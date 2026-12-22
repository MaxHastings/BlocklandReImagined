//! A road as a driver reads it: stations a few units apart, each with the
//! fastest a chassis may pass it and still take every bend after it, from its
//! measured handling. Built from points alone; nothing is tried or
//! remembered.
use super::*;
use crate::reach::Handling;
use std::sync::Arc;

/// Distance between stations.
const SPACING: f32 = 3.;
/// Stations to each side that a bend's radius is measured over.
const ARM: usize = 3;
/// Passes that take the steps of a sampled route out of the road. More
/// would round a corner away from the points the road goes through.
const SMOOTHING: usize = 2;
/// Stations looked through, on from last tick's, for where the chassis is.
const FOLLOWING: usize = 8;
/// Farther than this from all of those, it has been moved: look everywhere.
const ASTRAY: f32 = 16.;
/// Higher over the road than this, the wheels are off it.
const CLEAR: f32 = 0.5;
/// The speed a road that ends in a stop is reached at.
const PULL_UP: f32 = 2.;

#[derive(Clone, Copy, Debug)]
struct Station {
    at: Vec3,
    speed: f32,
}

#[derive(Debug)]
pub(in crate::session::bots) struct Course {
    stations: Vec<Station>,
    /// It ends where it ends, instead of running on the way it was going.
    stops: bool,
}

impl Course {
    /// The road through `points` for a chassis that handles like `handling`
    /// and falls at `gravity`.
    pub fn new(points: &[Vec3], handling: &Handling, gravity: f32, stops: bool) -> Self {
        let mut at = evenly(points);
        for _ in 0..SMOOTHING {
            let before = at.clone();
            for i in 1..at.len().saturating_sub(1) {
                at[i] = (before[i - 1] + before[i] * 2. + before[i + 1]) * 0.25;
            }
        }
        let mut stations: Vec<Station> = (0..at.len())
            .map(|i| {
                let a = at[i.saturating_sub(ARM)];
                let c = at[(i + ARM).min(at.len() - 1)];
                Station {
                    at: at[i],
                    speed: handling.arc_speed(radius(a, at[i], c)).min(handling.top),
                }
            })
            .collect();
        if let Some(end) = stations.last_mut().filter(|_| stops) {
            end.speed = PULL_UP;
        }
        // Where the road falls away the wheels leave it and nothing slows or
        // turns until they land, so what must be done is done before. How far
        // a flight carries depends on the speed it is left at: find the flights
        // at these speeds, slow for them, and look again at the slower ones.
        brake(&mut stations, handling, &[]);
        for _ in 0..2 {
            let airborne = flights(&stations, gravity);
            brake(&mut stations, handling, &airborne);
        }
        Self { stations, stops }
    }

    fn nearest(&self, among: std::ops::Range<usize>, at: Vec3) -> usize {
        among
            .clone()
            .min_by(|&a, &b| {
                self.stations[a]
                    .at
                    .distance_squared(at)
                    .total_cmp(&self.stations[b].at.distance_squared(at))
            })
            .unwrap_or(among.start)
    }

    /// Where a chassis at `at` is along the road: on from `here`, so that a
    /// road crossing over itself is not confused, or anywhere along it for one
    /// new to the road or moved off it.
    pub fn locate(&self, here: Option<usize>, at: Vec3) -> usize {
        let count = self.stations.len();
        here.map(|here| {
            let here = here.min(count - 1);
            self.nearest(here..(here + FOLLOWING).min(count), at)
        })
        .filter(|&here| self.stations[here].at.distance(at) <= ASTRAY)
        .unwrap_or_else(|| self.nearest(0..count, at))
    }

    /// The station where the road passes `point`.
    pub fn passing(&self, point: Vec3) -> usize {
        self.nearest(0..self.stations.len(), point)
    }

    /// The point of the road `reach` on from station `here`.
    pub fn ahead(&self, here: usize, reach: f32) -> Vec3 {
        let last = self.stations.len() - 1;
        let aim = here + (reach / SPACING).ceil() as usize;
        if aim <= last {
            return self.stations[aim].at;
        }
        let end = self.stations[last].at;
        if self.stops {
            return end;
        }
        let way = end - self.stations[last.saturating_sub(1)].at;
        end + way.normalize_or_zero() * ((aim - last) as f32 * SPACING)
    }

    /// The speed to be doing at station `here`.
    pub fn speed(&self, here: usize) -> f32 {
        self.stations[(here + 1).min(self.stations.len() - 1)].speed
    }
}

/// The roads modes carry, and each read for the chassis that drive it.
#[derive(Default)]
pub(in crate::session::bots) struct Roads {
    points: std::cell::RefCell<BTreeMap<u64, Arc<[Vec3]>>>,
    /// By road, chassis definition and scale.
    built: BTreeMap<(u64, String, u32), Arc<Course>>,
}

impl Roads {
    /// Keep the road a mode named `id`, for when a driver takes it.
    pub fn learn(&self, id: u64, points: &[[u32; 3]]) {
        self.points.borrow_mut().entry(id).or_insert_with(|| {
            points
                .iter()
                .map(|p| Vec3::from_array(p.map(f32::from_bits)))
                .collect()
        });
    }

    pub fn course(
        &mut self,
        id: u64,
        v: &VehicleSnapshot,
        handling: &Handling,
        gravity: f32,
    ) -> Option<Arc<Course>> {
        let key = (id, v.definition.clone(), v.scale.to_bits());
        if let Some(course) = self.built.get(&key) {
            return Some(course.clone());
        }
        let points = self.points.borrow().get(&id)?.clone();
        let course = Arc::new(Course::new(&points, handling, gravity, false));
        self.built.insert(key, course.clone());
        Some(course)
    }
}

/// Slow each station enough to reach the next one's speed. Between stations
/// flown over there is no slowing.
fn brake(stations: &mut [Station], handling: &Handling, airborne: &[bool]) {
    for i in (0..stations.len().saturating_sub(1)).rev() {
        let next = stations[i + 1];
        let fastest = if airborne.get(i).copied().unwrap_or(false) {
            next.speed
        } else {
            let room = flat(next.at - stations[i].at).length();
            handling.stopping_speed(room + handling.stopping(next.speed))
        };
        stations[i].speed = stations[i].speed.min(fastest);
    }
}

/// The stations a chassis at these speeds is off the road at: where the road
/// drops below the slope it came by, its flight is followed until it lands.
fn flights(stations: &[Station], gravity: f32) -> Vec<bool> {
    let count = stations.len();
    let mut airborne = vec![false; count];
    for from in 1..count {
        let (before, take_off) = (stations[from - 1].at, stations[from].at);
        let run = flat(take_off - before).length().max(f32::EPSILON);
        let slope = (take_off.y - before.y) / run;
        let speed = stations[from].speed.max(1.);
        let mut gone = 0.;
        for to in from + 1..count {
            gone += flat(stations[to].at - stations[to - 1].at).length();
            let time = gone / speed;
            let height = take_off.y + slope * gone - 0.5 * gravity * time * time;
            // Under the road again: landed, or never left it. A rounded
            // crest is left by inches at first, so it is followed on.
            if height < stations[to].at.y - 0.05 {
                break;
            }
            if height > stations[to].at.y + CLEAR {
                airborne[from..=to].fill(true);
            }
        }
    }
    airborne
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

#[cfg(test)]
mod tests {
    use super::*;

    fn handling() -> Arc<Handling> {
        let car = crate::reach::test_car(|_| {});
        let world = bri_vehicles::VehiclesWorld::new(bri_vehicles::Pack {
            schema_version: bri_vehicles::schema::SCHEMA_VERSION,
            definitions: vec![car.clone()],
            assets: vec![],
            evidence: vec![],
            unresolved: vec![],
            animation_aliases: Default::default(),
        })
        .unwrap();
        Handling::of(&world, &car, 1.0).expect("the test car drives")
    }

    #[test]
    fn a_road_is_slowed_before_its_bend_and_found_again_when_left() {
        let points = [
            Vec3::ZERO,
            Vec3::new(120., 0., 0.),
            Vec3::new(120., 0., 120.),
        ];
        let course = Course::new(&points, &handling(), 20., false);
        let start = course.locate(None, Vec3::ZERO);
        let bend = course.locate(None, Vec3::new(120., 0., 0.));
        assert!(course.speed(bend) < course.speed(start));
        // Moved far from where it was, it is found wherever it now is.
        assert_eq!(course.locate(Some(start), Vec3::new(120., 0., 0.)), bend);
        // Past the end a road runs on the way it was going.
        let last = course.locate(None, points[2]);
        assert!(course.ahead(last, 12.).z > 120.);
    }
}
