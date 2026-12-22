//! The driving lines of the roads in play. A road is what a track carries; a
//! line is that road proven for one chassis. Lines are worked out once, off
//! the tick where the game is live, shared by every driver of that chassis,
//! and dropped when the scenery changes.
use super::line::Line;
use super::wheeled::{Chassis, Rig, State};
use super::*;
use crate::reach::Handling;
use std::{collections::BTreeMap, sync::Arc};

/// Road, chassis definition and scale, and the driver's steering.
type Key = (u64, String, u32, (bool, bool));

/// A chassis stands about this far over the road it rests on.
const REST: f32 = 1.;
/// A change this near a station may matter to the line.
const TOUCHES: f32 = 3.;

#[derive(Default)]
struct Built {
    /// The last proven line; driven while a newer one is being proven.
    line: Option<Arc<Line>>,
    working: Option<std::thread::JoinHandle<Line>>,
    /// The scenery along it has changed since it was asked for.
    stale: bool,
}

#[derive(Default)]
pub(in crate::session) struct Lines {
    /// Learnt where offers are read, which only looks at the session.
    roads: std::cell::RefCell<BTreeMap<u64, Arc<[Vec3]>>>,
    built: BTreeMap<Key, Built>,
}

impl Lines {
    /// A road a mode has offered, under its number.
    pub(in crate::session::bots) fn learn(&self, id: u64, road: &[[u32; 3]]) {
        self.roads.borrow_mut().entry(id).or_insert_with(|| {
            road.iter()
                .map(|at| Vec3::from(at.map(f32::from_bits)))
                .collect()
        });
    }

    /// Bricks or map geometry changed within `boxes`: the lines that run
    /// there are proven again.
    pub fn touched(&mut self, boxes: &[(Vec3, Vec3)]) {
        for built in self.built.values_mut() {
            let near = built.line.as_ref().is_none_or(|line| {
                line.stations.iter().any(|station| {
                    boxes.iter().any(|(min, max)| {
                        station.at.cmpge(*min - TOUCHES).all()
                            && station.at.cmple(*max + TOUCHES).all()
                    })
                })
            });
            built.stale |= near;
        }
    }
}

impl Session {
    /// The line along road `id` for the chassis of `v`, or `None` while its
    /// first proof is still being worked out.
    pub(super) fn bot_line(
        &mut self,
        bot: OwnerId,
        id: u64,
        v: &VehicleSnapshot,
        chassis: Chassis,
        handling: &Arc<Handling>,
    ) -> Option<Arc<Line>> {
        let prefs = self.steering_prefs(bot);
        let key = (id, v.definition.clone(), v.scale.to_bits(), prefs);
        let lines = &mut self.bots.planning.lines;
        let built = lines.built.entry(key.clone()).or_insert(Built {
            stale: true,
            ..Default::default()
        });
        if built.working.as_ref().is_some_and(|t| t.is_finished()) {
            built.line = built.working.take()?.join().ok().map(Arc::new);
        }
        if !built.stale || built.working.is_some() {
            return built.line.clone();
        }
        built.stale = false;
        let road = lines.roads.borrow().get(&id)?.clone();
        let definition = self
            .vehicles
            .world
            .as_ref()?
            .definition(&v.definition)?
            .clone();
        let world = self.simulation.static_world();
        // Proven from the road's own start, so whoever asks first, and from
        // wherever, the line is the same.
        let start = road[0] + Vec3::Y * REST;
        let state = State::standing(v, start, road[1] + Vec3::Y * REST);
        let handling = handling.clone();
        let build = move || {
            let mut line = Line::new(&road, &handling);
            if let Some(mut rig) = Rig::new(world.colliders(), &definition, chassis.scale) {
                let (reached, drives) =
                    line.prove(&mut rig, &state, &chassis, world.waters(), &handling, prefs);
                if reached + 1 < line.stations.len() {
                    bri_console::warn(format!(
                        "Road unproven for {}: stuck at station {reached} of {} at {:?} after {drives} drives",
                        definition.id,
                        line.stations.len(),
                        line.stations[reached].at
                    ));
                }
            }
            line
        };
        let background = self.bots.planning.background;
        let built = self.bots.planning.lines.built.get_mut(&key)?;
        if background {
            built.working = Some(std::thread::spawn(build));
        } else {
            built.line = Some(Arc::new(build()));
        }
        built.line.clone()
    }
}
