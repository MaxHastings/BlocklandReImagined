//! The road as something to drive: a line of stations with the speed to be
//! doing at each, worked out from the chassis's measured handling, followed
//! with a driver's controls, and confirmed by driving it in a private copy
//! of the world. Where the confirmation fails, the stretch before the place
//! it failed is taken slower, the same way every time.
use super::wheeled::{Chassis, KART, RIDER, Rig, SEAT, State};
use super::*;
use crate::reach::Handling;

/// Distance between stations.
const SPACING: f32 = 3.;
/// Stations to each side that a corner's radius is measured over.
const ARM: usize = 3;
/// Passes that take the steps of a sampled route out of the line.
const SMOOTHING: usize = 8;
/// Off the line by more than this is not following it.
const ASTRAY: f32 = 8.;
/// Below the line by this much, the chassis has fallen off it.
const FALLEN: f32 = 4.;
/// How much of its speed a stretch keeps each time it fails.
const EASE: f32 = 0.75;
/// The stations before a failure that are eased.
const RUN_IN: usize = 8;
/// No stretch is asked to go slower than this.
const SLOWEST: f32 = 8.;
/// Times the same place is eased before the line is left as it stands.
const CORRECTIONS: usize = 8;
/// How far to the side of its line a driver may be and still get through.
const MARGIN: f32 = 0.7;
/// A line holds when it gets through from each of these: a driver a little
/// to one side, or a little faster or slower, than the line asks. One run
/// down the middle would pass a near miss.
const HELD: [Entry; 5] = [
    Entry { side: 0., pace: 1. },
    Entry { side: MARGIN, pace: 1. },
    Entry { side: -MARGIN, pace: 1. },
    Entry { side: 0., pace: 1.05 },
    Entry { side: 0., pace: 0.93 },
];

/// How far from the line a practice run is driven.
#[derive(Clone, Copy)]
struct Entry {
    /// To the right of the line.
    side: f32,
    /// Times the line's speed.
    pace: f32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Station {
    pub at: Vec3,
    pub speed: f32,
}

#[derive(Clone, Debug)]
pub(super) struct Line {
    pub stations: Vec<Station>,
}

impl Line {
    /// The line along `route` for a chassis that handles like `handling`.
    pub fn new(route: &[Vec3], handling: &Handling) -> Self {
        let mut at = evenly(route);
        for _ in 0..SMOOTHING {
            let before = at.clone();
            for i in 1..at.len().saturating_sub(1) {
                at[i] = (before[i - 1] + before[i] * 2. + before[i + 1]) * 0.25;
            }
        }
        let stations = (0..at.len())
            .map(|i| {
                let a = at[i.saturating_sub(ARM)];
                let c = at[(i + ARM).min(at.len() - 1)];
                Station {
                    at: at[i],
                    speed: handling.arc_speed(radius(a, at[i], c)).min(handling.top),
                }
            })
            .collect();
        let mut line = Self { stations };
        line.brake(handling);
        line
    }

    /// Slow each station enough to reach the next one's speed.
    fn brake(&mut self, handling: &Handling) {
        for i in (0..self.stations.len().saturating_sub(1)).rev() {
            let next = self.stations[i + 1];
            let room = flat(next.at - self.stations[i].at).length();
            let fastest = handling.stopping_speed(room + handling.stopping(next.speed));
            self.stations[i].speed = self.stations[i].speed.min(fastest);
        }
    }

    /// The station abreast of `at`, looking on from `from`.
    pub fn abreast(&self, from: usize, at: Vec3) -> usize {
        let end = (from + 8).min(self.stations.len());
        (from..end)
            .min_by(|&a, &b| {
                flat(self.stations[a].at - at)
                    .length_squared()
                    .total_cmp(&flat(self.stations[b].at - at).length_squared())
            })
            .unwrap_or(from)
    }

    /// Where a chassis at `at` is along the line: on from `here`, or
    /// anywhere along it when it has been moved off it.
    pub fn locate(&self, here: usize, at: Vec3) -> usize {
        let here = self.abreast(here.min(self.stations.len() - 1), at);
        if flat(self.stations[here].at - at).length() <= ASTRAY * 2. {
            return here;
        }
        (0..self.stations.len())
            .min_by(|&a, &b| {
                self.stations[a]
                    .at
                    .distance_squared(at)
                    .total_cmp(&self.stations[b].at.distance_squared(at))
            })
            .unwrap_or(here)
    }

    /// The keys and mouse for one tick, abreast of station `here`, from the
    /// ones `held` last tick. The game and practice both drive by these.
    pub fn follow(
        &self,
        v: &VehicleSnapshot,
        here: usize,
        chassis: &Chassis,
        held: &MoveInput,
    ) -> MoveInput {
        self.follow_off(v, here, chassis, held, HELD[0])
    }

    /// To the right of the line at a station, seen from above.
    fn right(&self, station: usize) -> Vec3 {
        let last = self.stations.len() - 1;
        let way = flat(
            self.stations[(station + 1).min(last)].at
                - self.stations[station.saturating_sub(1)].at,
        )
        .normalize_or_zero();
        Vec3::new(-way.z, 0., way.x)
    }

    fn follow_off(
        &self,
        v: &VehicleSnapshot,
        here: usize,
        chassis: &Chassis,
        held: &MoveInput,
        entry: Entry,
    ) -> MoveInput {
        let pose = pilot::Pose6::of(v);
        let speed = flat(pose.velocity).length();
        let signed = flat(pose.velocity).dot(pose.forward());
        let reach = (speed * 0.35).clamp(5., 16.);
        let last = self.stations.len() - 1;
        let aim = (here + (reach / SPACING).ceil() as usize).min(last);
        let goal = self.stations[aim].at + self.right(aim) * entry.side;
        let error = wrap(yaw_to(flat(goal - pose.at)) - pose.heading);
        let response = if signed < -0.5 { -1. } else { 1. };
        let steer = (response * (error * 1.8 - pose.yaw_rate * 0.25))
            .clamp(-chassis.max_steering, chassis.max_steering);
        let wanted = self.stations[(here + 1).min(last)].speed * entry.pace;
        let brake = pose.grounded && (signed < -0.5 || signed > wanted + 1.5);
        MoveInput {
            forward: if brake || signed >= wanted { 0. } else { 1. },
            right: 0.,
            jump: brake,
            yaw: wrap(held.yaw + (steer - pose.steering).clamp(-0.05, 0.05)),
            pitch: (held.pitch + (-v.mouse_steering[1]).clamp(-0.05, 0.05)).clamp(-1.4, 1.4),
            head_yaw: 0.,
            ..*held
        }
    }

    /// Drive the line from `state` as each of [`HELD`], correcting it
    /// wherever one fails, until all get through or one place will not
    /// yield. The station reached by all, and the drives it took.
    pub fn prove(
        &mut self,
        rig: &mut Rig,
        state: &State,
        chassis: &Chassis,
        waters: &[bri_content::water::Water],
        handling: &Handling,
        prefs: (bool, bool),
    ) -> (usize, usize) {
        let last = self.stations.len() - 1;
        let (mut furthest, mut tries_here, mut drives) = (0, 0, 0);
        loop {
            let mut failed = None;
            for entry in HELD {
                let reached = self.drive(rig, state, chassis, waters, entry, prefs).unwrap_or(0);
                drives += 1;
                if reached < last {
                    failed = Some((reached, entry));
                    break;
                }
            }
            let Some((reached, entry)) = failed else {
                return (last, drives);
            };
            if reached > furthest {
                (furthest, tries_here) = (reached, 0);
            }
            tries_here += 1;
            if tries_here > CORRECTIONS {
                return (furthest, drives);
            }
            let from = reached.saturating_sub(RUN_IN);
            // Slower, and, when it was a driver to one side that failed,
            // further from that side.
            for i in from..=reached {
                let away = self.right(i) * -entry.side * 0.5;
                let s = &mut self.stations[i];
                s.at += away;
                s.speed = (s.speed * EASE).max(SLOWEST);
            }
            self.brake(handling);
        }
    }

    /// The station it got to: the last one, or where it left the line, stuck
    /// or wrecked.
    fn drive(
        &self,
        rig: &mut Rig,
        state: &State,
        chassis: &Chassis,
        waters: &[bri_content::water::Water],
        entry: Entry,
        (strafe, auto_return): (bool, bool),
    ) -> Option<usize> {
        rig.vehicles
            .restore_motion(&mut rig.world, KART, &state.motion)
            .ok()?;
        let last = self.stations.len() - 1;
        let length = self.stations.len() as f32 * SPACING;
        let limit = (length / SLOWEST * 120.) as u32 + 480;
        let (mut here, mut slow) = (0, 0);
        let mut held = MoveInput::default();
        for tick in 0..limit {
            let v = rig.vehicles.vehicle_snapshot(&rig.world, KART)?;
            let at = Vec3::from(v.transform.position);
            here = self.abreast(here, at);
            if here >= last {
                break;
            }
            slow = if flat(Vec3::from(v.velocity)).length() < 1. && tick > 150 {
                slow + 1
            } else {
                0
            };
            let station = self.stations[here].at;
            if v.destroyed
                || at.y < station.y - FALLEN
                || flat(at - station).length() > ASTRAY
                || slow > 120
                || waters.iter().any(|w| w.coverage(at.to_array(), 0.5) > 0.)
            {
                break;
            }
            let keys = self.follow_off(&v, here, chassis, &held, entry);
            let controls = crate::session::vehicles::driver_controls(
                &keys,
                (held.yaw, held.pitch),
                false,
                (!strafe, !auto_return),
                false,
            );
            held = keys;
            rig.vehicles.set_controls(RIDER, SEAT, controls).ok()?;
            rig.vehicles.pre_step(&mut rig.world, &[]).ok()?;
            rig.world.step();
            rig.vehicles.post_step(&mut rig.world).ok()?;
            rig.vehicles.drain_intents();
        }
        Some(here)
    }
}

/// The route as points [`SPACING`] apart.
fn evenly(route: &[Vec3]) -> Vec<Vec3> {
    let Some(&first) = route.first() else {
        return Vec::new();
    };
    let mut out = vec![first];
    for &to in &route[1..] {
        loop {
            let from = out[out.len() - 1];
            if from.distance(to) < SPACING {
                break;
            }
            out.push(from + (to - from).normalize() * SPACING);
        }
    }
    if let Some(&end) = route.last()
        && out[out.len() - 1].distance(end) > 0.5
    {
        out.push(end);
    }
    out
}

/// The radius of the circle through three points, seen from above.
fn radius(a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let (u, v, w) = (flat(b - a), flat(c - b), flat(c - a));
    let area = (u.x * v.z - u.z * v.x).abs();
    if area < 1e-3 {
        return f32::INFINITY;
    }
    u.length() * v.length() * w.length() / (2. * area)
}
