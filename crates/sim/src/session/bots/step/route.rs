//! The next waypoint toward the goal, with the ways off a body or a ledge the walk grid does not see.
use super::*;

/// What this phase hands on.
pub(super) struct Route {
    pub(super) wanted: Option<Waypoint>,
    pub(super) home: Vec3,
    pub(super) on_body: bool,
    pub(super) support_jump: bool,
}

impl Session {
    pub(super) fn bot_waypoint(
        &mut self,
        bot: OwnerId,
        tick: u64,
        senses: &Senses,
        stakes: &Stakes,
        choice: &Choice,
    ) -> Result<Option<Route>> {
        let &Senses {
            ref state,
            own_feet,
            eye,
            ref costs,
            ref driving,
            feet,
            ref body,
            swim,
            wet,
            ref sight,
            ..
        } = senses;
        let &Hand {
            ref bite, weapon, ..
        } = &senses.hand;
        let Stakes { kind, .. } = stakes;
        let &Choice {
            behaviour,
            selected_objective,
            ..
        } = choice;
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        // Path.
        let home = brain.home;
        let departure = self.bots.brains[&bot].drive_departure;
        // A declared stretch of road has a direct approach. The driver
        // checks live obstacles, edges and room to land on the way.
        let road =
            selected_objective.filter(|v| (v.launch.is_some() || v.exit.is_some()) && !v.waiting);
        let mut wanted = if let Some(view) = road {
            Some(Waypoint::walk(view.point))
        } else if let Some(to) = departure.filter(|to| flat(*to - feet).length() > 0.5) {
            Some(Waypoint::walk(to))
        } else {
            if departure.is_some() {
                let brain = self.bots.brains.get_mut(&bot).unwrap();
                brain.drive_departure = None;
                brain.settled = false;
            }
            self.bot_path(bot, feet, body, costs.clone(), swim, state, tick)
        };
        if wanted.is_none()
            && driving.is_some()
            && (tick + bot).is_multiple_of(60)
            && self.bots.brains[&bot].search.is_none()
            && let Some(goal) = self.bots.brains[&bot].goal
            && let Some(to) = self.bot_vehicle_departure(bot, feet, body, goal.point(home))
        {
            self.bots.brains.get_mut(&bot).unwrap().drive_departure = Some(to);
            wanted = Some(Waypoint::walk(to));
        }
        // A contact can hold an ungrounded body on a corner after a blast
        // or failed hop. Waiting for a landing cannot recover that pose.
        // Reuse the bounded safe-floor departure and ordinary air steering,
        // retaining its waypoint until it clears the obstruction.
        if wanted.is_none()
            && driving.is_none()
            && swim.is_none()
            && !wet
            && let Some(to) = self.bot_stranded_step(bot, feet, body, state, tick)
        {
            let next = Waypoint::walk(to);
            let brain = self.bots.brains.get_mut(&bot).unwrap();
            brain.plan = vec![next];
            brain.search = None;
            brain.partial_route = Some(PartialRoute::Limited);
            brain.segment_anchor = feet;
            brain.settled = false;
            brain.path_stop = None;
            wanted = Some(next);
        }
        // Standing on a body (a vehicle's roof, a crate, a head): the
        // world has no floor anywhere under its feet (its middle can stand
        // over a gap between bricks it stands on).
        let on_body = swim.is_none()
            && driving.is_none()
            && state.grounded
            && [
                (0.0, 0.0),
                (1.0, 1.0),
                (1.0, -1.0),
                (-1.0, 1.0),
                (-1.0, -1.0),
            ]
            .into_iter()
            .all(|(x, z)| {
                let at = own_feet + Vec3::new(x, 0.0, z) * (body.width * 0.4);
                super::admin_players::world_ray(
                    &self.simulation,
                    at + Vec3::Y * 0.1,
                    Vec3::NEG_Y,
                    0.4,
                )
                .is_none()
            });
        // An actual allied support can give a melee fighter a higher takeoff
        // than the static walk grid knows. If an ordinary vertical jump can
        // bring a visible opponent into reach, use that contact rather than
        // immediately stepping down to the grid. The motor still owns the
        // jump and all collision and attack checks.
        let support_jump = kind.cooperative_stack
            && on_body
            && driving.is_none()
            && !self.seated(bot)
            && flat(Vec3::from(state.velocity)).length() <= STILL_HOP
            && matches!(behaviour, Behaviour::Fight | Behaviour::Chase)
            && wanted.is_none_or(|w| w.feet.y < feet.y - body.step - 0.5)
            && self.peers[&bot].player.support_tag().is_some_and(|tag| {
                tag >> 64 == 1
                    && self.peers.get(&(tag as OwnerId)).is_some_and(|p| {
                        p.combat.alive
                            && p.player.state().grounded
                            && Vec3::from(p.player.state().velocity).length() <= STILL_HOP
                    })
                    && self.bot_allies(bot, tag as OwnerId)
                    && self
                        .bots
                        .brains
                        .get(&(tag as OwnerId))
                        .is_none_or(|b| b.kind.cooperative_stack)
            })
            && sight.target.is_some_and(|seen| {
                if seen.feet.distance(seen.real) > 0.01 {
                    return false;
                }
                let reach = bite
                    .as_ref()
                    .map(|m| m.reach)
                    .or_else(|| weapon.filter(|w| w.melee).map(|w| w.reach));
                reach
                    .and_then(|reach| support_jump_rise(eye, seen.aim, reach, body.motion.apex()))
                    .is_some_and(|rise| {
                        let sim = &self.simulation;
                        let terrain = |o, d, r| sim.terrain_ray(o, d, r);
                        let passable = sim.bot_passable();
                        let solid = |h, _: &_| !passable.contains(&h);
                        let ground = Ground {
                            physics: &sim.physics,
                            terrain: &terrain,
                            passages: sim.passages(),
                            waters: &[],
                            bodies: &[],
                            motions: &[],
                            solid: &solid,
                        };
                        ground.sweep(body, feet, feet + Vec3::Y * rise)
                    })
            });
        if support_jump {
            wanted = None;
        }
        // The walk grid has no place for its feet there and no route: it
        // walks straight off toward wherever it is going, and plans again
        // once down. One going nowhere, or whose goal is close by below it
        // (under its feet or at the body's foot), goes nowhere walking at
        // it: it steps off to the nearest free floor instead, toward the
        // goal where that side is open.
        if wanted.is_none() && on_body && !support_jump && self.bots.brains[&bot].search.is_none() {
            let to = match self.bots.brains[&bot].goal.map(|g| g.point(home)) {
                Some(point) if flat(point - feet).length() > 1.5 => Some(point),
                Some(point) if point.y >= feet.y - body.step - 0.5 => None,
                point => self.bot_step_off(bot, feet, body, point.unwrap_or(feet), f32::INFINITY),
            };
            if let Some(to) = to {
                wanted = Some(Waypoint::walk(to));
                self.bots.brains.get_mut(&bot).unwrap().settled = false;
            }
        }
        // The same when its route starts well below its feet, right by it:
        // it stands on something the walk grid does not see (a narrow wall
        // top, a ledge between cell centres), so it steps off to the
        // nearest free floor toward the route first. On a moving body this
        // also applies to a distant waypoint: walking along someone's head
        // toward the deck's far rim leaves no room to land on that deck.
        if let Some(next) = wanted
            && next.mode == Mode::Walk
            && next.through.is_none()
            && feet.y - next.feet.y > body.step + 0.5
            && (on_body || flat(next.feet - feet).length() < body.width + 1.0)
            && driving.is_none()
            && !self.seated(bot)
            && swim.is_none()
            && !support_jump
        {
            let to = self.bot_step_off(bot, feet, body, next.feet, feet.y - body.step - 0.5);
            if on_body || to.is_some() {
                // No clear landing beside the support: wait for one rather
                // than resuming a route grounded for a different height.
                wanted = to.map(Waypoint::walk);
            }
        }
        Ok(Some(Route {
            wanted,
            home,
            on_body,
            support_jump,
        }))
    }
}
