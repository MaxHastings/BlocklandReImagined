//! What goes on beside the route: pushing, glances, idle play, extras, breaching and a carry's swing.
use super::*;

/// What this phase hands on.
pub(super) struct Play {
    pub(super) pushing: Option<Vec3>,
    pub(super) quarry: Option<OwnerId>,
    pub(super) goal_at: Option<Vec3>,
    pub(super) walk_direction: Option<Vec3>,
    pub(super) levels: ([f32; 3], [f32; 3]),
    pub(super) allies_near: Vec<Vec3>,
    pub(super) glance: Option<Vec3>,
    pub(super) idle: bool,
    pub(super) carry_pitch: Option<f32>,
    pub(super) act: surprise::Act,
    pub(super) extra: extras::Extra,
    pub(super) breach: Option<breach::Action>,
    pub(super) rules_gaze: Option<(f32, f32)>,
    pub(super) wanted: Option<Waypoint>,
}

impl Session {
    pub(super) fn bot_play(
        &mut self,
        bot: OwnerId,
        tick: u64,
        senses: &Senses,
        stakes: &Stakes,
        choice: &Choice,
        aim: &Aim,
        route: &Route,
    ) -> Result<Option<Play>> {
        let &Senses {
            ref state,
            eye,
            ref driving,
            feet,
            swim,
            wet,
            ref sight,
            hurt_by,
            threat,
            ..
        } = senses;
        let &Hand { weapon, .. } = &senses.hand;
        let &Stakes {
            holding,
            interaction_enemy,
            objective,
            objective_holding,
            gate,
            ref kind,
            ..
        } = stakes;
        let &Choice {
            situation,
            behaviour,
            selected_objective,
            ..
        } = choice;
        let &Aim { hold, .. } = aim;
        let &Route {
            wanted,
            home,
            on_body,
            ..
        } = route;
        let pushing = if behaviour == Behaviour::Interact {
            self.act_bot_interaction(bot, interaction_enemy.map(|k| k.at), tick)?
        } else {
            None
        };
        // The enemy it goes after is walked up to, not around.
        let quarry = sight
            .target
            .filter(|_| matches!(behaviour, Behaviour::Fight | Behaviour::Chase))
            .map(|seen| seen.owner);
        let goal_at = self.bots.brains[&bot].goal.map(|g| g.point(home));
        let walk_direction = wanted.map(|p| {
            self.bot_walk_direction(
                bot,
                flat(p.feet - feet).normalize_or_zero(),
                quarry,
                goal_at,
            )
        });
        // Only a grounded strafe asks about nearby allies. Keep the same
        // vertical overlap rule as walking and stall recovery.
        let levels = self.peers[&bot].player.world_bounds();
        let same_level = |p: &Peer| on_level(levels, p);
        let allies_near: Vec<Vec3> = if behaviour == Behaviour::Fight
            && wanted.is_none()
            && hold
            && kind.moves != Moves::Swim
            && weapon.is_some_and(|w| !w.melee)
        {
            self.peers
                .iter()
                .filter_map(|(&owner, p)| {
                    let delta = flat(Vec3::from(p.player.state().feet) - feet);
                    (owner != bot
                        && p.combat.alive
                        && delta.length_squared() < 1.5 * 1.5
                        && same_level(p)
                        && !self.seated(owner)
                        && self.bot_allies(bot, owner))
                    .then_some(delta)
                })
                .collect()
        } else {
            Vec::new()
        };
        let may_glance = perception::may_glance(behaviour) && sight.target.is_none();
        let glance = self.bot_glance(
            bot,
            tick,
            eye,
            may_glance
                && driving.is_none()
                && !self.seated(bot)
                && !situation.objective
                && !situation.holding,
            behaviour == Behaviour::Wander,
        );
        // Now and then something idle (`surprise`): goofing is an option
        // the chooser weighs against playing (`play_worth`).
        let idle = behaviour == Behaviour::Wander && objective.is_none();
        let play = self.play_worth(
            bot,
            behaviour,
            objective.as_ref(),
            selected_objective.is_some_and(|v| v.enemy.is_some()),
            sight.target,
            feet,
            tick,
        );
        // Idle play with a body (Interact) is already the bot's fun: a goof
        // would stand it still beside the ball it came to push.
        let natural = threat.is_none()
            && !matches!(behaviour, Behaviour::Interact | Behaviour::Carry)
            && !holding
            && driving.is_none()
            // A swimmer's idle hops and walks would take it out of its
            // water at the surface.
            && kind.moves != Moves::Swim
            && !self.seated(bot);
        let pause_gate = surprise::Gate {
            carrying: objective_holding || objective.as_ref().is_some_and(|v| v.committed),
            ..gate
        };
        // Carrying: the catch hangs off the floor, or it drags and trails
        // back into its holder's path, and under the roof, or it snags on
        // the roof's edge on the way out. The hold's point is raised or
        // lowered by how far the catch's body is off that band.
        let carry_pitch = holding
            .then(|| {
                let (_, distance, grip, _) = self.bot_hold_geometry(bot)?;
                let (low, high) = self.held_extent(bot)?;
                let ceiling =
                    super::admin_players::world_ray(&self.simulation, eye, Vec3::Y, CARRY_HEADROOM)
                        .map_or(f32::INFINITY, |up| eye.y + up);
                let lift = (feet.y + CARRY_CLEARANCE - low).max(0.0);
                let duck = (high - (ceiling - CARRY_CLEARANCE)).max(0.0);
                let wanted = grip.y + if duck > 0.0 { -duck } else { lift };
                Some(
                    ((wanted - eye.y) / distance.max(0.5))
                        .clamp(-1.0, 1.0)
                        .asin(),
                )
            })
            .flatten();
        let mut pause = self.surprise_pause(bot, natural, idle, pause_gate, eye, tick);
        pause.play = play;
        pause.perched = on_body;
        (pause.pull, pause.copy) = self.team_mood_now(bot, (feet, eye), threat.is_some(), tick);
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        if tick >= brain.surprise_player.0 + surprise::LOOK_TICKS {
            brain.surprise_player = (tick, pause.player);
            self.bots.goof_looks += 1;
        }
        let moment = brain
            .surprise
            .goof(&brain.kind.surprise, brain.kind.hold(), &pause, tick);
        let act = self.surprise_act(bot, moment, feet, eye, tick)?;
        if self.bot_gone(bot) {
            return Ok(None);
        }
        let extra = self.bot_extras(
            bot,
            extras::Scene {
                behaviour,
                enemy_seen: sight.target.is_some(),
                hurt_by,
                holding: wanted.is_none(),
                natural,
                calm: !gate.urgent && !gate.carrying,
                carrying: gate.carrying,
                feet,
            },
            tick,
        )?;
        if self.bot_gone(bot) {
            return Ok(None);
        }
        let breach = self.bot_breach(
            bot,
            tick,
            sight.target.is_none()
                && driving.is_none()
                && swim.is_none()
                && !wet
                && state.grounded
                && !self.seated(bot)
                && !matches!(
                    behaviour,
                    Behaviour::Carry | Behaviour::Interact | Behaviour::Flee
                )
                && selected_objective.is_none_or(|v| v.trigger.is_none() && v.equip.is_none())
                && act.trigger.is_none()
                && act.direction.is_none()
                && !extra.stand
                && extra.direction.is_none(),
        );
        // The gaze a rule holds (`set_bot_facing`) turns the bot even while
        // it walks: an armed bot tracks whoever its script aims it at (V21's
        // hShootAim), strafing as it goes. A gone target releases the hold.
        let rules_gaze = self.held_gaze(bot);
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        // Carried there (or as near as it gets: settled, or no way there):
        // swing, after holding it up a moment.
        if let Some(carry) = brain.carry.as_mut()
            && carry.swing.is_none()
            && tick >= carry.since + LIFT_TICKS
            && match carry.to {
                Spot::Looking(_) => false,
                Spot::Found(to) => {
                    to.is_none_or(|to| flat(to - feet).length() < 0.6) || brain.settled
                }
            }
        {
            carry.swing = Some(tick);
        }
        let mut wanted = wanted;
        if brain.carry.is_some_and(|c| c.swing.is_some()) {
            wanted = None;
        }
        Ok(Some(Play {
            pushing,
            quarry,
            goal_at,
            walk_direction,
            levels,
            allies_near,
            glance,
            idle,
            carry_pitch,
            act,
            extra,
            breach,
            rules_gaze,
            wanted,
        }))
    }
}
