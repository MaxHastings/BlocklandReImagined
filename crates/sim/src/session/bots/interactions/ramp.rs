//! A straight jump is an optional road connection. Only the live powered
//! approach can justify crossing a drop. The ordinary path, obstacle and
//! ally checks still apply, and no impulse or pose is supplied here.
use super::*;

/// Only distinctions that affect a control or a retry belong here.
/// Other reasons explain the same decision to the diagnostic consumer.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Crossing {
    Land,
    Airborne,
    OffLine,
    NoSpeed,
    NoTouchdown,
    ShortRunUp,
    Blocked(&'static str),
}

impl Crossing {
    pub(super) fn reason(self) -> &'static str {
        match self {
            Self::Land => "land",
            Self::Airborne => "airborne",
            Self::OffLine => "off-line",
            Self::NoSpeed => "no-speed",
            Self::NoTouchdown => "no-touchdown",
            Self::ShortRunUp => "short-run-up",
            Self::Blocked(why) => why,
        }
    }
}

// Coplanar convex faces can return slightly different ray normals.
// Treat a height change below one part in a thousand as level.
const LEVEL_GRADE: f32 = 0.001;
// Brick-built ramps and seams vary slightly across the chassis width
// (a Blockland plate riser is 0.2 units).
const RAMP_TOLERANCE: f32 = 0.6;

/// Fraction of measured stopping room needed beyond touchdown.
/// An unknown continuation is a stop, even on a previewed jump.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LandingMargin(f32);

impl LandingMargin {
    pub(super) fn new(continues: bool, risk: f32) -> Self {
        Self(if continues {
            0.45 - 0.35 * risk.clamp(0., 1.)
        } else {
            1.
        })
    }

    pub(super) fn reserve(self, stopping: f32) -> f32 {
        self.0 * stopping
    }
}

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

/// Walk back along the connected receiving road until it meets the
/// descending arc. A hole or a step in the road ends the search. Interpolate
/// the crossing within the last half-chassis interval.
fn touchdown(
    length: f32,
    end_y: f32,
    step: f32,
    height: impl Fn(f32) -> f32,
    surface: impl Fn(f32, f32) -> Option<f32>,
) -> Option<(f32, f32)> {
    let mut level = surface(length, end_y)?;
    let mut below = level - height(length);
    if (level - end_y).abs() > crate::nav::HINT_BAND || below <= 0. {
        return None;
    }
    for i in 1..=64 {
        let s = length - i as f32 * step;
        if s <= 0. {
            break;
        }
        let y = surface(s, level)?;
        if (y - level).abs() > step {
            return None;
        }
        let above = height(s) - y;
        if above >= 0. {
            let mix = above / (above + below);
            return Some((s + step * mix, y + (level - y) * mix));
        }
        below = -above;
        level = y;
    }
    None
}

impl Session {
    pub(super) fn approach_grade(&self, lip: Vec3, axis: Vec3, length: f32) -> Option<f32> {
        let probe = lip - axis * length + Vec3::Y * length;
        self.world_ray(probe, Vec3::NEG_Y, 2. * length)
            .map(|depth| grade_or_level(depth / length - 1.))
    }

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
        reserve: f32,
    ) -> bool {
        let road = flat(end - lip);
        let Some(axis) = road.try_normalize() else {
            return false;
        };
        if (lip - at).dot(axis) <= 0. || length <= 0. {
            return false;
        }
        let Some(grade) = self.approach_grade(lip, axis, length) else {
            return false;
        };
        // Allow a full chassis for the nose and the next control tick.
        grade >= 0.
            && flight(speed, grade, lip.y - end.y, gravity)
                .is_some_and(|(run, t)| run * t + reserve + length >= road.length())
    }

    pub(super) fn can_land(
        &self,
        bot: OwnerId,
        v: &VehicleSnapshot,
        (lip, end): (Vec3, Vec3),
        handling: &crate::reach::Handling,
        target: Option<f32>,
        margin: LandingMargin,
    ) -> Crossing {
        let Some(d) = self
            .vehicles
            .world
            .as_ref()
            .and_then(|w| w.definition_of(v.id))
        else {
            return Crossing::Blocked("no-definition");
        };
        let Some(forward) = flat(end - lip).try_normalize() else {
            return Crossing::Blocked("no-axis");
        };
        let size = (Vec3::from(d.bounds_max) - Vec3::from(d.bounds_min)) * v.scale;
        let half = size.z * 0.5;
        let side = Vec3::Y.cross(forward) * (size.x * 0.5);
        let at = Vec3::from(v.transform.position);
        let distance = (lip - at).dot(forward);
        let velocity = Vec3::from(v.velocity);
        let stopping = handling.stopping(velocity.length());
        let speed = velocity.dot(forward);
        let heading = flat(glam::Quat::from_array(v.transform.rotation) * Vec3::NEG_Z);
        let ahead = heading.dot(forward);
        // Only consult the rear approach on a failed launch. A short
        // runway must never veto a flight the current momentum can make.
        let refusal = |reason| {
            if distance > 0.
                && v.wheel_contact.iter().any(|&c| c)
                && let Some(plan) = self.bots.brains[&bot].run_up
                && (plan.lip, plan.end) == (lip, end)
                && let Some(pace) = plan.target
                && speed < pace
                && let Some(run) = handling.run_up_distance(pace)
            {
                // Reserve the last body length for checking actual momentum.
                let back = run + size.z - distance;
                if back > 0.
                    && back <= 64. * half
                    && self.bot_vehicle_edge(v, at - forward * back, -forward)
                {
                    return Crossing::ShortRunUp;
                }
            }
            reason
        };
        if speed <= 0. {
            return refusal(Crossing::NoSpeed);
        }
        if ahead <= 0. {
            return Crossing::Blocked("turned-away");
        }
        if half <= 0. || side.length_squared() == 0. || size.y <= 0. || d.gravity() <= 0. {
            return Crossing::Blocked("degenerate-hull");
        }
        if self.vehicles.powered_down.contains(&v.id) {
            return Crossing::Blocked("unpowered");
        }
        // The indicated line can share a wide road with parallel drivers.
        // Check the actual lane, including any sideways travel. Keep both
        // the nose and the predicted crossing within one body length.
        let way = flat(velocity) / speed;
        let origin = at + way * distance;
        let offset = flat(origin - lip);
        if offset.length() > size.z
            || flat(at + heading * (distance / ahead) - lip).length() > size.z
        {
            return Crossing::OffLine;
        }
        // An airborne vehicle has no braking surface. Resume checking
        // ordinary road as soon as a wheel touches down.
        if distance <= 0.
            && -distance < flat(end - lip).length()
            && at.y > end.y
            && !v.wheel_contact.iter().any(|c| *c)
        {
            return Crossing::Airborne;
        }
        if distance < -half || distance > stopping + size.length() {
            return Crossing::Blocked("out-of-window");
        }
        // Only the indicated gap can be crossed. Check the run to its
        // lip too, or a missing approach could be mistaken for that gap.
        let before = distance - size.z;
        if before > 0.
            && ((way * before).length() > half * 64.
                || self.bot_vehicle_edge(v, at + way * before, way))
        {
            return Crossing::Blocked("approach-drop");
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
        // The axles set the incline. A short ramp may carry both axles
        // before it carries the overhangs. Still sweep the complete hull.
        let (front, rear) = d
            .wheels
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), w| {
                (a.min(w.position[2]), b.max(w.position[2]))
            });
        let wheelbase = if rear > front {
            (rear - front) * v.scale
        } else {
            size.z
        };
        let mut grade: Option<f32> = None;
        for offset in [-side, Vec3::ZERO, side] {
            let top = Vec3::new(origin.x, lip.y, origin.z) + offset;
            let near = top - way * (half * 0.25);
            let Some((high, rise)) = floor(near) else {
                return Crossing::Blocked("no-floor");
            };
            let span = if rise > 0. { wheelbase } else { size.z };
            let Some((low, rear_rise)) = floor(near - way * span) else {
                return Crossing::Blocked("no-rear-floor");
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
                return Crossing::Blocked("flat-runs-on");
            }
            if rise < 0.
                || grade.is_some_and(|g| (g == 0.) != (rise == 0.))
                || (high - low - rise * span).abs() > RAMP_TOLERANCE
                || (high + rise * half * 0.25 - lip.y).abs() > RAMP_TOLERANCE
            {
                return Crossing::Blocked("grade-mismatch");
            }
            grade = Some(grade.map_or(rise, |g| g.min(rise)));
        }
        let grade = grade.unwrap();
        // Follow the receiving road back from the destination. Looking
        // only at its final elevation misses sloping catch ramps. The
        // first intersection from that end is the descending crossing.
        let length = flat(end - lip).length();
        // A chassis already climbing carries some of its speed vertically.
        // Projecting only its flat speed onto the slope a second time
        // predicts an increasingly short jump as the front wheels rise.
        let climbing = velocity.y.clamp(0., speed * grade);
        let actual = speed.hypot(climbing);
        // The stopping horizon can reach a gap while the driven wheels
        // still have plenty of ramp left. Use the measured acceleration
        // curve only while on pace, reserving the final chassis length.
        // Recheck every tick and use actual momentum by takeoff.
        let launch = target
            .filter(|&pace| {
                pace > actual
                    && distance > size.z
                    && v.wheel_contact.iter().any(|c| *c)
                    && actual >= handling.entry_speed(pace, distance - size.z)
            })
            .unwrap_or(actual);
        let stopping = handling.stopping(velocity.length().max(launch));
        let run = launch / (1. + grade * grade).sqrt();
        let up = run * grade;
        let g = d.gravity();
        let height = |s: f32| lip.y + s * grade - 0.5 * g * (s / run).powi(2);
        let on_road = |s: f32, y: f32| {
            let p = origin + way * s;
            Vec3::new(p.x, y, p.z)
        };
        let Some((far, deck)) = touchdown(length, end.y, half, height, |s, y| {
            floor(on_road(s, y)).map(|(h, _)| h)
        }) else {
            return refusal(Crossing::NoTouchdown);
        };
        let t = far / run;
        let short = far / (1. + d.drag / d.mass.max(0.01) * t);
        let reserve = margin.reserve(stopping);
        if !(short > half && far + reserve + half < length) {
            return Crossing::Blocked("short-flight");
        }
        let drift = (way - forward) * far;
        if (offset + drift).length() > size.z {
            return Crossing::Blocked("drift");
        }
        let steps = (far / half).ceil() as usize;
        if steps > 64 {
            return Crossing::Blocked("sample-window");
        }
        // The overhang can still be above the gap as the leading wheels
        // touch. Check centre and sides from the earliest touchdown and
        // sweep the full hull along the grade through the reserve.
        let span = far + reserve + half - short;
        let samples = (span / half).ceil() as usize;
        if samples == 0 || samples > 64 {
            return Crossing::Blocked("sample-window");
        }
        // A short ramp's tangent may be far below the actual approach.
        let support = floor(at).map_or(lip.y - distance * grade, |(h, _)| h);
        let clearance = (at.y - support).clamp(0., size.y);
        // Braking before takeoff can move touchdown back toward traffic
        // we would currently fly over. Sweep for vehicles at deck height
        // over that speed range. Only the predicted landing needs floor.
        if distance > 0. && v.wheel_contact.iter().any(|&c| c) {
            let slowed = handling.stopping_speed((stopping - distance).max(0.));
            let range = flight(slowed, grade, lip.y - deck, g).map_or(0., |(v, t)| v * t);
            if range < short
                && !self.bot_hull_clear(
                    bot,
                    v,
                    (on_road(range, deck + clearance) - at, glam::Quat::IDENTITY),
                    way,
                    short - range,
                    Sweep::Traffic,
                )
            {
                return Crossing::Blocked("landing-traffic");
            }
        }
        let mut ground_y = deck;
        let mut previous = None;
        let rotation = glam::Quat::from_array(v.transform.rotation);
        for i in 0..=samples {
            let s = short + span * i as f32 / samples as f32;
            let centre = on_road(s, ground_y);
            let Some((y, _)) = floor(centre) else {
                return Crossing::Blocked("no-floor");
            };
            if sim.liquid_at(on_road(s, y).to_array(), size.y).is_some() {
                return Crossing::Blocked("liquid");
            }
            if (y - ground_y).abs() > half {
                return Crossing::Blocked("floor-step");
            }
            if [-side, side].into_iter().any(|offset| {
                !floor(centre + offset).is_some_and(|(h, _)| (h - y).abs() <= RAMP_TOLERANCE)
            }) {
                return Crossing::Blocked("side-support");
            }
            let now = on_road(s, y + clearance);
            if let Some(from) = previous {
                let delta: Vec3 = now - from;
                let normal = delta.cross(side).normalize();
                if normal.y < DRIVE_FLOOR_COS
                    || !self.bot_hull_clear(
                        bot,
                        v,
                        (
                            from - at,
                            glam::Quat::from_rotation_arc(rotation * Vec3::Y, normal),
                        ),
                        delta,
                        1.,
                        Sweep::Clear,
                    )
                {
                    return Crossing::Blocked("hull-blocked");
                }
            }
            ground_y = y;
            previous = Some(now);
        }
        // Sweep the instantiated hull across short chords of the arc.
        let point = |s: f32| {
            let p = origin + way * (run * s);
            Vec3::new(p.x, lip.y + clearance + up * s - 0.5 * g * s * s, p.z)
        };
        for i in 0..steps {
            let from = point(t * i as f32 / steps as f32);
            let to = point(t * (i + 1) as f32 / steps as f32);
            if !self.bot_hull_clear(
                bot,
                v,
                (from - at, glam::Quat::IDENTITY),
                to - from,
                1.,
                if (to - origin).dot(forward) >= short - half {
                    Sweep::Touchdown(on_road(far, deck))
                } else {
                    Sweep::Clear
                },
            ) {
                return Crossing::Blocked("hull-blocked");
            }
        }
        Crossing::Land
    }
}
