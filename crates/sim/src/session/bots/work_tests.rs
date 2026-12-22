use super::*;

/// A bot a step below a weapon, near it across, with the step still to
/// climb is on its way, not at its work: getting nowhere there is a
/// stall (the Afghanistan cubby, where one stood frozen for minutes).
/// At a body or brick it works, pressing on is the work.
#[test]
fn near_a_weapon_with_a_step_still_to_climb_is_not_at_work() {
    let body = Body::of(&crate::player::PlayerTuning::default(), 1.0);
    let (feet, item) = (Vec3::new(-84.36, 16.4, 37.5), Vec3::new(-85.5, 17.9, 37.77));
    assert!(!at_work(Some(Goal::Arm(item)), feet, &body, true, false));
    assert!(at_work(Some(Goal::Arm(item)), feet, &body, false, false));
    assert!(at_work(
        Some(Goal::Interact(item)),
        feet,
        &body,
        true,
        false
    ));
}

#[test]
fn an_objective_on_another_floor_does_not_suppress_stall_recovery() {
    let body = Body::of(&crate::player::PlayerTuning::default(), 1.0);
    let feet = Vec3::ZERO;
    let close = Vec3::new(0.5, body.height * 0.5, 0.0);
    let upstairs = close + Vec3::Y * (body.height * 2.0);
    assert!(at_work(
        Some(Goal::Objective(close)),
        feet,
        &body,
        true,
        true
    ));
    assert!(!at_work(
        Some(Goal::Objective(upstairs)),
        feet,
        &body,
        true,
        true
    ));
    assert!(at_work(
        Some(Goal::Objective(upstairs)),
        feet,
        &body,
        true,
        false
    ));
    assert!(!at_work(
        Some(Goal::Objective(-upstairs)),
        feet,
        &body,
        true,
        true
    ));
}

#[test]
fn a_supported_melee_jump_requires_an_elevated_reachable_target() {
    let eye = Vec3::ZERO;
    let reach = 2.0;
    let apex = 3.0;
    assert_eq!(
        support_jump_rise(eye, Vec3::new(0.0, 4.0, 0.0), reach, apex),
        Some(2.0)
    );
    assert!(support_jump_rise(eye, Vec3::new(0.0, 6.0, 0.0), reach, apex).is_none());
    assert!(support_jump_rise(eye, Vec3::new(2.1, 3.0, 0.0), reach, apex).is_none());
    assert!(support_jump_rise(eye, Vec3::Y, reach, apex).is_none());
    assert!(support_jump_rise(eye, Vec3::NEG_Y * 4.0, reach, apex).is_none());
    assert!(support_jump_rise(eye, Vec3::Y * 4.0, f32::NAN, apex).is_none());
}
