//! The goal the behaviour sets: where to fight from, chase, wander or go.
use super::*;

/// What this phase hands on.
pub(super) struct Aim {
    pub(super) bite_contact: Option<fire::BiteContact>,
    pub(super) gunning: bool,
    pub(super) hold: bool,
}

impl Session {
    pub(super) fn bot_aim(
        &mut self,
        bot: OwnerId,
        tick: u64,
        senses: &Senses,
        stakes: &Stakes,
        choice: &Choice,
    ) -> Result<Option<Aim>> {
        let &Senses {
            ref costs,
            ref driving,
            feet,
            ref body,
            swim,
            ref sight,
            hurt_by,
            threat,
            flee_from,
            ..
        } = senses;
        let &Hand {
            ref bite, weapon, ..
        } = &senses.hand;
        let &Stakes {
            opportunity,
            arm,
            gate,
            flanks,
            explore_to,
            ref kind,
            idle_player,
            ..
        } = stakes;
        let &Choice {
            enemy,
            can_gun,
            near,
            situation,
            behaviour,
            selected_objective,
            ..
        } = choice;
        // Where it fights from (`spots`): a ranged fighter on its feet
        // weighs a few places to stand, against the enemies it knows of;
        // anything else stands its ground where it is.
        let spot = match (enemy, weapon) {
            (Some(seen), Some(weapon))
                if behaviour == Behaviour::Fight
                    && kind.tactics.cover
                    && !weapon.melee
                    && swim.is_none()
                    && driving.is_none()
                    && !self.seated(bot) =>
            {
                let mut threats = vec![seen.owner];
                for k in [threat, hurt_by].into_iter().flatten() {
                    if !threats.contains(&k.subject) {
                        threats.push(k.subject);
                    }
                }
                self.bot_stand(bot, seen, weapon, &threats, feet, body, costs, tick)
            }
            _ => None,
        };
        // A preferred combat band is not proof that a body attack can land.
        // Continue ordinary navigation until its actual contact rule agrees.
        let bite_contact = bite
            .as_ref()
            .and_then(|m| enemy.and_then(|seen| self.bot_bite_contact(bot, seen.owner, m)));
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        brain.spot = spot;

        // Carrying an objective's delivery that needs only its feet (no
        // tool, trigger, body or seat), it shoots an enemy in sight on the
        // way, as a player runs and guns; the walk goes on. (On the way to
        // pick up, an enemy in its band is fought instead.)
        let gunning = behaviour == Behaviour::Objective
            && can_gun
            && selected_objective.is_some_and(|view| view.committed)
            && selected_objective.is_some_and(|view| view.feet_only());
        // Goal.
        brain.chase_offset = Vec3::ZERO;
        if behaviour != Behaviour::Wander {
            brain.idle_seek_active = false;
        }
        // Both objective-directed and autonomous pursuit must keep closing
        // until a required physical contact is actually possible.
        let can_hold = bite.is_none() || bite_contact.is_some();
        let hold = match behaviour {
            Behaviour::Arm => {
                if let Some((at, _)) = arm {
                    brain.set_goal_near(Goal::Arm(at));
                }
                false
            }
            Behaviour::Interact => {
                if let Some(o) = opportunity {
                    brain.set_goal_near(Goal::Interact(o.point));
                }
                false
            }
            Behaviour::Objective => {
                if let Some(step) = selected_objective.as_ref() {
                    if step.enemy.is_some() {
                        // The objective supplies the intended participant;
                        // ordinary bands and dated evidence execute combat.
                        if let Some(evidence) = step.enemy_evidence
                            && brain.memory.is_none_or(|memory| {
                                memory.subject != evidence.subject
                                    || memory.observed < evidence.observed
                            })
                        {
                            // This is a dated observation from the selected
                            // participant, never its current hidden transform.
                            brain.memory = Some(evidence);
                            brain.evidence_search.observe(evidence, feet);
                        }
                        let intended = enemy.filter(|seen| Some(seen.owner) == step.enemy);
                        let in_band = can_hold && situation.in_band();
                        brain.pursue(intended, in_band, near, feet, body.width * 0.5, tick)
                    } else {
                        if step.waiting && !step.move_while_waiting {
                            brain.set_goal(None);
                        } else {
                            brain.set_goal_near(Goal::Objective(step.point));
                        }
                        false
                    }
                } else {
                    // Between steps, held by the hold rule: it stands where
                    // the last step finished until the next is planned.
                    brain.set_goal(None);
                    false
                }
            }
            Behaviour::Carry => {
                brain.set_goal(brain.carry.and_then(|c| c.to.place()).map(Goal::Carry));
                false
            }
            Behaviour::Fight => brain.pursue(enemy, can_hold, near, feet, body.width * 0.5, tick),
            Behaviour::Chase | Behaviour::Search => {
                // Straight at them, or wide round a side (`surprise`).
                if let Some(seen) = enemy.filter(|_| behaviour == Behaviour::Chase) {
                    brain.chase_offset = surprise::route(
                        &mut brain.surprise,
                        &kind.surprise,
                        kind.hold(),
                        seen.real,
                        flanks,
                        gate,
                        tick,
                    );
                }
                brain.pursue(enemy, false, near, feet, body.width * 0.5, tick)
            }
            Behaviour::Return => {
                // Where the way home ended short of it, it stands there.
                // Searching again from the same spot finds the same end.
                if brain
                    .home_given_up
                    .is_some_and(|at| at.distance(feet) > HOME_GIVEN_UP)
                {
                    brain.home_given_up = None;
                }
                brain.set_goal(brain.home_given_up.is_none().then_some(Goal::Home));
                false
            }
            Behaviour::Flee => {
                if let Some(from) = flee_from {
                    brain.flee(feet, from, tick);
                }
                false
            }
            Behaviour::Respawn => {
                brain.set_goal(None);
                false
            }
            Behaviour::Explore => {
                // A route that ends short of the place is as far as it goes
                // that way: it looks elsewhere next.
                if brain.settled && matches!(brain.goal, Some(Goal::Wander(_))) {
                    brain.explore.to = None;
                    brain.set_goal(None);
                } else if let Some(to) = explore_to {
                    brain.set_goal_near(Goal::Wander(to));
                }
                false
            }
            Behaviour::Wander => {
                if let Some(at) = idle_player {
                    brain.idle = None;
                    brain.idle_seek_active = true;
                    if flat(at - feet).length() <= body.width + 1.0
                        && (at.y - feet.y).abs() <= body.step + 1.0
                    {
                        brain.set_goal(None);
                    } else {
                        brain.set_goal_near(Goal::Wander(at));
                    }
                } else {
                    if std::mem::take(&mut brain.idle_seek_active) {
                        brain.set_goal(None);
                    }
                    brain.wander(feet, tick, swim.is_some());
                }
                false
            }
        };
        // Idle asks are the stroll's; any other behaviour has its own goal.
        if behaviour != Behaviour::Wander {
            brain.idle = None;
        }
        // Respawning: the command a player gives (Ctrl+K), with what it
        // costs them in this game.
        if behaviour == Behaviour::Respawn {
            if let Some((at, _)) = brain.life {
                brain.life = Some((at, true));
            }
            let sequence = self.peers.get(&bot).map_or(1, |p| p.last_sequence + 1);
            let _ = self.command(bot, sequence, Command::Suicide);
            return Ok(None);
        }

        // Its kind's own attack (`ability`): wound up in range of the enemy
        // it fights or chases, then the Add-On's hooks run.
        let quarry = sight
            .target
            .map(|seen| (seen.owner, seen.real, true))
            .or(self.bots.brains[&bot]
                .memory
                .map(|k| (k.subject, k.at, false)));
        let winding = self.bot_ability(
            bot,
            quarry.map(|(o, at, _)| (o, at)),
            quarry.is_some_and(|(_, _, seen)| seen),
            matches!(
                behaviour,
                Behaviour::Fight | Behaviour::Chase | Behaviour::Search
            ),
            feet,
            tick,
        )?;
        if self.bot_gone(bot) || !self.is_alive(bot) {
            return Ok(None);
        }
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        if winding.stand {
            brain.set_goal(None);
        }
        Ok(Some(Aim {
            bite_contact,
            gunning,
            hold,
        }))
    }
}
