use super::*;
use crate::player::MoveInput;

/// A player standing on a deck whose edge is 4 units ahead (+z) of
/// the origin.
fn deck() -> (Session, OwnerId) {
    use rapier3d::prelude::*;
    let world = bri_world::World::new("Hops".into(), "fixture".into(), vec![[1.0; 4]]);
    let deck = ColliderBuilder::cuboid(20.0, 0.5, 12.0).translation(Vector::new(0.0, -0.5, -8.0));
    let sim = crate::simulation::Simulation::new(world, crate::testing::definitions(), vec![deck])
        .unwrap();
    let mut s = Session::new(sim);
    let owner = s
        .join("Hopper".into(), Vec3::new(0.0, 0.05, -10.0), false)
        .unwrap();
    for _ in 0..30 {
        s.step().unwrap();
    }
    (s, owner)
}

/// Seconds a real hop is in the air: from leaving the deck until it
/// stands again, its jets held for `jet_ticks`, with a move each tick as
/// a client sends them.
fn airborne(jet_ticks: u64) -> (f32, crate::player::PlayerTuning) {
    let (mut s, owner) = deck();
    let mut left = None;
    let mut airborne = 0u32;
    for tick in 0..600u64 {
        s.movement(
            owner,
            tick + 1,
            MoveInput {
                jump: tick == 0,
                jet: tick < jet_ticks,
                ..Default::default()
            },
        )
        .unwrap();
        s.step().unwrap();
        let grounded = s.peers[&owner].player.state().grounded;
        match (left, grounded) {
            (None, false) => left = Some(tick),
            (Some(_), true) => break,
            _ => {}
        }
        if left.is_some() {
            airborne += 1;
        }
    }
    (
        airborne as f32 / 120.0,
        s.peers[&owner].player.tuning().clone(),
    )
}

/// The motor steps v20's 32 ms ticks inside the 120 Hz steps, so it
/// stands again up to a few steps after the exact landing: three of its
/// ticks.
const LANDING_SLACK: f32 = 3.0 * crate::player::TORQUE_TICK;

#[test]
fn a_hop_is_judged_over_the_time_a_real_jump_is_in_the_air() {
    let (measured, tuning) = airborne(0);
    let flight = hop_flight(&tuning, 0.0);
    assert!(
        (measured - flight).abs() < LANDING_SLACK,
        "a jump is {measured} s in the air, judged {flight} s"
    );
    // Moving 4 units from the edge, a little too fast it comes down
    // past it; a little slow, on the deck.
    let (mut s, _) = deck();
    s.step().unwrap();
    let at = Vec3::ZERO;
    let speed = 4.0 / flight;
    assert!(!hop_lands(
        &s.simulation,
        at,
        Vec3::Z * speed * 1.2,
        &tuning,
        0.0
    ));
    assert!(hop_lands(
        &s.simulation,
        at,
        Vec3::Z * speed * 0.8,
        &tuning,
        0.0
    ));
}

#[test]
fn a_hop_that_fires_its_jets_is_judged_over_its_jetted_flight() {
    let jets = extras::HOP_TICKS;
    let (measured, tuning) = airborne(jets);
    let flight = hop_flight(&tuning, jets as f32 / 120.0);
    assert!(
        (measured - flight).abs() < LANDING_SLACK,
        "a jetted hop is {measured} s in the air, judged {flight} s"
    );
    assert!(flight > hop_flight(&tuning, 0.0) + LANDING_SLACK);
    // At a speed the plain hop lands from, the jetted one goes off.
    let (s, _) = deck();
    let speed = 4.0 / flight;
    assert!(hop_lands(
        &s.simulation,
        Vec3::ZERO,
        Vec3::Z * speed,
        &tuning,
        0.0
    ));
    assert!(!hop_lands(
        &s.simulation,
        Vec3::ZERO,
        Vec3::Z * speed * 1.1,
        &tuning,
        jets as f32 / 120.0
    ));
}
