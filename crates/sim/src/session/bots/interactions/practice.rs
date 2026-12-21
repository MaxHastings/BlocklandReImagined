//! A driver's judgement of the road ahead: its own chassis, from exactly
//! where it is now, tried forward on a private copy of the scenery with the
//! same physics and pedals as the race. It takes the fastest pace that is
//! still on its wheels and on the road a few seconds later. Nothing here
//! touches the live world, and nothing is recorded per track.
use super::*;
use bri_vehicles::{Occupant, OccupantId, OwnerId as Rider, Spawn, Transform, VehiclesWorld};
use rapier3d::prelude::PhysicsWorld;
use std::collections::BTreeMap;

/// What is tried, boldest first: the pace as a share of the chassis's top
/// speed, and how many chassis widths off the middle of the road it runs.
const TRIES: [(f32, f32); 13] = [
    (1.0, 0.),
    (1.0, 1.),
    (1.0, -1.),
    (0.8, 0.),
    (0.8, 1.),
    (0.8, -1.),
    (0.62, 0.),
    (0.62, 1.),
    (0.62, -1.),
    (0.46, 0.),
    (0.46, 1.),
    (0.46, -1.),
    (0.32, 0.),
];
/// How much nearer the next point a look must end, to count as getting on.
const GAIN: f32 = 8.;
/// Simulated ticks spent looking ahead each server tick, shared by all.
const BUDGET: usize = 96;
/// How far ahead one look goes, and how much longer a jump is followed
/// to see it land.
const HORIZON: usize = 300;
const LANDING: usize = 300;
/// How stale a look may be before it is taken again.
const REFRESH: u64 = 18;
/// A route point counts as passed this near (in all three axes).
const REACHED: f32 = 5.5;
const KART: VehicleId = VehicleId(1);
const RIDER: Rider = Rider(1);
const SEAT: OccupantId = OccupantId(1);

/// The pace and line a look found.
#[derive(Clone, Copy, Debug)]
pub(super) struct Plan {
    pub pace: f32,
    /// Sideways shift of the aim, positive to the right of travel.
    pub offset: f32,
}

/// The kart as it stands, and the road it sees.
#[derive(Clone)]
struct Now {
    definition: String,
    scale: f32,
    motion: bri_vehicles::Motion,
    gear: crate::route::Gear,
    yaw: f32,
    road: Vec<Vec3>,
}

struct Scene {
    world: PhysicsWorld,
    vehicles: VehiclesWorld,
    definition: String,
    scale: f32,
}

struct Look {
    bot: OwnerId,
    now: Now,
    pace: usize,
    ticks: usize,
    slow: usize,
    passed: usize,
    gear: crate::route::Gear,
    yaw: f32,
    started: bool,
    /// (points passed, ticks lasted, pace) of the best that failed.
    best: (usize, usize, usize),
}

#[derive(Default)]
struct Driver {
    now: Option<Now>,
    plan: Option<Plan>,
    looked: u64,
}

#[derive(Default)]
pub(in crate::session::bots) struct Practice {
    drivers: BTreeMap<OwnerId, Driver>,
    look: Option<Look>,
    scene: Option<Scene>,
    /// The size of the build the scene copies.
    bricks: usize,
    tick: u64,
}

impl Session {
    /// The pace this driver last judged it can carry, noting where it is
    /// and what it sees for the next look.
    pub(super) fn bot_foresee(
        &mut self,
        bot: OwnerId,
        v: &VehicleSnapshot,
        gear: crate::route::Gear,
        road: &[Vec3],
    ) -> Option<Plan> {
        let yaw = self.peers[&bot].input.yaw;
        let driver = self.bots.practice.drivers.entry(bot).or_default();
        driver.now = Some(Now {
            definition: v.definition.clone(),
            scale: v.scale,
            motion: motion(v),
            gear,
            yaw,
            road: road.to_vec(),
        });
        driver.plan
    }

    /// Spend this tick's share of looking ahead.
    pub(super) fn bot_practise(&mut self) {
        let tick = self.simulation.state().tick;
        if self.bots.practice.tick == tick {
            return;
        }
        let bricks = self.simulation.state().bricks.len();
        let mut practice = std::mem::take(&mut self.bots.practice);
        practice.tick = tick;
        if practice.bricks != bricks {
            practice.bricks = bricks;
            practice.scene = None;
            practice.look = None;
        }
        practice
            .drivers
            .retain(|bot, _| self.mounted(*bot).is_some());
        let mut budget = BUDGET;
        while budget > 0 {
            if practice.look.is_none() {
                // Whoever has waited longest.
                let Some((&bot, driver)) = practice
                    .drivers
                    .iter_mut()
                    .filter(|(_, d)| d.now.is_some() && tick >= d.looked + REFRESH)
                    .min_by_key(|(_, d)| d.looked)
                else {
                    break;
                };
                let now = driver.now.take().unwrap();
                driver.looked = tick;
                practice.look = Some(Look {
                    bot,
                    gear: now.gear,
                    yaw: now.yaw,
                    now,
                    pace: 0,
                    ticks: 0,
                    slow: 0,
                    passed: 0,
                    started: false,
                    best: (0, 0, TRIES.len() - 1),
                });
            }
            let mut look = practice.look.take().unwrap();
            match self.look_ahead(&mut look, &mut practice.scene, &mut budget) {
                Some(found) => {
                    if let Some(driver) = practice.drivers.get_mut(&look.bot) {
                        driver.plan = found;
                    }
                }
                None => practice.look = Some(look),
            }
        }
        self.bots.practice = practice;
    }

    /// `Some` once the look is over, holding the pace to drive.
    fn look_ahead(
        &self,
        look: &mut Look,
        scene: &mut Option<Scene>,
        budget: &mut usize,
    ) -> Option<Option<Plan>> {
        let vehicles = self.vehicles.world.as_ref()?;
        let Some(d) = vehicles.definition(&look.now.definition) else {
            return Some(None);
        };
        let scale = look.now.scale;
        let Some(handling) = crate::reach::Handling::of(vehicles, d, scale) else {
            return Some(None);
        };
        if scene
            .as_ref()
            .is_none_or(|s| s.definition != look.now.definition || s.scale != scale)
        {
            *scene = self.practice_scene(&look.now);
        }
        let Some(here) = scene.as_mut() else {
            return Some(None);
        };
        let rig = pilot::Rig {
            length: (d.bounds_max[2] - d.bounds_min[2]) * scale,
            max_steering: d.max_steering,
            handling,
        };
        let drive = drive_rule(d, scale, &rig.handling);
        let road = &look.now.road;
        if road.len() < 2 {
            return Some(None);
        }
        let floor = road
            .iter()
            .take(3)
            .map(|p| p.y)
            .fold(f32::INFINITY, f32::min)
            - 8.;
        let width = (d.bounds_max[0] - d.bounds_min[0]) * scale;
        let plan = |index: usize| Plan {
            pace: rig.handling.top * TRIES[index].0,
            offset: width * TRIES[index].1,
        };
        while *budget > 0 {
            let Plan { pace, offset } = plan(look.pace);
            if !look.started {
                if here
                    .vehicles
                    .restore_motion(&mut here.world, KART, &look.now.motion)
                    .is_err()
                {
                    return Some(None);
                }
                look.started = true;
                look.gear = look.now.gear;
                look.yaw = look.now.yaw;
                look.ticks = 0;
                look.slow = 0;
                look.passed = 0;
            }
            *budget -= 1;
            look.ticks += 1;
            let Some(v) = here.vehicles.vehicle_snapshot(&here.world, KART) else {
                return Some(None);
            };
            let pose = pilot::Pose6::of(&v);
            while look.passed + 2 < road.len() && pose.at.distance(road[look.passed + 1]) < REACHED
            {
                look.passed += 1;
            }
            let speed = flat(pose.velocity).length();
            look.slow = if speed < 1. { look.slow + 1 } else { 0 };
            let failed = v.destroyed
                || pose.at.y < floor
                || look.slow > 150
                || look.slow > 60 && !crate::route::upright(v.transform.rotation)
                || self.simulation.liquid_at(pose.at.to_array(), 0.5).is_some();
            let over = look.ticks >= HORIZON && (pose.grounded || look.ticks >= HORIZON + LANDING);
            let next = road[look.passed + 1];
            let gained = look.passed > 0
                || flat(next - Vec3::from(look.now.motion.transform.position)).length()
                    - flat(next - pose.at).length()
                    > GAIN;
            if !failed && over && pose.grounded && gained {
                return Some(Some(plan(look.pace)));
            }
            if !failed && !over {
                let line = pilot::Line {
                    points: &road[look.passed..],
                    stops: false,
                    pace: [Some(pace), Some(pace)],
                    offset,
                };
                let allowed = pilot::speed_limit(&rig, &line, pose.at, 1.);
                let pedals = pilot::pedals(&rig, &pose, &line, &mut look.gear, &drive, allowed);
                if step(here, &mut look.yaw, &pedals).is_ok() {
                    continue;
                }
            }
            if (look.passed, look.ticks) > (look.best.0, look.best.1) {
                look.best = (look.passed, look.ticks, look.pace);
            }
            look.started = false;
            look.pace += 1;
            if v.destroyed {
                // Wrecks stay wrecked: start the next from a sound kart.
                *scene = self.practice_scene(&look.now);
                if scene.is_none() {
                    return Some(None);
                }
                return None;
            }
            if look.pace == TRIES.len() {
                return Some(Some(plan(look.best.2)));
            }
        }
        None
    }

    /// The kart on its own in a copy of the fixed scenery.
    fn practice_scene(&self, now: &Now) -> Option<Scene> {
        let live = self.vehicles.world.as_ref()?;
        let d = live.definition(&now.definition)?;
        let mut world = bri_physics::new_world();
        for (_, c) in self.simulation.physics.colliders.iter() {
            let fixed = c
                .parent()
                .is_none_or(|body| self.simulation.physics.bodies[body].is_fixed());
            if fixed && !c.is_sensor() {
                let mut copy = c.clone();
                if c.parent().is_some() {
                    copy.set_position(*c.position());
                }
                world.insert_collider(copy, None);
            }
        }
        bri_physics::detect_collisions(&mut world);
        let mut vehicles = live.practice(&now.definition)?;
        vehicles
            .spawn(
                &mut world,
                Spawn {
                    id: KART,
                    owner: RIDER,
                    definition: now.definition.clone(),
                    transform: now.motion.transform.clone(),
                    spawn_id: None,
                    respawn_ticks: None,
                    scale: now.scale,
                },
            )
            .ok()?;
        bri_physics::detect_collisions(&mut world);
        let seat = d.seats.iter().position(|s| s.controls)?;
        let sit = vehicles.seat_position(&world, KART, seat)?;
        vehicles
            .mount(
                &world,
                KART,
                seat,
                Occupant {
                    id: SEAT,
                    owner: RIDER,
                    body: [1.25, 2.65],
                },
                sit,
            )
            .ok()?;
        Some(Scene {
            world,
            vehicles,
            definition: now.definition.clone(),
            scale: now.scale,
        })
    }
}

fn motion(v: &VehicleSnapshot) -> bri_vehicles::Motion {
    bri_vehicles::Motion {
        passage_frame: Default::default(),
        transform: v.transform.clone(),
        velocity: v.velocity,
        angular_velocity: v.angular_velocity,
        mouse_steering: v.mouse_steering,
        steering: v.steering,
        steering_quiet: v.steering_quiet,
        wheel_suspension: v.wheel_suspension.clone(),
        wheel_rotation: v.wheel_rotation.clone(),
        wheel_contact: v.wheel_contact.clone(),
        wheel_tire: v.wheel_tire.clone(),
        actor: None,
    }
}

/// One tick of the practice kart, through the same controls a player's
/// move makes.
fn step(scene: &mut Scene, yaw: &mut f32, pedals: &pilot::Pedals) -> Result<()> {
    let input = MoveInput {
        forward: pedals.forward,
        jump: pedals.brake,
        yaw: wrap(*yaw + pedals.turn),
        head_yaw: pedals.steer,
        ..Default::default()
    };
    let controls =
        crate::session::vehicles::driver_controls(&input, (*yaw, 0.), false, (true, true), false);
    *yaw = input.yaw;
    scene.vehicles.set_controls(RIDER, SEAT, controls)?;
    scene.vehicles.pre_step(&mut scene.world, &[])?;
    scene.world.step();
    scene.vehicles.post_step(&mut scene.world)?;
    scene.vehicles.drain_intents();
    Ok(())
}

/// The reversing rule's terms for a chassis (`route::gear`).
pub(super) fn drive_rule(
    d: &bri_vehicles::Definition,
    scale: f32,
    handling: &crate::reach::Handling,
) -> crate::route::Driving {
    let arrive = (d.bounds_max[0] - d.bounds_min[0]) * scale * 0.5;
    crate::route::Driving {
        radius: handling.tightest,
        manoeuvre: handling.manoeuvre_speed(arrive),
        reach: arrive,
        cruise: (handling.top, d.reverse_speed * crate::route::CRUISE),
        behind: REVERSE_DEGREES.to_radians(),
        reverse_limit: f32::INFINITY,
    }
}
