//! The way from where a bot stands to its goal: searching, following and
//! giving up a route.
use super::*;

impl Session {
    /// The way to its goal: swum straight in water; otherwise a route the
    /// planner searches toward it a slice at a time, waypoints taken as
    /// reached, a chase given up where its best route cannot reach the
    /// enemy (unless a door it may open stands across the way), and a near
    /// interaction point finished by the ordinary motor. The next waypoint.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn bot_path(
        &mut self,
        bot: OwnerId,
        feet: Vec3,
        body: &Body,
        mut costs: crate::route::Costs,
        swim: Option<f32>,
        state: &crate::player::PlayerState,
        tick: u64,
    ) -> Option<Waypoint> {
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        let home = brain.home;
        if brain.settled
            && brain
                .path_stop
                .is_some_and(|(at, _)| feet.distance(at) > body.width.max(crate::nav::CELL))
        {
            brain.settled = false;
            brain.path_stop = None;
            brain.partial_route = None;
            brain.out_of_reach = None;
            brain.progress.reset();
        }
        if !brain.settled {
            brain.path_stop = None;
        }
        let mut wanted = None;
        if let Some(height) = swim {
            // In water it swims straight there, keeping to the water.
            brain.plan.clear();
            brain.search = None;
            if let Some(goal) = brain.goal
                && let Some((water, _)) = self.simulation.liquid_at(state.feet, height)
            {
                let to = crate::water::swim_point(water, goal.point(home), height);
                if to.distance(feet) < 0.8 {
                    brain.settled = true;
                    if matches!(brain.goal, Some(Goal::Wander(_) | Goal::Home)) {
                        brain.goal = None;
                    }
                } else {
                    wanted = Some(Waypoint::walk(to));
                }
            }
        } else if let Some(goal) = brain.goal {
            let point = goal.point(home);
            if brain.plan.is_empty() && brain.search.is_none() && !brain.settled {
                // On a long way to an objective each bot (each life of it)
                // leans its own way (`Costs::veer`), so a side spreads over
                // the ways there instead of filing down one. A near one (a
                // ball it is closing on) it takes straight.
                if matches!(goal, Goal::Objective(_)) && flat(point - feet).length() > VEER_FROM {
                    let life = self.peers.get(&bot).map_or(0, |p| p.combat.spawn_tick);
                    costs.veer = (bot << 32) ^ life | 1;
                }
                let search = Search::with(feet, point, SEARCH_BOUND, costs);
                let search = if matches!(goal, Goal::Chase(_) | Goal::Search(_))
                    && (point.y - feet.y).abs() > body.step
                {
                    search
                        .prefer_goal_floor()
                        .limited(crate::nav::EXPANSIONS_PER_TICK)
                } else {
                    search
                };
                brain.search = Some(if matches!(goal, Goal::Stand(_)) {
                    search.limited(STAND_EXPANSIONS)
                } else {
                    search
                });
            }
            // Where a chase's route ends short of its enemy, and the enemy.
            let mut gave_up = None;
            if brain.search.is_some() {
                let physics = &self.simulation.physics;
                let simulation = &self.simulation;
                let terrain = |o: Vec3, d: Vec3, r: f32| simulation.terrain_ray(o, d, r);
                let waters = simulation.liquids();
                // Living bodies a takeoff must not climb into, nor a
                // pulled straight walk cut through (`nav::pull`).
                let (bodies, motions): (Vec<(Vec3, Vec3)>, Vec<Vec3>) = {
                    self.peers
                        .iter()
                        .filter(|(o, p)| **o != bot && p.combat.alive)
                        .map(|(_, p)| {
                            let (lo, hi) = p.player.world_bounds();
                            (
                                (Vec3::from(lo), Vec3::from(hi)),
                                Vec3::from(p.player.state().velocity),
                            )
                        })
                        .unzip()
                };
                // A map door the package marked for bots to open is not in
                // their way: they walk to it and open it.
                let passable = simulation.bot_passable();
                let solid = |handle: rapier3d::prelude::ColliderHandle,
                             _: &rapier3d::prelude::Collider| {
                    !passable.contains(&handle)
                };
                let ground = Ground {
                    physics,
                    terrain: &terrain,
                    passages: simulation.passages(),
                    waters: &waters,
                    bodies: &bodies,
                    motions: &motions,
                    solid: &solid,
                };
                let at = match self.bots.navs.iter().position(|(b, _)| *b == *body) {
                    Some(at) => at,
                    None => {
                        let mut nav = Nav::default();
                        nav.begin_tick();
                        self.bots.navs.push((body.clone(), nav));
                        self.bots.navs.len() - 1
                    }
                };
                let (bots_navs, brains) = (&mut self.bots.navs, &mut self.bots.brains);
                let nav = &mut bots_navs[at].1;
                let brain = brains.get_mut(&bot).unwrap();
                let search = brain.search.as_mut().unwrap();
                if let Some(mut found) = search.step(nav, &ground, body) {
                    // Keep the frontier for short or backwards detours. A long
                    // productive leg is worth walking before the search finishes.
                    if let Found::Partial(path) = &mut found
                        && search.can_resume()
                    {
                        let pursuit = !body.conservative
                            && matches!(
                                goal,
                                Goal::Chase(_) | Goal::Search(_) | Goal::Objective(_)
                            );
                        // Replan a partial climb on its landing, before the
                        // path crosses the wrong floor beneath the goal.
                        if pursuit
                            && let Some(end) = path.last().map(|w| w.feet)
                            && (point.y - end.y).abs() > crate::nav::ARRIVAL_HEIGHT
                            && (point.y - feet.y).abs() - (point.y - end.y).abs() >= body.height
                            && let Some(i) = path
                                .iter()
                                .rposition(|w| (w.feet.y - end.y).abs() > crate::nav::HINT_BAND)
                        {
                            path.truncate(i + 2);
                        }
                        let end = path.last().map(|w| w.feet);
                        if end.is_none_or(|end| feet.distance(end) <= crate::nav::CELL)
                            || pursuit
                                && !useful_partial_progress(
                                    feet,
                                    point,
                                    end,
                                    body.width,
                                    body.height,
                                )
                        {
                            search.resume();
                            return None;
                        }
                    }
                    let explored = search.explored();
                    let confinement_radius = 2.0 * PINNED;
                    if brain.kind.weight("respawn") > 0.0
                        && !body.conservative
                        && !ground.bodies.iter().any(|(min, max)| {
                            let centre = (*min + *max) * 0.5;
                            centre.distance(feet)
                                < confinement_radius + (*max - *min).length() * 0.5
                        })
                        && flat(point - feet).length() > confinement_radius
                        && matches!(found, Found::Partial(_))
                        && brain
                            .search
                            .as_ref()
                            .is_some_and(|s| s.confined(confinement_radius))
                    {
                        let epoch = simulation.support_epoch();
                        let since = brain
                            .confined
                            .filter(|(at, _, old_epoch)| {
                                *old_epoch == epoch && at.distance(feet) <= confinement_radius
                            })
                            .map_or(tick, |(_, since, _)| since);
                        brain.confined = Some((feet, since, epoch));
                    }
                    let partial = matches!(&found, Found::Partial(_)).then(|| {
                        if brain.search.as_ref().unwrap().exhausted() {
                            PartialRoute::Exhausted
                        } else {
                            PartialRoute::Limited
                        }
                    });
                    if partial == Some(PartialRoute::Exhausted) || matches!(found, Found::Nowhere) {
                        brain.blocked_region = brain.search.as_ref().map(|s| s.region(body));
                    }
                    brain.search = None;
                    if let Found::Partial(path) = &found
                        && partial == Some(PartialRoute::Exhausted)
                        && let Some(goal) = brain.goal
                        && self
                            .bots
                            .dead_end_told
                            .get(&bot)
                            .is_none_or(|at| tick >= at + STALL_TELL_TICKS)
                    {
                        self.bots.dead_end_told.insert(bot, tick);
                        if explored <= 2 {
                            bri_console::warn(format!(
                                "bot {bot} is closed in at ({:.2}, {:.2}, {:.2}): {}",
                                feet.x,
                                feet.y,
                                feet.z,
                                nav.closed_in(&ground, body, feet)
                            ));
                        }
                        bri_console::warn(format!(
                            "bot {bot} ({}) got only part of the way from ({:.2}, {:.2}, {:.2}) toward {:?} at {:?}: {} waypoints, ending {:.2} short of it at {:?}, {explored} grid nodes reached, its body {} fit here",
                            brain.kind.id,
                            feet.x,
                            feet.y,
                            feet.z,
                            goal,
                            goal.point(brain.home),
                            path.len(),
                            path.last()
                                .map_or(f32::NAN, |w| w.feet.distance(goal.point(brain.home))),
                            path.last().map(|w| w.feet),
                            if ground.fits(body, feet, false) {
                                "does"
                            } else {
                                "does NOT"
                            }
                        ));
                    }
                    match found {
                        Found::Path(path) if !path.is_empty() => {
                            brain.partial_route = None;
                            if matches!(brain.goal, Some(Goal::Chase(_))) {
                                brain.out_of_reach = None;
                            }
                            brain.plan = crate::nav::pull(&ground, nav, body, feet, path);
                        }
                        Found::Partial(path) if !path.is_empty() => {
                            // The best route to an enemy ends where it cannot
                            // hurt them: chasing them there is worth nothing.
                            if partial == Some(PartialRoute::Exhausted)
                                && let (Some(Goal::Chase(p)), Some(end)) = (brain.goal, path.last())
                            {
                                let (across, up) = brain.reach;
                                if let Some(at) = brain.chase_feet.filter(|_| !body.conservative)
                                    && (flat(at - end.feet).length() > across
                                        || at.y - end.feet.y > up)
                                {
                                    brain.out_of_reach = Some(p);
                                    gave_up = Some((end.feet, at));
                                }
                            }
                            brain.partial_route = partial;
                            brain.segment_anchor = feet;
                            brain.plan = crate::nav::pull(&ground, nav, body, feet, path);
                        }
                        // Already as close as it gets, or nowhere to stand.
                        _ => {
                            brain.partial_route = partial;
                            brain.plan.clear();
                        }
                    }
                }
            }
            // A door it may open stands across the way on from where the
            // route ends: the enemy is in reach once it is clicked open.
            if let Some((end, at)) = gave_up
                && (self.bot_opens_way(end, at) || self.bot_breachable_way(bot, end, at, tick))
            {
                self.bots.brains.get_mut(&bot).unwrap().out_of_reach = None;
            }
            let brain = self.bots.brains.get_mut(&bot).unwrap();
            while let Some(next) = brain.plan.first() {
                let d = next.feet - feet;
                // A chassis is at a point once its side is: half its
                // footprint, never a pedestrian's tolerance.
                let near = if body.conservative {
                    (body.width * 0.5).max(1.2)
                } else {
                    0.4
                };
                // One it got nowhere toward, within a step of it (wedged
                // on a door jamb), it takes as reached, if more of the
                // route follows. (Not on the way to work a body or a brick:
                // pressing against those is the work.)
                let wedged = brain.progress.stalls() > 0
                    && !next.jump
                    && !next.crouch
                    && brain.plan.len() > 1
                    && flat(d).length() < 1.0
                    && !matches!(brain.goal, Some(Goal::Objective(_) | Goal::Interact(_)));
                // One through an opening is reached by going through; one
                // swum to by being over it, at whatever depth; one flown to
                // by standing on it after the landing.
                let reached = match next.mode {
                    Mode::Walk => {
                        next.through.is_none()
                            && (flat(d).length() < near || wedged)
                            && d.y.abs() < body.step + 0.5
                    }
                    Mode::Swim => next.through.is_none() && flat(d).length() < near.max(0.6),
                    Mode::Leap { .. } => {
                        state.grounded && flat(d).length() < near && d.y.abs() < body.step
                    }
                    Mode::Jet { .. } | Mode::Climb { .. } => {
                        state.grounded && flat(d).length() < 2.0 && d.y.abs() < body.step + 0.5
                    }
                };
                if reached {
                    brain.plan.remove(0);
                    // Waypoints may be re-created under the same stationary
                    // body after a replan. Only observed physical movement
                    // counts as headway; consuming one must not erase stalls.
                } else {
                    break;
                }
            }
            if brain.plan.is_empty() && brain.search.is_none() {
                // Walked the whole plan: arrived, or as near as it goes.
                if (body.conservative && !matches!(brain.goal, Some(Goal::Wander(_)))
                    || matches!(brain.goal, Some(Goal::Objective(_) | Goal::Home))
                    || matches!(brain.goal, Some(Goal::Chase(_) | Goal::Search(_)))
                        && brain.partial_route == Some(PartialRoute::Limited))
                    && brain.partial_route.is_some()
                {
                    // A search reaches only so far across and expands only so
                    // many nodes: a goal beyond that is gone for in segments,
                    // each from where the last ended. A segment that got
                    // nowhere is the end of the way.
                    brain.partial_route = None;
                    if feet.distance(brain.segment_anchor) > 0.5 {
                        brain.settled = false;
                    } else {
                        brain.settled = true;
                        if matches!(brain.goal, Some(Goal::Home)) {
                            brain.home_given_up = Some(feet);
                        } else if !body.conservative {
                            brain
                                .objective
                                .navigation_failed(tick, "objective navigation made no progress");
                        }
                    }
                } else {
                    brain.settled = true;
                }
                // An authored patrol keeps its stopped route until the next
                // waypoint, a corridor edit, displacement or a later retry.
                let patrol = matches!(brain.goal, Some(Goal::Wander(_)))
                    && brain
                        .intent
                        .as_ref()
                        .is_some_and(|h| matches!(h.intent, BotIntent::Patrol { .. }));
                if !patrol
                    && matches!(brain.goal, Some(Goal::Wander(_) | Goal::Home))
                    && (!body.conservative || brain.settled)
                {
                    brain.goal = None;
                }
            }
            wanted = brain.plan.first().copied();
            // Still searching the way to a goal that just moved: on along
            // the walk it was on while that heads toward it, as a player
            // keeps walking while they look where next.
            if wanted.is_none() && brain.search.is_some() {
                wanted = brain.bridge.filter(|w| {
                    let to = flat(w.feet - feet);
                    to.length() > 0.4
                        && (w.feet.y - feet.y).abs() < body.step + 0.5
                        && to.dot(flat(point - feet)) > 0.0
                });
            }
            if wanted.is_none() || !brain.plan.is_empty() {
                brain.bridge = None;
            }
            // Standing over a drop's landing, at the very edge or on a body
            // above it (a vehicle's roof, which a route from the floor
            // beneath starts under): heading for the landing itself just
            // wobbles there, so walk on toward the first of what comes
            // after it that is not underfoot until the drop carries it down.
            if let Some(next) = wanted.as_mut()
                && next.through.is_none()
                && state.grounded
                && next.feet.y < feet.y - body.step - 0.05
                && flat(next.feet - feet).length() < 0.6
            {
                let beyond = brain
                    .plan
                    .iter()
                    .skip(1)
                    .map(|w| w.feet)
                    .find(|at| flat(*at - feet).length() > 0.6)
                    .unwrap_or(point);
                if flat(beyond - feet).length() > 0.6 {
                    next.through = Some(beyond);
                }
            }
            // A grid route ends at a cell, not necessarily at the authored
            // interaction point. Finish a nearby approach with the ordinary
            // motor; the action's physical reach decides when it succeeds.
            // Include the search's arrival radius, consumed-waypoint tolerance
            // and bounded target drift rather than stopping in the gap between
            // those tolerances and an unrelated fixed one-unit cutoff.
            if wanted.is_none()
                && brain.search.is_none()
                && matches!(goal, Goal::Interact(_) | Goal::Objective(_) | Goal::Arm(_))
                && flat(point - feet).length()
                    < crate::nav::ARRIVAL_RADIUS + if body.conservative { 1.2 } else { 0.4 } + 0.2
                && flat(point - feet).length() > 0.1
                && (point.y - feet.y).abs() < body.step + 0.5
            {
                wanted = Some(Waypoint::walk(point));
            }
        }
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        if brain.settled {
            brain.path_stop.get_or_insert((feet, tick));
        }
        wanted
    }
}
