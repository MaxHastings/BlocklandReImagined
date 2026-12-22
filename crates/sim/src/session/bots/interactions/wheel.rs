//! A bot at the wheel: what road it is on, how it gets past others, and
//! the pedals it presses (`pilot`). One driver for every mode; a mode
//! only says where to go.
use super::*;
use crate::reach::Handling;

/// How far along a navigation path a driver looks.
const PATH_AHEAD: usize = 24;
/// Forward speed above which a chassis is getting somewhere, not stuck.
const CRAWL: f32 = 4.;
/// Ticks spent backing away from a drop.
const RETREAT: u64 = 150;
/// A first stretch this long is road rather than a way out of a bay.
const FAR: f32 = 30.;
/// How near another chassis has to be for a driver to plan around it.
const NOTICE: f32 = 18.;

/// What the driver remembers between ticks.
#[derive(Default)]
pub(in crate::session::bots) struct Wheel {
    /// Backing away from a drop until this tick.
    retreat: u64,
    /// The course point it drives to, and where that leg set out from.
    leg: Option<(Vec3, Vec3, bool)>,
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
        // A way onward, or a declared jump, is road to be planned; a bare place
        // is somewhere to pull up.
        let road = course.filter(|view| view.exit.is_some() || view.launch.is_some());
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
        // Nothing but the objective's own place to head for.
        let mut bare = false;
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
            points.extend([from, view.point]);
            points.extend(view.exit);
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
            if points.len() == 1
                && let Some(p) = wanted.filter(|p| p.through.is_none())
            {
                points.push(p.feet);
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
                bare = true;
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
        // Its own nerve: how much it dares at a corner.
        let style =
            super::super::cadence::spread(bot, super::super::cadence::salt::DRIVING, 0, -1., 1.)
                * self.bots.brains[&bot].kind.surprise.strength;

        let running_up = self.bots.brains[&bot]
            .wheel
            .attempt
            .and_then(|a| a.1)
            .is_some_and(|a| a.backing() && !a.overdue());
        let jammed = !running_up
            && flat(pose.velocity).dot(pose.forward()) < CRAWL
            && backing_up(self.bots.brains[&bot].vehicle_headway.idle(tick));
        let judged = road
            .filter(|view| {
                // Getting out of a start bay is manoeuvring; a jump or a
                // long run is road from wherever the seat was taken.
                has_road
                    && !jammed
                    && (known_road || view.launch.is_some() || flat(points[1] - at).length() > FAR)
            })
            .and_then(|_| {
                let to = points[1];
                let others = self.bot_others(v, d, flat(to - at).length() + NOTICE);
                match self.bots.brains[&bot].wheel.attempt {
                    Some((at, attempt, since))
                        if at.distance(to) < 0.5
                            && attempt.map_or(tick < since + 60, |a| !a.overdue())
                            // Someone close by changes things: think again.
                            && (others.is_empty()
                                || attempt.is_some_and(|a| a.step.backs_up())
                                || tick < since + 90) =>
                    {
                        attempt
                    }
                    _ => {
                        let state = wheeled::State::of(v);
                        let answer = self.bot_plan_move(
                            bot,
                            &v.definition,
                            chassis,
                            state,
                            &points,
                            &others,
                            style,
                        );
                        match answer {
                            Some(answer) => {
                                let attempt = answer.map(|(step, ticks)| {
                                    wheeled::Attempt::new(step, pose.at, to).expecting(ticks)
                                });
                                self.bots.brains.get_mut(&bot).unwrap().wheel.attempt =
                                    Some((to, attempt, tick));
                                attempt
                            }
                            // Still thinking: carry on with what it was doing.
                            None => self.bots.brains[&bot]
                                .wheel
                                .attempt
                                .filter(|a| a.0.distance(to) < 0.5)
                                .and_then(|a| a.1),
                        }
                    }
                }
            });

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
        let recovering =
            !running_up && flat(pose.velocity).dot(pose.forward()) < CRAWL && backing_up(stuck);

        // Lining up a jump is no time to change lanes.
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
                direct: road.is_none() && (course.is_none() || bare),
                stops,
                pace: [None, None],
                offset: 0.,
            };
            let limit = pilot::speed_limit(&rig, &line, at, 1. + 0.12 * style);
            // Knowing no way along this stretch, feel along it: never
            // faster than it can turn and stop.
            let lost = self.bots.brains[&bot]
                .wheel
                .attempt
                .is_some_and(|a| a.0.distance(points[1]) < 0.5 && a.1.is_none());
            let limit = if lost {
                limit.min(drive.manoeuvre)
            } else {
                limit
            };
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
        // Allies on foot are braked for anywhere; scenery only on a path
        // nobody has rehearsed, along the arc it is turning on.
        let curvature = (v.angular_velocity[1] / speed.max(f32::EPSILON))
            .clamp(-1. / rig.handling.tightest, 1. / rig.handling.tightest);
        let reach = if recovering {
            stopping.max(ALLY_ROOM)
        } else {
            stopping
        };
        let obstacle = if judged.is_none() && road.is_none() {
            self.bot_vehicle_path_blocked(
                bot,
                v,
                travel,
                curvature,
                reach,
                (nose + stopping + ALLY_ROOM, radius, false),
            )
        } else {
            self.bot_ally_corridor(bot, v, at, travel, nose + stopping + ALLY_ROOM, radius)
        };
        // With no move in hand nothing has proven the ground: never drive
        // off it.
        let unproven = judged.is_none();
        let drop = unproven && self.bot_vehicle_edge(v, at + travel * (stopping + radius), travel);
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        brain.edge_stop = (drop || brain.edge_stop) && unproven && speed > STOPPED_SPEED;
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
            let controls = attempt.press(v, &points, &chassis);
            self.bots.brains.get_mut(&bot).unwrap().wheel.attempt =
                Some((points[1], Some(attempt), tick));
            input.jump = controls.brake || obstacle || waiting;
            input.forward = if input.jump { 0. } else { controls.throttle };
            input.yaw = wrap(previous + controls.look_delta[0]);
            input.pitch = (self.peers[&bot].input.pitch + controls.look_delta[1]).clamp(-1.4, 1.4);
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
        // Stopped at a drop with no way over it: give ground and look again,
        // rather than hang on the lip.
        if drop && speed < STOPPED_SPEED && !recovering {
            self.bots.brains.get_mut(&bot).unwrap().wheel.retreat = tick + RETREAT;
        }
        let behind = self.bot_vehicle_edge(
            v,
            at - pose.forward() * (rig.handling.stopping(speed) + radius * 2.),
            -pose.forward(),
        );
        if tick < self.bots.brains[&bot].wheel.retreat && !waiting {
            let wheel = &mut self.bots.brains.get_mut(&bot).unwrap().wheel;
            if behind {
                wheel.retreat = 0;
                input.forward = 0.;
                input.jump = true;
            } else {
                input.forward = -0.6;
                input.jump = false;
                input.yaw = wrap(previous - pose.steering.clamp(-0.05, 0.05));
            }
        }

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

    /// The chassis near enough to matter to the next moment's driving.
    fn bot_others(
        &self,
        v: &VehicleSnapshot,
        d: &bri_vehicles::Definition,
        stretch: f32,
    ) -> Vec<wheeled::Other> {
        let Some(world) = self.vehicles.world.as_ref() else {
            return Vec::new();
        };
        let at = Vec3::from(v.transform.position);
        let ahead = flat(Vec3::from(v.velocity)).normalize_or_zero();
        let height = d.bounds_max[1] - d.bounds_min[1];
        self.bots
            .objects
            .iter()
            .filter(|o| o.id != v.id && !o.seats.is_empty())
            .filter_map(|o| {
                let delta = Vec3::from(o.transform.position) - at;
                // Those behind are the ones who have to look out.
                // Something standing still blocks a landing from much further off.
                let still = flat(Vec3::from(o.velocity)).length() < STOPPED_SPEED;
                let near = delta.length() < if still { stretch } else { NOTICE }
                    && delta.y.abs() < height * v.scale * 6.
                    && flat(delta).dot(ahead) > -d.bounds_max[2] * v.scale;
                let other = world.definition_of(o.id).filter(|_| near)?;
                Some(wheeled::Other {
                    position: Vec3::from(o.transform.position),
                    rotation: glam::Quat::from_array(o.transform.rotation),
                    velocity: flat(Vec3::from(o.velocity)),
                    half: (Vec3::from(other.bounds_max) - Vec3::from(other.bounds_min))
                        * (o.scale * 0.5),
                })
            })
            .collect()
    }
}
