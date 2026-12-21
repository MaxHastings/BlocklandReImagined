//! The part clunk: hull damage that falls through a `damage_parts`
//! threshold pops the part off client-side, and the kart clunks in the
//! same blow so every player hears the part go. A `damage_sections`
//! definition pops its parts where the blow landed instead — the
//! struck section's pool crossing a threshold — and clunks the same
//! way, unless a `damage_parts` ladder is present to clunk for it.

#[allow(unused_macros)]
mod common;
use bri_vehicles::{testing, *};
use common::Fixture;
use rapier3d::prelude::*;
use std::collections::BTreeMap;

/// The test car wearing `parts` as its damage ladder and `clunk` as its
/// part-pop sound, hurtable directly: a 100 hull, no invulnerability.
fn hurtable(
    parts: Option<BTreeMap<String, f32>>,
    clunk: Option<&str>,
) -> (VehiclesWorld, PhysicsWorld) {
    let f = Fixture::synthetic();
    let mut pack = f.pack.clone();
    let d = pack
        .definitions
        .iter_mut()
        .find(|d| d.id == testing::CAR)
        .unwrap();
    d.max_damage = 100.;
    d.invulnerable_ticks = 0;
    d.damage_parts = parts;
    match clunk {
        Some(sound) => {
            d.authored.insert("partpopsound".into(), sound.into());
        }
        None => {
            d.authored.remove("partpopsound");
        }
    }
    let mut v = VehiclesWorld::new(pack).unwrap();
    let mut w = common::floor(500.);
    v.spawn(
        &mut w,
        Spawn {
            scale: 1.,
            id: VehicleId(1),
            owner: OwnerId(10),
            definition: testing::CAR.into(),
            transform: Transform {
                position: [0., 3., 0.],
                ..Default::default()
            },
            spawn_id: None,
            respawn_ticks: None,
        },
    )
    .unwrap();
    (v, w)
}

/// The sounds among a drained batch of intents.
fn clunks(intents: &[Intent]) -> Vec<&str> {
    intents
        .iter()
        .filter_map(|i| match i {
            Intent::Audio { id, .. } => Some(id.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_blow_through_a_part_threshold_clunks_once() {
    // The ladder: the antenna at three quarters, the headlights at a
    // half, the bumpers at a quarter of the hull.
    let parts = Some(BTreeMap::from([
        ("antena".to_string(), 0.75),
        ("la".to_string(), 0.5),
        ("bumpers".to_string(), 0.25),
    ]));
    let (mut v, w) = hurtable(parts, Some("test:sound/part-clunk"));
    // A tap: health 0.96, no threshold falls through.
    v.damage(&w, VehicleId(1), 4., OwnerId(10)).unwrap();
    assert!(clunks(&v.drain_intents()).is_empty());
    // A harder blow takes the antenna and the headlights at once —
    // health down to 0.44 — one clunk, not two.
    v.damage(&w, VehicleId(1), 52., OwnerId(10)).unwrap();
    assert_eq!(clunks(&v.drain_intents()), ["test:sound/part-clunk"]);
    // The killing blow takes the bumpers too: one more clunk under the
    // boom, and the hull is gone.
    v.damage(&w, VehicleId(1), 100., OwnerId(10)).unwrap();
    assert_eq!(clunks(&v.drain_intents()), ["test:sound/part-clunk"]);
    // A dead kart clunks no more.
    v.damage(&w, VehicleId(1), 100., OwnerId(10)).unwrap();
    assert!(clunks(&v.drain_intents()).is_empty());
}

#[test]
fn a_list_of_clunks_rides_one_member_per_pop() {
    // `partpopsound` may carry a comma-separated list of ids; each
    // pop rides exactly one of them, whitespace and empty entries
    // notwithstanding.
    let parts = Some(BTreeMap::from([("antena".to_string(), 0.75)]));
    let (mut v, w) = hurtable(parts, Some(" test:sound/clunk_a , ,test:sound/clunk_b , "));
    v.damage(&w, VehicleId(1), 100., OwnerId(10)).unwrap();
    let drained = v.drain_intents();
    let got = clunks(&drained);
    assert_eq!(got.len(), 1, "one blow, one clunk");
    assert!(
        ["test:sound/clunk_a", "test:sound/clunk_b"].contains(&got[0]),
        "the pop rode {got:?}, not a list member"
    );
}

#[test]
fn no_ladder_or_no_sound_means_no_clunk() {
    // A ladder but no part-pop sound: the parts pop off silently.
    let parts = Some(BTreeMap::from([("antena".to_string(), 0.75)]));
    let (mut v, w) = hurtable(parts, None);
    v.damage(&w, VehicleId(1), 100., OwnerId(10)).unwrap();
    assert!(clunks(&v.drain_intents()).is_empty());
    // A sound but no ladder: nothing pops off, nothing clunks.
    let (mut v, w) = hurtable(None, Some("test:sound/part-clunk"));
    v.damage(&w, VehicleId(1), 100., OwnerId(10)).unwrap();
    assert!(clunks(&v.drain_intents()).is_empty());
}

/// A test car split into a nose and a tail section, hurt the way the
/// playtest hurts it — thrown nose-first into a wall: a 200 hull, the
/// impact-damage opt-in on (threshold 20, scale 8), and a `damage_parts`
/// ladder only when `ladder` brings one.
fn sectioned(
    ladder: Option<BTreeMap<String, f32>>,
    clunk: Option<&str>,
) -> (VehiclesWorld, PhysicsWorld) {
    let f = Fixture::synthetic();
    let mut pack = f.pack.clone();
    let d = pack
        .definitions
        .iter_mut()
        .find(|d| d.id == testing::CAR)
        .unwrap();
    d.max_damage = 200.;
    d.invulnerable_ticks = 0;
    d.impact_threshold = 20.;
    d.impact_damage_scale = 8.;
    d.damage_parts = ladder;
    d.damage_sections = Some(vec![
        schema::DamageSection {
            z: [-100., 0.],
            parts: [("nose".to_string(), 0.7)].into_iter().collect(),
        },
        schema::DamageSection {
            z: [0., 100.],
            parts: [("tail".to_string(), 0.7)].into_iter().collect(),
        },
    ]);
    match clunk {
        Some(sound) => {
            d.authored.insert("partpopsound".into(), sound.into());
        }
        None => {
            d.authored.remove("partpopsound");
        }
    }
    let mut v = VehiclesWorld::new(pack).unwrap();
    let mut w = common::floor(500.);
    // A wall across the way, 20 ahead: the kart flies nose-first into it.
    w.insert(
        RigidBodyBuilder::fixed().translation(Vec3::new(0., 5., -20.)),
        ColliderBuilder::cuboid(40., 5., 0.5),
    );
    v.spawn(
        &mut w,
        Spawn {
            scale: 1.,
            id: VehicleId(1),
            owner: OwnerId(10),
            definition: testing::CAR.into(),
            transform: Transform {
                position: [0., 3., 0.],
                ..Default::default()
            },
            spawn_id: None,
            respawn_ticks: None,
        },
    )
    .unwrap();
    w.detect_collisions(&(), &());
    (v, w)
}

fn step(v: &mut VehiclesWorld, w: &mut PhysicsWorld, n: usize) -> Vec<Intent> {
    let mut intents = vec![];
    for _ in 0..n {
        v.pre_step(w, &[]).unwrap();
        w.step();
        v.post_step(w).unwrap();
        intents.extend(v.drain_intents());
    }
    intents
}

#[test]
fn an_impact_landing_in_a_sections_window_fills_that_pool_and_clunks() {
    let (mut v, mut w) = sectioned(None, Some("test:sound/part-clunk"));
    // Settling onto the floor lands gently: the opt-in stays quiet.
    step(&mut v, &mut w, 180);
    let s = &v.snapshot(&w).vehicles[0];
    assert_eq!(s.sections, vec![1., 1.], "undamaged before the throw");
    // Thrown at the wall: the blow lands on the nose, so the front
    // window's pool fills and its threshold falls through — one clunk —
    // while the tail section rides on whole. The hull itself takes the
    // same blow through the usual path.
    v.set_velocity(&mut w, VehicleId(1), [0., 8., -30.])
        .unwrap();
    let intents = step(&mut v, &mut w, 180);
    let s = &v.snapshot(&w).vehicles[0];
    assert!(
        s.sections[0] < 0.9,
        "the struck section took the blow: {:?}",
        s.sections
    );
    assert_eq!(s.sections[1], 1., "the far section stayed whole");
    assert!(s.damage > 0., "the hull took the blow too");
    // One part clunk rides the blow, among the datablock's own sounds.
    assert_eq!(
        clunks(&intents)
            .iter()
            .filter(|s| **s == "test:sound/part-clunk")
            .count(),
        1
    );
}

#[test]
fn a_damage_parts_ladder_silences_the_sections_clunk() {
    // With a hull ladder present the blow clunks through the hull's own
    // crossings; the section clunk stays quiet so one blow never
    // double-clunks. Here the hull never falls through its ladder's
    // threshold, so the whole encounter is silent — while the struck
    // section still fills.
    let ladder = Some(BTreeMap::from([("nose".to_string(), 0.05)]));
    let (mut v, mut w) = sectioned(ladder, Some("test:sound/part-clunk"));
    step(&mut v, &mut w, 180);
    v.set_velocity(&mut w, VehicleId(1), [0., 8., -30.])
        .unwrap();
    let intents = step(&mut v, &mut w, 180);
    let s = &v.snapshot(&w).vehicles[0];
    assert!(s.sections[0] < 1., "the section still fills");
    assert!(
        !clunks(&intents).contains(&"test:sound/part-clunk"),
        "the ladder silenced the section clunk: {:?}",
        clunks(&intents)
    );
}
