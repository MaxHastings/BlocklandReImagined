//! How a bot drives a line: where to steer and how hard to press, as a
//! pure function of the chassis it sits in. The live driver and the
//! rehearsal (`practice`) both call it, so what was practised is what is
//! driven. It only ever produces a driver's pedals and mouse turn.
use super::*;
use crate::reach::Handling;

/// How near a route point a line is kept: a corner is cut by no more.
const CORNER_SLACK: f32 = 3.5;
/// Seconds ahead the steering aims.
const AIM_SECONDS: f32 = 0.4;

/// What a driver knows about its own chassis.
pub(super) struct Rig {
    pub handling: std::sync::Arc<Handling>,
    pub length: f32,
    pub max_steering: f32,
}

/// The road ahead: `points[0]` is where this leg set out from and
/// `points[1]` what it drives to; any further points are what follows.
pub(super) struct Line<'a> {
    pub points: &'a [Vec3],
    /// The road ends at its last point: stop there.
    pub stops: bool,
    /// The pace each of the first two legs was practised at.
    pub pace: [Option<f32>; 2],
    /// Steer straight at `points[1]` itself, as a walking path is driven.
    pub direct: bool,
    /// Sideways shift of the aim, positive to the right of travel.
    pub offset: f32,
}

/// Where the chassis is now.
pub(super) struct Pose6 {
    pub at: Vec3,
    pub velocity: Vec3,
    pub heading: f32,
    pub yaw_rate: f32,
    pub steering: f32,
    pub grounded: bool,
}

impl Pose6 {
    pub fn of(v: &VehicleSnapshot) -> Self {
        Self {
            at: Vec3::from(v.transform.position),
            velocity: Vec3::from(v.velocity),
            heading: super::super::vehicles::heading(v.transform.rotation),
            yaw_rate: -v.angular_velocity[1],
            steering: v.mouse_steering[0],
            grounded: v.wheel_contact.iter().any(|c| *c),
        }
    }

    pub fn forward(&self) -> Vec3 {
        Vec3::new(self.heading.sin(), 0., -self.heading.cos())
    }
}

/// The point to steer at: `reach` along the line from where the chassis is
/// abreast of it.
fn aim(line: &Line, at: Vec3, reach: f32) -> Vec3 {
    let p = line.points;
    let mut leg = 0;
    let a = flat(p[0]);
    let b = flat(p[1]);
    let span = b - a;
    let share = if span.length_squared() > 0.01 {
        ((flat(at) - a).dot(span) / span.length_squared()).clamp(0., 1.)
    } else {
        1.
    };
    // Run past the point still uncollected: go back for it.
    if share >= 1. && flat(at - p[1]).length() > CORNER_SLACK {
        return p[1];
    }
    let mut from = a + span * share;
    let mut left = reach;
    // Not past the next point until near enough that rounding it still
    // passes within reach of it.
    let turn = p.get(2).map_or(0., |next| {
        let (u, v) = (b - a, flat(*next) - b);
        u.normalize_or_zero()
            .dot(v.normalize_or_zero())
            .clamp(-1., 1.)
            .acos()
    });
    let cut = CORNER_SLACK / (turn * 0.5).sin().max(1e-3);
    let near = flat(p[1] - at).length() < reach.min(cut).max(CORNER_SLACK);
    while leg + 1 < p.len() {
        let to = flat(p[leg + 1]);
        let run = (to - from).length();
        if run >= left {
            return from + (to - from).normalize_or_zero() * left;
        }
        if leg == 0 && !near {
            return p[1];
        }
        left -= run;
        from = to;
        leg += 1;
    }
    let last = flat(p[p.len() - 1]);
    if line.stops || p.len() < 2 {
        return last;
    }
    last + (last - flat(p[p.len() - 2])).normalize_or_zero() * left
}

/// The fastest a corner at `b` can be taken while passing within
/// [`CORNER_SLACK`] of it.
fn corner_speed(h: &Handling, a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let into = flat(b - a);
    let out = flat(c - b);
    let (Some(u), Some(v)) = (into.try_normalize(), out.try_normalize()) else {
        return f32::INFINITY;
    };
    let turn = u.dot(v).clamp(-1., 1.).acos();
    if turn < 0.12 {
        return f32::INFINITY;
    }
    let half = (turn * 0.5).cos();
    let wide = CORNER_SLACK * half / (1. - half).max(1e-3);
    let room = 0.6 * into.length().min(out.length()) / (turn * 0.5).tan().max(1e-3);
    h.arc_speed(wide.min(room.max(h.tightest)))
}

/// The speed to be doing here: the practised pace of this leg, and slow
/// enough to brake for every corner and slower leg ahead. `verve` scales
/// what it dares at a corner.
pub(super) fn speed_limit(rig: &Rig, line: &Line, at: Vec3, verve: f32) -> f32 {
    let h = &rig.handling;
    let p = line.points;
    let mut limit = line.pace[0].unwrap_or(f32::INFINITY);
    let mut distance = flat(p[1] - at).length();
    for i in 1..p.len() {
        let slack = (distance - rig.length).max(0.);
        let brake_to = |speed: f32| h.stopping_speed(slack + h.stopping(speed));
        if i == 1
            && let Some(next) = line.pace[1]
        {
            limit = limit.min(brake_to(next));
        }
        if i + 1 < p.len() {
            // A practised leg has already proven its corner.
            if line.pace[0].is_none() || i > 1 {
                let corner = corner_speed(h, p[i - 1], p[i], p[i + 1]) * verve;
                if corner.is_finite() {
                    limit = limit.min(brake_to(corner));
                }
            }
            distance += flat(p[i + 1] - p[i]).length();
        } else if line.stops {
            limit = limit.min(h.stopping_speed(distance).max(2.));
        }
        if distance > h.stopping(h.top) + 3. * rig.length {
            break;
        }
    }
    limit
}

/// One tick's pedals and the mouse turn, in the direction chosen by
/// `gear`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pedals {
    pub forward: f32,
    pub brake: bool,
    /// Change to the driver's look yaw this tick.
    pub turn: f32,
    /// The steering lock wanted, for a chassis steered by the look.
    pub steer: f32,
    pub travel_sign: f32,
    pub heading_error: f32,
}

pub(super) fn pedals(
    rig: &Rig,
    pose: &Pose6,
    line: &Line,
    gear: &mut crate::route::Gear,
    drive: &crate::route::Driving,
    limit: f32,
) -> Pedals {
    let speed = flat(pose.velocity).length();
    let reach = (speed * AIM_SECONDS).clamp(rig.length, 4. * rig.length);
    let mut target = if line.direct {
        line.points[1]
    } else {
        aim(line, pose.at, reach)
    };
    if line.offset != 0. {
        let along = flat(target - pose.at).normalize_or_zero();
        target += along.cross(Vec3::Y) * line.offset;
    }
    let delta = flat(target - pose.at);
    let error = wrap(yaw_to(delta) - pose.heading);
    *gear = crate::route::gear(drive, error, delta.length(), *gear);
    let (travel_sign, heading_error) = gear.steer(error);
    let signed = flat(pose.velocity).dot(pose.forward());
    let response = if signed.abs() > 0.5 {
        signed.signum()
    } else {
        travel_sign
    };
    let steer = response * (heading_error * 1.8 - pose.yaw_rate * 0.25);
    let desired = steer.clamp(-rig.max_steering, rig.max_steering);
    let turn = (desired - pose.steering).clamp(-0.05, 0.05);
    let limit = if travel_sign > 0. {
        limit
    } else {
        limit.min(drive.cruise.1)
    };
    let limit = if *gear == crate::route::Gear::Forward {
        limit.max(drive.manoeuvre.min(limit + 2.))
    } else {
        drive.manoeuvre.min(limit)
    };
    let wrong_way = signed * travel_sign < -0.5;
    // Nothing brakes in the air, and no pedal helps there.
    let brake = pose.grounded && (wrong_way || signed * travel_sign > limit + 1.5);
    let forward = if brake {
        0.
    } else if pose.grounded && signed * travel_sign > limit {
        0.
    } else {
        travel_sign * (1. - heading_error.abs() * 0.4).clamp(0.3, 1.)
    };
    Pedals {
        forward,
        brake,
        turn,
        steer,
        travel_sign,
        heading_error,
    }
}

/// The reversing rule's terms for a chassis (`route::gear`).
pub(super) fn drive_rule(
    d: &bri_vehicles::Definition,
    scale: f32,
    handling: &Handling,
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
