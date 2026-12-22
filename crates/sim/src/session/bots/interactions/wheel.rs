//! A bot at the wheel, the same for every mode: a mode only says where to
//! go. Each tick it works out the road ahead (`Road`), decides on exactly
//! one thing to be doing (`Act`), and presses a driver's controls for it.
//!
//! On a road with a rehearsed move (`planner`) it follows the move. Without
//! one it steers by eye (`pilot`) and trusts nothing: it stops at drops,
//! backs off them, and backs out of jams.
use super::*;
use crate::reach::Handling;

/// How far along a walking path a driver looks.
const PATH_AHEAD: usize = 24;
/// Forward speed under which a chassis may be called stuck.
const CRAWL: f32 = 4.;
/// Ticks spent backing away from a drop before looking again.
const RETREAT: u64 = 150;
/// A first stretch this long is road rather than a way out of a bay.
const FAR: f32 = 30.;
/// How near a moving chassis has to be to matter to a plan.
const NOTICE: f32 = 18.;
/// How often a move is thought over while others are near.
const RECONSIDER: u64 = 90;
/// How long "no way found" stands before it is asked again.
const ASK_AGAIN: u64 = 60;

/// What the driver remembers between ticks.
#[derive(Default)]
pub(in crate::session::bots) struct Wheel {
    /// The course point it drives to, where that stretch set out from, and
    /// whether that start was itself a course point.
    leg: Option<(Vec3, Vec3, bool)>,
    plan: Option<Plan>,
    /// Where it is along the track's line.
    station: usize,
    /// Braking to rest for a drop ahead: once begun it is finished.
    braking_for_drop: bool,
    /// Backing away from a drop until this tick.
    retreat: u64,
}

/// What the planner last said about the stretch to `to`.
#[derive(Clone, Copy)]
struct Plan {
    to: Vec3,
    /// The move being made; `None` when nothing tried gets through.
    attempt: Option<wheeled::Attempt>,
    since: u64,
}

impl Wheel {
    /// The start of the stretch to `to`, and whether it is a stretch of road
    /// rather than the way from wherever the seat was taken.
    fn stretch(&mut self, to: Vec3, at: Vec3) -> (Vec3, bool) {
        match self.leg {
            Some((point, from, road)) if point.distance(to) < 0.5 => (from, road),
            previous => {
                let from = previous.map_or(at, |(point, ..)| point);
                self.leg = Some((to, from, previous.is_some()));
                (from, previous.is_some())
            }
        }
    }

    fn plan_for(&self, to: Vec3) -> Option<Plan> {
        self.plan.filter(|p| p.to.distance(to) < 0.5)
    }
}

/// Where this tick's driving is headed.
struct Road {
    /// `points[0]` is where the stretch in hand set out from, `points[1]`
    /// what it drives to, the rest what follows.
    points: Vec<Vec3>,
    kind: Kind,
}

#[derive(Clone, Copy)]
enum Kind {
    /// A mode's road, or a declared jump: something to rehearse. `proven`
    /// when the stretch in hand is road and not the way out of a bay.
    Course { proven: bool, jump: bool },
    /// A walking path or a bare destination, steered by eye.
    Path {
        /// Pull up where it ends.
        stops: bool,
        /// Steer straight at the next point, as a walking path is driven.
        direct: bool,
    },
}

/// The one thing a driver does in a tick.
enum Act {
    /// Follow the track's proven line, with these keys and mouse.
    Line(MoveInput),
    /// Follow the rehearsed move.
    Move(wheeled::Attempt),
    /// Steer the line by eye.
    Steer(pilot::Pedals),
    /// Brake, keeping the wheel where the line wants it.
    Hold(Option<pilot::Pedals>),
    /// Give ground away from a drop with no way over it.
    Retreat,
    /// Back out of a jam, a different lock each time.
    Unstick(pilot::Pedals),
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

impl Seat<'_> {
    fn size(&self) -> Vec3 {
        (Vec3::from(self.d.bounds_max) - Vec3::from(self.d.bounds_min)) * self.v.scale
    }

    /// The objective this seat drives for, if it does.
    fn course(&self) -> Option<objectives::View> {
        self.objective
            .filter(|view| view.drive == Some((self.v.id.0, self.seat)))
    }
}

impl Session {
    pub(super) fn bot_drive(&mut self, s: Seat<'_>, mut input: MoveInput) -> Driven {
        let pose = pilot::Pose6::of(s.v);
        let (at, speed) = (pose.at, flat(pose.velocity).length());
        let signed = flat(pose.velocity).dot(pose.forward());
        let strike = self.bot_strike(&s);
        let road = self.bot_road(&s, strike);
        let to = road.points.get(1).copied();

        let waiting = s.course().is_some_and(|view| view.waiting)
            && self.vehicles.powered_down.contains(&s.v.id)
            || self.bot_assembling_crew(s.bot, s.tick)
                && self.bot_coming_aboard(s.bot, s.v.id.0, s.tick);
        let brain = self.bots.brains.get_mut(&s.bot).unwrap();
        let stuck = brain.drive_idle_ticks(at, to.map(|to| flat(to - at)), waiting, s.tick);
        // A run-up gives ground on purpose, and a kart under way is not
        // stuck, whatever the clock says.
        let running_up = brain
            .wheel
            .plan
            .and_then(|p| p.attempt)
            .is_some_and(|a| a.backing() && !a.overdue());
        let recovering = !running_up && signed < CRAWL && backing_up(stuck);
        if recovering {
            // Whatever it was doing did not work: start it over afterwards.
            brain.wheel.plan = None;
        }

        let chassis = wheeled::Chassis {
            width: s.size().x,
            top: s.handling.top,
            max_steering: s.d.max_steering,
            scale: s.v.scale,
        };
        // A track that carries its road is driven by its line, and by
        // nothing else: while it is being proven, the driver waits.
        let carried = s.course().and_then(|view| view.road);
        let line = carried.and_then(|id| self.bot_line(s.bot, id, s.v, chassis, &s.handling));
        let held = self.peers[&s.bot].input;
        let on_line = line.filter(|_| !recovering).map(|line| {
            let wheel = &mut self.bots.brains.get_mut(&s.bot).unwrap().wheel;
            wheel.station = line.locate(wheel.station, at);
            line.follow(s.v, wheel.station, &chassis, &held)
        });
        let following = if recovering || carried.is_some() {
            None
        } else {
            self.bot_move_for(&s, &road, &pose, chassis)
        };

        let rig = pilot::Rig {
            length: s.size().z,
            max_steering: s.d.max_steering,
            handling: s.handling.clone(),
        };
        let pedals = to
            .filter(|_| following.is_none() && on_line.is_none())
            .map(|to| self.bot_steer(&s, &rig, &road, &pose, to, strike));

        // Which way it is about to roll.
        let intended = pedals.map_or(1., |p| p.travel_sign) * if recovering { -1. } else { 1. };
        let rolling = if signed.abs() > 0.5 {
            signed.signum()
        } else {
            intended
        };
        let travel = pose.forward() * rolling;
        let radius = chassis.width * 0.5;
        let nose = if rolling > 0. {
            -s.d.bounds_min[2]
        } else {
            s.d.bounds_max[2]
        } * s.v.scale;
        let stopping = rig.handling.stopping(speed);
        let ally_reach = nose + stopping + ALLY_ROOM;

        // Allies on foot are braked for anywhere; scenery only on a path
        // nobody rehearses, along the arc it is turning on.
        let obstacle = if following.is_none() && on_line.is_none() && matches!(road.kind, Kind::Path { .. }) {
            let curvature = (s.v.angular_velocity[1] / speed.max(f32::EPSILON))
                .clamp(-1. / rig.handling.tightest, 1. / rig.handling.tightest);
            let reach = if recovering {
                stopping.max(ALLY_ROOM)
            } else {
                stopping
            };
            self.bot_vehicle_path_blocked(
                s.bot,
                s.v,
                travel,
                curvature,
                reach,
                (ally_reach, radius, false),
            )
        } else {
            self.bot_ally_corridor(s.bot, s.v, at, travel, ally_reach, radius)
        };
        // With no move in hand nothing has proven the ground.
        let drop = following.is_none()
            && on_line.is_none()
            && self.bot_vehicle_edge(s.v, at + travel * (stopping + radius), travel);
        let shut_behind = following.is_none() && on_line.is_none() && {
            let back = -pose.forward();
            self.bot_vehicle_edge(s.v, at + back * (stopping + radius * 2.), back)
        };
        let brain = self.bots.brains.get_mut(&s.bot).unwrap();
        brain.wheel.braking_for_drop =
            following.is_none() && (drop || brain.wheel.braking_for_drop) && speed > STOPPED_SPEED;
        let edge = drop || brain.wheel.braking_for_drop;
        // Stopped on the lip: give ground and look again.
        if drop && speed < STOPPED_SPEED && !recovering {
            brain.wheel.retreat = s.tick + RETREAT;
        }
        if shut_behind {
            brain.wheel.retreat = 0;
        }
        let retreating = s.tick < brain.wheel.retreat;
        brain.sweep =
            (s.d.runover_damage > 0.0 && (speed > STOPPED_SPEED || to.is_some())).then(|| {
                super::claims::Harmed {
                    way: super::claims::Space {
                        from: at,
                        to: at + travel * ally_reach,
                        radius,
                        spread: 0.0,
                    },
                    burst: None,
                }
            });

        let act = if waiting {
            Act::Hold(pedals)
        } else if let Some(controls) = on_line {
            Act::Line(controls)
        } else if let Some(attempt) = following {
            Act::Move(attempt)
        } else if retreating {
            Act::Retreat
        } else {
            match pedals {
                Some(p) if recovering => {
                    let still_rolling_on = signed * -p.travel_sign < -STOPPED_SPEED;
                    if obstacle || edge || !pose.grounded || still_rolling_on {
                        Act::Hold(Some(p))
                    } else {
                        Act::Unstick(p)
                    }
                }
                Some(p) if !(obstacle || edge || p.brake) => Act::Steer(p),
                p => Act::Hold(p),
            }
        };
        self.bot_press(&s, &pose, act, obstacle, &road, chassis, &mut input);

        Driven {
            input,
            waypoint: to,
            obstacle,
            edge,
            planned: following.is_some() || on_line.is_some(),
            waiting,
            recovering,
            stuck,
        }
    }

    /// A chassis that runs over the enemy it fights on foot is the blow
    /// itself: where that enemy stands.
    fn bot_strike(&self, s: &Seat<'_>) -> Option<Vec3> {
        let target = self.bots.brains[&s.bot].target?;
        let fighting = matches!(s.behaviour, Behaviour::Fight | Behaviour::Chase)
            && s.d.runover_damage > 0.0
            && self.mounted(target).is_none()
            && self.can_damage_player(s.bot, target, false);
        let peer = self
            .peers
            .get(&target)
            .filter(|p| fighting && p.combat.alive)?;
        let feet = Vec3::from(peer.player.state().feet);
        self.bot_vehicle_reaches_player(s.v, target, feet)
            .then_some(feet)
    }

    /// The road: a course's own points, else the path navigation found.
    fn bot_road(&mut self, s: &Seat<'_>, strike: Option<Vec3>) -> Road {
        let at = Vec3::from(s.v.transform.position);
        let course = s.course();
        // A way onward, or a declared jump, is road; a bare place is
        // somewhere to pull up.
        if let Some(view) = course.filter(|v| v.exit.is_some() || v.launch.is_some()) {
            let brain = self.bots.brains.get_mut(&s.bot).unwrap();
            let (from, proven) = brain.wheel.stretch(view.point, at);
            let mut points = vec![from, view.point];
            points.extend(view.exit);
            points.extend(view.lookahead.iter().flatten().copied());
            let jump = view.launch.is_some();
            return Road {
                points,
                kind: Kind::Course { proven, jump },
            };
        }
        let brain = &self.bots.brains[&s.bot];
        let mut points = vec![at];
        points.extend(
            brain
                .plan
                .iter()
                .take(PATH_AHEAD)
                .take_while(|p| p.through.is_none())
                .map(|p| p.feet)
                // Points under the chassis steer nothing.
                .skip_while(|p| flat(*p - at).length() < s.size().x),
        );
        if points.len() == 1 {
            points.extend(s.wanted.filter(|p| p.through.is_none()).map(|p| p.feet));
        }
        if points.len() == 1 {
            points.extend(strike);
        }
        // Nothing but the objective's own place to head for.
        let bare = points.len() == 1 && course.is_some();
        if bare {
            points.extend(course.map(|view| view.point));
        }
        Road {
            points,
            kind: Kind::Path {
                stops: strike.is_none(),
                direct: course.is_none() || bare,
            },
        }
    }

    /// The rehearsed move for the stretch in hand, asking the planner for a
    /// new one when this one is spent or the road around it has changed.
    fn bot_move_for(
        &mut self,
        s: &Seat<'_>,
        road: &Road,
        pose: &pilot::Pose6,
        chassis: wheeled::Chassis,
    ) -> Option<wheeled::Attempt> {
        let Kind::Course { proven, jump } = road.kind else {
            return None;
        };
        let to = *road.points.get(1)?;
        let stretch = flat(to - pose.at).length();
        // Getting out of a start bay is manoeuvring.
        if !(proven || jump || stretch > FAR) {
            return None;
        }
        let others = self.bot_others(s, stretch + NOTICE);
        let held = self.bots.brains[&s.bot].wheel.plan_for(to);
        let keep = held.filter(|held| {
            // Nothing can be started in mid-air.
            !pose.grounded
                || match held.attempt {
                    None => s.tick < held.since + ASK_AGAIN,
                    // A run-up is seen through; otherwise someone close by
                    // is reason to think again.
                    Some(a) => {
                        !a.overdue()
                            && (others.is_empty()
                                || a.step.backs_up()
                                || s.tick < held.since + RECONSIDER)
                    }
                }
        });
        if let Some(plan) = keep {
            return plan.attempt;
        }
        // Its own nerve: how it treats the others.
        let temper = self.bot_nerve(s.bot);
        let state = wheeled::State::of(s.v);
        let Some(answer) = self.bot_plan_move(
            s.bot,
            &s.v.definition,
            chassis,
            state,
            &road.points,
            &others,
            temper,
        ) else {
            // Still thinking: carry on with what it was doing.
            return held?.attempt;
        };
        let attempt =
            answer.map(|(step, ticks)| wheeled::Attempt::new(step, pose.at, to).expecting(ticks));
        self.bots.brains.get_mut(&s.bot).unwrap().wheel.plan = Some(Plan {
            to,
            attempt,
            since: s.tick,
        });
        attempt
    }

    /// A driver's own daring, at corners and among others.
    fn bot_nerve(&self, bot: OwnerId) -> f32 {
        super::super::cadence::spread(bot, super::super::cadence::salt::DRIVING, 0, -1., 1.)
            * self.bots.brains[&bot].kind.surprise.strength
    }

    /// Steer the road by eye.
    fn bot_steer(
        &mut self,
        s: &Seat<'_>,
        rig: &pilot::Rig,
        road: &Road,
        pose: &pilot::Pose6,
        to: Vec3,
        strike: Option<Vec3>,
    ) -> pilot::Pedals {
        let mut drive = pilot::drive_rule(s.d, s.v.scale, &rig.handling);
        if matches!(
            s.behaviour,
            Behaviour::Fight | Behaviour::Chase | Behaviour::Search
        ) {
            drive.reverse_limit = REVERSE_DISTANCE;
        }
        let (stops, direct) = match road.kind {
            Kind::Course { .. } => (false, false),
            Kind::Path { stops, direct } => (stops, direct),
        };
        let line = pilot::Line {
            points: &road.points,
            stops,
            direct,
        };
        let mut gear = self.bots.brains[&s.bot].drive_gear;
        let limit = match road.kind {
            // A walking path is steered point by point, as tight a turn as
            // it takes, pulling up where it ends.
            Kind::Path { .. } => {
                let delta = flat(to - pose.at);
                let error = wrap(yaw_to(delta) - pose.heading);
                let (_, heading) =
                    crate::route::gear(&drive, error, delta.length(), gear).steer(error);
                let end = if strike.is_some() {
                    f32::INFINITY
                } else {
                    self.bots.brains[&s.bot]
                        .plan
                        .last()
                        .map_or(delta.length(), |p| flat(p.feet - pose.at).length())
                };
                crate::route::pace(&rig.handling, &drive, gear, heading, delta.length())
                    .max(2.)
                    .min(rig.handling.stopping_speed(end).max(2.))
            }
            Kind::Course { .. } => {
                let verve = 1. + 0.12 * self.bot_nerve(s.bot);
                let limit = pilot::speed_limit(rig, &line, pose.at, verve);
                // Knowing no way along this stretch, feel along it.
                let lost = self.bots.brains[&s.bot]
                    .wheel
                    .plan_for(to)
                    .is_some_and(|p| p.attempt.is_none());
                if lost {
                    limit.min(drive.manoeuvre)
                } else {
                    limit
                }
            }
        };
        let pedals = pilot::pedals(rig, pose, &line, &mut gear, &drive, limit);
        self.bots.brains.get_mut(&s.bot).unwrap().drive_gear = gear;
        pedals
    }

    /// Turn what was decided into a driver's controls.
    #[allow(clippy::too_many_arguments)]
    fn bot_press(
        &mut self,
        s: &Seat<'_>,
        pose: &pilot::Pose6,
        act: Act,
        obstacle: bool,
        road: &Road,
        chassis: wheeled::Chassis,
        input: &mut MoveInput,
    ) {
        let previous = self.peers[&s.bot].input.yaw;
        let held_pitch = self.peers[&s.bot].input.pitch;
        input.yaw = previous;
        input.pitch = 0.;
        input.right = 0.;
        input.forward = 0.;
        input.jump = false;
        // Steer to a wanted lock, by mouse or by look.
        let looks = s.d.steering.toward_look;
        let steer = |input: &mut MoveInput, lock: f32, turn: f32| {
            if looks {
                input.head_yaw = lock.clamp(
                    -bri_motor::player::MAX_FREELOOK,
                    bri_motor::player::MAX_FREELOOK,
                );
            } else {
                input.yaw = wrap(previous + turn);
            }
        };
        let toward = |lock: f32| (lock - pose.steering).clamp(-0.05, 0.05);
        match act {
            Act::Line(keys) => {
                input.yaw = keys.yaw;
                input.pitch = keys.pitch;
                input.head_yaw = keys.head_yaw;
                input.jump = keys.jump || obstacle;
                if !input.jump {
                    input.forward = keys.forward;
                }
            }
            Act::Move(mut attempt) => {
                let controls = attempt.press(s.v, &road.points, &chassis);
                // Where the move has got to is what is remembered.
                if let Some(plan) = self
                    .bots
                    .brains
                    .get_mut(&s.bot)
                    .unwrap()
                    .wheel
                    .plan
                    .as_mut()
                {
                    plan.attempt = Some(attempt);
                }
                input.yaw = wrap(previous + controls.look_delta[0]);
                input.pitch = (held_pitch + controls.look_delta[1]).clamp(-1.4, 1.4);
                input.jump = controls.brake || obstacle;
                if !input.jump {
                    input.forward = controls.throttle;
                }
            }
            Act::Steer(p) => {
                steer(input, p.steer, p.turn);
                input.forward = p.forward;
            }
            Act::Hold(p) => {
                if let Some(p) = p {
                    steer(input, p.steer, p.turn);
                }
                input.jump = true;
            }
            Act::Retreat => {
                steer(input, 0., toward(0.));
                input.forward = -0.6;
            }
            Act::Unstick(p) => {
                let turn = (s.tick / VEHICLE_GIVE_UP) as usize % 3;
                let lock = [0., 1., -1.][turn] * s.d.max_steering;
                steer(input, lock, toward(lock));
                input.forward = -0.6 * p.travel_sign;
            }
        }
    }

    /// The chassis near enough to matter to a plan: moving ones close by,
    /// still ones anywhere along the stretch.
    fn bot_others(&self, s: &Seat<'_>, stretch: f32) -> Vec<wheeled::Other> {
        let Some(world) = self.vehicles.world.as_ref() else {
            return Vec::new();
        };
        let at = Vec3::from(s.v.transform.position);
        let ahead = flat(Vec3::from(s.v.velocity)).normalize_or_zero();
        self.bots
            .objects
            .iter()
            .filter(|o| o.id != s.v.id && !o.seats.is_empty())
            .filter_map(|o| {
                let delta = Vec3::from(o.transform.position) - at;
                let velocity = flat(Vec3::from(o.velocity));
                let still = velocity.length() < STOPPED_SPEED;
                let near = delta.length() < if still { stretch } else { NOTICE }
                    && delta.y.abs() < s.size().y * 6.
                    // Those behind are the ones who have to look out.
                    && flat(delta).dot(ahead) > -s.d.bounds_max[2] * s.v.scale;
                let other = world.definition_of(o.id).filter(|_| near)?;
                Some(wheeled::Other {
                    position: Vec3::from(o.transform.position),
                    rotation: glam::Quat::from_array(o.transform.rotation),
                    velocity: if still { Vec3::ZERO } else { velocity },
                    half: (Vec3::from(other.bounds_max) - Vec3::from(other.bounds_min))
                        * (o.scale * 0.5),
                })
            })
            .collect()
    }
}
