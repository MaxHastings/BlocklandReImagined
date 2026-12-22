//! Which behaviour the bot follows, what it tells its side, and the objective resource it takes up.
use super::*;

/// What this phase hands on.
pub(super) struct Choice {
    pub(super) enemy: Option<Seen>,
    pub(super) can_gun: bool,
    pub(super) near: f32,
    pub(super) situation: Situation,
    pub(super) behaviour: Behaviour,
    pub(super) callout: Option<String>,
    pub(super) selected_objective: Option<objectives::View>,
}

impl Session {
    pub(super) fn bot_choose(
        &mut self,
        bot: OwnerId,
        tick: u64,
        senses: &Senses,
        stakes: &Stakes,
    ) -> Result<Option<Choice>> {
        let &Senses {
            ref state,
            ref driving,
            feet,
            ref body,
            leash,
            swim,
            ref sight,
            followed,
            hurt_by,
            threat,
            flee_from,
            ..
        } = senses;
        let &Hand { weapon, .. } = &senses.hand;
        let &Stakes {
            holding,
            vehicle_weapon,
            can_retaliate,
            objective,
            opportunity,
            objective_holding,
            objective_hold_control,
            contest_engaged,
            menace,
            mounted,
            ref allies,
            cover,
            arm,
            damageable,
            gate,
            hurt_now,
            ref intents,
            seats,
            mount,
            sightline,
            carries,
            explore_to,
            respawn_worth,
            deficit,
            target_gone,
            ref kind,
            spare_band,
            exposed,
            idle_player,
            ..
        } = stakes;
        let &Shot {
            ally_in_way, harm, ..
        } = &stakes.shot;
        let mut leash = leash;
        let simulation = &self.simulation;
        let clear = move |a: Vec3, b: Vec3| {
            let d = b - a;
            super::super::admin_players::world_ray(simulation, a, d.normalize_or_zero(), d.length())
                .is_none()
        };
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        if std::mem::take(&mut brain.rehome) {
            brain.home = feet;
            brain.leash = feet;
            leash = brain.leash(driving.is_some());
        }
        if brain.sequence == 0 {
            brain.yaw = state.yaw;
        }
        // Remember enemies seen, and where a hit came from.
        let memory_ticks = ticks(kind.memory_seconds);
        let mut warn = None;
        match sight.target {
            Some(seen) => {
                let fresh = brain.target != Some(seen.owner);
                if fresh {
                    brain.target = Some(seen.owner);
                    brain.seen_since = tick;
                    self.bots.reports.tell(Report::Spotted(bot, seen.owner));
                }
                brain.perceive(seen.owner, seen.real, feet, tick, fresh, damageable);
                let knowledge = Knowledge {
                    subject: seen.owner,
                    at: seen.real,
                    observed: tick,
                    expires: tick + memory_ticks,
                };
                brain.memory = Some(knowledge);
                brain.evidence_search.observe(knowledge, feet);
                if cadence::beat(bot, cadence::salt::ALERT, tick, 30) || brain.seen_since == tick {
                    warn = Some(knowledge);
                }
            }
            None => {
                if let Some(lost) = brain.target.take()
                    && self.peers.get(&lost).is_some_and(|p| p.combat.alive)
                {
                    self.bots.reports.tell(Report::LostEnemy(bot, lost));
                }
                if let Some(k) = hurt_by.or(followed) {
                    if brain.memory.is_none_or(|old| old.observed <= k.observed) {
                        brain.memory = Some(k);
                    }
                    warn = hurt_by;
                }
            }
        }
        // A hit still interrupts at once; return fire waits its reaction.
        if let Some(k) = hurt_by {
            brain.hurt_by(&k, feet, tick);
        }
        if kind.alerts_allies
            && let Some(knowledge) = warn
        {
            self.bots.alerts.push(Alert {
                from: bot,
                knowledge,
                reach: kind.sight,
            });
        }
        let away = leash.away(feet);
        if away > leash.radius {
            brain.memory = None;
            brain.evidence_search.clear();
            brain.target = None;
        }

        // Behaviour: the most urgent that applies.
        let enemy = sight.target.filter(|_| away <= leash.radius);
        // An enemy in sight it can shoot on the way to an objective that
        // needs only its feet (run and gun).
        let can_gun = enemy.is_some()
            && weapon.is_some_and(|w| !w.melee)
            && objective.is_some_and(|view| view.feet_only());
        let (near, far) = if driving.is_some() && !vehicle_weapon {
            spare_band.unwrap_or((0.0, 0.0))
        } else {
            weapon.map_or((2.0, 3.0), |w| w.band())
        };
        let remembers = brain
            .search_knowledge(tick)
            .is_some_and(|m| brain.may_pursue(m.at) && !brain.evidence_search.exhausted_for(m));
        let situation = Situation {
            holding: holding && !objective_hold_control,
            interaction: opportunity.map_or(0.0, |o| o.utility),
            objective: objective.is_some(),
            committed: objective.is_some_and(|view| view.committed),
            arm: arm.map_or(0.0, |(_, score)| score),
            // A swimmer reaches any depth, and a swing reaches round it
            // alike: only how far counts.
            spared: 1.0 - menace,
            exposed,
            enemy: enemy
                // A visible enemy above still warrants holding the reachable
                // frontier. It might descend or allies might provide support;
                // unseen enemies retain the ordinary bounded search policy.
                .filter(|seen| {
                    brain.may_pursue(seen.real) || seen.feet.y > feet.y + body.step + 1.0
                })
                .map(|seen| {
                    if swim.is_some() || weapon.is_none_or(|w| w.melee) {
                        (seen.feet.distance(feet), 0.0)
                    } else {
                        (flat(seen.feet - feet).length(), seen.feet.y - feet.y)
                    }
                }),
            far,
            step: body.step,
            // A ranged weapon shoots up at what its band reaches; only a
            // body or melee hit must be level with its enemy.
            reach_up: weapon
                .filter(|w| !w.melee && far > 0.0)
                .map_or(0.0, |_| far),
            // Nor is searching where it cannot reach them.
            // Nor once it has looked everywhere that evidence leads: it
            // gets on with something else rather than stand there until
            // the memory fades.
            hunted: threat.is_some() && sight.target.is_none(),
            remembers,
            // Strayed past where it strolls; while it works a body or a
            // seat (an interaction, idle play's included) its leash is
            // the chase's, as for a fight.
            strayed: if brain.tethered() && idle_player.is_none() {
                let radius = if opportunity.is_some() {
                    brain.chase_radius()
                } else {
                    brain.stroll_radius()
                };
                (away - radius) / STRAY
            } else {
                0.0
            },
            // Returning home is idle work, not a competing reaction to a
            // valid target or a dated search still being carried out.
            pursuing: brain.objective.pursuing()
                || enemy.is_some() && (kind.weight("chase") > 0.0 || kind.weight("fight") > 0.0)
                || remembers && kind.weight("search") > 0.0,
            explore: explore_to.is_some(),
            flee: flee_from.is_some(),
            // Never a way out of a fight: not with an enemy in sight or
            // one that hurt it, nor while it carries something.
            trapped: if brain.auto_respawn
                && sight.target.is_none()
                && hurt_by.is_none()
                && !holding
                && !objective.is_some_and(|view| view.committed)
            {
                respawn_worth
            } else {
                0.0
            },
        };
        // Across its band; up, what a jump brings within its band.
        brain.reach = (situation.far.max(2.0), body.jump + 1.0 + situation.reach_up);
        brain.chase_feet = enemy.map(|seen| seen.feet);
        let mut scores = behaviour::scores(&situation, |b| kind.weight(b.name()));
        // What the choice must answer at once (`behaviour::Hold`): urgent
        // damage, an objective offered (one gone a moment is held, `paused`),
        // picked up or dropped, an enemy coming into sight, another target,
        // or the target dead or gone (one out of sight a moment is held). A choice no longer possible, or a must-do
        // one winning, the rule sees for itself.
        let target = sight.target.map(|seen| seen.owner);
        let retarget = brain
            .choice_was
            .target
            .is_some_and(|t| target.is_some_and(|now| now != t));
        // Hurt by the one it already went after tells it nothing new: only
        // a hit from someone else re-opens the choice at once.
        let hurt_anew =
            hurt_now && hurt_by.is_some_and(|k| brain.choice_was.target != Some(k.subject));
        let interrupt = hurt_anew
            || situation.flee && !brain.choice_was.flee
            || situation.objective && !brain.choice_was.objective
            || situation.committed != brain.choice_was.committed
            || situation.holding != brain.choice_was.holding
            || retarget
            || target_gone
            || brain.behaviour == Behaviour::Wander
                && brain.choice_was.target.is_none()
                && target.is_some();
        brain.choice_was = ChoiceWas {
            flee: situation.flee,
            objective: situation.objective,
            committed: situation.committed,
            holding: situation.holding,
            target,
        };
        // What each option would do, and what allies' intents add to it
        // (`team`): never while it carries an objective or is urgent.
        let choices = team_choices(
            opportunity,
            enemy,
            brain.memory,
            arm.map(|(at, _)| at),
            objective,
            brain.home,
            brain.spot.map_or(feet, |a| a.at),
            carries,
            explore_to,
        );
        let plain_before = team::pressed(&kind.team, deficit, &mut scores);
        let claims = &self.bots.claims;
        brain.team.terms = team::side_terms(
            &kind.team,
            bot,
            gate,
            |b| claims.held_since(bot, b as u8, choices[b].target, tick),
            &mut scores,
            &choices,
            intents,
            &clear,
        );
        brain.team.allies = intents.len();
        // The plain pick, or a near one the surprise chooser takes.
        brain.surprise.gate = gate;
        let behaviour = surprise::behaviour(
            &mut brain.surprise,
            &kind.surprise,
            kind.hold(),
            &scores,
            interrupt,
            // Between steps, or the objective gone a moment as one step
            // hands over to the next (a checkpoint reached), or the enemy
            // it chases out of sight a moment (heading for where it was
            // last seen): held, not dropped for a tick.
            brain.behaviour == Behaviour::Objective
                && (brain.objective.between_steps() || objective.is_none())
                || brain.behaviour == Behaviour::Chase
                    && target.is_none()
                    && brain.memory.is_some(),
            if can_retaliate {
                &behaviour::MUST_ARMED
            } else {
                &behaviour::MUST
            },
            gate,
            tick,
        );
        // A choice the terms changed is called out, else a vehicle's seats
        // newly offered, or a shot held for an ally in its way (`team`).
        let offering = seats.is_some() && seats != brain.team.offered;
        brain.team.offered = seats;
        let callout = (tick >= brain.team.next_callout)
            .then(|| {
                (behaviour != brain.behaviour && behaviour as usize != plain_before)
                    .then(|| {
                        team::callout(
                            &kind.team,
                            &brain.team.terms,
                            plain_before,
                            behaviour as usize,
                        )
                    })
                    .flatten()
                    .or_else(|| {
                        team::call(&kind.team, offering, ally_in_way && sight.target.is_some())
                    })
            })
            .flatten()
            .map(str::to_owned);
        if behaviour != brain.behaviour {
            brain.behaviour_since = tick;
        }
        brain.behaviour = behaviour;
        // A driver's harm is its shot's, else what its chassis sweeps.
        let harm = harm.or(brain.sweep.take());
        let chosen = choices[behaviour as usize];
        self.bots.claims.publish(
            bot,
            claims::Intent {
                option: behaviour as u8,
                since: self
                    .bots
                    .claims
                    .held_since(bot, behaviour as u8, chosen.target, tick),
                place: chosen.place,
                target: chosen.target,
                seats,
                harm,
                mount,
                sight: sightline,
                flavour: brain.surprise.flavour().map(|f| f as u8),
                until: tick + 3,
            },
        );
        let mut selected_objective = objective.filter(|_| behaviour == Behaviour::Objective);
        let objective_resource = selected_objective
            .and_then(|view| view.resource)
            .filter(|_| {
                // After real sensor admission, the native grip already owns
                // exclusivity. A stationary delayed guard needs no advisory
                // approach lease; expiring that lease must not release an
                // otherwise valid physical hold. The provider still checks
                // identity, inventory, permission and occupancy every turn.
                // A delivered loose body likewise needs no lease while its
                // authored delay runs; an ally may take it up meanwhile.
                !selected_objective.is_some_and(|view| {
                    view.waiting
                        && if view.held.is_some() {
                            objective_holding
                        } else {
                            view.drive.is_none() && view.board.is_none()
                        }
                })
            });
        if behaviour != Behaviour::Interact
            && self
                .bots
                .claims
                .owner_claim(bot, tick)
                .is_some_and(|claim| {
                    objective_resource != Some(claim.resource) || claim.subject != bot
                })
        {
            self.bots.claims.release_interaction(bot);
        }
        if let Some(resource) = objective_resource {
            if self.bots.claims.acquire(
                bot,
                bot,
                resource,
                selected_objective.unwrap().point.distance(feet),
                tick,
                |o| allies.contains(&o),
            ) {
                // Boarding ends the walk to the seat and starts the drive:
                // the drive's progress counts from where it begins.
                self.bots.claims.leg(
                    bot,
                    mounted == Some(resource.vehicle()),
                    selected_objective.unwrap().point.distance(feet),
                    tick,
                );
                self.bots.claims.progress(
                    bot,
                    selected_objective.unwrap().point.distance(feet),
                    selected_objective.unwrap().physical_progress || contest_engaged,
                    tick,
                );
            } else if let Some((point, view)) = cover {
                // A teammate has the body: keep the objective and cover
                // behind it instead, ready to take it up when the claim ends.
                selected_objective = Some(objectives::View::locomotion(point, view.aim));
            } else {
                // Advisory contention blocks this proposed action, never the
                // authority/physics rules. It cannot grant tool or seat use.
                // Retry a blocked walk to a seat. A driver who already
                // boarded and failed a delivery needs a different method.
                if selected_objective.is_some_and(|view| view.board.is_some()) {
                    brain
                        .objective
                        .navigation_failed(tick, "objective resource claimed");
                } else {
                    brain.objective.fail(tick, "objective resource claimed");
                }
                brain.set_goal(None);
                brain.native_combat_tick = None;
                selected_objective = None;
            }
        }
        Ok(Some(Choice {
            enemy,
            can_gun,
            near,
            situation,
            behaviour,
            callout,
            selected_objective,
        }))
    }
}

/// What each of a bot's options would do (`team::Choice`): where it would
/// stand, what it acts on and whose seat it takes. A fight stands where it
/// is, or at `exit`, the nearest place out of a teammate's line of fire.
#[allow(clippy::too_many_arguments)]
fn team_choices(
    opportunity: Option<interactions::Opportunity>,
    enemy: Option<Seen>,
    memory: Option<Knowledge>,
    arm: Option<Vec3>,
    objective: Option<objectives::View>,
    home: Vec3,
    stand: Vec3,
    carries: Option<(u64, Vec3)>,
    explore: Option<Vec3>,
) -> [team::Choice; Behaviour::COUNT] {
    use claims::{Resource, Target};
    let mut c = [team::Choice::default(); Behaviour::COUNT];
    let at = |b: Behaviour| b as usize;
    // Where it would go looking: teammates look elsewhere (`explore`).
    c[at(Behaviour::Explore)].place = explore;
    if let Some(o) = opportunity {
        c[at(Behaviour::Interact)] = team::Choice {
            place: Some(o.point),
            target: match o.resource {
                Resource::Body { vehicle } => Some(Target::Object(vehicle)),
                Resource::Seat { .. } => None,
            },
            seat: match o.resource {
                Resource::Seat { vehicle, .. } => Some(vehicle),
                Resource::Body { .. } => None,
            },
            ..Default::default()
        };
    }
    if let Some(seen) = enemy {
        let target = Some(Target::Player(seen.owner));
        c[at(Behaviour::Fight)] = team::Choice {
            place: Some(stand),
            target,
            ..Default::default()
        };
        c[at(Behaviour::Chase)].target = target;
    }
    // A search goes to look where the enemy was: searchers crowd one spot,
    // but one coming to back up an ally on that enemy is not a pile-on.
    if let Some(k) = memory {
        c[at(Behaviour::Search)].place = Some(k.at);
    }
    c[at(Behaviour::Arm)].place = arm;
    c[at(Behaviour::Return)].place = Some(home);
    if let Some(v) = objective {
        c[at(Behaviour::Objective)] = team::Choice {
            // Only a team's step crowds a teammate's: one's own progress
            // is not given way to an ally making the same.
            place: (v.shared).then_some(v.point),
            target: v
                .resource
                .map(|r| Target::Object(r.vehicle()))
                .or(v.enemy.map(Target::Player)),
            seat: v.board.map(|(vehicle, _)| vehicle),
            ..Default::default()
        };
    }
    for choice in &mut c {
        choice.carries = carries;
    }
    c
}
