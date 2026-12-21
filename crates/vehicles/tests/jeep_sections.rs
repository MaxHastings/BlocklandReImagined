//! The shipped jeep thrown at walls: where the blow lands — its normal
//! projected into the body, not the manifold's recycled contact anchors —
//! decides which section's pool fills, and the pack's thresholds must sit
//! where a crash actually pops parts off. The playtest caught both halves
//! of the regression: stale anchors mapped a yawing kart's blow outside
//! every window, and thresholds so strict that even a max-speed crash
//! darkened the hull without shedding a single part.
//!
//! The SpeedKart pack is an optional Add-On: when it is not installed
//! under content/, the audit skips with a message rather than fail.
#[allow(unused_macros)]
mod common;
use bri_vehicles::*;
use rapier3d::prelude::*;

fn karts_pack() -> Option<Pack> {
    let manifest = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../content/addons/speedkart-pack/speedkart-karts/assets/vehicles.json"
    );
    if !std::path::Path::new(manifest).is_file() {
        eprintln!("skipped: the speedkart pack is not installed at {manifest}");
        return None;
    }
    Some(Pack::load(manifest).expect("the speedkart karts pack loads"))
}

fn step(v: &mut VehiclesWorld, w: &mut PhysicsWorld, n: usize) {
    for _ in 0..n {
        v.pre_step(w, &[]).unwrap();
        w.step();
        v.post_step(w).unwrap();
    }
}

/// A jeep on the floor, a wall nose-first ahead and one tail-first behind.
///
/// `walls_first` inserts the walls before the jeep, the way a loaded
/// brick world meets a spawned kart; the default inserts them after, the
/// way the throw harness builds its test. Rapier numbers colliders by
/// creation, and which one a contact pair calls `collider1` follows that
/// numbering — the strike classification must read the same blow either
/// way round.
fn jeep_world_walls(
    pack: Pack,
    id: VehicleId,
    x: f32,
    walls_first: bool,
) -> (VehiclesWorld, PhysicsWorld) {
    let jeep_id = pack
        .definitions
        .iter()
        .find(|d| d.id.contains("jeep"))
        .expect("the pack ships the jeep")
        .id
        .clone();
    let mut v = VehiclesWorld::new(pack).unwrap();
    let mut w = common::floor(500.);
    if walls_first {
        w.insert(
            RigidBodyBuilder::fixed().translation(Vec3::new(0., 5., -20.)),
            ColliderBuilder::cuboid(40., 5., 0.5),
        );
        w.insert(
            RigidBodyBuilder::fixed().translation(Vec3::new(0., 5., 20.)),
            ColliderBuilder::cuboid(40., 5., 0.5),
        );
    }
    v.spawn(
        &mut w,
        Spawn {
            scale: 1.,
            id,
            owner: OwnerId(10),
            definition: jeep_id,
            transform: Transform {
                position: [x, 3., 0.],
                ..Default::default()
            },
            spawn_id: None,
            respawn_ticks: None,
        },
    )
    .unwrap();
    if !walls_first {
        w.insert(
            RigidBodyBuilder::fixed().translation(Vec3::new(0., 5., -20.)),
            ColliderBuilder::cuboid(40., 5., 0.5),
        );
        w.insert(
            RigidBodyBuilder::fixed().translation(Vec3::new(0., 5., 20.)),
            ColliderBuilder::cuboid(40., 5., 0.5),
        );
    }
    w.detect_collisions(&(), &());
    (v, w)
}

/// One solid nose-first blow into a wall strips the jeep's front: the
/// blow's normal places it in the front window (the hull spans ±2.1 in
/// model z, the window starts at -2.6), and the pack's loosest front
/// threshold falls through on the first hit — the parts the playtest
/// expected to see fly. A second blow strips further; the middle and
/// rear windows stay whole throughout.
#[test]
fn the_shipped_jeep_loses_its_front_to_a_solid_wall_blow() {
    let Some(pack) = karts_pack() else {
        return;
    };
    let jeep = pack
        .definitions
        .iter()
        .find(|d| d.id.contains("jeep"))
        .expect("the pack ships the jeep");
    let front = jeep
        .damage_sections
        .as_ref()
        .and_then(|s| s.first())
        .expect("the jeep authors its front damage section");
    // The loosest (first to fall) front threshold: the blow must strip
    // at least the parts sitting at it.
    let first = front.parts.values().copied().fold(f32::MIN, f32::max);
    let (mut v, mut w) = jeep_world_walls(pack, VehicleId(1), 0., false);
    step(&mut v, &mut w, 180);
    let s = v.vehicle_snapshot(&w, VehicleId(1)).unwrap();
    assert_eq!(s.sections.len(), 3, "the jeep authors three sections");
    assert_eq!(s.sections, vec![1., 1., 1.], "undamaged before the throw");
    // Nose-first at the wall ahead.
    v.set_velocity(&mut w, VehicleId(1), [0., 6., -32.])
        .unwrap();
    step(&mut v, &mut w, 120);
    let s = v.vehicle_snapshot(&w, VehicleId(1)).unwrap();
    assert!(
        s.sections[0] < first,
        "the first solid blow must strip the jeep's front parts (health {:?} vs threshold {first})",
        s.sections
    );
    assert_eq!(s.sections[1], 1., "the middle window stayed whole");
    assert_eq!(s.sections[2], 1., "the rear window stayed whole");
    // A second blow strips further.
    v.set_velocity(&mut w, VehicleId(1), [0., 6., -32.])
        .unwrap();
    step(&mut v, &mut w, 120);
    let s = v.vehicle_snapshot(&w, VehicleId(1)).unwrap();
    assert!(
        s.sections[0] < first - 0.15,
        "the second blow must strip further: {:?}",
        s.sections
    );
    assert_eq!(s.sections[1], 1., "the middle window stayed whole");
    assert_eq!(s.sections[2], 1., "the rear window stayed whole");
}

/// The same projection reads a tail-first blow: thrown backwards into
/// the wall behind, the jeep's rear window fills while its front rides
/// on whole — the sign of the projected normal, not the blow's speed,
/// decides the window.
#[test]
fn the_shipped_jeeps_rear_fills_on_a_tail_first_blow() {
    let Some(pack) = karts_pack() else {
        return;
    };
    let (mut v, mut w) = jeep_world_walls(pack, VehicleId(1), 0., false);
    step(&mut v, &mut w, 180);
    // The jeep faces -Z by default, so its tail is towards the wall
    // behind: thrown backwards, the tail strikes it.
    v.set_velocity(&mut w, VehicleId(1), [0., 6., 32.]).unwrap();
    step(&mut v, &mut w, 120);
    let s = v.vehicle_snapshot(&w, VehicleId(1)).unwrap();
    assert!(
        s.sections[2] < 1.,
        "the tail blow must fill the rear window: {:?}",
        s.sections
    );
    assert_eq!(s.sections[0], 1., "the front window stayed whole");
}

/// A hard tail-first blow takes the taillight bar off: the white bar the
/// rear lamps shine through sits at a threshold a real crash reaches, so
/// the bar flies while the lamps go dark with it instead of glowing on
/// from a bare hull. The front and middle windows stay whole.
#[test]
fn a_hard_tail_blow_takes_the_jeeps_taillight_bar_off() {
    let Some(pack) = karts_pack() else {
        return;
    };
    let jeep = pack
        .definitions
        .iter()
        .find(|d| d.id.contains("jeep"))
        .expect("the pack ships the jeep");
    let bar = jeep
        .damage_sections
        .as_ref()
        .and_then(|s| s.get(2))
        .and_then(|s| {
            s.parts
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("light"))
                .map(|(_, t)| *t)
        })
        .expect("the jeep authors its taillight bar in the rear section");
    let (mut v, mut w) = jeep_world_walls(pack, VehicleId(1), 0., false);
    step(&mut v, &mut w, 180);
    // Tail-first at the wall behind, hard: 44 m/s past the 20 impact
    // threshold times the 3.5 scale is 84 pool — 0.58 health, past the
    // bar's threshold.
    v.set_velocity(&mut w, VehicleId(1), [0., 6., 44.]).unwrap();
    step(&mut v, &mut w, 120);
    let s = v.vehicle_snapshot(&w, VehicleId(1)).unwrap();
    assert!(
        s.sections[2] < bar,
        "a hard tail blow must take the taillight bar (health {:?} vs threshold {bar})",
        s.sections
    );
    assert_eq!(s.sections[0], 1., "the front window stayed whole");
    assert_eq!(s.sections[1], 1., "the middle window stayed whole");
}

/// The playtest's ordering: the brick world is loaded before the jeep
/// spawns, so the walls hold the lower collider numbers and the jeep is
/// `collider2` in its contact pairs — the reverse of the throw harness.
/// A nose-first blow into a wall that was there first must still strip
/// the front and leave the rear whole; the same for a tail-first blow.
#[test]
fn the_jeep_reads_a_blow_the_same_whichever_collider_number_its_wall_holds() {
    let Some(pack) = karts_pack() else {
        return;
    };
    for walls_first in [false, true] {
        // Nose-first into the wall ahead.
        let (mut v, mut w) = jeep_world_walls(pack.clone(), VehicleId(1), 0., walls_first);
        step(&mut v, &mut w, 180);
        v.set_velocity(&mut w, VehicleId(1), [0., 6., -32.])
            .unwrap();
        step(&mut v, &mut w, 120);
        let s = v.vehicle_snapshot(&w, VehicleId(1)).unwrap();
        assert!(
            s.sections[0] < 1.,
            "walls_first={walls_first}: the nose blow must darken the front window: {:?}",
            s.sections
        );
        assert_eq!(
            s.sections[2], 1.,
            "walls_first={walls_first}: a nose blow must not touch the rear window: {:?}",
            s.sections
        );
        // Tail-first into the wall behind, a fresh jeep.
        let (mut v, mut w) = jeep_world_walls(pack.clone(), VehicleId(2), 0., walls_first);
        step(&mut v, &mut w, 180);
        v.set_velocity(&mut w, VehicleId(2), [0., 6., 32.]).unwrap();
        step(&mut v, &mut w, 120);
        let s = v.vehicle_snapshot(&w, VehicleId(2)).unwrap();
        assert!(
            s.sections[2] < 1.,
            "walls_first={walls_first}: the tail blow must darken the rear window: {:?}",
            s.sections
        );
        assert_eq!(
            s.sections[0], 1.,
            "walls_first={walls_first}: a tail blow must not touch the front window: {:?}",
            s.sections
        );
    }
}

/// Damage heals: past a grace without a blow the pools fade back —
/// scattered clips no longer stack into a part coming off long after
/// the hits — and a fresh blow re-stamps the grace from where it lands.
/// The jeep authors no `damage_parts` ladder, so its hull fades freely.
#[test]
fn damage_heals_after_its_grace_and_a_new_blow_re_stamps_it() {
    let Some(pack) = karts_pack() else {
        return;
    };
    let (mut v, mut w) = jeep_world_walls(pack, VehicleId(1), 0., false);
    step(&mut v, &mut w, 180);
    v.damage(&w, VehicleId(1), 60., OwnerId(10)).unwrap();
    let s = v.vehicle_snapshot(&w, VehicleId(1)).unwrap();
    assert!(
        (s.damage - 60.).abs() < 1e-4,
        "the blow lands: {}",
        s.damage
    );
    // Inside the grace the damage sits.
    step(&mut v, &mut w, 200);
    let s = v.vehicle_snapshot(&w, VehicleId(1)).unwrap();
    assert!(
        (s.damage - 60.).abs() < 1e-4,
        "the grace holds the damage: {}",
        s.damage
    );
    // Past it the hull fades: a full 200-pool heals in four seconds,
    // so the 60 ticks past the grace take a quarter of the 60 off.
    step(&mut v, &mut w, 100);
    let s = v.vehicle_snapshot(&w, VehicleId(1)).unwrap();
    assert!(
        (30. ..40.).contains(&s.damage),
        "the hull heals past the grace: {}",
        s.damage
    );
    // A fresh blow re-stamps: the grace runs from there, not from the
    // first blow's tick.
    v.damage(&w, VehicleId(1), 5., OwnerId(10)).unwrap();
    let hurt = v.vehicle_snapshot(&w, VehicleId(1)).unwrap().damage;
    step(&mut v, &mut w, 200);
    let s = v.vehicle_snapshot(&w, VehicleId(1)).unwrap();
    assert!(
        (s.damage - hurt).abs() < 1e-4,
        "a fresh blow re-stamps the grace: {hurt} became {}",
        s.damage
    );
}

/// A section that has lost a part is latched: its pool never fades, so
/// what came off never reattaches — the destruction balance stands.
#[test]
fn a_section_that_lost_its_parts_never_heals_back() {
    let Some(pack) = karts_pack() else {
        return;
    };
    let jeep = pack
        .definitions
        .iter()
        .find(|d| d.id.contains("jeep"))
        .expect("the pack ships the jeep");
    let front = jeep
        .damage_sections
        .as_ref()
        .and_then(|s| s.first())
        .expect("the jeep authors its front damage section");
    let first = front.parts.values().copied().fold(f32::MIN, f32::max);
    let (mut v, mut w) = jeep_world_walls(pack, VehicleId(1), 0., false);
    step(&mut v, &mut w, 180);
    // The solid nose blow strips the front (the test above proves it).
    v.set_velocity(&mut w, VehicleId(1), [0., 6., -32.])
        .unwrap();
    step(&mut v, &mut w, 120);
    let struck = v.vehicle_snapshot(&w, VehicleId(1)).unwrap();
    assert!(
        struck.sections[0] < first,
        "the blow must pop the front's loosest parts: {:?}",
        struck.sections
    );
    // Long past any grace: the latched section sits where it is, and
    // the untouched windows stay whole.
    step(&mut v, &mut w, 600);
    let healed = v.vehicle_snapshot(&w, VehicleId(1)).unwrap();
    assert!(
        healed.sections[0] <= struck.sections[0] + 1e-6,
        "a popped section must never heal back: {:?} rose to {:?}",
        struck.sections,
        healed.sections
    );
    assert_eq!(healed.sections[1], 1., "the middle window stays whole");
    assert_eq!(healed.sections[2], 1., "the rear window stays whole");
}

/// A graze that pops nothing heals back to whole: a middling tail blow
/// lands in the rear window — whose loosest threshold (0.66) sits far
/// below what the blow fills — so its pool darkens without shedding a
/// part, and past the grace the section fades home. The front window
/// stays whole throughout: the blow's normal places it, alone.
#[test]
fn a_grazed_section_heals_back_to_whole() {
    let Some(pack) = karts_pack() else {
        return;
    };
    let jeep = pack
        .definitions
        .iter()
        .find(|d| d.id.contains("jeep"))
        .expect("the pack ships the jeep");
    let rear = jeep
        .damage_sections
        .as_ref()
        .and_then(|s| s.last())
        .expect("the jeep authors its rear damage section");
    let last = rear.parts.values().copied().fold(f32::MIN, f32::max);
    let (mut v, mut w) = jeep_world_walls(pack, VehicleId(1), 0., false);
    step(&mut v, &mut w, 180);
    // A middling tail blow: past the impact threshold, but the rear's
    // loosest threshold sits so low that nothing pops.
    v.set_velocity(&mut w, VehicleId(1), [0., 6., 24.]).unwrap();
    step(&mut v, &mut w, 120);
    let grazed = v.vehicle_snapshot(&w, VehicleId(1)).unwrap();
    assert!(
        grazed.sections[2] < 1.,
        "the graze must darken the rear window: {:?}",
        grazed.sections
    );
    assert!(
        grazed.sections[2] >= last,
        "a graze must pop nothing (health {:?} vs loosest {last})",
        grazed.sections
    );
    assert_eq!(grazed.sections[0], 1., "the front window stays whole");
    // Past grace and a full fade the section reads whole again.
    step(&mut v, &mut w, 400);
    let healed = v.vehicle_snapshot(&w, VehicleId(1)).unwrap();
    assert_eq!(
        healed.sections,
        vec![1., 1., 1.],
        "the graze must heal home: {:?}",
        healed.sections
    );
}

/// Every lamp lens names a part damage can actually take off: a lens
/// wired to a name no ladder lists could never go dark with its lamp —
/// the loader only warns about it, so the pack is pinned here.
#[test]
fn every_lamp_lens_names_a_damageable_part() {
    let Some(pack) = karts_pack() else {
        return;
    };
    for d in &pack.definitions {
        for lamp in &d.lights {
            for part in &lamp.lens_parts {
                let listed = d
                    .damage_parts
                    .as_ref()
                    .is_some_and(|p| p.keys().any(|k| k.eq_ignore_ascii_case(part)))
                    || d.damage_sections.as_ref().is_some_and(|s| {
                        s.iter()
                            .any(|sec| sec.parts.keys().any(|k| k.eq_ignore_ascii_case(part)))
                    });
                assert!(
                    listed,
                    "{}: the lamp at {} names lens part {part}, which no damage ladder lists",
                    d.id, lamp.node
                );
            }
        }
    }
}
