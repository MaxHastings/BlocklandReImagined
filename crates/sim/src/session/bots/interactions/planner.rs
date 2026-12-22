//! What drivers have worked out about the roads ahead of them: for each
//! stretch a move that gets through, found by trying moves with the chassis
//! itself on a private copy of the scenery, and remembered by place. A new
//! or rebuilt road needs nothing from anybody; nothing here touches the
//! live world.
use super::wheeled::{Chassis, Dice, Move, Rig, State};
use super::*;
use std::collections::BTreeMap;

/// Arrivals each move is tried from.
const ARRIVALS: usize = 9;
/// Rounds of guesses before settling for the best found.
const ROUNDS: usize = 40;
/// Times one stretch may send the search back to arrive differently.
const RETREATS: u32 = 6;
/// How far down the road a move being made is checked.
const AHEAD: f32 = 90.;

type Key = [[i32; 3]; 2];

fn key(from: Vec3, to: Vec3) -> Key {
    [from, to].map(|p| (p * 2.).round().as_ivec3().to_array())
}

/// One road, for one chassis, as far as it has been seen.
struct Road {
    definition: String,
    chassis: Chassis,
    points: Vec<Vec3>,
    /// Stretches solved, in order, and the arrivals at each point.
    moves: Vec<Move>,
    arrivals: Vec<Vec<State>>,
    retreats: Vec<u32>,
    careful: Vec<bool>,
    rigs: Vec<Option<Rig>>,
}

#[derive(Default)]
pub(in crate::session::bots) struct Planner {
    roads: Vec<Road>,
    known: BTreeMap<(String, Key), Move>,
    /// The size of the build it was learned on, and the scenery copied.
    bricks: usize,
    colliders: Vec<Collider>,
    dice: u64,
}

/// Try each move from every arrival, on as many threads as there are rigs.
#[allow(clippy::type_complexity)]
fn trial(
    road: &mut Road,
    definition: &bri_vehicles::Definition,
    colliders: &[Collider],
    waters: &[bri_content::water::Water],
    from: &[State],
    stretch: &[Vec3],
    moves: &[Move],
) -> Vec<(usize, u32, Vec<State>)> {
    let chassis = road.chassis;
    let share = moves.len().div_ceil(road.rigs.len()).max(1);
    std::thread::scope(|scope| {
        let threads: Vec<_> = moves
            .chunks(share)
            .zip(road.rigs.iter_mut())
            .map(|(moves, slot)| {
                scope.spawn(move || {
                    moves
                        .iter()
                        .map(|&step| {
                            let mut ends = Vec::new();
                            let mut ticks = 0;
                            for (i, state) in from.iter().enumerate() {
                                if slot.as_ref().is_none_or(Rig::wrecked) {
                                    *slot = Rig::new(colliders, definition, chassis.scale);
                                }
                                let Some(rig) = slot.as_mut() else { break };
                                if let Some((end, t)) =
                                    rig.run(state, step, stretch, &chassis, waters)
                                {
                                    ticks += t;
                                    ends.push(end);
                                }
                                if i >= 2 && ends.is_empty() {
                                    break;
                                }
                            }
                            (ends.len(), ticks / ends.len().max(1) as u32, ends)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        threads
            .into_iter()
            .flat_map(|t| t.join().unwrap_or_default())
            .collect()
    })
}

impl Road {
    /// Work out the next unsolved stretch, or go back to arrive at it
    /// differently. Returns the move found.
    fn solve_one(
        &mut self,
        definition: &bri_vehicles::Definition,
        colliders: &[Collider],
        waters: &[bri_content::water::Water],
        dice: &mut Dice,
    ) -> Option<(usize, Move)> {
        let leg = self.moves.len();
        if self.arrivals.is_empty() {
            // Setting out: standing, and already rolling.
            if self.rigs[0].is_none() {
                self.rigs[0] = Rig::new(colliders, definition, self.chassis.scale);
            }
            let rig = self.rigs[0].as_mut()?;
            let way = self.points[1] - self.points[0];
            let first: Vec<State> = [0., 0.5, 0.8]
                .into_iter()
                .filter_map(|share| {
                    rig.standing(
                        definition,
                        self.chassis.scale,
                        self.points[0],
                        way,
                        share * self.chassis.top,
                    )
                })
                .collect();
            if first.is_empty() {
                return None;
            }
            self.arrivals.push(first);
        }
        let from = self.arrivals[leg].clone();
        let stretch: Vec<Vec3> = self.points[leg..self.points.len().min(leg + 5)].to_vec();
        let careful = self.careful[leg];
        let need = from.len();
        let mut best: Option<(usize, u32, Move, Vec<State>)> = None;
        for round in 0..ROUNDS {
            let moves: Vec<Move> = (0..self.rigs.len() * 2)
                .map(|i| {
                    if round == 0 && i == 0 {
                        return Move::PLAIN;
                    }
                    let near = best.as_ref().filter(|b| b.0 > 0 && i % 2 == 0).map(|b| b.2);
                    Move::guess(dice, near)
                })
                .collect();
            let results = trial(self, definition, colliders, waters, &from, &stretch, &moves);
            for (&step, (ok, ticks, ends)) in moves.iter().zip(results) {
                // The quickest, unless the road beyond wants a gentler
                // arrival.
                let rank = if careful {
                    (ends.iter().map(State::speed).sum::<f32>() / ends.len().max(1) as f32 * 100.)
                        as u32
                } else {
                    ticks
                };
                if best
                    .as_ref()
                    .is_none_or(|b| ok > b.0 || ok == b.0 && rank < b.1)
                {
                    best = Some((ok, rank, step, ends));
                }
            }
            if best.as_ref().is_some_and(|b| b.0 == need) && round >= if careful { 4 } else { 1 } {
                break;
            }
        }
        let (ok, _, step, ends) = best?;
        if ok * 3 < need * 2 && leg > 0 && self.retreats[leg] < RETREATS {
            self.retreats[leg] += 1;
            let back = (self.retreats[leg] as usize).div_ceil(2).min(leg);
            for l in leg - back..leg {
                self.careful[l] = true;
            }
            self.moves.truncate(leg - back);
            self.arrivals.truncate(leg - back + 1);
            return None;
        }
        // Carry on from where it arrived, some of them roughened. Nothing
        // arriving at all, the next stretch is learned from a fresh start.
        let mut next: Vec<State> = ends.iter().take(ARRIVALS / 2 + 1).cloned().collect();
        if ends.is_empty() {
            let rig = self.rigs[0].as_mut()?;
            let way = self.points[leg + 2] - self.points[leg + 1];
            next.extend(rig.standing(
                definition,
                self.chassis.scale,
                self.points[leg + 1],
                way,
                0.5 * self.chassis.top,
            ));
        }
        let real = next.len();
        for i in real..ARRIVALS {
            if ends.is_empty() {
                break;
            }
            next.push(ends[(i + leg) % ends.len()].roughened(dice));
        }
        self.moves.push(step);
        self.arrivals.push(next);
        Some((leg, step))
    }
}

impl Session {
    /// Note the road a driver can see ahead.
    pub(super) fn bot_sees_road(&mut self, definition: &str, chassis: Chassis, seen: &[Vec3]) {
        if seen.len() < 2 {
            return;
        }
        let planner = &mut self.bots.planner;
        for road in &mut planner.roads {
            if road.definition != definition || road.chassis.scale != chassis.scale {
                continue;
            }
            let Some(at) = road.points.iter().position(|p| p.distance(seen[0]) < 0.5) else {
                continue;
            };
            let known = road.points.len() - at;
            if road.points[at..]
                .iter()
                .zip(seen)
                .all(|(a, b)| a.distance(*b) < 0.5)
            {
                if seen.len() > known {
                    road.points.extend_from_slice(&seen[known..]);
                    road.retreats.resize(road.points.len(), 0);
                    road.careful.resize(road.points.len(), false);
                }
                return;
            }
        }
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        planner.roads.push(Road {
            definition: definition.to_owned(),
            chassis,
            points: seen.to_vec(),
            moves: Vec::new(),
            arrivals: Vec::new(),
            retreats: vec![0; seen.len()],
            careful: vec![false; seen.len()],
            rigs: (0..(cores / 2).max(2)).map(|_| None).collect(),
        });
    }

    /// Every rehearsal needs the road under it: copy the fixed scenery
    /// before the first one.
    fn bot_copies_scenery(&self, planner: &mut Planner) {
        if !planner.colliders.is_empty() {
            return;
        }
        planner.colliders = self
            .simulation
            .physics
            .colliders
            .iter()
            .filter(|(_, c)| {
                !c.is_sensor()
                    && c.parent()
                        .is_none_or(|b| self.simulation.physics.bodies[b].is_fixed())
            })
            .map(|(_, c)| c.clone())
            .collect();
    }

    /// Solve everything that can be: every stretch whose way on is known.
    pub(super) fn bot_plan(&mut self) {
        let bricks = self.simulation.state().bricks.len();
        let pending = self
            .bots
            .planner
            .roads
            .iter()
            .any(|r| r.moves.len() + 2 < r.points.len());
        if self.bots.planner.bricks != bricks {
            let planner = &mut self.bots.planner;
            planner.bricks = bricks;
            planner.roads.clear();
            planner.known.clear();
            planner.colliders.clear();
            return;
        }
        if !pending {
            return;
        }
        let mut planner = std::mem::take(&mut self.bots.planner);
        self.bot_copies_scenery(&mut planner);
        let waters: Vec<_> = self.simulation.waters.clone();
        if let Some(world) = self.vehicles.world.as_ref() {
            let mut dice = Dice(planner.dice);
            for road in &mut planner.roads {
                let Some(definition) = world.definition(&road.definition) else {
                    continue;
                };
                while road.moves.len() + 2 < road.points.len() {
                    let before = road.moves.len();
                    if let Some((leg, step)) =
                        road.solve_one(definition, &planner.colliders, &waters, &mut dice)
                    {
                        let at = key(road.points[leg], road.points[leg + 1]);
                        planner.known.insert((road.definition.clone(), at), step);
                    } else if road.moves.len() >= before {
                        break;
                    }
                }
            }
            planner.dice = dice.0;
        }
        self.bots.planner = planner;
    }

    /// The move to make from where this chassis really is: the remembered
    /// one if it gets through from here, else the best variation that does.
    pub(super) fn bot_checked_move(
        &mut self,
        definition: &str,
        chassis: Chassis,
        state: State,
        stretch: &[Vec3],
    ) -> Move {
        let known = self.bot_known_move(definition, stretch[0], stretch[1]);
        // The stretches a move must leave room for: by distance, since a
        // few short ones pass in an instant.
        let mut beyond = Vec::new();
        let mut seen = stretch[0].distance(stretch[1]);
        for i in 1..stretch.len().saturating_sub(1) {
            if seen >= AHEAD {
                break;
            }
            let Some(next) = self.bot_known_move(definition, stretch[i], stretch[i + 1]) else {
                break;
            };
            beyond.push(next);
            seen += stretch[i].distance(stretch[i + 1]);
        }
        let first = known.unwrap_or(Move::PLAIN);
        let mut planner = std::mem::take(&mut self.bots.planner);
        self.bot_copies_scenery(&mut planner);
        let mut chosen = first;
        let mut dice = Dice(planner.dice);
        if let Some(d) = self
            .vehicles
            .world
            .as_ref()
            .and_then(|w| w.definition(definition))
            && let Some(road) = planner
                .roads
                .iter_mut()
                .find(|r| r.definition == definition && r.chassis.scale == chassis.scale)
        {
            let waters = &self.simulation.waters;
            let from = [state];
            let mut moves = vec![first];
            let mut furthest = None;
            for round in 0..5 {
                let results = trial(
                    road,
                    d,
                    &planner.colliders,
                    waters,
                    &from,
                    stretch,
                    &moves,
                );
                let mut through: Vec<_> = moves
                    .iter()
                    .zip(results)
                    .filter(|(_, r)| r.0 > 0)
                    .collect();
                through.sort_by_key(|(_, r)| r.1);
                // Reaching the point is no good if the road beyond cannot
                // be driven from how it arrives there.
                for &(&step, ref result) in through.iter().take(8) {
                    let mut at = result.2.clone();
                    let mut clear = 0;
                    for (i, &next) in beyond.iter().enumerate() {
                        let on = trial(
                            road,
                            d,
                            &planner.colliders,
                            waters,
                            &at,
                            &stretch[i + 1..],
                            &[next],
                        );
                        match on.into_iter().next() {
                            Some((1.., _, ends)) => at = ends,
                            _ => break,
                        }
                        clear += 1;
                    }
                    if furthest.is_none_or(|f| clear > f) {
                        furthest = Some(clear);
                        chosen = step;
                    }
                    if clear == beyond.len() {
                        break;
                    }
                }
                if furthest == Some(beyond.len()) {
                    break;
                }
                moves = (0..road.rigs.len() * 2)
                    .map(|i| Move::guess(&mut dice, (i % 2 == 0 && round < 3).then_some(first)))
                    .collect();
            }
        }
        planner.dice = dice.0;
        self.bots.planner = planner;
        chosen
    }

    /// The move remembered for this stretch.
    pub(super) fn bot_known_move(&self, definition: &str, from: Vec3, to: Vec3) -> Option<Move> {
        self.bots
            .planner
            .known
            .get(&(definition.to_owned(), key(from, to)))
            .copied()
    }
}
