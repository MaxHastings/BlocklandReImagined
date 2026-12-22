//! A bot's hands and feet: the pedals and mouse turn that take its chassis
//! toward a point at no more than a speed.
use super::*;
use crate::reach::Handling;

/// Seconds ahead the steering aims.
const AIM_SECONDS: f32 = 0.4;

/// What a driver knows about its own chassis.
pub(super) struct Rig {
    pub handling: std::sync::Arc<Handling>,
    pub length: f32,
    pub max_steering: f32,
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
}

/// How far ahead a driver at this speed looks for where to steer.
pub(super) fn reach(rig: &Rig, speed: f32) -> f32 {
    (speed * AIM_SECONDS).clamp(rig.length, 4. * rig.length)
}

pub(super) fn pedals(
    rig: &Rig,
    pose: &Pose6,
    target: Vec3,
    gear: &mut crate::route::Gear,
    drive: &crate::route::Driving,
    limit: f32,
) -> Pedals {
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
    let forward = if brake || pose.grounded && signed * travel_sign > limit {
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
