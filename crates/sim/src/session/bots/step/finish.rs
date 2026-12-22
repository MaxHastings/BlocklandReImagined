//! One order decides between the proposals, safety has the last word, stalls are judged and the tick is carried out.
use super::*;

impl Session {
    pub(super) fn bot_finish(
        &mut self,
        bot: OwnerId,
        tick: u64,
        senses: Senses,
        stakes: &Stakes,
        choice: &Choice,
        route: &Route,
        play: &Play,
        gaze: &Gaze,
        motion: Motion,
    ) -> Result<()> {
        let Senses {
            ref state,
            eye,
            ref driving,
            feet,
            ref body,
            swim,
            wet,
            ref sight,
            ..
        } = senses;
        let Hand {
            native_choice,
            held,
            ref bite,
            weapon,
            ..
        } = senses.hand;
        let &Stakes {
            grabbing,
            vehicle_weapon,
            ..
        } = stakes;
        let &Shot {
            mounted_charging,
            charged_ready,
            ..
        } = &stakes.shot;
        let &Choice {
            behaviour,
            ref callout,
            selected_objective,
            ..
        } = choice;
        let &Route { support_jump, .. } = route;
        let &Play {
            pushing,
            quarry,
            goal_at,
            levels,
            ref act,
            ref extra,
            ref breach,
            wanted,
            ..
        } = play;
        let &Gaze { gunning, fire, .. } = gaze;
        let Motion {
            mut input,
            forward,
            right,
            mut proposals,
            missed,
            ..
        } = motion;
        // Walking into something: hop, then plan again, then give up. One
        // judge says whether it is getting anywhere; held back at an edge
        // it is not (safety only takes a walk away, so a walk proposed is
        // one it tries). Getting somewhere is net progress across a window
        // (`route`), not moving at an instant: wobbling on a roof's edge or
        // between two spots is as stuck as standing against a wall. (Not
        // pressing against what it came to work: an item to pick up, a
        // brick or a body to use, at the goal itself.)
        let trying = proposals
            .iter()
            .max_by_key(|p| p.walk.is_some().then_some(p.mover))
            // Deliberate diversions are not failed attempts at the route.
            .filter(|p| !matches!(p.mover, act::Mover::Goof | act::Mover::Dodge))
            .and_then(|p| p.walk)
            .is_some_and(|walk| walk != Vec3::ZERO);
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        let at_work = at_work(
            brain.goal,
            feet,
            body,
            wanted.is_some(),
            selected_objective.is_some_and(|v| v.feet_only()),
        );
        let walking = driving.is_none()
            && trying
            && pushing.is_none()
            && !at_work
            && wanted.is_some_and(|w| matches!(w.mode, Mode::Walk | Mode::Swim));
        let stalled = walking
            && brain
                .progress
                .stalled(feet, self.peers[&bot].player.tuning().forward, 120.0, tick);
        if !walking {
            brain.progress.reset();
        }
        // Trapped: trying again and again to get somewhere beyond
        // `2 * PINNED` (walking at it, or wanting a goal it has no route
        // to), and still within `PINNED` of where it began. A stroll that
        // gets there leaves the spot, which clears it, as does no try for
        // `TRY_GAP`. An objective's step is the step's to give up (its own
        // deadline), not a trap.
        let far_goal = brain.goal.is_some_and(|g| {
            !matches!(g, Goal::Objective(_))
                && flat(g.point(brain.home) - feet).length() > 2.0 * PINNED
        });
        let tries = far_goal
            && driving.is_none()
            && pushing.is_none()
            && !at_work
            && (walking || wanted.is_none());
        brain.pinned = update_pinned(
            brain.pinned,
            feet,
            tick,
            tries,
            state.grounded || wet || state.jetting,
        );
        // A goof's, an extra's, an objective's (into a body) or the stall
        // judge's hop, which safety lets through where it comes down on
        // floor. The first window gone nowhere hops (off a body it stands
        // on, over what its shins catch); the next plans again.
        let into_body = selected_objective.is_some_and(|v| v.jump);
        let stall_hop = stalled && brain.progress.stalls() == 1;
        // Stalled while still moving (wobbling between two spots, not
        // pressed against what it cannot pass): its jump carries it on the
        // way it moves, so safety judges where it comes down, as a hop's.
        let in_place = flat(Vec3::from(state.velocity)).length() <= STILL_HOP;
        let controls = act::resolve(
            &mut proposals,
            act::Press {
                hop: act.jump || extra.jump || into_body || stall_hop && !in_place,
                jump: stall_hop && in_place || support_jump,
                crouch: act.crouch || extra.crouch,
                jet: extra.jet,
            },
        );
        (input.crouch, input.jet) = (controls.crouch, controls.jet);
        // Safety follows the exact leg the controller is executing,
        // including a verified bridge into the route. Later waypoints do
        // not authorize this step's descent.
        let route_floor = wanted.map(|way| way.feet.y);
        // The walk grid leaves vehicles out. Walk around them except
        // when pushing one or boarding the vehicle we're approaching.
        // A narrow bay can leave no space beside the door. Within a
        // stride, hop onto the sill when walking into the hull stalls.
        // Use the usual landing check and the real boarding reach.
        let boarding = selected_objective
            .filter(|_| {
                driving.is_none()
                    && swim.is_none()
                    && !wet
                    && matches!(controls.by, None | Some(act::Mover::Route))
            })
            .and_then(|view| view.board)
            .and_then(|(id, seat)| {
                self.observed_vehicle(id)
                    .and_then(|v| v.seats.get(usize::from(seat)))
            })
            .map(|seat| Vec3::from(seat.transform.position) - feet)
            .filter(|delta| {
                flat(*delta).length() < body.width * 3.0 && delta.y.abs() < body.height
            });
        let controls = act::Controls {
            hop: controls.hop
                || boarding.is_some()
                    && state.grounded
                    && flat(Vec3::from(state.velocity)).length() < 1.,
            walk: if let Some(delta) = boarding {
                flat(delta).normalize_or_zero()
            } else if driving.is_none() && pushing.is_none() {
                self.bot_vehicle_detour(bot, controls.walk, quarry, goal_at)
            } else {
                controls.walk
            },
            ..controls
        };
        let (direction, vetoed, jump) = self.bot_safe_walk(
            bot,
            body,
            feet,
            state,
            controls,
            act::Ground {
                route_floor,
                driving: driving.is_some(),
                swimming: swim.is_some() || wet,
                air_leg: matches!(
                    controls.by,
                    Some(act::Mover::Jet | act::Mover::Leap | act::Mover::Climb)
                ),
            },
        );
        // Facing the way it walks, it turns into a sharp bend (a stair's
        // landing, a wall's end) before it goes on at full pace, rather than
        // sidestepping or backing round it while its head comes about.
        let direction = if controls.by == Some(act::Mover::Route)
            && self.bots.brains[&bot].acted.look == act::Looker::Route
            && driving.is_none()
            && state.grounded
        {
            direction * turn_pace(direction.dot(forward))
        } else {
            direction
        };
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        input.forward = direction.dot(forward).clamp(-1.0, 1.0);
        input.right = direction.dot(right).clamp(-1.0, 1.0);
        input.jump = jump;
        let mut forget = false;
        if stalled && brain.progress.stalls() > 1 && wanted.is_some() {
            // A crowd at this height may explain the stall without a world edit.
            let same_level = |p: &Peer| on_level(levels, p);
            let jammed = self.peers.iter().any(|(&other, p)| {
                let distance = (body.width + p.player.tuning().width) * 0.5 + CLEARANCE_BODIES;
                other != bot
                    && p.combat.alive
                    && same_level(p)
                    && flat(Vec3::from(p.player.state().feet) - feet).length_squared()
                        < distance * distance
            });
            brain.route_failed();
            // Stuck: what it was doing is not working.
            let cfg = &brain.kind.surprise;
            let route = brain.surprise.chosen(surprise::Domain::Route);
            brain.surprise.outcome(
                cfg,
                surprise::Domain::Behaviour,
                behaviour as u32,
                false,
                tick,
            );
            if let Some(route) = route.filter(|_| behaviour == Behaviour::Chase) {
                brain
                    .surprise
                    .outcome(cfg, surprise::Domain::Route, route, false, tick);
            }
            // What blocked it may be newer than the grid: look again. Not
            // when other bodies hold it up (a crowd in a gap): that way is
            // open, and the search keeps off where they stand.
            forget = !jammed;
            if brain.replans > MAX_REPLANS {
                brain.goal = None;
                brain.explore.to = None;
                if behaviour == Behaviour::Arm {
                    // No way to the item: pass it over.
                    brain.arming.pass_over(tick);
                }
                if let Some(carry) = brain.carry.as_mut() {
                    // No way to open space: throw from here.
                    carry.to = Spot::Found(None);
                }
                if behaviour == Behaviour::Objective {
                    brain
                        .objective
                        .navigation_failed(tick, "objective navigation blocked");
                }
                brain.replans = 0;
                brain.next_wander = tick + 120;
                if let Some(c) = self.bots.claims.owner_claim(bot, tick) {
                    self.bots.claims.fail(bot, c.resource, tick);
                }
            }
        }
        brain.acted.walk = controls.by;
        brain.acted.held_back = vetoed;
        brain.acted.stalls = brain.progress.stalls();
        brain.acted.replans = brain.replans;
        brain.sequence += 1;
        let sequence = brain.sequence;
        if state.grounded {
            brain.footing = feet;
        }
        let brain_footing = brain.footing;
        if brain.acted.stalls == 2 {
            self.tell_stall(bot, feet, tick);
            if stalled {
                self.bots.reports.tell(Report::Stalled(bot));
            }
        }
        if forget && let Some((_, nav)) = self.bots.navs.iter_mut().find(|(b, _)| *b == *body) {
            nav.resample(feet - Vec3::splat(1.0), feet + Vec3::splat(1.0), body);
            // What it walked toward and got nowhere: the grid avoids that
            // way out of where it stands a while, for every body of this
            // size (`Nav::avoid_walk`).
            if let Some(next) = wanted.filter(|w| w.through.is_none()) {
                nav.avoid_walk(
                    brain_footing,
                    next.feet,
                    body.width * 0.5,
                    tick + AVOID_TICKS,
                );
            }
        }
        // A leap that missed: that leap alone is avoided.
        if let Some((from, to)) = missed
            && let Some((_, nav)) = self.bots.navs.iter_mut().find(|(b, _)| *b == *body)
        {
            nav.avoid(from, to, tick + AVOID_TICKS);
        }
        // A kind whose only attack is its ability or its touch pulls no
        // trigger: its hands are empty.
        let body_only = held.is_none() && bite.is_none() && !vehicle_weapon;
        self.bot_act(
            bot,
            tick,
            sequence,
            Act {
                input,
                wanted,
                behaviour,
                weapon,
                bite: bite.clone(),
                native: senses.hand.native,
                native_choice,
                target: sight.target,
                fire: fire && !body_only,
                grabbing,
                gunning,
                vehicle_weapon,
                charged_ready,
                mounted_charging,
                objective: selected_objective,
                goof_trigger: act.trigger,
                breach: breach.map(|mut a| {
                    let delta = a.aim - eye;
                    a.ready &= wrap(yaw_to(delta) - input.yaw).abs() < 0.025
                        && (pitch_to(delta) - input.pitch).abs() < 0.025;
                    a
                }),
                callout: callout.clone(),
            },
        )
    }
}
