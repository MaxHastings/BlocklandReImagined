//! Everything about a move that knows it is made by wheels on a road: what
//! a move is made of, the pedals it presses, and what counts as getting
//! there or failing. The search and its memory (`planner`) know none of it.
use super::*;
use bri_vehicles::{
    Controls, Definition, Motion, Occupant, OccupantId, OwnerId as Rider, Pack, Spawn, Transform,
    VehiclesWorld,
};
use rapier3d::prelude::PhysicsWorld;

const KART: VehicleId = VehicleId(1);
const RIDER: Rider = Rider(1);
const SEAT: OccupantId = OccupantId(1);
/// A route point counts as reached this near (in all three axes).
const REACHED: f32 = 4.5;
/// Where a road ends is a finish, to be driven through the middle of.
const ARRIVED: f32 = 2.5;
/// Braking a move plans on when it slows for its end.
const BRAKING: f32 = 18.;
/// Below the road by this much, the chassis has fallen off it.
const FALLEN: f32 = 4.;

/// A small deterministic stream of numbers for trying things.
#[derive(Clone, Copy)]
pub(super) struct Dice(pub u64);
impl Dice {
    pub fn roll(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn within(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.roll()
    }
}

/// How one stretch of road is driven.
#[derive(Clone, Copy, Debug)]
pub(in crate::session::bots) struct Move {
    /// Ground to back up first, for a run at it.
    runup: f32,
    /// Chassis widths off the line at the start, middle and end.
    offset: [f32; 3],
    /// Share of top speed wanted at the same places.
    pace: [f32; 3],
    /// Share of top speed to be down to on arriving.
    exit: f32,
}

fn along(k: [f32; 3], share: f32) -> f32 {
    if share < 0.5 {
        k[0] + (k[1] - k[0]) * share * 2.
    } else {
        k[1] + (k[2] - k[1]) * (share - 0.5) * 2.
    }
}

impl Move {
    /// Flat out down the middle.
    pub const PLAIN: Self = Self {
        runup: 0.,
        offset: [0.; 3],
        pace: [1.; 3],
        exit: 1.,
    };

    /// Something to try: anything at all, or a small change to `near`.
    pub fn guess(dice: &mut Dice, near: Option<Self>) -> Self {
        if let Some(mut m) = near {
            for k in &mut m.offset {
                *k = (*k + dice.within(-0.6, 0.6)).clamp(-2.5, 2.5);
            }
            for k in &mut m.pace {
                *k = (*k + dice.within(-0.2, 0.2)).clamp(0.2, 1.);
            }
            if m.runup > 0. {
                m.runup = (m.runup + dice.within(-12., 12.)).clamp(0., 90.);
            }
            m.exit = (m.exit + dice.within(-0.2, 0.2)).clamp(0.2, 1.);
            return m;
        }
        let base = dice.within(-1.5, 1.5);
        let pace = if dice.roll() < 0.5 {
            1.
        } else {
            dice.within(0.25, 1.)
        };
        Self {
            runup: if dice.roll() < 0.15 {
                dice.within(10., 80.)
            } else {
                0.
            },
            offset: [base * dice.roll(), base, dice.within(-1., 1.)],
            pace: if dice.roll() < 0.5 {
                [pace; 3]
            } else {
                [pace, dice.within(0.25, 1.), dice.within(0.25, 1.)]
            },
            exit: if dice.roll() < 0.5 {
                1.
            } else {
                dice.within(0.2, 0.9)
            },
        }
    }
}

/// A move under way: which stretch, and how far its run-up has got.
#[derive(Clone, Copy, Debug)]
pub(in crate::session::bots) struct Attempt {
    pub step: Move,
    backing: bool,
    back_until: f32,
    ticks: u32,
    /// How long it should take, as rehearsed.
    expected: u32,
    still: u32,
    /// What others on the road ask of it: a sideways shift of the aim and a
    /// speed not to exceed. Nothing in a rehearsal.
    pub shift: f32,
    pub cap: f32,
}

impl Attempt {
    pub fn new(step: Move, at: Vec3, to: Vec3) -> Self {
        Self {
            step,
            backing: step.runup > 0.,
            back_until: flat(at - to).length() + step.runup,
            ticks: 0,
            expected: u32::MAX,
            still: 0,
            shift: 0.,
            cap: f32::INFINITY,
        }
    }

    pub fn expecting(mut self, ticks: u32) -> Self {
        self.expected = ticks;
        self
    }

    /// Well past when it should have arrived: it has not gone as rehearsed.
    pub fn overdue(&self) -> bool {
        self.ticks > self.expected.saturating_add(self.expected / 3 + 90)
    }

    /// This tick's pedals and steering: `road[0]` to `road[1]` is the
    /// stretch, what follows is where it leads.
    pub fn press(&mut self, v: &VehicleSnapshot, road: &[Vec3], chassis: &Chassis) -> Controls {
        self.ticks += 1;
        let pose = pilot::Pose6::of(v);
        let (at, from, to) = (pose.at, road[0], road[1]);
        let speed = flat(pose.velocity).length();
        let signed = flat(pose.velocity).dot(pose.forward());
        // Backed far enough, or into something.
        self.still = if speed < 0.5 { self.still + 1 } else { 0 };
        if self.backing
            && (flat(at - to).length() >= self.back_until || self.ticks > 600 || self.still > 60)
        {
            self.backing = false;
        }
        let span = flat(to - from);
        let share = (flat(at - from).dot(span) / span.length_squared().max(0.01)).clamp(0., 1.);
        let mut left = (speed * 0.4).clamp(5., 18.);
        let mut target = flat(from.lerp(to, share));
        let mut k = 1;
        loop {
            let run = (flat(road[k]) - target).length();
            if run >= left || k + 1 == road.len() {
                target += (flat(road[k]) - target).normalize_or_zero() * left;
                break;
            }
            left -= run;
            target = flat(road[k]);
            k += 1;
        }
        let way = (target - flat(at)).normalize_or_zero();
        target +=
            way.cross(Vec3::Y) * (along(self.step.offset, share) * chassis.width + self.shift);
        // Driven past the point without making it: turn back for it.
        let past = flat(at - to).dot(span) > 0. && flat(at - to).length() > 6.;
        if past {
            target = flat(to);
        }
        let wanted = if self.backing {
            -0.5 * chassis.top
        } else if past {
            0.3 * chassis.top
        } else {
            let arriving = ((self.step.exit * chassis.top).powi(2)
                + 2. * BRAKING * flat(to - at).length())
            .sqrt();
            (along(self.step.pace, share) * chassis.top)
                .min(arriving)
                .min(self.cap)
        };
        let error = wrap(yaw_to(target - flat(at)) - pose.heading);
        let response = if signed < -0.5 || signed <= 0.5 && wanted < 0. {
            -1.
        } else {
            1.
        };
        let steer = (response * (error * 1.8 - pose.yaw_rate * 0.25))
            .clamp(-chassis.max_steering, chassis.max_steering);
        let towards = signed * wanted.signum();
        let brake = pose.grounded && (towards < -0.5 || towards > wanted.abs() + 1.5);
        Controls {
            throttle: if brake || towards >= wanted.abs() {
                0.
            } else {
                wanted.signum()
            },
            brake,
            look_delta: [(steer - pose.steering).clamp(-0.05, 0.05), 0.],
            strafe_steering_off: true,
            auto_return_off: true,
            ..Default::default()
        }
    }
}

/// What a move needs to know of the chassis making it.
#[derive(Clone, Copy)]
pub(in crate::session::bots) struct Chassis {
    pub width: f32,
    pub top: f32,
    pub max_steering: f32,
    pub scale: f32,
}

/// A chassis as it stands somewhere.
#[derive(Clone)]
pub(in crate::session::bots) struct State {
    pub motion: Motion,
}

impl State {
    pub fn of(v: &VehicleSnapshot) -> Self {
        Self {
            motion: Motion {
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
            },
        }
    }

    pub fn speed(&self) -> f32 {
        Vec3::from(self.motion.velocity).length()
    }

    /// A slightly different arrival, so a move is not tuned to one.
    pub fn roughened(&self, dice: &mut Dice) -> Self {
        let mut m = self.motion.clone();
        let q = glam::Quat::from_array(m.transform.rotation);
        let turn = glam::Quat::from_rotation_y(dice.within(-0.05, 0.05));
        let side = q * Vec3::X * dice.within(-0.7, 0.7);
        let p = Vec3::from(m.transform.position) + Vec3::new(side.x, 0., side.z);
        m.transform = Transform {
            position: p.to_array(),
            rotation: (turn * q).to_array(),
        };
        m.velocity = (turn * Vec3::from(m.velocity) * dice.within(0.93, 1.02)).to_array();
        Self { motion: m }
    }
}

/// One private copy of the scenery with one chassis to try moves in.
pub(super) struct Rig {
    world: PhysicsWorld,
    vehicles: VehiclesWorld,
}

impl Rig {
    pub fn new(colliders: &[Collider], definition: &Definition, scale: f32) -> Option<Self> {
        let mut world = bri_physics::new_world();
        for c in colliders {
            world.insert_collider(c.clone(), None);
        }
        bri_physics::detect_collisions(&mut world);
        let mut vehicles = VehiclesWorld::new(Pack {
            schema_version: bri_vehicles::schema::SCHEMA_VERSION,
            definitions: vec![definition.clone()],
            assets: vec![],
            evidence: vec![],
            unresolved: vec![],
            animation_aliases: Default::default(),
        })
        .ok()?;
        // Out of the way until a state is restored into it.
        vehicles
            .spawn(
                &mut world,
                Spawn {
                    id: KART,
                    owner: RIDER,
                    definition: definition.id.clone(),
                    transform: Transform {
                        position: [0., 4000., 0.],
                        ..Default::default()
                    },
                    spawn_id: None,
                    respawn_ticks: None,
                    scale,
                },
            )
            .ok()?;
        bri_physics::detect_collisions(&mut world);
        let seat = definition.seats.iter().position(|s| s.controls)?;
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
        Some(Self { world, vehicles })
    }

    /// The chassis standing at `at`, facing along `way`, rolling at `speed`.
    pub fn standing(
        &mut self,
        definition: &Definition,
        scale: f32,
        at: Vec3,
        way: Vec3,
        speed: f32,
    ) -> Option<State> {
        let support = definition
            .wheels
            .iter()
            .map(|w| (w.position[1] - w.radius - w.rest_length) * scale)
            .fold(definition.bounds_min[1] * scale, f32::min);
        let above = at + Vec3::Y * 3.;
        let floor = self
            .world
            .query_pipeline_with_filter(QueryFilter::only_fixed())
            .cast_ray(&Ray::new(above, Vec3::NEG_Y), 16., true)
            .map_or(at.y, |(_, t)| above.y - t);
        let v = self.vehicles.vehicle_snapshot(&self.world, KART)?;
        let q = glam::Quat::from_rotation_y(-yaw_to(flat(way)));
        let mut state = State::of(&v);
        let m = &mut state.motion;
        m.transform = Transform {
            position: [at.x, floor - support + 0.15, at.z],
            rotation: q.to_array(),
        };
        m.velocity = (q * Vec3::NEG_Z * speed).to_array();
        m.angular_velocity = [0.; 3];
        m.mouse_steering = [0.; 2];
        m.steering = 0.;
        for (tire, w) in m.wheel_tire.iter_mut().zip(&definition.wheels) {
            *tire = Default::default();
            tire.spin = speed / (w.radius * scale).max(0.05);
        }
        Some(state)
    }

    /// Make `step` from `state`: the state on reaching `road[1]` and the
    /// ticks it took, or `None` if it fell, stuck or wrecked.
    pub fn run(
        &mut self,
        state: &State,
        step: Move,
        road: &[Vec3],
        chassis: &Chassis,
        waters: &[bri_content::water::Water],
        ending: bool,
    ) -> Option<(State, u32)> {
        self.vehicles
            .restore_motion(&mut self.world, KART, &state.motion)
            .ok()?;
        let (from, to) = (road[0], road[1]);
        let start = Vec3::from(state.motion.transform.position);
        let mut attempt = Attempt::new(step, start, to);
        let floor = from.y.min(to.y) - FALLEN;
        let limit = ((from.distance(to) + step.runup * 2.) / 8. * 120.) as u32 + 480;
        let mut slow = 0;
        for tick in 0..limit {
            let v = self.vehicles.vehicle_snapshot(&self.world, KART)?;
            let at = Vec3::from(v.transform.position);
            let seat = self
                .vehicles
                .seat_position(&self.world, KART, 0)
                .map_or(at, Vec3::from);
            if seat.distance(to) < if ending { ARRIVED } else { REACHED } {
                return Some((State::of(&v), tick));
            }
            let speed = flat(Vec3::from(v.velocity)).length();
            slow = if speed < 1. && !attempt.backing && tick > 150 {
                slow + 1
            } else {
                0
            };
            if v.destroyed
                || at.y < floor
                || slow > 120
                || slow > 40 && !crate::route::upright(v.transform.rotation)
                || waters.iter().any(|w| w.coverage(at.to_array(), 0.5) > 0.)
            {
                // A wreck stays wrecked: the rig is spent.
                return None;
            }
            let controls = attempt.press(&v, road, chassis);
            self.vehicles.set_controls(RIDER, SEAT, controls).ok()?;
            self.vehicles.pre_step(&mut self.world, &[]).ok()?;
            self.world.step();
            self.vehicles.post_step(&mut self.world).ok()?;
            self.vehicles.drain_intents();
        }
        None
    }

    /// Whether the last run left the chassis unusable.
    pub fn wrecked(&self) -> bool {
        self.vehicles
            .vehicle_snapshot(&self.world, KART)
            .is_none_or(|v| v.destroyed)
    }
}
