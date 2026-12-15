//! A straight jump is an optional road connection. Only the live powered
//! approach can justify crossing a drop. The ordinary path, obstacle and
//! ally checks still apply, and no impulse or pose is supplied here.
use super::*;

// Coplanar convex faces can return slightly different ray normals.
// Treat a height change below one part in a thousand as level.
const LEVEL_GRADE: f32 = 0.001;

fn grade_or_level(grade: f32) -> f32 {
    if grade.abs() < LEVEL_GRADE { 0. } else { grade }
}

/// Horizontal travel to the receiving height, at the measured incline.
fn flight(speed: f32, grade: f32, drop: f32, gravity: f32) -> Option<(f32, f32)> {
    let run = speed / (1. + grade * grade).sqrt();
    let up = run * grade;
    let discriminant = up * up + 2. * gravity * drop;
    (discriminant > 0. && gravity > 0.).then(|| (run, (up + discriminant.sqrt()) / gravity))
}

impl Session {
    /// Pace the run-up before the ordinary edge stop commits the driver
    /// to a full halt. One sample suffices for easing off. Only can_land
    /// can admit a crossing, with both wheel paths and the hull checked.
    pub(super) fn overshoots_ramp(
        &self,
        at: Vec3,
        (lip, end): (Vec3, Vec3),
        length: f32,
        speed: f32,
        gravity: f32,
        stopping: f32,
    ) -> bool {
        let road = flat(end - lip);
        let Some(axis) = road.try_normalize() else {
            return false;
        };
        if (lip - at).dot(axis) <= 0. || length <= 0. {
            return false;
        }
        let probe = lip - axis * length + Vec3::Y * length;
        let Some(depth) = self.world_ray(probe, Vec3::NEG_Y, 2. * length) else {
            return false;
        };
        let grade = grade_or_level(depth / length - 1.);
        // Allow a full chassis for the nose and the next control tick.
        grade >= 0.
            && flight(speed, grade, lip.y - end.y, gravity)
                .is_some_and(|(run, t)| run * t + stopping + length >= road.length())
    }

    pub(super) fn can_land(
        &self,
        bot: OwnerId,
        v: &VehicleSnapshot,
        lip: Vec3,
        end: Vec3,
        stopping: f32,
    ) -> bool {
        let Some(d) = self
            .vehicles
            .world
            .as_ref()
            .and_then(|w| w.definition_of(v.id))
        else {
            return false;
        };
        let Some(forward) = flat(end - lip).try_normalize() else {
            return false;
        };
        let size = (Vec3::from(d.bounds_max) - Vec3::from(d.bounds_min)) * v.scale;
        let half = size.z * 0.5;
        let side = Vec3::Y.cross(forward) * (size.x * 0.5);
        let at = Vec3::from(v.transform.position);
        let distance = (lip - at).dot(forward);
        let velocity = Vec3::from(v.velocity);
        let speed = velocity.dot(forward);
        let heading = flat(glam::Quat::from_array(v.transform.rotation) * Vec3::NEG_Z);
        let ahead = heading.dot(forward);
        if speed <= 0.
            || ahead <= 0.
            || half <= 0.
            || side.length_squared() == 0.
            || size.y <= 0.
            || d.gravity() <= 0.
            || self.vehicles.powered_down.contains(&v.id)
        {
            return false;
        }
        // The nose and the actual direction of travel must both meet the lip.
        let way = flat(velocity) / speed;
        let origin = at + way * distance;
        if flat(origin - lip).length() > side.length()
            || flat(at + heading * (distance / ahead) - lip).length() > side.length()
        {
            return false;
        }
        // An airborne vehicle has no braking surface. Resume checking
        // ordinary road as soon as a wheel touches down.
        if distance <= 0.
            && -distance < flat(end - lip).length()
            && at.y > end.y
            && !v.wheel_contact.iter().any(|c| *c)
        {
            return true;
        }
        if distance < -half || distance > stopping + size.length() {
            return false;
        }
        // Only the indicated gap can be crossed. Check the run to its
        // lip too, or a missing approach could be mistaken for that gap.
        let before = distance - size.z;
        if before > 0.
            && (before > half * 64. || self.bot_vehicle_edge(v, at + forward * before, forward))
        {
            return false;
        }
        // Require one continuous takeoff across the vehicle. A level
        // road can carry momentum to a lower deck, but a curb or a mix
        // of sloped and flat wheel paths cannot stand in for a ramp.
        let sim = &self.simulation;
        let terrain = |o, d, r| sim.terrain_ray(o, d, r);
        let ground = Ground {
            physics: &sim.physics,
            terrain: &terrain,
            passages: sim.passages(),
            waters: &[],
            bodies: &[],
            motions: &[],
            solid: &crate::nav::all_solid,
        };
        let floor = |p: Vec3| {
            ground
                .ray(p + Vec3::Y * size.y, Vec3::NEG_Y, size.y * 2. + size.z)
                .filter(|(_, normal)| normal.y >= DRIVE_FLOOR_COS)
                .map(|(hit, n)| (p.y + size.y - hit, grade_or_level(-n.dot(way) / n.y)))
        };
        let mut grade: Option<f32> = None;
        for offset in [-side, Vec3::ZERO, side] {
            let top = Vec3::new(origin.x, lip.y, origin.z) + offset;
            let near = top - way * (half * 0.25);
            let (Some((high, rise)), Some((low, rear_rise))) =
                (floor(near), floor(near - way * size.z))
            else {
                return false;
            };
            // A flat takeoff must end here. A missing stretch farther
            // along a continuous road is a different, undeclared gap.
            if rise == 0.
                && (rear_rise != 0.
                    || (high - low).abs() > size.z * LEVEL_GRADE
                    || lip.y <= end.y
                    || floor(top + way * (half * 0.25))
                        .is_some_and(|(h, _)| h >= high - crate::nav::HINT_BAND))
            {
                return false;
            }
            if rise < 0.
                || grade.is_some_and(|g| (g == 0.) != (rise == 0.))
                || (high - low - rise * size.z).abs() > crate::nav::HINT_BAND
                || (high + rise * half * 0.25 - lip.y).abs() > crate::nav::HINT_BAND
            {
                return false;
            }
            grade = Some(grade.map_or(rise, |g| g.min(rise)));
        }
        let grade = grade.unwrap();
        // Use observed speed projected along the incline. Bound the
        // touchdown between a damped estimate and free flight.
        let g = d.gravity();
        let Some((run, t)) = flight(speed, grade, lip.y - end.y, g) else {
            return false;
        };
        let up = run * grade;
        let far = run * t;
        let short = far / (1. + d.drag / d.mass.max(0.01) * t);
        if !(short > half && far + stopping + half < flat(end - lip).length()) {
            return false;
        }
        if (way - forward).length() * far > side.length() {
            return false;
        }
        let start = short - half;
        let span = far + stopping + half - start;
        let samples = (span / half).ceil() as usize;
        if samples == 0 || samples > 64 {
            return false;
        }
        for i in 0..=samples {
            let centre = origin + way * (start + span * i as f32 / samples as f32);
            for offset in [-side, Vec3::ZERO, side] {
                let p = Vec3::new(centre.x, end.y, centre.z) + offset;
                if !floor(p).is_some_and(|(h, _)| (h - end.y).abs() <= crate::nav::HINT_BAND) {
                    return false;
                }
            }
        }
        // Sweep the instantiated hull across short chords of the arc.
        let clearance = (at.y - (lip.y - distance * grade)).max(0.);
        let point = |s: f32| {
            let p = origin + way * (run * s);
            Vec3::new(p.x, lip.y + clearance + up * s - 0.5 * g * s * s, p.z)
        };
        let steps = (far / half).ceil() as usize;
        if steps > 64 {
            return false;
        }
        for i in 0..steps {
            let from = point(t * i as f32 / steps as f32);
            let to = point(t * (i + 1) as f32 / steps as f32);
            if !self.bot_hull_clear(
                bot,
                v,
                (from - at, glam::Quat::IDENTITY),
                to - from,
                1.,
                if (to - origin).dot(forward) >= start {
                    Sweep::Touchdown(end.y)
                } else {
                    Sweep::Clear
                },
            ) {
                return false;
            }
        }
        // A supported deck can still contain a parked car or a barrier.
        // Sweep level from the earliest plausible touchdown through the stop.
        let touchdown = origin + way * short;
        let level = glam::Quat::from_rotation_arc(
            glam::Quat::from_array(v.transform.rotation) * Vec3::Y,
            Vec3::Y,
        );
        let parked = Vec3::new(touchdown.x, end.y + clearance, touchdown.z);
        self.bot_hull_clear(
            bot,
            v,
            (parked - at, level),
            way,
            far - short + stopping,
            Sweep::Clear,
        )
    }
}
