//! Headless round-transition check for SpeedKart (`gamemode_speedkart`),
//! played through the authoritative session on the pack's own content.
//!
//! The mode loads Descent itself when its mini-game is created; a racer is
//! held out of spawn until the track is in, then stands still on the garage
//! lane and dies there when the floor arms at gate open (V21's `_garageKill`
//! sequence). With no racers left the round ends, the engine reset lands,
//! and round two begins with fresh lives on the same lane. This test then
//! parks one of the mode's karts on their own bay's pad (where pressing the
//! button would put it), boards it, holds full throttle through the wait -
//! and asserts the kart stays powered off and immovable until the lights go
//! green again.
//!
//! The regression guarded: a stale countdown stamp (`chain_at`) let round
//! two start racing at once after the reset, so fresh karts were drivable
//! in their bays before the lights turned green. `speedkart.rhai` re-stamps
//! the stamp whenever an engine reset lands; without that, the thirty-six
//! second fallback (or a stale map-side relay) would power every bay on at
//! the start of round two instead of twenty-one seconds into it.

use bri_package::packages::PackageSet;
use bri_package_runtime::Catalog;
use bri_sim::{
    definitions::Definitions,
    player::MoveInput,
    session::{Command, Session},
    simulation::Simulation,
};
use bri_world::World;
use glam::Vec3;
use std::path::PathBuf;

/// The game mode this test runs (the pack's own).
const MODE: &str = "gamemode_speedkart-rules:mode/speedkart";
/// One of the mode's karts, by its content id.
const KART: &str = "speedkart-karts:vehicle/speedkartbuggyvehicle";

fn content_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("content")
}

/// The brick definitions a dedicated host builds for this content root: the
/// stock catalog and geometry plus every enabled Add-On's own brick catalog
/// (`crates/net/src/content_identity.rs` does the same walk). Descent is
/// built from ModTer bricks and bot holes, none of them in the base game.
fn definitions() -> Definitions {
    let root = content_root();
    let set = PackageSet::load_root(&root).unwrap_or_else(|e| panic!("content packages: {e:#}"));
    let extras: Vec<(String, PathBuf)> = set
        .packages
        .iter()
        .filter(|p| p.role.is_none())
        .filter_map(|p| {
            let dir = bri_package::packages::package_dir(&root, p)
                .ok()?
                .join("assets");
            if dir.join("brick-catalog/stock-catalog.json").is_file() {
                Some((format!("{}/assets", p.dir), dir.join("brick-catalog")))
            } else {
                None
            }
        })
        .collect();
    Definitions::load_with(
        &bri_package::testing::pack_dir(&root, "brick_catalog"),
        &bri_package::testing::pack_dir(&root, "geometry"),
        &extras,
    )
    .expect("Run the documented importer first")
}

/// v20's vehicles merged with the mode's karts, as a host merges them.
fn vehicle_pack() -> bri_vehicles::Pack {
    let root = content_root();
    let base = bri_vehicles::Pack::load(
        bri_package::testing::pack_dir(&root, "vehicles").join("vehicles.json"),
    )
    .unwrap_or_else(|e| panic!("v20 vehicles: {e:#}"));
    let karts =
        bri_vehicles::Pack::load(root.join("speedkart-pack/speedkart-karts/assets/vehicles.json"))
            .unwrap_or_else(|e| panic!("speedkart karts: {e:#}"));
    let (pack, problems) = base.merge(vec![("speedkart-karts".into(), karts)]);
    assert!(problems.is_empty(), "{problems:?}");
    pack
}

/// A server running the SpeedKart mode on its own content: every enabled
/// package loaded as a dedicated host loads them, narrowed to what the mode
/// runs (its Add-Ons and their dependencies), with the base event catalog
/// and the world-save root so the rules can load Descent from `content/`.
fn session() -> Session {
    let root = content_root();
    let set = PackageSet::load_root(&root).unwrap_or_else(|e| panic!("content packages: {e:#}"));
    let (catalog, problems) = Catalog::load_skipping(&root, &set, true);
    // The mode must have survived the skip pass; without it nothing below
    // would run and the failure would read as a missing seam.
    let narrowed = catalog
        .for_mode(MODE)
        .unwrap_or_else(|e| panic!("mode {MODE}: {e:#?} (skipped: {problems:?})"));

    let mut s = Session::new(
        Simulation::new(
            // Bare Slate, as the mode's map file would give it; Descent
            // replaces the world when its save loads.
            World::new("Descent".into(), "descent".into(), vec![[1.0; 4], [0.0; 4]]),
            definitions(),
            Vec::new(),
        )
        .unwrap_or_else(|e| panic!("simulation: {e:#}")),
    );
    s.set_lan_host(false);
    // Where the rules' `load_world_save` may reach (the host's content).
    s.set_world_save_root(root.clone());
    // The base game's events first; installing the packages re-merges this
    // with their own brick inputs and outputs.
    s.set_event_catalog(
        bri_events::Catalog::load(
            bri_package::testing::pack_dir(&root, "events").join("catalog.json"),
        )
        .expect("Run the documented importer first"),
        Vec::new(),
    )
    .unwrap();
    s.set_vehicle_pack(vehicle_pack(), Vec::new()).unwrap();
    // Creates the mode's server mini-game and registers its rules.
    let spawn_points = s
        .install_packages(std::sync::Arc::new(narrowed), None)
        .unwrap_or_else(|e| panic!("packages: {e:#}"));
    assert!(
        spawn_points.is_empty(),
        "the mode supplies no package world"
    );
    s
}

/// The tick the session is on now.
fn tick(s: &Session) -> u64 {
    s.simulation().state().tick
}

/// Feed `owner` one move of `input`, step, and report the new tick. A move
/// refused (a dead body has none to take it) still refreshes nothing the
/// test needs; the step is what matters.
fn feed(s: &mut Session, owner: u64, input: MoveInput) -> u64 {
    let seq = 1_000_000 + tick(s);
    let _ = s.movement(owner, seq, input);
    s.step()
        .unwrap_or_else(|e| panic!("step at {}: {e:#}", tick(s)));
    tick(s)
}

/// Standing still: the default look, no keys.
fn idle(s: &mut Session, owner: u64) -> u64 {
    feed(s, owner, MoveInput::default())
}

/// Where `vehicle` is drawn now; panics naming the tick if it is gone.
fn pose_of(s: &Session, vehicle: u64, context: &str) -> Vec3 {
    let position = s
        .vehicle_poses()
        .into_iter()
        .find(|p| p.id == vehicle)
        .map(|p| p.position)
        .unwrap_or_else(|| panic!("{context}: the kart is gone at tick {}", tick(s)));
    Vec3::from(position)
}

/// The engine state of `vehicle` (`setVehiclePowered`), or none if it is
/// already destroyed.
fn powered_off(s: &Session, vehicle: u64) -> Option<bool> {
    s.vehicle_infos()
        .into_iter()
        .find(|v| v.id == vehicle)
        .map(|v| v.powered_off)
}

/// The yaw of `vehicle`'s accumulated steering (`mSteering`), or none if it
/// is gone.
fn steer_yaw(s: &Session, vehicle: u64) -> Option<f32> {
    s.vehicle_poses()
        .into_iter()
        .find(|p| p.id == vehicle)
        .map(|p| p.mouse_steering[0])
}

#[test]
fn round_two_karts_stay_powered_off_until_the_lights_go_green() {
    let mut s = session();
    // Above the garage lane: where Descent's own spawn bricks stand. The
    // mode holds them out of spawn until the track is in, so this only
    // matters if a respawn ever lands before the load (it does not).
    let p = s
        .join("Racer".into(), Vec3::new(160.0, 295.0, -102.75), false)
        .unwrap();

    // --- Round one: held while Descent loads, then released onto the lane.
    let mut released = None;
    for _ in 0..5000 {
        idle(&mut s, p);
        if s.is_alive(p) {
            released = Some(tick(&s));
            break;
        }
    }
    let l = released.unwrap_or_else(|| {
        panic!(
            "the racer was never released after the track load (5000 ticks; in minigame {}, alive {})",
            s.vitals()[&p].minigame.is_some(),
            s.is_alive(p)
        )
    });
    // The mode's game is what holds them: without it nothing below runs.
    assert!(
        s.vitals()[&p].minigame.is_some(),
        "not in the mode's mini-game"
    );

    // --- Standing still on the lane: the floor arms at gate open and takes
    //     whoever is still out of a kart (V21's garage kill). The round ends
    //     with no racers left, and the engine reset starts round two.
    let mut died = None;
    for _ in 0..6000 {
        idle(&mut s, p);
        if !s.is_alive(p) {
            died = Some(tick(&s));
            break;
        }
    }
    let d = died.unwrap_or_else(|| panic!("the racer never died on the garage lane (6000 ticks after release at {l}; now tick {})", tick(&s)));

    // --- Round two: fresh lives on the same lane. If this never comes back,
    //     the engine reset did not land or the rules stopped ticking - both
    //     are findings in themselves.
    let mut r2 = None;
    for _ in 0..4000 {
        idle(&mut s, p);
        if s.is_alive(p) {
            r2 = Some(tick(&s));
            break;
        }
    }
    let r2 = r2.unwrap_or_else(|| {
        panic!(
            "no round two: the racer never came back after dying at {d} (4000 ticks; now tick {})",
            tick(&s)
        )
    });

    // --- Park a kart on their own bay's pad - exactly where pressing the
    //     pad's button would put it - and board it. Descent's bays are five
    //     wide around pads on a 2.5 + 5k grid, open down +Z into the room,
    //     and the spawn row stands at their mouths; facing -X there is along
    //     the bay wall, so turn toward the pad and walk out of the bay.
    //     The kart faces +Z: through the starting gate (which opens for five
    //     seconds at GO) onto the track beyond. It leaves the pad within a
    //     couple of seconds of green - well inside the seven seconds before
    //     the garage kill reaches it (that reach is five units).
    let state = s
        .motion_states()
        .into_iter()
        .find(|(st, _)| st.owner == p)
        .unwrap()
        .0;
    let feet = Vec3::from(state.feet);
    let pad_x = 2.5 + 5.0 * ((feet.x - 2.5) / 5.0).round();
    assert!(
        (pad_x - feet.x).abs() <= 2.5,
        "not standing in a bay: {feet:?}"
    );
    let pad = Vec3::new(pad_x, 293.1, -97.5);
    let kart = s
        .spawn_vehicle_at(0, KART, pad, std::f32::consts::PI, Vec3::ZERO)
        .unwrap_or_else(|e| panic!("kart at {pad:?}: {e:#}"));

    // A few ticks for the hull to settle on the pad before boarding.
    for _ in 0..24 {
        idle(&mut s, p);
    }

    // Walk out of the bay toward it; touching a free seat seats them (the
    // driver seat is the only one).
    let board_yaw = (pad.x - feet.x).atan2(-(pad.z - feet.z));
    for i in 0..600 {
        feed(
            &mut s,
            p,
            MoveInput {
                forward: 1.0,
                jump: i % 3 == 0,
                yaw: board_yaw,
                ..Default::default()
            },
        );
        if s.mounted(p).is_some() {
            break;
        }
    }
    let (vehicle, seat) = s.mounted(p).unwrap_or_else(|| {
        panic!(
            "never boarded the kart at tick {} (feet {feet:?}, pad {pad:?})",
            tick(&s)
        )
    });
    assert_eq!(vehicle, kart);
    assert_eq!(seat, 0, "the driver seat");

    // Coast to a rest so the wait's displacement is measured from stillness.
    for _ in 0..30 {
        idle(&mut s, p);
    }

    // --- The wait: full throttle held, and with strafe steering on a turn
    //     key held too. A powered-off kart takes no throttle from its driver
    //     (only its brake still works), so through this whole window the kart
    //     must not move - and must stay reported off. This is the user's exact
    //     complaint: round two karts driving in their bays before the lights
    //     went green. But v21's `setVehiclePowered` cut wheel torque only:
    //     the wheels must still turn under a held key while it sits there,
    //     exactly as they do with strafe steering off (where the mouse turns
    //     them). The window ends well short of the countdown's end (about
    //     twenty-one seconds after the reset).
    s.command(
        p,
        7_000_000 + tick(&s),
        Command::SteeringPrefs {
            strafe: true,
            auto_return: false,
        },
    )
    .unwrap_or_else(|e| panic!("steering prefs: {e:#}"));
    let start = pose_of(&s, kart, "at the wait");
    let mut steered = 0.0_f32;
    for i in 0..960 {
        // Right for the first half, left for the second: net roll and net
        // steer cancel, so nothing carries the parked kart along.
        let right = if i < 480 { 1.0 } else { -1.0 };
        feed(
            &mut s,
            p,
            MoveInput {
                forward: 1.0,
                right,
                yaw: std::f32::consts::PI,
                ..Default::default()
            },
        );
        if i % 60 == 59 {
            steered = steered.max(steer_yaw(&s, kart).unwrap_or(0.).abs());
        }
        if i % 120 == 119 {
            let now = tick(&s);
            assert!(
                powered_off(&s, kart) == Some(true),
                "the kart powered on at round two's start (tick {now}, {} ticks after the reset): \
                 the countdown did not re-arm for this round",
                now.saturating_sub(r2)
            );
        }
    }
    let waited = pose_of(&s, kart, "after holding throttle");
    assert!(
        start.distance(waited) < 0.5,
        "the kart moved {start:?} -> {waited:?} while waiting in round two: \
         a powered-off kart must not take throttle"
    );
    assert!(
        steered > 0.01,
        "the wheels never turned under a held key while powered off (max steer \
         {steered}): v21's setVehiclePowered cut wheel torque only, so strafe \
         steering must still turn them in the bay"
    );

    // --- The lights come back green on their own (the track's relay chain
    //     re-ran at the reset), and they power every bay on. Hold the
    //     throttle through it; the moment the engine turns on is the start
    //     of round two's race, no later than the thirty-six second fallback.
    let mut powered_on = None;
    while tick(&s) < r2 + 4200 {
        feed(
            &mut s,
            p,
            MoveInput {
                forward: 1.0,
                yaw: std::f32::consts::PI,
                ..Default::default()
            },
        );
        match powered_off(&s, kart) {
            Some(false) => {
                powered_on = Some(tick(&s));
                break;
            }
            None => panic!(
                "the kart was destroyed while still waiting at tick {} (now {} ticks after the reset)",
                tick(&s),
                tick(&s).saturating_sub(r2)
            ),
            Some(true) => {}
        }
    }
    let g = powered_on.unwrap_or_else(|| {
        panic!(
            "round two never went green: the kart was still powered off at tick {} ({} ticks after \
         the reset at {r2}); neither the track's chain nor the fallback started it",
            tick(&s),
            tick(&s).saturating_sub(r2)
        )
    });

    // --- And once on, it actually drives: full throttle through the opening
    //     gate and onto the track beyond (four seconds is past the pad's
    //     kill reach and still short of the floor's end).
    let at_green = pose_of(&s, kart, "at green");
    for _ in 0..240 {
        feed(
            &mut s,
            p,
            MoveInput {
                forward: 1.0,
                yaw: std::f32::consts::PI,
                ..Default::default()
            },
        );
    }
    let drove = pose_of(&s, kart, "after driving");
    assert!(
        at_green.distance(drove) > 5.0,
        "the kart powered on but did not drive: {at_green:?} -> {drove:?}"
    );

    // The whole round two waited out its countdown instead of starting at
    // once: green came twenty seconds or more after the reset.
    assert!(
        g.saturating_sub(r2) >= 1800,
        "green came only {} ticks after the reset (round {r2}): an early start",
        g.saturating_sub(r2)
    );
}
