//! Where its eyes go, and whether it fires.
use super::*;

/// What this phase hands on.
pub(super) struct Gaze {
    pub(super) gunning: bool,
    pub(super) fire: bool,
}

impl Session {
    pub(super) fn bot_look(
        &mut self,
        bot: OwnerId,
        tick: u64,
        senses: &Senses,
        stakes: &Stakes,
        choice: &Choice,
        aim: &Aim,
        play: &Play,
    ) -> Result<Option<Gaze>> {
        let &Senses {
            ref state,
            eye,
            ref driving,
            feet,
            ref sight,
            ..
        } = senses;
        let &Hand {
            native_choice,
            weapon,
            ..
        } = &senses.hand;
        let &Stakes {
            grabbing,
            vehicle_weapon,
            ref kind,
            ..
        } = stakes;
        let &Shot {
            crew_ready,
            attack_clear,
            target_velocity,
            ..
        } = &stakes.shot;
        let &Choice {
            enemy,
            behaviour,
            selected_objective,
            ..
        } = choice;
        let &Aim {
            ref bite_contact,
            gunning,
            hold,
            ..
        } = aim;
        let &Play {
            glance,
            idle,
            carry_pitch,
            ref act,
            ref extra,
            ref breach,
            rules_gaze,
            wanted,
            ..
        } = play;
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        // It runs on facing its way and shoots only an enemy ahead or to
        // the side: walking backwards is slow (`PlayerTuning::backward`).
        let gunning = gunning
            && sight.target.zip(wanted).is_none_or(|(seen, next)| {
                let way = flat(next.feet - feet).normalize_or_zero();
                let to = flat(seen.feet - feet).normalize_or_zero();
                way == Vec3::ZERO || way.dot(to) > GUN_BEHIND_COS
            });
        // Aim: each that wants its eyes proposes a look; the highest has
        // them (`act::look`).
        let mut looks = vec![act::Look {
            by: act::Looker::Hold,
            yaw: brain.yaw,
            pitch: 0.0,
        }];
        let mut fire = false;
        let mut step = kind.turn_degrees.to_radians() * TICK;
        if behaviour == Behaviour::Carry
            && let Some(carry) = brain.carry
        {
            // Hold on while carrying; the swing turns as fast as it can,
            // rising, and lets go while still turning, so it flings.
            fire = true;
            match carry.swing {
                Some(start) => {
                    looks.push(act::Look {
                        by: act::Looker::Carry,
                        yaw: wrap(brain.yaw + 1.0),
                        pitch: 0.6,
                    });
                    step *= 2.0;
                    fire = tick < start + SWING_TICKS;
                    if !fire {
                        brain.next_grab = tick + REGRAB_TICKS;
                    }
                }
                None => {
                    let d = wanted.map_or(Vec3::ZERO, |next| {
                        flat(next.through.unwrap_or(next.feet) - feet)
                    });
                    looks.push(act::Look {
                        by: act::Looker::Carry,
                        yaw: if d.length() > 0.05 {
                            yaw_to(d)
                        } else {
                            brain.yaw
                        },
                        pitch: carry_pitch.unwrap_or(0.15),
                    });
                }
            }
        } else if behaviour == Behaviour::Objective
            && !gunning
            && selected_objective.is_none_or(|view| view.enemy.is_none())
        {
            // On the way to a step that needs only its feet it faces the
            // way it walks, as a player does (round a wall, down a stair),
            // and turns to the point once it is near: not walking sideways
            // or backwards while it stares at the point through the walls.
            let along = selected_objective
                .filter(|view| {
                    view.feet_only() && flat(view.point - feet).length() > OBJECTIVE_LOOK_NEAR
                })
                .and(wanted)
                .map(|next| flat(next.through.unwrap_or(next.feet) - feet))
                .filter(|d| d.length() > 0.05);
            if let Some(d) = along {
                looks.push(act::Look {
                    by: act::Looker::Route,
                    yaw: yaw_to(d),
                    pitch: 0.0,
                });
            } else {
                let delta = selected_objective
                    .as_ref()
                    .map(|objective| objective.aim - eye);
                looks.push(act::Look {
                    by: act::Looker::Objective,
                    yaw: delta.map_or(brain.yaw, yaw_to),
                    pitch: delta.map_or(0.0, pitch_to),
                });
            }
        } else if let Some(seen) = sight
            .target
            .filter(|_| wanted.is_none() || gunning || behaviour == Behaviour::Fight && hold)
        {
            // A blast hurts all around where it lands: a splash weapon
            // aims at the feet, so a near miss still lands within it.
            let mut at = if weapon.is_some_and(|w| !w.melee && w.splash > 0.0) {
                seen.feet + Vec3::Y * FEET_AIM
            } else {
                bite_contact
                    .as_ref()
                    .map_or(seen.eye - Vec3::Y * 0.5, |c| c.point)
            };
            if let Some(w) = weapon.filter(|w| !w.melee && w.speed > 0.0) {
                let time = at.distance(eye) / w.speed;
                at += target_velocity * lead(bot, tick) * time;
                at.y += 0.5 * w.fall * time * time;
            }
            let delta = native_choice.map_or(at - eye, |c| c.direction);
            let tracked = tick.saturating_sub(brain.seen_since) as f32 * TICK;
            // How fast it moves across the bot's line of sight, the bot's
            // own motion included: tracking it lags (`perception`).
            let line = (at - eye).normalize_or_zero();
            let relative = target_velocity - Vec3::from(state.velocity);
            let across = (relative - line * relative.dot(line)).length();
            let size = kind.aim_error_degrees.to_radians()
                * (1.0 - (tracked / 2.0).min(1.0) * (1.0 - ERROR_FLOOR))
                * brain.perception.aim_scale(seen.owner, tracked)
                + perception::steady_error(&kind.perception, across, at.distance(eye));
            brain.error = aim_error(bot, tick, size);
            let aim_yaw = wrap(yaw_to(delta) + brain.error.0);
            let aim_pitch = (delta.y.atan2(flat(delta).length()) + brain.error.1).clamp(-1.5, 1.5);
            looks.push(act::Look {
                by: act::Looker::Target,
                yaw: aim_yaw,
                pitch: aim_pitch,
            });
            let reaction = ticks(kind.reaction_seconds);
            let in_reach = weapon.is_some_and(|w| at.distance(eye) <= w.reach.max(1.0) * 1.1 + 0.5);
            fire = enemy.is_some()
                && (driving.is_none() || vehicle_weapon)
                && brain
                    .perception
                    .acted(seen.owner, tick)
                    .unwrap_or(tick >= brain.seen_since + reaction)
                && in_reach
                && attack_clear
                && crew_ready
                && wrap(aim_yaw - brain.yaw).abs() < 0.1
                && (aim_pitch - brain.pitch).abs() < 0.12
                // It fires in bursts with short pauses, as a player does;
                // a charge it winds up is let go when it is ready instead.
                && (weapon.is_some_and(|w| w.charge) || cadence::bursting(bot, tick));
            // A tool reaching to hold keeps its trigger down while it
            // watches its target, until it catches; none just after a
            // throw.
            if grabbing && enemy.is_some() && driving.is_none() {
                fire = true;
            }
            // A goof is not an attack.
            if tick < brain.next_grab || brain.surprise.flavour().is_some() {
                fire = false;
            }
        } else if let Some(at) = glance {
            // A glance turns the ordinary aim; the walk goes on.
            let delta = at - eye;
            looks.push(act::Look {
                by: act::Looker::Glance,
                yaw: yaw_to(delta),
                pitch: pitch_to(delta),
            });
        } else if let Some(next) = wanted {
            let d = flat(next.through.unwrap_or(next.feet) - feet);
            let mut yaw = if d.length() > 0.05 {
                yaw_to(d)
            } else {
                brain.yaw
            };
            // A climber faces the rungs, going up or down.
            if let Mode::Climb { yaw: rungs, .. } = next.mode {
                yaw = rungs;
            }
            // Strolling, the look drifts a little off the way.
            if idle {
                yaw = wrap(yaw + perception::drift(&kind.perception, bot, tick));
            }
            looks.push(act::Look {
                by: act::Looker::Route,
                yaw,
                pitch: 0.0,
            });
        } else if hold {
            // Searching the spot: it looks one way and back, all round the
            // way it came facing, pausing unevenly (a seeded drift eases in
            // and out of each point), not a turret's steady spin.
            let from = *brain.sweep_from.get_or_insert(brain.yaw);
            looks.push(act::Look {
                by: act::Looker::Sweep,
                yaw: wrap(
                    from + SWEEP * cadence::drift(bot, cadence::salt::SWEEP, 0, tick, SWEEP_TICKS),
                ),
                pitch: 0.0,
            });
        }
        if !hold || sight.target.is_some() || glance.is_some() {
            brain.sweep_from = None;
        }
        // A goof's gesture (waving a tool, looking about) does not keep its
        // eyes off someone it just noticed: the glance has the look.
        if let Some((yaw, pitch)) = act.aim.filter(|_| glance.is_none()).or(extra.aim) {
            looks.push(act::Look {
                by: act::Looker::Gesture,
                yaw,
                pitch,
            });
        }
        if act.look_down && glance.is_none() {
            looks.push(act::Look {
                by: act::Looker::Down,
                yaw: brain.yaw,
                pitch: LOOK_DOWN,
            });
        }
        if let Some(action) = breach {
            let delta = action.aim - eye;
            looks.push(act::Look {
                by: act::Looker::Breach,
                yaw: yaw_to(delta),
                pitch: pitch_to(delta),
            });
        }
        let look = act::look(&looks);
        // A held facing outranks every look the walk proposes: the bot turns
        // to its rule's target and keeps tracking it as it moves.
        let (aim_yaw, aim_pitch) = rules_gaze.unwrap_or((look.yaw, look.pitch));
        brain.acted.look = look.by;
        // Handling things (a carry's swing, an objective's or interaction's
        // controls) keeps the plain turn its controllers are built on, and
        // a startle does not stop it.
        let handling = matches!(
            behaviour,
            Behaviour::Carry | Behaviour::Objective | Behaviour::Interact
        );
        if let Some(seen) = sight.target {
            step *= brain.perception.turn_scale(seen.owner, tick);
        } else if !handling && brain.perception.startled(tick) {
            step = 0.0;
        }
        brain.yaw = if handling {
            turn(brain.yaw, aim_yaw, step)
        } else {
            brain
                .perception
                .turn(&kind.perception, brain.yaw, aim_yaw, step)
        };
        brain.pitch += (aim_pitch - brain.pitch).clamp(-step, step);
        Ok(Some(Gaze { gunning, fire }))
    }
}
