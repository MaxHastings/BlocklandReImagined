use super::*;

#[test]
fn confinement_evidence_expires_on_geometry_actor_or_location_change() {
    let observed = Some((Vec3::ZERO, 100, 7));
    assert_eq!(valid_confinement(observed, Vec3::X, 7, false), observed);
    assert!(valid_confinement(observed, Vec3::X, 8, false).is_none());
    assert!(valid_confinement(observed, Vec3::X, 7, true).is_none());
    assert!(valid_confinement(observed, Vec3::X * 5.0, 7, false).is_none());
}

#[test]
fn climbing_is_progress_but_a_stationary_bot_can_still_be_trapped() {
    let mut climbing = None;
    let mut stationary = None;
    let mut hopping = None;
    for tick in 0..=3600 {
        // Three units every ten seconds: slower than an ordinary stair,
        // yet enough physical headway to leave each two-unit trap area.
        let feet = Vec3::Y * (tick as f32 * 3.0 / 1200.0);
        climbing = update_pinned(climbing, feet, tick, true, true);
        stationary = update_pinned(stationary, Vec3::ZERO, tick, true, true);
        let airborne = tick % 120 < 60;
        let hop_feet = if airborne { Vec3::Y * 3.0 } else { Vec3::ZERO };
        hopping = update_pinned(hopping, hop_feet, tick, true, !airborne);
        assert_eq!(trapped(climbing), 0.0, "climbing at tick {tick}");
    }
    assert_eq!(trapped(stationary), 1.0);
    assert_eq!(trapped(hopping), 1.0, "hopping in place is not progress");
    assert!(update_pinned(stationary, Vec3::ZERO, 3600 + TRY_GAP, false, true).is_none());
}
