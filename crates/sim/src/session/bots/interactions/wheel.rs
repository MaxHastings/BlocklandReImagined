//! A bot at the wheel, the same for every mode: a mode only says where to
//! go. Each tick it works out the way ahead (`Way`), decides on exactly one
//! thing to be doing (`Act`), and presses a driver's controls for it.
//!
//! A road, the mode's own or the few points it names, is read as a `course`
//! and driven as it lies. A walking path or a bare place is not road: there
//! the driver watches the ground, stops at drops and backs off them.
use super::course::Course;
use super::*;
use crate::reach::Handling;
use std::sync::Arc;

/// How far along a walking path a driver looks.
const PATH_AHEAD: usize = 24;
/// Forward speed under which a chassis may be called stuck.
const CRAWL: f32 = 4.;
/// Ticks spent backing away from a drop before looking again.
const RETREAT: u64 = 150;

/// What the driver remembers between ticks.
#[derive(Default)]
pub(in crate::session::bots) struct Wheel {
    /// The course point it drives to and where that stretch set out from.
    leg: Option<(Vec3, Vec3)>,
    /// The mode's road it is on, and where along it.
    station: Option<(u64, usize)>,
    /// Braking to rest for a drop ahead: once begun it is finished.
    braking_for_drop: bool,
    /// Backing away from a drop until this tick.
    retreat: u64,
}

impl Wheel {
    /// Where the stretch to `to` set out from.
    fn stretch(&mut self, to: Vec3, at: Vec3) -> Vec3 {
        match self.leg {
            Some((point, from)) if point.distance(to) < 0.5 => from,
            previous => {
                let from = previous.map_or(at, |(point, _)| point);
                self.leg = Some((to, from));
                from
            }
        }
    }
}

/// Where this tick's driving is headed.
enum Way {
    /// A road, and where along it the chassis is. `trusted` when the mode
    /// laid it, so the ground under it needs no watching.
    Road {
        course: Arc<Course>,
        here: usize,
        /// It has run past `to` without reaching it.
        passed: bool,
        to: Vec3,
        trusted: bool,
    },
    /// A walking path or a bare place, steered at point by point, pulling up
    /// where it ends when `stops`.
    Walk { to: Option<Vec3>, stops: bool },
}

impl Way {
    fn to(&self) -> Option<Vec3> {
        match self {
            Way::Road { to, .. } => Some(*to),
            Way::Walk { to, .. } => *to,
        }
    }
}

/// The one thing a driver does in a tick.
enum Act {
    /// Steer the way.
    Steer(pilot::Pedals),
    /// Brake, keeping the wheel where the way wants it.
    Hold(Option<pilot::Pedals>),
    /// Give ground away from a drop.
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
        let way = self.bot_way(&s, strike);
        let to = way.to();
        let trusted = matches!(way, Way::Road { trusted: true, .. });
        let waiting = s.course().is_some_and(|view| view.waiting)
            && self.vehicles.powered_down.contains(&s.v.id)
            || self.bot_assembling_crew(s.bot, s.tick)
                && self.bot_coming_aboard(s.bot, s.v.id.0, s.tick);
        let brain = self.bots.brains.get_mut(&s.bot).unwrap();
        let stuck = brain.drive_idle_ticks(at, to.map(|to| flat(to - at)), waiting, s.tick);
        let recovering = signed < CRAWL && backing_up(stuck);

        let rig = pilot::Rig {
            length: s.size().z,
            max_steering: s.d.max_steering,
            handling: s.handling.clone(),
        };
        let pedals = self.bot_steer(&s, &rig, &way, &pose, strike);

        // Which way it is about to roll.
        let intended = pedals.map_or(1., |p| p.travel_sign) * if recovering { -1. } else { 1. };
        let rolling = if signed.abs() > 0.5 {
            signed.signum()
        } else {
            intended
        };
        let travel = pose.forward() * rolling;
        let radius = s.size().x * 0.5;
        let nose = if rolling > 0. {
            -s.d.bounds_min[2]
        } else {
            s.d.bounds_max[2]
        } * s.v.scale;
        let stopping = rig.handling.stopping(speed);
        let ally_reach = nose + stopping + ALLY_ROOM;

        // Allies on foot are braked for anywhere; scenery only off a road,
        // along the arc it is turning on.
        let obstacle = if matches!(way, Way::Walk { .. }) {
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
        let drop =
            !trusted && self.bot_vehicle_edge(s.v, at + travel * (stopping + radius), travel);
        let shut_behind = !trusted && {
            let back = -pose.forward();
            self.bot_vehicle_edge(s.v, at + back * (stopping + radius * 2.), back)
        };
        let brain = self.bots.brains.get_mut(&s.bot).unwrap();
        brain.wheel.braking_for_drop =
            !trusted && (drop || brain.wheel.braking_for_drop) && speed > STOPPED_SPEED;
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
        self.bot_press(&s, &pose, act, &mut input);

        Driven {
            input,
            waypoint: to,
            obstacle,
            edge,
            planned: trusted,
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

    /// The way ahead: the mode's road, else the points a course names, else
    /// the path navigation found.
    fn bot_way(&mut self, s: &Seat<'_>, strike: Option<Vec3>) -> Way {
        let at = Vec3::from(s.v.transform.position);
        let course = s.course();
        if let Some(view) = course {
            // A track that carries its road is driven by it.
            if let Some(id) = view.road
                && let Some(road) = self.bots.roads.course(id, s.v, &s.handling, s.d.gravity())
            {
                let wheel = &mut self.bots.brains.get_mut(&s.bot).unwrap().wheel;
                let here = wheel.station.filter(|(on, _)| *on == id).map(|(_, at)| at);
                let here = road.locate(here, at);
                wheel.station = Some((id, here));
                return Way::Road {
                    passed: here > road.passing(view.point) + 1,
                    course: road,
                    here,
                    to: view.point,
                    trusted: true,
                };
            }
            // A way onward, or a declared jump, is road too.
            if view.exit.is_some() || view.launch.is_some() {
                let brain = self.bots.brains.get_mut(&s.bot).unwrap();
                let mut points = vec![brain.wheel.stretch(view.point, at), view.point];
                points.extend(view.exit);
                points.extend(view.lookahead.iter().flatten().copied());
                let road = Arc::new(Course::new(&points, &s.handling, s.d.gravity(), false));
                return Way::Road {
                    passed: false,
                    here: road.locate(None, at),
                    course: road,
                    to: view.point,
                    trusted: true,
                };
            }
        }
        let brain = &self.bots.brains[&s.bot];
        let mut points: Vec<Vec3> = brain
            .plan
            .iter()
            .take(PATH_AHEAD)
            .take_while(|p| p.through.is_none())
            .map(|p| p.feet)
            // Points under the chassis steer nothing.
            .skip_while(|p| flat(*p - at).length() < s.size().x)
            .collect();
        // A course reached by a walking path pulls up at the path's end.
        if course.is_some() && !points.is_empty() {
            let to = points[0];
            points.insert(0, at);
            let road = Arc::new(Course::new(
                &points,
                &s.handling,
                s.d.gravity(),
                strike.is_none(),
            ));
            return Way::Road {
                passed: false,
                here: road.locate(None, at),
                course: road,
                to,
                trusted: false,
            };
        }
        let to = points
            .first()
            .copied()
            .or_else(|| s.wanted.filter(|p| p.through.is_none()).map(|p| p.feet))
            .or(strike)
            // Nothing but the objective's own place to head for.
            .or_else(|| course.map(|view| view.point));
        Way::Walk {
            to,
            stops: strike.is_none(),
        }
    }

    /// A driver's own daring at bends.
    fn bot_nerve(&self, bot: OwnerId) -> f32 {
        super::super::cadence::spread(bot, super::super::cadence::salt::DRIVING, 0, -1., 1.)
            * self.bots.brains[&bot].kind.surprise.strength
    }

    /// Where to steer and how hard to press, for the way ahead.
    fn bot_steer(
        &mut self,
        s: &Seat<'_>,
        rig: &pilot::Rig,
        way: &Way,
        pose: &pilot::Pose6,
        strike: Option<Vec3>,
    ) -> Option<pilot::Pedals> {
        let mut drive = pilot::drive_rule(s.d, s.v.scale, &rig.handling);
        if matches!(
            s.behaviour,
            Behaviour::Fight | Behaviour::Chase | Behaviour::Search
        ) {
            drive.reverse_limit = REVERSE_DISTANCE;
        }
        let mut gear = self.bots.brains[&s.bot].drive_gear;
        let (target, limit) = match way {
            Way::Road {
                course,
                here,
                passed,
                to,
                ..
            } => {
                // A road is never backed along: facing the wrong way, it is
                // turned round on.
                drive.reverse_limit = 0.;
                let speed = flat(pose.velocity).length();
                // The boldest takes bends as fast as the chassis was
                // measured to, the most careful well under it.
                let verve = 0.9 + 0.1 * self.bot_nerve(s.bot).clamp(-1., 1.);
                if *passed {
                    // Missed: go back for it, as tight as it turns.
                    (*to, drive.manoeuvre)
                } else {
                    let target = course.ahead(*here, pilot::reach(rig, speed));
                    // Off its line, the turn back may be tighter than the
                    // road's own: no faster than that turn can be taken.
                    let delta = flat(target - pose.at);
                    let off = wrap(yaw_to(delta) - pose.heading).sin().abs();
                    let turn = delta.length() / (2. * off).max(1e-3);
                    let held = rig.handling.arc_speed(turn).max(drive.manoeuvre);
                    (target, (course.speed(*here) * verve).min(held))
                }
            }
            // Steered point by point, as tight a turn as it takes, pulling up
            // where it ends.
            Way::Walk { to, stops } => {
                let to = (*to)?;
                let delta = flat(to - pose.at);
                let error = wrap(yaw_to(delta) - pose.heading);
                let (_, heading) =
                    crate::route::gear(&drive, error, delta.length(), gear).steer(error);
                let end = if !*stops || strike.is_some() {
                    f32::INFINITY
                } else {
                    self.bots.brains[&s.bot]
                        .plan
                        .last()
                        .map_or(delta.length(), |p| flat(p.feet - pose.at).length())
                };
                let limit =
                    crate::route::pace(&rig.handling, &drive, gear, heading, delta.length())
                        .max(2.)
                        .min(rig.handling.stopping_speed(end).max(2.));
                (to, limit)
            }
        };
        let pedals = pilot::pedals(rig, pose, target, &mut gear, &drive, limit);
        self.bots.brains.get_mut(&s.bot).unwrap().drive_gear = gear;
        Some(pedals)
    }

    /// Turn what was decided into a driver's controls.
    fn bot_press(&mut self, s: &Seat<'_>, pose: &pilot::Pose6, act: Act, input: &mut MoveInput) {
        let previous = self.peers[&s.bot].input.yaw;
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
}
