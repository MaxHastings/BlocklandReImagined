//! A bot at the wheel: what road it is on, how it gets past others, and
//! the pedals it presses (`pilot`). One driver for every mode; a mode
//! only says where to go.
use super::*;
use crate::reach::Handling;

/// How far along a navigation path a driver looks.
const PATH_AHEAD: usize = 24;

/// What the driver remembers between ticks.
#[derive(Default)]
pub(in crate::session::bots) struct Wheel {
    /// The course point it drives to, and where that leg set out from.
    leg: Option<(Vec3, Vec3, bool)>,
    /// The side it has committed to for a pass, and until when.
    pass: Option<(f32, u64)>,
    /// The move it is making for a point, or when it last found none.
    attempt: Option<(Vec3, Option<wheeled::Attempt>, u64)>,
}

impl Wheel {
    /// The start of the leg to `to`, remembered from the leg before, and
    /// whether it is a stretch of road (not from wherever the seat was taken).
    fn from(&mut self, to: Vec3, at: Vec3) -> (Vec3, bool) {
        match self.leg {
            Some((point, from, road)) if point.distance(to) < 0.5 => (from, road),
            previous => {
                let from = previous.map_or(at, |(point, ..)| point);
                self.leg = Some((to, from, previous.is_some()));
                (from, previous.is_some())
            }
        }
    }
}

/// What the driver did this tick, for the rest of the seat's rules.
pub(super) struct Driven {
    pub input: MoveInput,
    pub waypoint: Option<Vec3>,
    pub obstacle: bool,
    pub edge: bool,
    pub planned: bool,
    pub waiting: bool,
    pub recovering: bool,
    pub stuck: u64,
}

pub(super) struct Seat<'a> {
    pub bot: OwnerId,
    pub tick: u64,
    pub behaviour: Behaviour,
    pub v: &'a VehicleSnapshot,
    pub d: &'a bri_vehicles::Definition,
    pub handling: std::sync::Arc<Handling>,
    pub wanted: Option<Waypoint>,
    pub objective: Option<objectives::View>,
    pub seat: u8,
}

impl Session {
    pub(super) fn bot_drive(&mut self, s: Seat<'_>, mut input: MoveInput) -> Driven {
        let Seat {
            bot,
            tick,
            behaviour,
            v,
            d,
            handling,
            wanted,
            objective,
            seat,
        } = s;
        let pose = pilot::Pose6::of(v);
        let at = pose.at;
        let speed = flat(pose.velocity).length();
        let length = (d.bounds_max[2] - d.bounds_min[2]) * v.scale;
        let width = (d.bounds_max[0] - d.bounds_min[0]) * v.scale;
        let course = objective.filter(|view| view.drive == Some((v.id.0, seat)));
        let road = course.filter(|view| view.exit.is_some());
        // A chassis that runs over the enemy it fights on foot is the blow
        // itself.
        let strike = self.bots.brains[&bot]
            .target
            .filter(|t| {
                matches!(behaviour, Behaviour::Fight | Behaviour::Chase)
                    && d.runover_damage > 0.0
                    && self.mounted(*t).is_none()
                    && self.can_damage_player(bot, *t, false)
            })
            .and_then(|t| self.peers.get(&t))
            .filter(|p| {
                p.combat.alive
                    && self.bot_vehicle_reaches_player(
                        v,
                        p.player.state().owner,
                        Vec3::from(p.player.state().feet),
                    )
            })
            .map(|p| Vec3::from(p.player.state().feet));

        // The road: a course's own points, else the path navigation found.
        let mut points = Vec::new();
        let mut stops = false;
        // Whether the current leg can be practised and trusted.
        let mut known_road = false;
        if let Some(view) = road {
            let (from, known) = self
                .bots
                .brains
                .get_mut(&bot)
                .unwrap()
                .wheel
                .from(view.point, at);
            known_road = known;
            points.extend([from, view.point, view.exit.unwrap()]);
            points.extend(view.lookahead.iter().flatten().copied());
        } else {
            points.push(at);
            points.extend(
                self.bots.brains[&bot]
                    .plan
                    .iter()
                    .take(PATH_AHEAD)
                    .take_while(|p| p.through.is_none())
                    .map(|p| p.feet)
                    // Points under the chassis steer nothing.
                    .skip_while(|p| flat(*p - at).length() < width),
            );
            if points.len() == 1 {
                if let Some(p) = wanted.filter(|p| p.through.is_none()) {
                    points.push(p.feet);
                }
            }
            if let Some(feet) = strike {
                if points.len() == 1 {
                    points.push(feet);
                }
            } else {
                stops = true;
            }
            if let Some(view) = course
                && points.len() == 1
            {
                points.push(view.point);
            }
        }
        let has_road = points.len() > 1;
        let chassis = wheeled::Chassis {
            width,
            top: handling.top,
            max_steering: d.max_steering,
            scale: v.scale,
        };
        // On a course, the move worked out for this stretch.
        let jammed = backing_up(self.bots.brains[&bot].vehicle_headway.idle(tick));
        let judged = road
            .filter(|_| has_road && known_road && !jammed)
            .and_then(|_| {
                let to = points[1];
                match self.bots.brains[&bot].wheel.attempt {
                    Some((at, attempt, since))
                        if at.distance(to) < 0.5
                            && attempt.map_or(tick < since + 60, |a| !a.overdue()) =>
                    {
                        attempt
                    }
                    _ => {
                        let state = wheeled::State::of(v);
                        let attempt = self
                            .bot_plan_move(&v.definition, chassis, state, &points)
                            .map(|(step, ticks)| {
                                wheeled::Attempt::new(step, pose.at, to).expecting(ticks)
                            });
                        self.bots.brains.get_mut(&bot).unwrap().wheel.attempt =
                            Some((to, attempt, tick));
                        attempt
                    }
                }
            });
        // Its own nerve: how much it dares at a corner.
        let style =
            super::super::cadence::spread(bot, super::super::cadence::salt::DRIVING, 0, -1., 1.)
                * self.bots.brains[&bot].kind.surprise.strength;

        let waiting = course.is_some_and(|view| view.waiting)
            && self.vehicles.powered_down.contains(&v.id)
            || self.bot_assembling_crew(bot, tick) && self.bot_coming_aboard(bot, v.id.0, tick);
        let toward = has_road.then(|| flat(points[1] - at));
        let stuck = self
            .bots
            .brains
            .get_mut(&bot)
            .unwrap()
            .drive_idle_ticks(at, toward, waiting, tick);
        let recovering = backing_up(stuck);

        // Lining up a jump is no time to change lanes.
        let (offset, follow) = if road.is_some() && has_road {
            self.bot_pass(bot, v, d, &points, tick, style)
        } else {
            (0., f32::INFINITY)
        };
        let rig = pilot::Rig {
            length,
            max_steering: d.max_steering,
            handling,
        };
        let mut drive = pilot::drive_rule(d, v.scale, &rig.handling);
        if matches!(
            behaviour,
            Behaviour::Fight | Behaviour::Chase | Behaviour::Search
        ) {
            drive.reverse_limit = REVERSE_DISTANCE;
        }
        let line;
        let mut gear = self.bots.brains[&bot].drive_gear;
        let pedals = if has_road {
            line = pilot::Line {
                points: &points,
                stops,
                pace: [None, None],
                offset,
            };
            let limit = pilot::speed_limit(&rig, &line, at, 1. + 0.12 * style).min(follow);
            Some(pilot::pedals(&rig, &pose, &line, &mut gear, &drive, limit))
        } else {
            None
        };
        self.bots.brains.get_mut(&bot).unwrap().drive_gear = gear;

        let looks = d.steering.toward_look;
        let previous = self.peers[&bot].input.yaw;
        let travel_sign = pedals.map_or(1., |p| p.travel_sign) * if recovering { -1. } else { 1. };
        input.pitch = 0.;
        input.right = 0.;
        input.yaw = previous;
        if let Some(p) = pedals {
            if looks {
                input.head_yaw = p.steer.clamp(
                    -bri_motor::player::MAX_FREELOOK,
                    bri_motor::player::MAX_FREELOOK,
                );
            } else {
                input.yaw = wrap(previous + p.turn);
            }
        }
        if recovering {
            // Back off; try another wheel each time it comes to this.
            let lock = [0., 1., -1.][(tick / VEHICLE_GIVE_UP) as usize % 3] * d.max_steering;
            if looks {
                input.head_yaw = lock;
            } else {
                input.yaw = wrap(previous + (lock - pose.steering).clamp(-0.05, 0.05));
            }
        }

        // What it would hit before it could stop: allies on foot always,
        // and the scenery on a path nobody has practised.
        let stopping = rig.handling.stopping(speed);
        let signed = flat(pose.velocity).dot(pose.forward());
        let rolling = if signed.abs() > 0.5 {
            signed.signum()
        } else {
            travel_sign
        };
        let travel = pose.forward() * rolling;
        let radius = width * 0.5;
        let nose = if rolling > 0. {
            -d.bounds_min[2]
        } else {
            d.bounds_max[2]
        } * v.scale;
        let ally = self.bot_ally_corridor(bot, v, at, travel, nose + stopping + ALLY_ROOM, radius);
        let wall = road.is_none()
            && !recovering
            && strike.is_none()
            && speed > STOPPED_SPEED
            && !self.bot_vehicle_clear(bot, v, travel, stopping);
        let obstacle = ally || wall;
        // Off a course nothing has proven the ground: never drive off it.
        let drop =
            road.is_none() && self.bot_vehicle_edge(v, at + travel * (stopping + radius), travel);
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        brain.edge_stop = (drop || brain.edge_stop) && road.is_none() && speed > STOPPED_SPEED;
        let edge = drop || brain.edge_stop;
        brain.sweep = (d.runover_damage > 0.0 && (speed > STOPPED_SPEED || has_road)).then(|| {
            super::claims::Harmed {
                way: super::claims::Space {
                    from: at,
                    to: at + travel * (nose + stopping + ALLY_ROOM),
                    radius,
                    spread: 0.0,
                },
                burst: None,
            }
        });
        if let Some(mut attempt) = judged {
            attempt.shift = offset;
            attempt.cap = follow;
            let controls = attempt.press(v, &points, &chassis);
            self.bots.brains.get_mut(&bot).unwrap().wheel.attempt =
                Some((points[1], Some(attempt), tick));
            input.jump = controls.brake || obstacle || waiting;
            input.forward = if input.jump { 0. } else { controls.throttle };
            input.yaw = wrap(previous + controls.look_delta[0]);
            return Driven {
                input,
                waypoint: Some(points[1]),
                obstacle,
                edge: false,
                planned: true,
                waiting,
                recovering,
                stuck,
            };
        }
        if recovering {
            // Stuck: whatever it was doing, start the move over afterwards.
            self.bots.brains.get_mut(&bot).unwrap().wheel.attempt = None;
        }
        let brake = obstacle
            || waiting
            || edge
            || if recovering {
                !pose.grounded || signed * travel_sign < -STOPPED_SPEED
            } else {
                pedals.is_none_or(|p| p.brake)
            };
        input.forward = if brake {
            0.
        } else if recovering {
            0.6 * travel_sign
        } else {
            pedals.map_or(0., |p| p.forward)
        };
        input.jump = brake;
        Driven {
            input,
            waypoint: has_road.then(|| points[1]),
            obstacle,
            edge,
            planned: judged.is_some(),
            waiting,
            recovering,
            stuck,
        }
    }

    /// Getting past a slower chassis ahead: the side to take and how far to
    /// shift the aim, or the speed to sit behind it at. A side must have
    /// floor under it and nobody already there.
    fn bot_pass(
        &mut self,
        bot: OwnerId,
        v: &VehicleSnapshot,
        d: &bri_vehicles::Definition,
        points: &[Vec3],
        tick: u64,
        style: f32,
    ) -> (f32, f32) {
        let at = Vec3::from(v.transform.position);
        let Some(axis) = flat(points[1] - at).try_normalize() else {
            return (0., f32::INFINITY);
        };
        let side = axis.cross(Vec3::Y);
        let size = (Vec3::from(d.bounds_max) - Vec3::from(d.bounds_min)) * v.scale;
        let speed = Vec3::from(v.velocity).dot(axis);
        // (ahead, to the side, speed along the road)
        let cars: Vec<(f32, f32, f32)> = self
            .bots
            .objects
            .iter()
            .filter(|o| o.id != v.id && !o.seats.is_empty())
            .filter_map(|o| {
                let delta = Vec3::from(o.transform.position) - at;
                (delta.y.abs() < size.y).then(|| {
                    (
                        delta.dot(axis),
                        delta.dot(side),
                        Vec3::from(o.velocity).dot(axis),
                    )
                })
            })
            .filter(|c| c.0 > -size.z && c.0 < size.z * 6. && c.1.abs() < size.x * 3.)
            .collect();
        let slower = cars
            .iter()
            .filter(|c| c.0 > 0. && c.1.abs() < size.x * 1.2 && c.2 < speed + 1.)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        let held = brain.wheel.pass.filter(|p| p.1 > tick).map(|p| p.0);
        if slower.is_none() && held.is_none() {
            return (0., f32::INFINITY);
        }
        let shift = size.x * 1.5;
        let open = |sign: f32| {
            let lane = sign * shift;
            !cars
                .iter()
                .any(|c| c.0 > -size.z && c.0 < size.z * 3. && (c.1 - lane).abs() < size.x)
                && [size.z, size.z * 3.].into_iter().all(|ahead| {
                    let over = at + axis * ahead + side * (lane + sign * size.x * 0.5);
                    self.world_ray(over + Vec3::Y * size.y, Vec3::NEG_Y, size.y * 2. + 1.)
                        .is_some()
                })
        };
        // A dare-devil takes the inside of the next turn; a careful driver
        // the outside, waiting for the leader to run wide.
        let turn = points.get(2).map_or(0., |p| flat(*p - points[1]).dot(side));
        let preferred = if let Some(held) = held {
            held
        } else if turn.abs() > size.x {
            turn.signum() * if style >= 0. { 1. } else { -1. }
        } else if let Some(c) = slower.filter(|c| c.1.abs() > 0.3) {
            -c.1.signum()
        } else if style >= 0. {
            1.
        } else {
            -1.
        };
        let chosen = [preferred, -preferred].into_iter().find(|&s| open(s));
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        match (chosen, slower) {
            (Some(sign), _) => {
                if slower.is_some() {
                    brain.wheel.pass = Some((sign, tick + 90));
                }
                (sign * shift, f32::INFINITY)
            }
            (None, Some(c)) => {
                brain.wheel.pass = None;
                (0., (c.2.max(0.) + c.0 - size.z * 1.5).max(0.))
            }
            (None, None) => (0., f32::INFINITY),
        }
    }
}
