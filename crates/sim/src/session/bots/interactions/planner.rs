//! What a driver works out before it drives: from exactly where its
//! chassis is, a move for each stretch of road it can see, found by trying
//! moves with that chassis on a private copy of the scenery. A move that
//! leads nowhere is taken back. Moves that worked are remembered by place
//! and tried first next time. Nothing here touches the live world.
//!
//! The copy of the scenery is thrown away when the scenery changes; the
//! remembered moves stay, since every one is tried again before it is used.
use super::wheeled::{Chassis, Dice, Move, Other, Outcome, Rig, State};
use super::*;
use std::collections::BTreeMap;

/// How far down the road a driver plans.
const AHEAD: f32 = 120.;
/// Moves a driver may try for one decision.
const TRIES: usize = 1200;
/// Ways of getting through a stretch carried on from.
const BRANCHES: usize = 3;
/// Batches of guesses before a stretch is given up on.
const ROUNDS: usize = 8;
/// Rounds tried with the wheels level before the nose is used too.
const LEVEL: usize = 3;
/// Room a careful driver likes to leave.
const ROOM: f32 = 3.;
/// Past this temper a driver goes looking for contact.
const BULLY: f32 = 0.5;
/// Ticks a run-up is counted as worse than it is.
const BACKING: f32 = 600.;

type Key = [[i32; 3]; 2];

fn key(from: Vec3, to: Vec3) -> Key {
    [from, to].map(|p| (p * 2.).round().as_ivec3().to_array())
}

#[derive(Default)]
pub(in crate::session::bots) struct Planner {
    known: BTreeMap<(String, Key), Move>,
    /// The scenery as last copied, and chassis standing in copies of it.
    colliders: Vec<Collider>,
    rigs: BTreeMap<(String, u32), Vec<Option<Rig>>>,
    dice: u64,
}

/// One decision's search.
struct Search<'a> {
    definition: &'a bri_vehicles::Definition,
    chassis: Chassis,
    colliders: &'a [Collider],
    waters: &'a [bri_content::water::Water],
    known: &'a BTreeMap<(String, Key), Move>,
    rigs: &'a mut Vec<Option<Rig>>,
    road: &'a [Vec3],
    /// The chassis nearby, and how this driver feels about them: from
    /// giving them room (-1) to leaning on them (1).
    others: &'a [Other],
    temper: f32,
    dice: Dice,
    tried: usize,
    /// The longest chain found: its moves.
    best: Vec<Move>,
    /// How long the first of them took.
    first: u32,
    /// A move for the stretch in hand that got through only from exactly
    /// here: better than none, when nothing sturdier does.
    fragile: Option<(Move, u32)>,
}

impl Search<'_> {
    /// Try each move from `state` over stretch `leg`, one thread per rig.
    fn trial(&mut self, leg: usize, state: &State, moves: &[Move]) -> Vec<Option<Outcome>> {
        let Self {
            definition,
            chassis,
            colliders,
            waters,
            rigs,
            road,
            others,
            ..
        } = self;
        // Only the stretch in hand can know where they will be.
        let others = if leg == 0 { *others } else { &[] };
        let stretch = &road[leg..];
        // Nothing seen past the way out: the stretch in hand ends the road.
        let ending = leg == 0 && road.len() <= 3;
        let share = moves.len().div_ceil(rigs.len()).max(1);
        std::thread::scope(|scope| {
            let threads: Vec<_> = moves
                .chunks(share)
                .zip(rigs.iter_mut())
                .map(|(moves, slot)| {
                    let (definition, chassis, colliders, waters) =
                        (*definition, *chassis, *colliders, *waters);
                    scope.spawn(move || {
                        moves
                            .iter()
                            .map(|&step| {
                                if slot.as_ref().is_none_or(Rig::wrecked) {
                                    *slot = Rig::new(colliders, definition, chassis.scale);
                                }
                                slot.as_mut()?
                                    .among(others, state, step, stretch, &chassis, waters, ending)
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            threads
                .into_iter()
                .flat_map(|t| t.join().unwrap_or_default())
                .collect()
        })
    }

    /// Extend `chain` from `state` at stretch `leg`; true once it reaches
    /// as far as a driver plans.
    fn extend(&mut self, leg: usize, state: &State, seen: f32, chain: &mut Vec<Move>) -> bool {
        if chain.len() > self.best.len() {
            self.best.clone_from(chain);
        }
        // However long the stretch in hand, look past it: how to arrive
        // depends on what comes next.
        if leg + 1 >= self.road.len() || leg >= 2 && seen >= AHEAD {
            return true;
        }
        let length = self.road[leg].distance(self.road[leg + 1]);
        let known = self
            .known
            .get(&(
                self.definition.id.clone(),
                key(self.road[leg], self.road[leg + 1]),
            ))
            .copied();
        let mut taken = 0;
        for round in 0.. {
            // Having found nothing at all for the stretch in hand is worth
            // the whole budget; anything further on only its share.
            let empty_handed = chain.is_empty() && self.best.is_empty() && self.fragile.is_none();
            if self.tried >= TRIES || round >= ROUNDS && !empty_handed {
                break;
            }
            let count = self.rigs.len();
            let moves: Vec<Move> = (0..count)
                .map(|i| match (round, i) {
                    (0, 0) => known.unwrap_or(Move::PLAIN),
                    (0, 1) => Move::PLAIN,
                    _ => {
                        let near = known.filter(|_| i % 2 == 0 && round < 3);
                        Move::guess(&mut self.dice, near, round >= LEVEL)
                    }
                })
                .collect();
            // What worked before is tried alone first: usually enough, on an
            // empty road.
            let moves = if round == 0 && known.is_some() && (leg > 0 || self.others.is_empty()) {
                moves[..1].to_vec()
            } else {
                moves
            };
            self.tried += moves.len();
            let temper = self.temper;
            // Time, and what the driver thinks of how close it came.
            let cost = |o: &Outcome| {
                let near = (ROOM - o.nearest).clamp(0., ROOM);
                let touched = o.nearest < 0.;
                if temper > BULLY {
                    o.ticks as f32 - if touched { 60. } else { 0. }
                } else {
                    o.ticks as f32 + near * 30. * (1. - temper)
                }
            };
            let mut through: Vec<_> = moves
                .iter()
                .zip(self.trial(leg, state, &moves))
                .filter_map(|(&m, r)| {
                    // Backing up in traffic is a last resort.
                    let retreat = if m.backs_up() { BACKING } else { 0. };
                    r.map(|o| (m, o.end.clone(), o.ticks, cost(&o) + retreat))
                })
                .collect();
            through.sort_by(|a, b| a.3.total_cmp(&b.3));
            // The quickest, and a gentler arrival in case the quickest
            // leaves no way on.
            if through.len() > 2 {
                let slowest = (1..through.len())
                    .min_by(|&a, &b| through[a].1.speed().total_cmp(&through[b].1.speed()))
                    .unwrap_or(1);
                through.swap(1, slowest);
            }
            for (step, end, ticks, _) in through {
                // A move that only works from exactly here is a coin flip,
                // for this stretch and for how the next one is taken.
                if chain.is_empty() {
                    let mut dice = self.dice;
                    let close = [state.roughened(&mut dice), state.roughened(&mut dice)];
                    self.dice = dice;
                    if close.iter().any(|near| {
                        self.trial(leg, near, &[step])
                            .first()
                            .is_none_or(Option::is_none)
                    }) {
                        if chain.is_empty() {
                            self.fragile.get_or_insert((step, ticks));
                        }
                        continue;
                    }
                }
                if chain.is_empty() {
                    self.first = ticks;
                }
                chain.push(step);
                if self.extend(leg + 1, &end, seen + length, chain) {
                    return true;
                }
                chain.pop();
                taken += 1;
                if taken >= BRANCHES || self.tried >= TRIES {
                    return false;
                }
            }
        }
        false
    }
}

/// Everything one decision needs, owned, so it can be made off the game's
/// own thread.
struct Question {
    definition: bri_vehicles::Definition,
    chassis: Chassis,
    state: State,
    points: Vec<Vec3>,
    others: Vec<Other>,
    temper: f32,
    waters: Vec<bri_content::water::Water>,
}

/// The move to make and how long it should take; `None` when nothing tried
/// gets through.
type Answer = Option<(Move, u32)>;

impl Planner {
    fn answer(&mut self, q: &Question) -> Answer {
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        let rigs = self
            .rigs
            .entry((q.definition.id.clone(), q.chassis.scale.to_bits()))
            .or_insert_with(|| (0..cores.saturating_sub(1).max(2)).map(|_| None).collect());
        let mut search = Search {
            definition: &q.definition,
            chassis: q.chassis,
            colliders: &self.colliders,
            waters: &q.waters,
            known: &self.known,
            rigs,
            road: &q.points,
            others: &q.others,
            temper: q.temper,
            dice: Dice(self.dice),
            tried: 0,
            best: Vec::new(),
            first: 0,
            fragile: None,
        };
        // What stands still is scenery, and stays in the way.
        let parked: Vec<Other> = q
            .others
            .iter()
            .copied()
            .filter(|o| o.velocity.length() < STOPPED_SPEED)
            .collect();
        search.extend(0, &q.state, 0., &mut Vec::new());
        if search.best.is_empty() && search.fragile.is_none() && parked.len() < q.others.len() {
            // No way through without touching someone moving: go anyway.
            search.others = &parked;
            search.tried = 0;
            search.extend(0, &q.state, 0., &mut Vec::new());
        }
        let (dice, best, ticks, fragile) = (search.dice, search.best, search.first, search.fragile);
        self.dice = dice.0;
        for (leg, &step) in best.iter().enumerate() {
            let at = key(q.points[leg], q.points[leg + 1]);
            self.known.insert((q.definition.id.clone(), at), step);
        }
        best.first().map(|&step| (step, ticks)).or(fragile)
    }
}

/// Who asked, for which point, and the thread that has the planner.
type Working = (OwnerId, Vec3, std::thread::JoinHandle<(Planner, Answer)>);

/// The planner and the one question it may be working on in the background.
#[derive(Default)]
pub(in crate::session) struct Planning {
    /// Answer on a thread of its own, as a live game does, instead of
    /// within the tick.
    pub background: bool,
    /// The scenery has changed since it was last copied.
    stale: bool,
    planner: Planner,
    pub lines: super::lines::Lines,
    working: Option<Working>,
    ready: BTreeMap<OwnerId, (Vec3, Answer)>,
}

impl Planning {
    /// Bricks or map geometry changed: rehearse on a fresh copy from now on,
    /// and drop answers worked out on the old one.
    pub fn scenery_changed(&mut self, boxes: &[(Vec3, Vec3)]) {
        self.stale = true;
        self.lines.touched(boxes);
        self.ready.clear();
    }
}

impl Session {
    /// Make bot decisions on a background thread, so that thinking never
    /// holds up a tick. A live host turns this on.
    pub fn set_bot_planning_in_background(&mut self, on: bool) {
        self.bots.planning.background = on;
    }

    /// The move `bot` should make from where its chassis really is, with the
    /// road `points` ahead: `points[0]` to `points[1]` is the stretch in
    /// hand. `None` while it is still being worked out.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn bot_plan_move(
        &mut self,
        bot: OwnerId,
        definition: &str,
        chassis: Chassis,
        state: State,
        points: &[Vec3],
        others: &[Other],
        temper: f32,
    ) -> Option<Answer> {
        let mut planning = std::mem::take(&mut self.bots.planning);
        let answer = self.planned(
            &mut planning,
            bot,
            definition,
            (chassis, state),
            points,
            others,
            temper,
        );
        self.bots.planning = planning;
        answer
    }

    #[allow(clippy::too_many_arguments)]
    fn planned(
        &mut self,
        planning: &mut Planning,
        bot: OwnerId,
        definition: &str,
        (chassis, state): (Chassis, State),
        points: &[Vec3],
        others: &[Other],
        temper: f32,
    ) -> Option<Answer> {
        if planning.working.as_ref().is_some_and(|w| w.2.is_finished())
            && let Some((asker, to, thread)) = planning.working.take()
            && let Ok((planner, answer)) = thread.join()
        {
            planning.planner = planner;
            planning.ready.insert(asker, (to, answer));
        }
        let to = points[1];
        if let Some((for_point, answer)) = planning.ready.remove(&bot)
            && for_point.distance(to) < 0.5
        {
            return Some(answer);
        }
        if planning.working.is_some() {
            return None;
        }
        let planner = &mut planning.planner;
        if std::mem::take(&mut planning.stale) {
            planner.colliders.clear();
            planner.rigs.clear();
        }
        // Every rehearsal needs the road under it.
        if planner.colliders.is_empty() {
            let sim = &self.simulation;
            planner.colliders = sim
                .physics
                .colliders
                .iter()
                .filter(|(_, c)| {
                    !c.is_sensor() && c.parent().is_none_or(|b| sim.physics.bodies[b].is_fixed())
                })
                .map(|(_, c)| c.clone())
                .collect();
        }
        let question = Question {
            definition: self
                .vehicles
                .world
                .as_ref()
                .and_then(|w| w.definition(definition))?
                .clone(),
            chassis,
            state,
            points: points.to_vec(),
            others: others.to_vec(),
            temper,
            waters: self.simulation.waters.clone(),
        };
        if !planning.background {
            return Some(planner.answer(&question));
        }
        let mut planner = std::mem::take(planner);
        planning.working = Some((
            bot,
            to,
            std::thread::spawn(move || {
                let answer = planner.answer(&question);
                (planner, answer)
            }),
        ));
        None
    }
}
