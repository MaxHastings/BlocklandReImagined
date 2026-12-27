//! A selection as a copy job: the stack or box found a slice at a time,
//! then each brick taken into the copy a slice at a time.
use super::*;
use crate::blueprint::CopyBuilder;
use crate::session::copy_jobs::{CopyWork, Ending, Progress};
use crate::session::copy_store::CopyOutcome;
use crate::simulation::{BoxScan, Selection, StackScan, center_copy, spend, work};

/// A brick taken into a copy: read under its highlight and stored small.
const CAPTURE: u32 = work::EDIT * 2;

enum Finding {
    Stack(StackScan),
    Box { scan: BoxScan, limited: bool },
    Found,
}

/// Copying the stack at a brick or the bricks in a box for a player.
pub(in crate::session) struct SelectWork {
    finding: Finding,
    actor: Actor,
    rule: CopyRule,
    limit: usize,
    hold: CopyHold,
    package: String,
    selection: Selection,
    /// The bricks to take, in order: those held already first when adding.
    ids: Vec<BrickId>,
    next: usize,
    /// Taken already, when adding to a held copy.
    taken: Option<crate::id_map::IdSet>,
    builder: CopyBuilder,
    sources: Vec<BrickId>,
    area: Option<(Vec3, Vec3)>,
    /// Why it took nothing, once found.
    refusal: Option<Refusal>,
}

/// Why a selection took nothing: `trust`, `public`, `empty` or
/// `invalid`, and the words for it.
type Refusal = (&'static str, String);

impl SelectWork {
    #[allow(clippy::too_many_arguments)]
    fn new(
        s: &Session,
        owner: OwnerId,
        finding: Finding,
        limit: usize,
        rule: CopyRule,
        tool: &str,
        package: &str,
        hold: CopyHold,
    ) -> Result<Self> {
        let actor = s
            .peers
            .get(&owner)
            .context("Unknown connection")?
            .actor
            .clone();
        Ok(Self {
            finding,
            actor,
            rule,
            limit,
            hold,
            package: package.into(),
            selection: Selection::default(),
            ids: Vec::new(),
            next: 0,
            taken: None,
            builder: CopyBuilder::new(tool),
            sources: Vec::new(),
            area: None,
            refusal: None,
        })
    }

    /// The stack at `brick` ([`crate::simulation::Simulation::select_stack`]).
    #[allow(clippy::too_many_arguments)]
    pub fn stack(
        s: &Session,
        owner: OwnerId,
        brick: BrickId,
        limit: usize,
        reach: StackReach,
        rule: CopyRule,
        tool: &str,
        package: &str,
        hold: CopyHold,
    ) -> Result<std::result::Result<Self, Refusal>> {
        s.check_copy(limit, tool)?;
        let actor = &s.peers.get(&owner).context("Unknown connection")?.actor;
        let first = s
            .simulation
            .state()
            .bricks
            .get(&brick)
            .context("Unknown brick")?;
        if !admits(actor, rule, &s.simulation, brick, first) {
            return Ok(Err(if first.owner == 0 {
                ("public", "Public bricks cannot be copied.".to_string())
            } else {
                (
                    "trust",
                    "The brick's owner does not trust you enough to do that.".to_string(),
                )
            }));
        }
        let reach = crate::simulation::StackReach {
            up: reach.up,
            limited: reach.limited,
        };
        let scan = StackScan::new(&s.simulation, brick, reach, limit)?;
        Self::new(
            s,
            owner,
            Finding::Stack(scan),
            limit,
            rule,
            tool,
            package,
            hold,
        )
        .map(Ok)
    }

    /// The bricks in the box `min` to `max` ([`Session::copy_box`]).
    #[allow(clippy::too_many_arguments)]
    pub fn boxed(
        s: &Session,
        owner: OwnerId,
        (min, max): ([f32; 3], [f32; 3]),
        limited: bool,
        limit: usize,
        rule: CopyRule,
        tool: &str,
        package: &str,
        hold: CopyHold,
    ) -> Result<Self> {
        s.check_copy(limit, tool)?;
        let area = grid_box(min, max)?;
        let scan = BoxScan::new(&s.simulation, area, limited, limit);
        Self::new(
            s,
            owner,
            Finding::Box { scan, limited },
            limit,
            rule,
            tool,
            package,
            hold,
        )
    }

    /// Done finding: what to take, or why nothing.
    fn found(&mut self, s: &Session, owner: OwnerId) -> std::result::Result<(), Refusal> {
        let finding = std::mem::replace(&mut self.finding, Finding::Found);
        let selection = match finding {
            Finding::Stack(scan) => scan.selection,
            Finding::Box { scan, limited } => {
                let selection = scan.selection;
                if selection.bricks.is_empty() && selection.refused > 0 {
                    return Err((
                        "trust",
                        "The bricks in that box belong to builds that do not trust you enough."
                            .to_string(),
                    ));
                }
                if selection.bricks.is_empty() {
                    return Err((
                        "empty",
                        if limited {
                            "There are no bricks wholly inside that box."
                        } else {
                            "There are no bricks in that box."
                        }
                        .to_string(),
                    ));
                }
                selection
            }
            Finding::Found => unreachable!("found once"),
        };
        self.selection = Selection {
            bricks: Vec::new(),
            ..selection
        };
        // Added to the copy held from the same Add-On: its bricks first.
        let held = s
            .copies
            .get(&owner)
            .filter(|c| self.hold.add && c.package == self.package);
        self.ids = match held {
            Some(held) => {
                self.taken = Some(Default::default());
                let mut ids = Vec::with_capacity(held.sources.len() + selection.bricks.len());
                ids.extend_from_slice(&held.sources);
                ids.extend(selection.bricks);
                ids
            }
            None => selection.bricks,
        };
        // Grown once here, not doubled (and copied) a tick at a time.
        let taking = self.ids.len().min(self.limit);
        self.builder.reserve(taking);
        self.sources.reserve(taking);
        Ok(())
    }

    /// The copy taken, held by `owner`; or why there is none.
    pub fn complete(self, s: &mut Session, owner: OwnerId) -> Copied {
        match self.hold(s, owner) {
            Ok((selection, sources)) => Copied {
                selection: Selection {
                    bricks: sources.to_vec(),
                    ..selection
                },
                error: None,
            },
            Err(error) => Copied {
                selection: Default::default(),
                error: Some(error),
            },
        }
    }

    /// The copy taken, held by `owner`, with the selection's counts and
    /// the bricks it came from; or why there is none.
    fn hold(
        self,
        s: &mut Session,
        owner: OwnerId,
    ) -> std::result::Result<(Selection, Arc<Vec<BrickId>>), Refusal> {
        if let Some(refusal) = self.refusal {
            return Err(refusal);
        }
        let blueprint = self
            .builder
            .finish()
            .map_err(|error| ("invalid", format!("{error:#}")))?;
        let mut held = HeldCopy::new(self.sources, &self.package, self.rule.partial);
        held.stack = self.rule.stack;
        held.shown = !self.hold.hidden;
        held.area = self.area;
        // Added to: what glowed until let go still does.
        held.lit = self.hold.add
            && s.copies
                .get(&owner)
                .is_some_and(|c| c.lit && c.package == self.package);
        let sources = held.sources.clone();
        s.hold_blueprint(owner, Arc::new(blueprint), held);
        Ok((self.selection, sources))
    }
}

impl CopyWork for SelectWork {
    fn progress(&self) -> Progress {
        match &self.finding {
            Finding::Stack(scan) => Progress {
                action: "select",
                done: scan.selection.bricks.len(),
                queued: scan.queued(),
                ..Default::default()
            },
            Finding::Box { scan, .. } => Progress {
                action: "select",
                done: scan.found(),
                searched: Some(scan.searched()),
                ..Default::default()
            },
            Finding::Found => Progress {
                action: "select",
                done: self.next,
                total: self.ids.len(),
                ..Default::default()
            },
        }
    }

    fn step(&mut self, s: &mut Session, owner: OwnerId, budget: &mut u32) -> Result<bool> {
        // Like a mutating copy slice, capture uses current authority. A
        // partially read selection cannot keep stale grants across ticks;
        // refuse it without replacing the player's previous held copy.
        // A deliberately unrestricted read does not depend on trust.
        let current = s.live_copy_actor(owner, None)?;
        if current.owner != self.actor.owner
            || self.rule.trust != CopyTrust::None
                && (current.trust != self.actor.trust
                    || self.rule.admin && current.administrator != self.actor.administrator)
        {
            self.refusal = Some((
                "trust",
                "Copy permission changed while the selection was being read.".into(),
            ));
            return Ok(true);
        }
        self.actor = current;
        let (actor, rule) = (&self.actor, self.rule);
        let found = match &mut self.finding {
            Finding::Stack(scan) => {
                let sim = &s.simulation;
                scan.step(sim, budget, |id, b| admits(actor, rule, sim, id, b))?
            }
            Finding::Box { scan, .. } => {
                let sim = &s.simulation;
                scan.step(sim, budget, |id, b| admits(actor, rule, sim, id, b))
            }
            Finding::Found => true,
        };
        if !found {
            return Ok(false);
        }
        if !matches!(self.finding, Finding::Found)
            && let Err(refusal) = self.found(s, owner)
        {
            // Nothing to take: said when the job finishes.
            self.refusal = Some(refusal);
            return Ok(true);
        }
        let world = s.simulation.state();
        let definitions = &s.simulation.definitions;
        while let Some(&id) = self.ids.get(self.next) {
            if !spend(budget, CAPTURE) {
                return Ok(false);
            }
            self.next += 1;
            // Gone since it was found.
            let Some(brick) = world.bricks.get(&id) else {
                continue;
            };
            if self.taken.as_mut().is_some_and(|taken| !taken.insert(id)) {
                continue;
            }
            // Ownership/stack support can change after the finding pass,
            // independently of the actor's trust map. Read only what the
            // actual current brick still permits.
            if !admits(&self.actor, self.rule, &s.simulation, id, brick) {
                self.selection.refused += 1;
                continue;
            }
            if self.builder.len() >= self.limit {
                self.selection.limit_reached = true;
                break;
            }
            let brick = s.unlit(id, brick);
            self.builder.push(&brick, definitions)?;
            let (low, high) = crate::definitions::brick_box(&brick, &definitions.get(&brick)?.mesh);
            self.area = Some(match self.area {
                Some((a, b)) => (a.min(low), b.max(high)),
                None => (low, high),
            });
            self.sources.push(id);
        }
        // All in: moved round the copy's pivot, a slice at a time too.
        Ok(self.builder.is_empty() || center_copy(&mut self.builder, budget))
    }

    fn finish(self: Box<Self>, s: &mut Session, owner: OwnerId, ending: Ending) {
        let package = self.package.clone();
        // Told by count: the bricks' ids stay with the held copy.
        let none = Selection::default();
        let outcome = match ending {
            Ending::Done => match self.hold(s, owner) {
                Ok((selection, sources)) => CopyOutcome::selected(sources.len(), &selection, None),
                Err(error) => CopyOutcome::selected(0, &none, Some(error)),
            },
            Ending::Left => return,
            Ending::Canceled => CopyOutcome::selected(
                0,
                &none,
                Some(("canceled", "Selection canceled!".to_string())),
            ),
            Ending::Failed(error) => {
                CopyOutcome::selected(0, &none, Some(("invalid", format!("{error:#}"))))
            }
        };
        s.report_copy(&package, owner, outcome);
    }
}

#[cfg(test)]
mod authority_tests {
    use super::*;
    use bri_admin::Principal;
    use rapier3d::prelude::*;

    #[test]
    fn trust_revocation_aborts_a_sliced_selection_without_replacing_the_held_copy() {
        let mut s = Session::new(
            crate::simulation::Simulation::new(
                bri_world::World::new("Copy".into(), "test".into(), vec![[1.; 4]]),
                crate::testing::definitions(),
                vec![ColliderBuilder::cuboid(100.0, 0.5, 100.0).translation(Vector::Y * -0.5)],
            )
            .unwrap(),
        );
        let ann = s
            .join_verified(
                "Ann".into(),
                Vec3::new(0., 0.05, 8.),
                false,
                Some(Principal([1; 32])),
            )
            .unwrap();
        let bob = s
            .join_verified(
                "Bob".into(),
                Vec3::new(4., 0.05, 8.),
                false,
                Some(Principal([2; 32])),
            )
            .unwrap();
        let plant = |s: &mut Session, owner, x| {
            s.simulation
                .restore_one(Brick::new(
                    ContentRef::Resolved(crate::testing::PLATE.into()),
                    [x, 0.1, 0.25],
                    owner,
                ))
                .unwrap()
        };
        let own = plant(&mut s, ann, -0.25);
        for i in 0..64 {
            plant(&mut s, bob, 0.25 + i as f32 * 0.5);
        }
        s.simulation.settle();
        let rule = CopyRule {
            trust: CopyTrust::Full,
            public: false,
            admin: false,
            ..CopyRule::default()
        };
        let tool = bri_weapons::CORE_TOOLS[0];
        let old = s.copy_build(
            ann,
            own,
            100,
            StackReach {
                up: true,
                limited: true,
            },
            rule,
            tool,
            "fixture",
        );
        assert_eq!(old.selection.bricks, [own]);
        let before = s.blueprints[&ann].clone();
        s.command(
            bob,
            1,
            Command::TrustInvite {
                target: ann,
                level: 2,
            },
        )
        .unwrap();
        s.command(ann, 1, Command::AcceptTrust { from: bob })
            .unwrap();
        s.set_copy_work(32);
        s.start_select(
            ann,
            "fixture",
            SelectWhat::Box {
                area: ([0., 0., 0.], [32., 0.2, 0.5]),
                limited: true,
            },
            (100, rule, tool, CopyHold::default()),
        );
        assert!(
            s.copy_working(ann),
            "selection must span more than one tick"
        );
        s.step().unwrap();
        assert!(s.copy_working(ann), "still slicing the large selection");
        s.command(
            bob,
            2,
            Command::DemoteTrust {
                target: ann,
                level: 0,
            },
        )
        .unwrap();
        s.step().unwrap();
        assert!(!s.copy_working(ann));
        assert!(Arc::ptr_eq(&s.blueprints[&ann], &before));
        assert_eq!(s.copies[&ann].sources.as_slice(), [own]);
        // A deliberate no-trust rule is still allowed after revocation.
        let open = CopyRule {
            trust: CopyTrust::None,
            ..rule
        };
        let copied = s.copy_box(
            ann,
            [0., 0., 0.],
            [32., 0.2, 0.5],
            true,
            100,
            open,
            tool,
            "fixture",
        );
        assert_eq!(copied.selection.bricks.len(), 64, "{:?}", copied.error);
    }
}
