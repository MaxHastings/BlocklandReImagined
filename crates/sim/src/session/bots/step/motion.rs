//! How it moves: each mover proposes its walk, jump, crouch and jets.
use super::*;

/// What this phase hands on.
pub(super) struct Motion {
    pub(super) input: MoveInput,
    pub(super) forward: Vec3,
    pub(super) right: Vec3,
    pub(super) proposals: Vec<act::Proposal>,
    pub(super) missed: Option<(Vec3, Vec3)>,
}

impl Session {
    pub(super) fn bot_motion(
        &mut self,
        bot: OwnerId,
        tick: u64,
        senses: &Senses,
        stakes: &Stakes,
        choice: &Choice,
        aim: &Aim,
        play: &Play,
    ) -> Result<Option<Motion>> {
        let &Senses {
            ref state,
            ref driving,
            feet,
            ref body,
            swim,
            wet,
            hurt_by,
            ..
        } = senses;
        let &Hand { weapon, .. } = &senses.hand;
        let Stakes { kind, .. } = stakes;
        let &Choice {
            enemy,
            near,
            behaviour,
            ..
        } = choice;
        let &Aim { hold, .. } = aim;
        let &Play {
            pushing,
            walk_direction,
            ref allies_near,
            ref act,
            ref extra,
            ref breach,
            wanted,
            ..
        } = play;
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        // Move along the plan, facing wherever it aims.
        let input = MoveInput {
            yaw: brain.yaw,
            pitch: brain.pitch.clamp(-1.5, 1.5),
            ..Default::default()
        };
        let forward = Vec3::new(brain.yaw.sin(), 0.0, -brain.yaw.cos());
        let right = Vec3::new(brain.yaw.cos(), 0.0, brain.yaw.sin());
        // How it moves (`act`): each mover proposes, one order decides,
        // safety has the last word.
        let mut proposals: Vec<act::Proposal> = Vec::new();
        // Along its route, or through the opening it leads through.
        if let Some(next) = wanted {
            proposals.push(act::Proposal {
                jump: Some(
                    next.jump
                        && flat(next.feet - feet).length() < crate::route::PRESS_NEAR
                        && state.grounded,
                ),
                // Into a crawlspace: crouch on the way in (the body stays
                // down until it has room to stand); one jumped into, once
                // off the ground. A pulled waypoint may lie deep inside the
                // gap: waiting until near it wedges the standing body at
                // the entrance, before it can reach the crouch threshold.
                crouch: Some(next.crouch && !(next.jump && state.grounded)),
                // Bent round a body in the way, its walk is no longer
                // the route's own: a step off the route's line is judged
                // by an unplanned step's rules at an edge.
                plan: next
                    .through
                    .is_none()
                    .then(|| flat(next.feet - feet).normalize_or_zero()),
                ..act::Proposal::walk(
                    act::Mover::Route,
                    if let Some(through) = next.through {
                        flat(through - feet).normalize_or_zero()
                    } else {
                        walk_direction.unwrap_or(Vec3::ZERO)
                    },
                )
            });
        }
        let routed = proposals.first().and_then(|p| p.walk).unwrap_or(Vec3::ZERO);
        if let Some(action) = breach {
            proposals.push(act::Proposal::walk(act::Mover::Breach, action.walk));
        }
        if let Some(push) = pushing {
            proposals.push(act::Proposal::walk(act::Mover::Push, push));
        }
        // Its stance, from the walk the route or the push gives it.
        let given = pushing.unwrap_or(routed);
        let stance = match behaviour {
            // In its band at an objective, or a swimmer fighting (no floor
            // to probe, its water all round): weave so it is not a still
            // target.
            Behaviour::Objective | Behaviour::Fight
                if wanted.is_none()
                    && hold
                    && (behaviour == Behaviour::Objective || kind.moves == Moves::Swim) =>
            {
                let side = brain.strafe_leg(tick, WEAVE_SECONDS, &|_| true, false) * 0.7;
                Some(right * side)
            }
            Behaviour::Fight if wanted.is_none() && hold => {
                let mut walk = given;
                let melee = weapon.is_none_or(|w| w.melee);
                let gap = enemy.map(|seen| flat(seen.feet - feet).length());
                if melee {
                    // A melee fighter closes to its band rather than
                    // circling its target; one on its head, or under it,
                    // steps off sideways (no swing reaches straight up or
                    // down its own body).
                    let stacked = enemy.is_some_and(|seen| {
                        flat(seen.feet - feet).length() < body.width
                            && (seen.feet.y - feet.y).abs() > body.step
                    });
                    if stacked {
                        walk = right;
                    } else if gap.is_some_and(|gap| gap > near.max(1.0) + 0.5) {
                        // Straight at it: not along its facing, which its
                        // aim error turns off the line (off a stair's edge).
                        walk = enemy
                            .map_or(forward, |seen| flat(seen.feet - feet).normalize_or(forward));
                    } else if let Some(gap) = gap {
                        // In its band it keeps its feet moving: in, back
                        // out and aside, on its own seeded beat.
                        // A kind that never gives ground steps in and
                        // aside only.
                        let room = kind.tactics.retreat && gap + FOOTWORK_BACK <= near.max(1.0);
                        walk = footwork(bot, tick, forward, right, room);
                    }
                } else {
                    // A ranged fighter strafes one way for a while, but
                    // not where the floor ends or a wall or an ally stands
                    // that way.
                    let floor = |side: f32| {
                        let under = floor_below(&self.simulation, feet + right * side * 0.9, body);
                        let wall = super::admin_players::world_ray(
                            &self.simulation,
                            feet + Vec3::Y * 0.5,
                            right * side,
                            0.9,
                        );
                        under.is_some() && wall.is_none()
                    };
                    let ally = |side: f32| allies_near.iter().any(|d| d.dot(right * side) > 0.0);
                    let ground = |side: f32| floor(side) && !ally(side);
                    // Each leg turns back the other way, unless only this
                    // way is open. One that reaches an edge stands there
                    // until the leg is up; one that meets an ally, or is hit
                    // mid-leg, turns the other way at once.
                    let parted =
                        (hurt_by.is_some() || ally(brain.strafe.0)) && ground(-brain.strafe.0);
                    let side = brain.strafe_leg(tick, STRAFE_SECONDS, &ground, parted);
                    if ground(side) {
                        walk = right * side * 0.7;
                    }
                }
                Some(walk)
            }
            _ => None,
        };
        if let Some(walk) = stance {
            proposals.push(act::Proposal::walk(act::Mover::Stance, walk));
        }
        // A jet leg flies itself: climb in the open, cross, land.
        let mut missed = None;
        match wanted.map(|w| (w.feet, w.mode)) {
            Some((
                to,
                Mode::Jet {
                    from,
                    apex,
                    seconds,
                },
            )) if driving.is_none() => {
                let leg = brain
                    .jet_leg
                    .get_or_insert(crate::route::JetLeg::start(to, from, tick));
                if leg.to != to {
                    *leg = crate::route::JetLeg::start(to, from, tick);
                }
                let control = crate::route::jet(
                    leg,
                    feet,
                    Vec3::from(state.velocity),
                    state.grounded,
                    to,
                    apex,
                    self.peers[&bot].player.tuning(),
                );
                // Replan from what happened.
                if leg.failed(feet, state.grounded, body.step, seconds, tick) {
                    brain.jet_leg = None;
                    brain.route_failed();
                } else {
                    proposals.push(act::Proposal {
                        jet: Some(control.jet),
                        jump: Some(control.jump),
                        crouch: Some(false),
                        ..act::Proposal::walk(act::Mover::Jet, control.direction)
                    });
                }
            }
            Some((to, Mode::Leap { from, seconds })) if driving.is_none() => {
                brain.jet_leg = None;
                let tuning = self.peers[&bot].player.tuning();
                let leg = brain
                    .leap_leg
                    .get_or_insert(crate::route::LeapLeg::start(to, from, feet, tuning, tick));
                if leg.to != to {
                    *leg = crate::route::LeapLeg::start(to, from, feet, tuning, tick);
                }
                let control = crate::route::leap(
                    leg,
                    feet,
                    Vec3::from(state.velocity),
                    state.grounded,
                    tuning,
                    tick,
                );
                // Replan from what happened.
                if leg.failed(feet, state.grounded, body.step, seconds, tick) {
                    missed = Some((from, to));
                    brain.leap_leg = None;
                    brain.route_failed();
                } else {
                    proposals.push(act::Proposal {
                        jet: Some(false),
                        jump: Some(control.jump),
                        crouch: Some(false),
                        ..act::Proposal::walk(act::Mover::Leap, control.direction)
                    });
                }
            }
            Some((to, Mode::Climb { from, yaw, seconds })) if driving.is_none() => {
                brain.jet_leg = None;
                let began = *brain.climb_since.get_or_insert(tick);
                // Pushed into the rungs it climbs; past the last of them it
                // steps off toward the floor above.
                // Down, it backs off the edge facing the rungs, falls onto
                // them and lets itself down; past the last rung it walks on
                // toward the floor.
                let facing = Vec3::new(yaw.sin(), 0.0, -yaw.cos());
                let down = to.y < from.y - body.step;
                let direction = if (!down && feet.y >= to.y - body.step)
                    || (down && feet.y <= to.y + body.step)
                {
                    flat(to - feet).normalize_or_zero()
                } else if down {
                    -facing
                } else {
                    facing
                };
                if tick.saturating_sub(began) as f32 > (seconds * 2.0 + 4.0) * 120.0 {
                    // Replan from what happened.
                    missed = Some((from, to));
                    brain.climb_since = None;
                    brain.route_failed();
                } else {
                    proposals.push(act::Proposal {
                        jet: Some(false),
                        jump: Some(false),
                        crouch: Some(false),
                        ..act::Proposal::walk(act::Mover::Climb, direction)
                    });
                }
            }
            Some((to, Mode::Swim | Mode::Walk)) if swim.is_none() && wet && !state.grounded => {
                // Afloat: swim on toward it, rising where the way on (out
                // onto a higher bank) is higher.
                brain.jet_leg = None;
                if to.y > feet.y - 0.2 {
                    proposals.push(act::Proposal {
                        jump: Some(true),
                        ..act::Proposal::buttons(act::Mover::Swim)
                    });
                }
            }
            _ => brain.jet_leg = None,
        }
        if !wanted.is_some_and(|w| matches!(w.mode, Mode::Leap { .. })) {
            brain.leap_leg = None;
        }
        if !wanted.is_some_and(|w| matches!(w.mode, Mode::Climb { .. })) {
            brain.climb_since = None;
        }
        if swim.is_some() {
            // Up and down as a swimmer does: jump rises, crouch dives.
            let to = match behaviour {
                Behaviour::Fight => enemy.map(|seen| seen.feet),
                _ => wanted.map(|w| w.feet),
            };
            if let Some(to) = to {
                proposals.push(act::Proposal {
                    jump: Some(to.y > feet.y + 0.4),
                    crouch: Some(to.y < feet.y - 0.4),
                    ..act::Proposal::buttons(act::Mover::Swim)
                });
            }
        }
        if let Some(walk) = act.direction {
            proposals.push(act::Proposal::walk(act::Mover::Goof, walk));
        }
        if let Some(walk) = extra.direction {
            proposals.push(act::Proposal::walk(act::Mover::Dodge, walk));
        }
        if extra.stand {
            proposals.push(act::Proposal::walk(act::Mover::Stand, Vec3::ZERO));
        }
        // Falling, with jets, too fast to land unhurt: it holds them and
        // stops walking (they push straight up), as a player breaks a fall.
        let tuning = self.peers[&bot].player.tuning();
        if driving.is_none()
            && swim.is_none()
            && !wet
            && !state.grounded
            && state.velocity[1] < -BRAKE_FROM
            && kind.weight("fly") > 0.0
            && tuning.can_jet
            && state.energy > tuning.min_jet_energy
            && let Some(safe) = self.bot_safe_drop(bot)
            && let Some(height) = self.world_ray(feet + Vec3::Y * 0.1, Vec3::NEG_Y, 256.0)
            && crate::route::brake_fall(
                height - 0.1,
                -state.velocity[1],
                (2.0 * tuning.gravity.max(1.0) * safe).sqrt(),
                tuning,
            )
        {
            proposals.push(act::Proposal {
                jet: Some(true),
                crouch: Some(false),
                ..act::Proposal::walk(act::Mover::Brake, Vec3::ZERO)
            });
        }
        Ok(Some(Motion {
            input,
            forward,
            right,
            proposals,
            missed,
        }))
    }
}
