use super::*;

#[test]
fn brief_lost_sight_and_nearby_warnings_keep_the_pursuit_frontier() {
    let feet = Vec3::ZERO;
    let target = Vec3::new(10.0, 30.0, 0.0);
    let mut brain = Brain::new(None, BotKind::default(), feet, 1, 0);
    brain.set_goal(Some(Goal::Chase(target)));
    brain.search = Some(Search::new(feet, target, 72.0));
    for (tick, offset) in [(1, 0.0), (2, 0.4), (3, -0.4)] {
        brain.memory = Some(Knowledge {
            subject: 2,
            at: target + Vec3::X * offset,
            observed: tick,
            expires: 1200,
        });
        brain.pursue(None, false, 1.0, feet, 0.5, tick);
        assert!(
            brain.search.is_some(),
            "a nearby report must not discard an unfinished route"
        );
    }
    let seen = Seen {
        owner: 2,
        real: target,
        feet: target,
        eye: target,
        aim: target,
        way: Way {
            aim: target,
            carry: None,
            length: target.length(),
        },
    };
    brain.pursue(Some(seen), false, 1.0, feet, 0.5, 4);
    assert!(
        brain.search.is_some(),
        "regaining sight of the same destination keeps the frontier"
    );
    brain.search = None;
    brain.plan = vec![Waypoint::walk(Vec3::X), Waypoint::walk(target)];
    brain.pursue(None, false, 1.0, feet, 0.5, 4);
    assert_eq!(
        brain.plan.len(),
        2,
        "lost sight also keeps an existing route"
    );
    brain.pursue(Some(seen), false, 1.0, feet, 0.5, 4);
    assert_eq!(brain.plan.len(), 2, "regained sight keeps that route");
    for tick in 5..600 {
        brain.pursue(None, false, 1.0, feet, 0.5, tick);
        assert_eq!(
            brain.plan.len(),
            2,
            "travel is not time spent searching the destination"
        );
    }
    brain.plan.clear();
    brain.search = Some(Search::new(feet, target, 72.0));
    brain.memory = Some(Knowledge {
        subject: 2,
        at: target + Vec3::X * 12.0,
        observed: 600,
        expires: 1200,
    });
    brain.pursue(None, false, 1.0, feet, 0.5, 600);
    assert!(
        brain.search.is_none(),
        "materially displaced evidence needs a new route"
    );
}

#[test]
fn a_settled_visible_enemy_does_not_restart_the_same_failed_route() {
    let feet = Vec3::ZERO;
    let target = Vec3::new(10.0, 12.0, 0.0);
    let mut brain = Brain::new(None, BotKind::default(), feet, 1, 0);
    brain.goal = Some(Goal::Chase(target));
    brain.out_of_reach = Some(target);
    brain.settled = true;
    let seen = |at: Vec3| Seen {
        owner: 2,
        real: at,
        feet: at,
        eye: at,
        aim: at,
        way: Way {
            aim: at,
            carry: None,
            length: at.length(),
        },
    };
    brain.pursue(Some(seen(target + Vec3::X * 0.1)), false, 1.0, feet, 0.5, 1);
    assert!(
        brain.settled,
        "small target movement must not restart a failed route"
    );
    assert_eq!(brain.goal, Some(Goal::Chase(target)));
    let moved = target + Vec3::X * (CHASE_SLACK + 1.0);
    brain.pursue(Some(seen(moved)), false, 1.0, feet, 0.5, 2);
    assert!(
        !brain.settled,
        "a materially moved target must be replanned"
    );
    assert_eq!(brain.goal, Some(Goal::Chase(moved)));
}

#[test]
fn a_settled_chase_retries_when_its_unreachable_marker_is_for_an_old_target_position() {
    let feet = Vec3::ZERO;
    let target = Vec3::new(10.0, 0.0, 0.0);
    let mut brain = Brain::new(None, BotKind::default(), feet, 1, 0);
    brain.goal = Some(Goal::Chase(target));
    brain.out_of_reach = Some(target + Vec3::Z * (CHASE_SLACK + 1.0));
    brain.settled = true;
    let seen = Seen {
        owner: 2,
        real: target,
        feet: target,
        eye: target,
        aim: target,
        way: Way {
            aim: target,
            carry: None,
            length: target.length(),
        },
    };
    brain.pursue(Some(seen), false, 1.0, feet, 0.5, 1);
    assert!(
        !brain.settled,
        "stale failure must not suppress the current route"
    );
    assert_eq!(brain.out_of_reach, None);
    assert_eq!(brain.goal, Some(Goal::Chase(target)));
}

#[test]
fn a_budget_partial_with_headway_does_not_reject_a_reachable_enemy() {
    use rapier3d::prelude::ColliderBuilder;
    let from = Vec3::new(-2.0, 0.05, 0.0);
    let to = Vec3::new(4.0, 0.05, 0.0);
    let simulation = crate::simulation::Simulation::new(
        bri_world::World::new("Enemy detour".into(), "fixture".into(), vec![[1.0; 4]]),
        crate::testing::definitions(),
        vec![
            ColliderBuilder::cuboid(12.0, 0.5, 12.0).translation(Vec3::new(0.0, -0.5, 0.0)),
            ColliderBuilder::cuboid(0.2, 5.0, 8.0).translation(Vec3::new(0.0, 5.0, 0.0)),
        ],
    )
    .unwrap();
    let mut session = Session::new(simulation);
    let bot = session.join("Searcher".into(), from, true).unwrap();
    let mut brain = Brain::new(None, BotKind::default(), from, bot, 0);
    brain.goal = Some(Goal::Chase(to));
    brain.chase_feet = Some(to);
    brain.reach = (1.0, 2.0);
    // Force the same soft-limit boundary cheaply. The best early node
    // makes horizontal headway toward the wall but is not the real detour.
    brain.search = Some(Search::new(from, to, 24.0).limited(64));
    session.bots.brains.insert(bot, brain);
    let body = Body::of(session.peers[&bot].player.tuning(), 1.0);
    let state = session.peers[&bot].player.state().clone();
    let mut found = false;
    for tick in 1..=600 {
        for (_, nav) in &mut session.bots.navs {
            nav.begin_tick();
        }
        session.bot_path(bot, from, &body, Default::default(), None, &state, tick);
        let brain = &session.bots.brains[&bot];
        assert!(
            brain.out_of_reach.is_none(),
            "a time-sliced planning limit is not evidence that the enemy cannot be reached"
        );
        if brain.search.is_none() {
            found = brain
                .plan
                .last()
                .is_some_and(|way| way.feet.distance(to) < 2.0);
            break;
        }
    }
    assert!(
        found,
        "the retained frontier must find the walk around the wall"
    );
}

#[test]
fn an_objective_keeps_its_frontier_for_a_detour_after_a_soft_limit() {
    use rapier3d::prelude::ColliderBuilder;
    let from = Vec3::new(-2.0, 0.05, 0.0);
    let to = Vec3::new(4.0, 0.05, 0.0);
    let simulation = crate::simulation::Simulation::new(
        bri_world::World::new("Objective detour".into(), "fixture".into(), vec![[1.0; 4]]),
        crate::testing::definitions(),
        vec![
            ColliderBuilder::cuboid(12.0, 0.5, 12.0).translation(Vec3::new(0.0, -0.5, 0.0)),
            ColliderBuilder::cuboid(0.2, 5.0, 8.0).translation(Vec3::new(0.0, 5.0, 0.0)),
        ],
    )
    .unwrap();
    let mut session = Session::new(simulation);
    let bot = session.join("Searcher".into(), from, true).unwrap();
    let mut brain = Brain::new(None, BotKind::default(), from, bot, 0);
    brain.goal = Some(Goal::Objective(to));
    brain.search = Some(Search::new(from, to, 24.0).limited(64));
    session.bots.brains.insert(bot, brain);
    let body = Body::of(session.peers[&bot].player.tuning(), 1.0);
    let state = session.peers[&bot].player.state().clone();
    let mut found = false;
    for tick in 1..=600 {
        for (_, nav) in &mut session.bots.navs {
            nav.begin_tick();
        }
        session.bot_path(bot, from, &body, Default::default(), None, &state, tick);
        let brain = &session.bots.brains[&bot];
        if brain.search.is_none() {
            found = brain
                .plan
                .last()
                .is_some_and(|way| way.feet.distance(to) < 2.0);
            break;
        }
    }
    assert!(
        found,
        "the objective search must retain its frontier and find the route around the wall"
    );
}

#[test]
fn distant_partial_progress_does_not_send_bots_under_an_elevated_goal() {
    let start = Vec3::ZERO;
    let goal = Vec3::new(0.0, 40.0, 100.0);
    assert!(useful_partial_progress(
        start,
        goal,
        Some(Vec3::Z * 50.0),
        1.25,
        2.25
    ));
    assert!(!useful_partial_progress(
        start,
        goal,
        Some(Vec3::Z * 99.0),
        1.25,
        2.25
    ));
    assert!(!useful_partial_progress(
        start,
        goal,
        Some(Vec3::NEG_Z * 10.0),
        1.25,
        2.25
    ));
    assert!(!useful_partial_progress(start, goal, None, 1.25, 2.25));
}

#[test]
fn a_partial_stair_route_counts_rise_without_requiring_horizontal_distance() {
    for sign in [-1.0, 1.0] {
        let goal = Vec3::Y * sign * 30.0;
        assert!(useful_partial_progress(
            Vec3::ZERO,
            goal,
            Some(Vec3::new(8.0, sign * 4.0, 0.0)),
            1.25,
            2.25
        ));
        assert!(!useful_partial_progress(
            Vec3::ZERO,
            goal,
            Some(Vec3::new(0.0, sign * 0.2, 0.0)),
            1.25,
            2.25
        ));
        assert!(!useful_partial_progress(
            Vec3::X * 20.,
            goal,
            Some(Vec3::Y * sign * 4.0),
            1.25,
            2.25
        ));
        assert!(!useful_partial_progress(
            Vec3::ZERO,
            goal,
            Some(Vec3::new(8.0, -sign * 4.0, 0.0)),
            1.25,
            2.25
        ));
    }
}

#[test]
fn replanned_underfoot_waypoints_cannot_erase_a_stationary_walk() {
    for moving in [false, true] {
        let sim = crate::simulation::Simulation::new(
            bri_world::World::new("Waypoint headway".into(), "fixture".into(), vec![[1.0; 4]]),
            crate::testing::definitions(),
            vec![],
        )
        .unwrap();
        let mut s = Session::new(sim);
        let bot = s.join("Walker".into(), Vec3::ZERO, true).unwrap();
        let mut brain = Brain::new(None, BotKind::default(), Vec3::ZERO, bot, 0);
        brain.set_goal(Some(Goal::Objective(Vec3::X * 30.0)));
        s.bots.brains.insert(bot, brain);
        let body = Body::of(s.peers[&bot].player.tuning(), 1.0);
        let state = s.peers[&bot].player.state().clone();
        let mut stalls = 0;
        for tick in 0..360 {
            let feet = if moving {
                Vec3::X * (tick as f32 / 120.0) * 6.0
            } else {
                Vec3::ZERO
            };
            if tick % 12 == 0 {
                s.bots.brains.get_mut(&bot).unwrap().plan =
                    vec![Waypoint::walk(feet), Waypoint::walk(Vec3::X * 30.0)];
            }
            let next = s.bot_path(bot, feet, &body, Default::default(), None, &state, tick);
            assert!(
                next.is_some(),
                "there is a proposed walk after the underfoot waypoint"
            );
            stalls += usize::from(
                s.bots
                    .brains
                    .get_mut(&bot)
                    .unwrap()
                    .progress
                    .stalled(feet, 6.0, 120.0, tick),
            );
        }
        assert_eq!(
            stalls == 0,
            moving,
            "only real displacement satisfies the walk"
        );
    }
}

#[test]
fn a_stalled_approach_cannot_skip_an_unfinished_jump_or_crouched_landing() {
    for (jump, crouch) in [(false, false), (true, false), (false, true), (true, true)] {
        let sim = crate::simulation::Simulation::new(
            bri_world::World::new("Required stance".into(), "fixture".into(), vec![[1.0; 4]]),
            crate::testing::definitions(),
            vec![],
        )
        .unwrap();
        let mut s = Session::new(sim);
        let bot = s.join("Walker".into(), Vec3::ZERO, true).unwrap();
        let mut brain = Brain::new(None, BotKind::default(), Vec3::ZERO, bot, 0);
        let goal = Vec3::X * 30.0;
        let required = Waypoint {
            feet: Vec3::new(0.65, 1.2, 0.0),
            jump,
            crouch,
            through: None,
            mode: Mode::Walk,
        };
        brain.set_goal(Some(Goal::Chase(goal)));
        brain.plan = vec![required, Waypoint::walk(goal)];
        brain.progress.stalled(Vec3::ZERO, 8.0, 120.0, 0);
        assert!(brain.progress.stalled(Vec3::ZERO, 8.0, 120.0, 91));
        s.bots.brains.insert(bot, brain);
        let body = Body::of(s.peers[&bot].player.tuning(), 1.0);
        let state = s.peers[&bot].player.state().clone();
        let next = s
            .bot_path(bot, Vec3::ZERO, &body, Default::default(), None, &state, 92)
            .unwrap();
        assert_eq!(
            next.feet,
            if jump || crouch { required.feet } else { goal },
            "jump={jump}, crouch={crouch}: only plain walking points may be skipped at a jam"
        );
        assert_eq!(
            s.bots.brains[&bot].progress.stalls(),
            1,
            "a waypoint is not physical progress"
        );
    }
}

#[test]
fn changing_search_targets_cannot_erase_failed_physical_headway() {
    for moving in [false, true] {
        let mut brain = Brain::new(None, BotKind::default(), Vec3::ZERO, 1, 0);
        let mut failures = 0;
        for tick in 0..360 {
            if tick % 12 == 0 {
                brain.set_goal(Some(Goal::Search(Vec3::new(tick as f32, 2.0, 30.0))));
            }
            let feet = if moving {
                Vec3::X * (tick as f32 / 120.0) * 6.0
            } else {
                Vec3::ZERO
            };
            if brain.progress.stalled(feet, 6.0, 120.0, tick) {
                failures += 1;
            }
        }
        if moving {
            assert_eq!(failures, 0, "ordinary moving pursuit is still progress");
        } else {
            assert!(
                failures >= 2,
                "retargeting must not suppress hop/replan recovery"
            );
        }
        brain.set_goal(None);
        assert_eq!(
            brain.progress.stalls(),
            0,
            "an intentional stop ends the attempt"
        );
    }
}

#[test]
fn an_ungrounded_empty_route_can_depart_but_real_flight_and_guards_do_not() {
    let sim = crate::simulation::Simulation::new(
        bri_world::World::new("Departure".into(), "fixture".into(), vec![[1.0; 4]]),
        crate::testing::definitions(),
        vec![
            rapier3d::prelude::ColliderBuilder::cuboid(30.0, 0.5, 30.0)
                .translation(Vec3::new(0.0, -0.5, 0.0)),
        ],
    )
    .unwrap();
    let mut s = Session::new(sim);
    let feet = Vec3::Y * 2.0;
    let bot = s.join("Hung up".into(), feet, true).unwrap();
    let mut brain = Brain::new(None, BotKind::default(), Vec3::ZERO, bot, 0);
    brain.set_goal(Some(Goal::Objective(Vec3::X * 20.0)));
    brain.path_stop = Some((feet, 0));
    s.bots.brains.insert(bot, brain);
    let body = Body::of(s.peers[&bot].player.tuning(), 1.0);
    let mut state = s.peers[&bot].player.state().clone();
    state.grounded = false;
    assert!(s.bot_stranded_step(bot, feet, &body, &state, 60).is_none());
    let to = s.bot_stranded_step(bot, feet, &body, &state, 121).unwrap();
    assert!(to.y.abs() < 0.02 && flat(to - feet).length() >= body.width);
    assert!(feet.y - to.y <= body.drop);
    state.velocity = [0.0, -5.0, 0.0];
    assert!(s.bot_stranded_step(bot, feet, &body, &state, 121).is_none());
    state.velocity = [0.0; 3];
    state.jetting = true;
    assert!(s.bot_stranded_step(bot, feet, &body, &state, 121).is_none());
    state.jetting = false;
    state.grounded = true;
    assert!(s.bot_stranded_step(bot, feet, &body, &state, 121).is_none());
    state.grounded = false;
    s.bots.brains.get_mut(&bot).unwrap().set_goal(None);
    assert!(s.bot_stranded_step(bot, feet, &body, &state, 121).is_none());
}

#[test]
fn an_empty_airborne_route_is_reconsidered_after_landing_without_a_new_goal() {
    let sim = crate::simulation::Simulation::new(
        bri_world::World::new("Landing".into(), "fixture".into(), vec![[1.0; 4]]),
        crate::testing::definitions(),
        vec![
            rapier3d::prelude::ColliderBuilder::cuboid(30.0, 0.5, 30.0)
                .translation(Vec3::new(0.0, -0.5, 0.0)),
        ],
    )
    .unwrap();
    let mut s = Session::new(sim);
    let air = Vec3::Y * 20.0;
    let bot = s.join("Displaced".into(), air, true).unwrap();
    let mut brain = Brain::new(None, BotKind::default(), Vec3::ZERO, bot, 0);
    let goal = Goal::Objective(Vec3::X * 12.0);
    brain.set_goal(Some(goal));
    s.bots.brains.insert(bot, brain);
    let body = Body::of(s.peers[&bot].player.tuning(), 1.0);
    let mut state = s.peers[&bot].player.state().clone();
    assert!(
        s.bot_path(bot, air, &body, Default::default(), None, &state, 1)
            .is_none()
    );
    assert!(
        s.bots.brains[&bot].settled,
        "there was no start node in the air"
    );
    state.grounded = true;
    state.feet = [0.0; 3];
    let next = s.bot_path(bot, Vec3::ZERO, &body, Default::default(), None, &state, 2);
    let brain = &s.bots.brains[&bot];
    assert_eq!(
        brain.goal,
        Some(goal),
        "ordinary displacement does not abandon the objective"
    );
    assert!(
        next.is_some() || brain.search.is_some(),
        "landing makes the same objective approachable again"
    );
    assert!(!brain.settled);
}

#[test]
fn a_partial_idle_drive_is_finished_instead_of_becoming_an_endless_pursuit() {
    let sim = crate::simulation::Simulation::new(
        bri_world::World::new("Idle drive".into(), "fixture".into(), vec![[1.0; 4]]),
        crate::testing::definitions(),
        vec![],
    )
    .unwrap();
    let mut s = Session::new(sim);
    let bot = s.join("Idler".into(), Vec3::Y * 3.0, true).unwrap();
    let mut brain = Brain::new(None, BotKind::default(), Vec3::ZERO, bot, 0);
    brain.set_goal(Some(Goal::Wander(Vec3::X * 12.0)));
    brain.plan.push(Waypoint::walk(Vec3::X * 0.1));
    brain.partial_route = Some(PartialRoute::Exhausted);
    brain.segment_anchor = Vec3::NEG_X * 10.0;
    s.bots.brains.insert(bot, brain);
    let mut body = Body::of(s.peers[&bot].player.tuning(), 1.0);
    body.conservative = true;
    let state = s.peers[&bot].player.state().clone();
    s.bot_path(bot, Vec3::ZERO, &body, Default::default(), None, &state, 1);
    let brain = &s.bots.brains[&bot];
    assert!(
        brain.settled && brain.goal.is_none(),
        "an incidental stroll can end short; meaningful pursuit/transport is tested separately"
    );
}

#[test]
fn a_partial_drive_segment_is_not_arrival_or_a_reason_to_explore_elsewhere() {
    for (conservative, extent) in [
        (false, PartialRoute::Limited),
        (false, PartialRoute::Exhausted),
        (true, PartialRoute::Limited),
        (true, PartialRoute::Exhausted),
    ] {
        let sim = crate::simulation::Simulation::new(
            bri_world::World::new("Segments".into(), "fixture".into(), vec![[1.0; 4]]),
            crate::testing::definitions(),
            vec![],
        )
        .unwrap();
        let mut session = Session::new(sim);
        let bot = session
            .join("Searcher".into(), Vec3::Y * 3.0, true)
            .unwrap();
        let feet = Vec3::ZERO;
        let mut brain = Brain::new(None, BotKind::default(), feet, bot, 0);
        let goal = Goal::Search(Vec3::X * 100.0);
        brain.goal = Some(goal);
        brain.plan = vec![Waypoint::walk(Vec3::X * 0.1)];
        brain.partial_route = Some(extent);
        brain.segment_anchor = Vec3::NEG_X * 10.0;
        session.bots.brains.insert(bot, brain);
        let mut body = Body::of(session.peers[&bot].player.tuning(), 1.0);
        body.conservative = conservative;
        let state = session.peers[&bot].player.state().clone();
        session.bot_path(bot, feet, &body, Default::default(), None, &state, 1);
        let brain = &session.bots.brains[&bot];
        assert_eq!(brain.goal, Some(goal));
        assert_eq!(
            brain.settled,
            !conservative && extent == PartialRoute::Exhausted,
            "an exhausted pedestrian route can end short; a planning window cannot declare arrival"
        );
    }
}

#[test]
fn boarding_and_dismounting_invalidate_routes_without_dropping_the_goal() {
    let mut brain = Brain::new(None, BotKind::default(), Vec3::ZERO, 1, 0);
    let walker = Body::of(&crate::player::PlayerTuning::default(), 1.0);
    brain.navigate_as(&walker);
    let goal = Goal::Objective(Vec3::new(20.0, 8.0, -30.0));
    brain.set_goal(Some(goal));
    let mut jump = Waypoint::walk(Vec3::new(2.0, 3.0, 0.0));
    jump.jump = true;
    brain.plan.push(jump);
    brain.bridge = Some(jump);
    brain.search = Some(Search::new(Vec3::ZERO, goal.point(Vec3::ZERO), 72.0));
    brain.settled = true;
    brain.partial_route = Some(PartialRoute::Exhausted);
    brain.navigate_as(&walker);
    assert_eq!(brain.plan.len(), 1, "the unchanged body retains its work");
    let mut chassis = walker.clone();
    chassis.width = 7.0;
    chassis.conservative = true;
    chassis.jump = 0.2;
    brain.navigate_as(&chassis);
    assert_eq!(brain.goal, Some(goal));
    assert!(brain.plan.is_empty() && brain.bridge.is_none() && brain.search.is_none());
    assert!(!brain.settled && brain.partial_route.is_none());
    brain.plan.push(Waypoint::walk(Vec3::X * 10.0));
    brain.drive_departure = Some(Vec3::X * 3.0);
    brain.navigate_as(&walker);
    assert_eq!(brain.goal, Some(goal));
    assert!(brain.plan.is_empty() && brain.drive_departure.is_none());
}

#[test]
fn a_bot_that_died_on_its_way_home_starts_its_new_attempt_clean() {
    let sim = crate::simulation::Simulation::new(
        bri_world::World::new("Home death".into(), "fixture".into(), vec![[1.0; 4]]),
        crate::testing::definitions(),
        vec![],
    )
    .unwrap();
    let mut s = Session::new(sim);
    let bot = s.join("Walker".into(), Vec3::ZERO, true).unwrap();
    let mut brain = Brain::new(None, BotKind::default(), Vec3::ZERO, bot, 0);
    brain.set_goal(Some(Goal::Home));
    // Pinned on the walk home: every window closes with no progress.
    for tick in 0..360 {
        brain.progress.stalled(Vec3::ZERO, 6.0, 120.0, tick);
    }
    assert!(
        brain.progress.stalls() > 0,
        "the walk home stalled before the death"
    );
    s.bots.brains.insert(bot, brain);
    // It died on that walk. Its wait is not up yet, so the step
    // only wipes the old life's state -- no respawn machinery.
    let peer = s.peers.get_mut(&bot).unwrap();
    peer.combat.alive = false;
    peer.combat.respawn_tick = 1000;
    s.step_dead_bot(bot, 0).unwrap();
    let brain = s.bots.brains.get(&bot).unwrap();
    assert_eq!(brain.goal, None);
    assert_eq!(
        brain.progress.stalls(),
        0,
        "a new life knows nothing of the old one"
    );
    assert!(brain.bridge.is_none());
}
