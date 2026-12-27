//! V21's `setVehiclePowered` only cuts wheel torque, so a vehicle with its
//! engine off must not accelerate or reverse — but its brake and all
//! steering (strafe keys or mouse) stay live. The engine used to zero the
//! driver's strafe input along with the throttle, which froze the wheels
//! under a held turn key whenever strafe steering was on. This plays the
//! whole chain headlessly on the made-up test car: a script Add-On toggles
//! the power through the same `set_vehicle_power` operation V21's gamemodes
//! call, the driver's steering prefs go in as their client sends them, and
//! the session steps the mounted driver against the car. No game content.
use bri_package::packages::{PackageEntry, PackageSet, Side};
use bri_package_runtime::Catalog;
use bri_sim::{
    player::MoveInput,
    session::{Command, PackageArg, PackageCommand, Session, VehiclePose},
    simulation::Simulation,
};
use bri_world::{Brick, ContentRef, VehicleSpawn, World};
use glam::Vec3;
use rapier3d::prelude::*;
use serde_json::json;
use std::{
    path::PathBuf,
    sync::Arc,
    sync::atomic::{AtomicUsize, Ordering},
};

mod common;
use common::{Fixture, Vehicle};

/// A temp root for the made-up package, removed when the test ends.
struct Root(PathBuf);
impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The power-toggle Add-On: one command that flips a vehicle's engine
/// through the physics operation, exactly as a V21 minigame would. `hook`
/// appends an `on_tick` rule (tick interval 1) for tests that need a
/// caller-less invocation; with a hook the package also declares an `armed`
/// gate and a `fired` counter in its state, plus the `arm` command that
/// opens the gate, so a test can prove the hook ran before its refusal
/// matters.
fn power_catalog(hook: Option<&str>) -> Arc<Catalog> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let root = Root(std::env::temp_dir().join(format!(
        "bri-vehicle-power-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    let dir = root.0.join("power_probe");
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = json!({
        "schema_version": 1, "id": "power_probe", "version": "1.0.0", "api": 1,
        "name": "power_probe", "license": "CC0-1.0",
        "capabilities": ["physics"],
        "provides": [
            { "kind": "behaviour", "id": "power_probe:behaviour/main", "file": "behaviour.json" },
            { "kind": "script", "id": "power_probe:script/main", "file": "main.rhai" }
        ]
    });
    std::fs::write(dir.join("package.json"), manifest.to_string()).unwrap();
    let mut behaviour = json!({
        "schema_version": 1,
        "script": "main.rhai",
        "commands": [{ "name": "power", "args": ["int", "bool"] }]
    });
    if hook.is_some() {
        behaviour["tick_interval"] = json!(1);
        behaviour["state"] = json!({
            "global": { "armed": { "default": false }, "fired": { "default": 0 } }
        });
        behaviour["commands"] = json!([
            { "name": "power", "args": ["int", "bool"] },
            { "name": "arm", "args": [] }
        ]);
    }
    std::fs::write(dir.join("behaviour.json"), behaviour.to_string()).unwrap();
    let mut script =
        String::from("fn cmd_power(p, vehicle, on) { set_vehicle_power(vehicle, on); }\n");
    if let Some(hook) = hook {
        script.push_str(hook);
    }
    std::fs::write(dir.join("main.rhai"), script).unwrap();
    let set = PackageSet {
        schema_version: 1,
        packages: vec![PackageEntry {
            id: "power_probe".into(),
            version: "1.0.0".into(),
            side: Side::Server,
            dir: "power_probe".into(),
            role: None,
        }],
    };
    Arc::new(Catalog::load(&root.0, &set, true).unwrap_or_else(|e| panic!("{e:#?}")))
}

fn ground() -> ColliderBuilder {
    ColliderBuilder::cuboid(200.0, 0.5, 200.0).translation(Vector::new(0.0, -0.5, 0.0))
}

/// A session with the made-up car on its spawn brick 12 ahead of the
/// driver-to-be, and the power-toggle Add-On installed.
fn session(f: &Fixture) -> anyhow::Result<(Session, u64)> {
    let car = f.vehicle(Vehicle::Car);
    let mut world = World::new(
        "VehiclePower".into(),
        "test".into(),
        vec![[1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0]],
    );
    let mut brick = Brick::new(
        ContentRef::Resolved(f.vehicle_spawn_brick().into()),
        [0.0, 0.1, -12.0],
        0,
    );
    brick.vehicle = Some(Box::new(VehicleSpawn {
        vehicle: ContentRef::Resolved(car.into()),
        recolor: true,
        team: None,
    }));
    world.bricks.insert(1, brick);
    world.next_brick_id = 2;
    let mut s = Session::new(Simulation::new(world, f.bricks(), vec![ground()])?);
    s.set_weapon_pack(f.weapons.clone())?;
    s.set_vehicle_pack(f.vehicles(), Vec::new())?;
    s.set_spawn_points(vec![Vec3::new(0.0, 0.05, 0.0)])?;
    s.install_packages(power_catalog(None), None)?;
    let owner = s.join("Driver".into(), Vec3::new(0.0, 0.05, 0.0), true)?;
    Ok((s, owner))
}

/// The pose of `vehicle`, or a panic naming the ones there are.
fn pose_of(s: &Session, vehicle: u64) -> VehiclePose {
    s.vehicle_poses()
        .into_iter()
        .find(|p| p.id == vehicle)
        .unwrap_or_else(|| panic!("no pose for vehicle {vehicle}"))
}

/// Feed the driver's move for `ticks`, stepping the session each tick.
fn feed(s: &mut Session, owner: u64, input: MoveInput, ticks: usize) {
    for _ in 0..ticks {
        s.movement(owner, common::move_sequence(s), input).unwrap();
        s.step().unwrap();
    }
}

/// Run the Add-On's power command: the script flips the vehicle's engine
/// through the physics operation, as a V21 minigame does.
fn power(s: &mut Session, owner: u64, sequence: &mut u64, car: u64, on: bool) {
    *sequence += 1;
    s.command(
        owner,
        *sequence,
        Command::Package(PackageCommand {
            package: "power_probe".into(),
            command: "power".into(),
            args: vec![PackageArg::Int(car as i64), PackageArg::Bool(on)],
        }),
    )
    .unwrap_or_else(|e| panic!("power {on}: {e:#}"));
}

#[test]
fn a_powered_off_vehicle_takes_no_throttle_but_still_steers_and_drives_again_when_powered_on() {
    let f = Fixture::synthetic();
    let (mut s, owner) = session(&f).unwrap();
    let mut sequence = 0;
    // Let the car settle on its brick, then hop onto it the way the driving
    // regression does: walk forward, tapping jump.
    feed(&mut s, owner, MoveInput::default(), 120);
    let infos = s.vehicle_infos();
    assert_eq!(infos.len(), 1, "the spawn brick produced its car");
    let car = infos[0].id;
    for i in 0..60 {
        feed(
            &mut s,
            owner,
            MoveInput {
                forward: 1.0,
                jump: i % 3 == 0,
                ..Default::default()
            },
            10,
        );
        if s.mounted(owner).is_some() {
            break;
        }
    }
    let (mounted, seat) = s.mounted(owner).expect("walked to the car and mounted");
    assert_eq!((mounted, seat), (car, 0));
    let start = Vec3::from(pose_of(&s, car).position);

    // The driver turns strafe steering on, as their client sends it, and the
    // Add-On switches the engine off through the physics operation.
    sequence += 1;
    s.command(
        owner,
        sequence,
        Command::SteeringPrefs {
            strafe: true,
            auto_return: true,
        },
    )
    .unwrap_or_else(|e| panic!("steering prefs: {e:#}"));
    power(&mut s, owner, &mut sequence, car, false);
    assert!(
        s.vehicle_infos()[0].powered_off,
        "the script's set_vehicle_power did not switch the engine off"
    );

    // Full throttle while powered off: the car must not move.
    feed(
        &mut s,
        owner,
        MoveInput {
            forward: 1.0,
            ..Default::default()
        },
        240,
    );
    let after_throttle = Vec3::from(pose_of(&s, car).position);
    assert!(
        start.distance(after_throttle) < 0.5,
        "the car moved {start:?} -> {after_throttle:?} on throttle while powered off"
    );

    // A held turn key must still steer it while it sits there: right for the
    // first half, left for the second, so net roll and net steer cancel and
    // nothing carries the car along. The accumulated steering is the wheels
    // turning — v21's setVehiclePowered cut wheel torque only, so strafe
    // steering must still turn them with the engine off.
    let mut steered = 0.0_f32;
    for i in 0..960 {
        let right = if i < 480 { 1.0 } else { -1.0 };
        feed(
            &mut s,
            owner,
            MoveInput {
                forward: 1.0,
                right,
                ..Default::default()
            },
            1,
        );
        steered = steered.max(pose_of(&s, car).mouse_steering[0].abs());
    }
    let after_steering = Vec3::from(pose_of(&s, car).position);
    assert!(
        start.distance(after_steering) < 1.0,
        "the car moved {start:?} -> {after_steering:?} while strafe-steering it in place"
    );
    assert!(
        steered > 0.01,
        "the wheels never turned under a held key while powered off (max steer \
         {steered}): v21's setVehiclePowered cut wheel torque only, so strafe \
         steering must still turn them"
    );

    // The engine comes back on: the same throttle now drives. Auto-return
    // steering centers the wheels on the way out (no turn key held, throttle
    // on), so the run ends up straight enough to measure.
    power(&mut s, owner, &mut sequence, car, true);
    assert!(
        !s.vehicle_infos()[0].powered_off,
        "the script's set_vehicle_power did not switch the engine back on"
    );
    feed(
        &mut s,
        owner,
        MoveInput {
            forward: 1.0,
            ..Default::default()
        },
        240,
    );
    let pose = pose_of(&s, car);
    let after_power_on = Vec3::from(pose.position);
    let speed = Vec3::from(pose.velocity).length();
    assert!(
        speed > 5.0,
        "the car was still at {speed} m/s four seconds after its engine was \
         powered back on and the throttle held"
    );
    assert!(
        after_steering.distance(after_power_on) > 5.0,
        "the car did not drive after its engine was powered back on: \
         {after_steering:?} -> {after_power_on:?}"
    );
}

/// The control operations carry the ownership the removal and movement rules
/// do: a stranger may not freeze or flip a vehicle that belongs to someone
/// else, while its rider and an administrator may.
#[test]
fn vehicle_control_respects_ownership() {
    let f = Fixture::synthetic();
    let car = f.vehicle(Vehicle::Car);
    let mut world = World::new(
        "VehicleControl".into(),
        "test".into(),
        vec![[1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0]],
    );
    // A spawn brick owned by a player who is not in this session: the car
    // belongs to them, not to the map.
    let mut brick = Brick::new(
        ContentRef::Resolved(f.vehicle_spawn_brick().into()),
        [0.0, 0.1, -12.0],
        5,
    );
    brick.vehicle = Some(Box::new(VehicleSpawn {
        vehicle: ContentRef::Resolved(car.into()),
        recolor: true,
        team: None,
    }));
    world.bricks.insert(1, brick);
    world.next_brick_id = 2;
    let mut s = Session::new(Simulation::new(world, f.bricks(), vec![ground()]).unwrap());
    s.set_weapon_pack(f.weapons.clone()).unwrap();
    s.set_vehicle_pack(f.vehicles(), Vec::new()).unwrap();
    s.set_spawn_points(vec![Vec3::new(0.0, 0.05, 0.0)]).unwrap();
    s.install_packages(power_catalog(None), None).unwrap();
    let stranger = s
        .join("Stranger".into(), Vec3::new(0.0, 0.05, 0.0), false)
        .unwrap();
    let admin = s
        .join("Admin".into(), Vec3::new(0.0, 0.05, 0.0), true)
        .unwrap();
    feed(&mut s, stranger, MoveInput::default(), 120);
    let car = s.vehicle_infos()[0].id;
    let mut sequence = 0;

    // A stranger's command is refused: the car keeps its engine.
    power(&mut s, stranger, &mut sequence, car, false);
    assert!(
        !s.vehicle_infos()[0].powered_off,
        "a stranger must not control a vehicle that is not theirs"
    );
    // An administrator's command lands.
    power(&mut s, admin, &mut sequence, car, false);
    assert!(
        s.vehicle_infos()[0].powered_off,
        "an administrator controls any vehicle"
    );

    // The stranger walks to the car and rides it: a rider may control the
    // vehicle they ride, engine off or not.
    for i in 0..60 {
        feed(
            &mut s,
            stranger,
            MoveInput {
                forward: 1.0,
                jump: i % 3 == 0,
                ..Default::default()
            },
            10,
        );
        if s.mounted(stranger).is_some() {
            break;
        }
    }
    assert!(
        s.mounted(stranger).is_some(),
        "the stranger reached the car"
    );
    power(&mut s, stranger, &mut sequence, car, true);
    assert!(
        !s.vehicle_infos()[0].powered_off,
        "a rider controls the vehicle they ride"
    );
}

/// A tick hook carries no caller, so the ownership gate refuses it on a
/// vehicle the package did not spawn, build or ride: the hook's freeze of a
/// stranger's car never lands. The `fired` counter proves the hook itself
/// ran, so the refusal is the gate's and not an idle script.
#[test]
fn a_tick_hook_cannot_freeze_a_strangers_vehicle() {
    let f = Fixture::synthetic();
    let car = f.vehicle(Vehicle::Car);
    let mut world = World::new(
        "VehicleHook".into(),
        "test".into(),
        vec![[1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0]],
    );
    // The same absent-owner spawn brick: the car belongs to player 5, who is
    // not in this session.
    let mut brick = Brick::new(
        ContentRef::Resolved(f.vehicle_spawn_brick().into()),
        [0.0, 0.1, -12.0],
        5,
    );
    brick.vehicle = Some(Box::new(VehicleSpawn {
        vehicle: ContentRef::Resolved(car.into()),
        recolor: true,
        team: None,
    }));
    world.bricks.insert(1, brick);
    world.next_brick_id = 2;
    let mut s = Session::new(Simulation::new(world, f.bricks(), vec![ground()]).unwrap());
    s.set_weapon_pack(f.weapons.clone()).unwrap();
    s.set_vehicle_pack(f.vehicles(), Vec::new()).unwrap();
    s.set_spawn_points(vec![Vec3::new(0.0, 0.05, 0.0)]).unwrap();
    s.install_packages(
        power_catalog(Some(
            "fn cmd_arm(p) { set(\"armed\", true); }\n\
             fn on_tick() {\n\
                 set(\"fired\", get(\"fired\") + 1);\n\
                 if (get(\"armed\")) { set_vehicle_power(1, false); }\n\
             }\n",
        )),
        None,
    )
    .unwrap();
    let stranger = s
        .join("Stranger".into(), Vec3::new(0.0, 0.05, 0.0), false)
        .unwrap();
    // The car spawns as the stranger settles near its brick.
    feed(&mut s, stranger, MoveInput::default(), 120);
    let car = s.vehicle_infos()[0].id;
    assert_eq!(
        car, 1,
        "the test pins the vehicle id the hook targets, so a missing vehicle \
         cannot pass the test for the wrong reason"
    );
    assert!(
        hook_global(&s, "fired")
            .and_then(|n| n.as_i64())
            .is_some_and(|n| n > 0),
        "the on_tick hook never ran"
    );
    // Open the gate: the hook now attempts the freeze every tick, and the
    // ownership gate refuses a caller-less package on a stranger's car.
    s.command(
        stranger,
        1,
        Command::Package(PackageCommand {
            package: "power_probe".into(),
            command: "arm".into(),
            args: vec![],
        }),
    )
    .unwrap();
    feed(&mut s, stranger, MoveInput::default(), 30);
    assert!(
        !s.vehicle_infos()[0].powered_off,
        "a caller-less hook must not freeze a vehicle that is not the \
         package's to control"
    );
}

/// A package global as its own rules last wrote it.
fn hook_global(s: &Session, key: &str) -> Option<serde_json::Value> {
    s.package_save()?
        .store
        .namespace("power_probe")?
        .global
        .get(key)
        .cloned()
}
