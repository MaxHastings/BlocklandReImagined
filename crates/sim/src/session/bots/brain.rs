//! What one bot keeps from tick to tick, and the goals, leash and memory in it.
use super::*;

/// A bot that saw an enemy, or was hurt, tells its side where.
pub(super) struct Alert {
    pub(super) from: OwnerId,
    /// Where the enemy was.
    pub(super) knowledge: Knowledge,
    /// How far it is heard: the warner's sight.
    pub(super) reach: f32,
}
/// Evidence keeps its subject and observation time when shared. No receiver
/// can extend it by relaying or look up an unseen subject's current transform.
#[derive(Clone, Copy, Debug)]
pub(super) struct Knowledge {
    pub(super) subject: OwnerId,
    pub(super) at: Vec3,
    pub(super) observed: u64,
    pub(super) expires: u64,
}
pub(super) struct Brain {
    /// The vehicle spawn brick that made it; `None` for a bot the rules
    /// added (`Bots::by_rules`).
    pub(super) brick: Option<BrickId>,
    /// Shared, so reading it each tick copies nothing.
    pub(super) kind: std::sync::Arc<BotKind>,
    /// Where it strolls around: its brick, or for a rules bot wherever it
    /// last stood idle.
    pub(super) home: Vec3,
    /// `home` as seen from where it stands: carried with it through every
    /// opening it goes through, so how far it strayed is how far it walked.
    pub(super) leash: Vec3,
    /// Spawner policy survives a change of creature kind (infection).
    pub(super) return_home: bool,
    pub(super) auto_respawn: bool,
    /// An authored encounter may direct idle movement toward eligible players.
    pub(super) seek_players_when_idle: bool,
    pub(super) idle_seek_active: bool,
    /// The last trip through a portal (`Session::crossings`) it took
    /// account of.
    pub(super) crossed: u64,
    /// The rules hold its brain still (`rest_bot`).
    pub(super) resting: bool,
    pub(super) rules_locomotion: bool,
    /// A rule holds its facing too (`set_bot_facing`): what a held-still
    /// bot keeps turning toward; re-resolved each tick for a moving object.
    pub(super) rules_facing: Option<FacingTarget>,
    /// A rules bot came back to life: where it stands next is its home.
    pub(super) rehome: bool,
    pub(super) sequence: u64,
    pub(super) rng: u64,
    /// Where it is going and how.
    pub(super) goal: Option<Goal>,
    pub(super) plan: Vec<Waypoint>,
    /// The walk it was on when its goal moved: kept while the route to the
    /// new goal is searched, when it heads that way, so a goal that moves
    /// on (the next search spot, a chase's runner) never stops it dead.
    pub(super) bridge: Option<Waypoint>,
    /// Routes and unfinished searches belong to the body that planned them.
    /// Boarding, changing control seats, dismounting or changing a body must
    /// not reuse a pedestrian jump/crawl route for a chassis (or the reverse).
    pub(super) path_body: Option<Body>,
    pub(super) driving: Option<BotDriving>,
    /// A collision-checked straight departure into the conservative drive grid.
    pub(super) drive_departure: Option<Vec3>,
    /// Keep one side while walking around a moving chassis. A changing
    /// grid waypoint must not reverse that local detour every tick.
    pub(super) vehicle_detour: Option<(u64, f32)>,
    pub(super) search: Option<Search>,
    /// Geometry that supported the last negative routing decision.
    pub(super) blocked_region: Option<(Vec3, Vec3)>,
    /// The goal's plan is walked (or none exists): no new search until the
    /// goal changes or the bot gets stuck.
    pub(super) settled: bool,
    /// An empty/finished route is evidence about this pose. An impulse,
    /// moving support or fall can make a new approach possible without
    /// changing the goal or body.
    pub(super) path_stop: Option<(Vec3, u64)>,
    pub(super) partial_route: Option<PartialRoute>,
    pub(super) breach: breach::State,
    /// Where the best route home ended short of home and the bot stood at its
    /// end: going home from there is no use until it has been moved
    /// (`HOME_GIVEN_UP`), so `Return` stands instead of searching again.
    pub(super) home_given_up: Option<Vec3>,
    /// A chase point whose best route ends beyond its reach (`reach`):
    /// Once its reachable partial route is executed, avoid searching the same
    /// unreachable destination again while it stays there.
    pub(super) out_of_reach: Option<Vec3>,
    /// How far across and up it hurts from where it stands.
    pub(super) reach: (f32, f32),
    /// Where the enemy it chases stands (their feet, not their eyes).
    pub(super) chase_feet: Option<Vec3>,
    pub(super) segment_anchor: Vec3,
    pub(super) next_wander: u64,
    /// The walk leg's net progress (`route::Progress`): the one judge of
    /// whether it is stuck.
    pub(super) progress: crate::route::Progress,
    pub(super) replans: u32,
    /// What the act stage did last tick (`act::Acted`), for the readout.
    pub(super) acted: act::Acted,
    /// The controls it pressed last tick, before a seat converts them
    /// (`BotThought::input`).
    pub(super) pressed: MoveInput,
    /// The way it faced as it began sweeping the spot it searches.
    pub(super) sweep_from: Option<f32>,
    /// Where it has been trying to get away from, since when, and when it
    /// last tried (`trapped`).
    pub(super) pinned: Option<(Vec3, u64, u64)>,
    /// Exhausted local walk graph, tied to the collision revision and pose.
    pub(super) confined: Option<(Vec3, u64, u64)>,
    /// Where this life began, and whether it began by respawning itself:
    /// trapped again there, a respawn would only bring it back (`trapped`).
    pub(super) life: Option<(Vec3, bool)>,
    /// Current aim, turned toward the wanted one at the kind's rate.
    pub(super) yaw: f32,
    pub(super) pitch: f32,
    pub(super) target: Option<OwnerId>,
    /// First opponent that could not be checked before the sight budget ran out.
    pub(super) resume_scan: Option<OwnerId>,
    /// It found itself out of rounds and has not fired since
    /// (`Report::OutOfAmmo`).
    pub(super) out_of_ammo: bool,
    /// Tick the current target was first seen.
    pub(super) seen_since: u64,
    /// Its aim error now, radians (yaw, pitch): a seeded drift.
    pub(super) error: (f32, f32),
    /// Where an enemy was last seen or heard, until when.
    pub(super) memory: Option<Knowledge>,
    pub(super) evidence_search: search_memory::State,
    pub(super) evidence_context:
        Option<(bri_minigames::GameId, u64, Option<bri_minigames::TeamId>)>,
    pub(super) fire_down: bool,
    /// The last tick it was on target while winding up a hand weapon: a
    /// held wind-up off target is kept for the kind's hold time from here
    /// ([`charged_control::keeps_wind_up`]).
    pub(super) wind_up_on_target: u64,
    /// What it is doing ([`behaviour`]).
    pub(super) behaviour: Behaviour,
    /// Tick it took up `behaviour`.
    pub(super) behaviour_since: u64,
    /// What its last behaviour choice saw, to tell an interrupt.
    pub(super) choice_was: ChoiceWas,
    /// The weapon it is going to pick up, with nothing to attack with
    /// (`arming`).
    pub(super) arming: arming::Arming,
    /// The way a ranged fighter strafes (+1 right, -1 left), and the tick
    /// it turns back.
    pub(super) strafe: (f32, u64),
    /// Its strafe leg turned the other way at once (an ally in the way, a
    /// hit): one such turn a leg, so fire every tick does not jitter it.
    pub(super) strafe_parted: bool,
    pub(super) objective: objectives::State,
    pub(super) combat: hand_combat::State,
    pub(super) native_combat_tick: Option<u64>,
    /// What the fire gate last said of a press of its trigger, and when.
    pub(super) gate: Option<(u64, &'static str)>,
    /// The tick it last looked around for a player to goof at, and whom it
    /// found (`surprise::surprise_pause`): looked up again every
    /// [`surprise::LOOK_TICKS`], not every tick.
    pub(super) surprise_player: (u64, Option<OwnerId>),
    /// The selected objective owns the ordinary hand trigger this tick.
    pub(super) objective_tool: bool,
    /// Actual damage evidence can interrupt a noncombat goal. Merely seeing
    /// someone damageable does not make them more urgent than winning.
    pub(super) objective_threat: Option<Knowledge>,
    /// The place it heads for to fight from (`spots`); none where it
    /// stands.
    pub(super) spot: Option<spots::Anchor>,
    /// What a goof or an extra asks of its stroll (`Idle`), for the wander
    /// behaviour, the one owner of an idle bot's goal, to take up next tick.
    pub(super) idle: Option<Idle>,
    /// The body its objective works, as of its last think: what an
    /// opponent it shoves off it contests (`contest::shove_worth`).
    pub(super) contest_body: Option<u64>,
    /// Carrying what it holds to throw it.
    pub(super) carry: Option<Carry>,
    /// No grabbing before this tick (just threw).
    pub(super) next_grab: u64,
    /// No hit with its body before this tick (`BotKind::melee`).
    pub(super) next_bite: u64,
    /// Its kind's emote is struck for this life.
    pub(super) posed: bool,
    /// Ticks in a row a swimmer spent out of water in a mini-game.
    pub(super) dry: u32,
    /// The kind its brick made, while a bite has turned it into another
    /// (`BotMelee::converts_below`); it comes back as this one.
    pub(super) born: Option<std::sync::Arc<BotKind>>,
    pub(super) next_interaction: u64,
    pub(super) object_cursor: usize,
    pub(super) push_contact: Option<(u64, u64)>,
    pub(super) push_anchor: Option<(u64, Vec3)>,
    /// Headway of the chassis it drives: where it last got somewhere.
    pub(super) vehicle_headway: crate::route::Headway<Vec3>,
    pub(super) vehicle_since: Option<(u64, u64)>,
    /// The hull it rides: the damage it last saw on it and the last hit
    /// it saw it take (`bot_seated_input` gets out before the next).
    pub(super) hull: Option<(u64, f32, f32)>,
    /// What the chassis it drives sweeps before it can stop, while that
    /// runs people over: published as its harm (`team`), taken each tick.
    pub(super) sweep: Option<claims::Harmed>,
    /// Its chassis is braking to rest for a drop ahead (`bot_seated_input`).
    pub(super) edge_stop: bool,
    /// Side committed to for the current overtake.
    pub(super) traffic_pass: Option<interactions::Pass>,
    pub(super) run_up: Option<interactions::RunUp>,
    /// The jet leg of its route it is flying, if any.
    pub(super) jet_leg: Option<crate::route::JetLeg>,
    /// Where its feet last stood on something: where a walk it got nowhere
    /// on was from, though a stall's hop has it in the air.
    pub(super) footing: Vec3,
    /// The leap of its route it is taking, if any.
    pub(super) leap_leg: Option<crate::route::LeapLeg>,
    /// The tick the climb it is on began, for giving it up.
    pub(super) climb_since: Option<u64>,
    /// The gear its driving is in (`route::gear`).
    pub(super) drive_gear: crate::route::Gear,
    /// Where it took a mount's controls (the vehicle and its feet then):
    /// the anchor of a driver's leash.
    pub(super) mount_anchor: Option<(u64, Vec3)>,
    /// The spawn brick's Team choice last put into effect, with the game
    /// it was applied in; a new life starts without one, so it is applied
    /// again.
    pub(super) brick_team: Option<(bri_minigames::GameId, u32)>,
    /// The name this brick bot last asked for (before a number makes it
    /// unique).
    pub(super) named: String,
    /// Builder-set name for this life; an empty event restores the derived name.
    pub(super) name_override: Option<String>,
    /// Variation among its choices over time ([`surprise`]).
    pub(super) surprise: surprise::Mind,
    /// Where a flanking chase aims, from the enemy (zero straight at them).
    pub(super) chase_offset: Vec3,
    /// What teammates' intents did to its last choice ([`team`]).
    pub(super) team: team::State,
    /// Glances and reaction delays (`perception`).
    pub(super) perception: perception::State,
    /// The small extra options' memory ([`extras`]).
    pub(super) extras: extras::State,
    /// Where it has been and what it knows of enemies, for exploring.
    pub(super) explore: explore::Explore,
    /// What its rules want of it (`bot_intent`).
    pub(super) intent: Option<intents::Held>,
    /// Its kind's ability and harm on touch (`ability`).
    pub(super) ability: ability::State,
}
/// A bot holding something with a tool that holds (the Gravity Gun, or
/// any tool whose trigger reaches and holds: `reach`, `hold`) carries it
/// out into open space and flings it with a swing of its aim.
#[derive(Clone, Copy, Debug)]
pub(super) struct Carry {
    /// Where it is open to throw from (`Session::bot_open_spot`).
    pub(super) to: Spot,
    pub(super) since: u64,
    /// When the throwing swing began.
    pub(super) swing: Option<u64>,
}
/// Where a carry goes to throw: still looking (from this candidate on, as
/// the shared ray budget allows), or found: a place, or here (open here,
/// nowhere near, or no way there).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Spot {
    Looking(usize),
    Found(Option<Vec3>),
}
impl Spot {
    pub(super) fn place(self) -> Option<Vec3> {
        match self {
            Spot::Found(at) => at,
            Spot::Looking(_) => None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Goal {
    Wander(Vec3),
    Chase(Vec3),
    Search(Vec3),
    /// Carrying what it holds to open space.
    Carry(Vec3),
    Interact(Vec3),
    Objective(Vec3),
    /// Where a weapon lies that it goes to pick up.
    Arm(Vec3),
    /// A place to fight from (`spots`).
    Stand(Vec3),
    /// Away from what it runs from (`intents`).
    Flee(Vec3),
    Home,
}
impl Goal {
    pub(super) fn point(self, home: Vec3) -> Vec3 {
        match self {
            Self::Wander(p)
            | Self::Chase(p)
            | Self::Search(p)
            | Self::Carry(p)
            | Self::Interact(p)
            | Self::Objective(p)
            | Self::Arm(p)
            | Self::Stand(p)
            | Self::Flee(p) => p,
            Self::Home => home,
        }
    }
}
/// How far a bot follows an enemy from a spot: past `radius` from `at` it
/// lets the chase and what it remembers go.
#[derive(Clone, Copy, Debug)]
pub(super) struct Leash {
    pub(super) at: Vec3,
    pub(super) radius: f32,
}
impl Leash {
    pub(super) fn away(&self, feet: Vec3) -> f32 {
        flat(feet - self.at).length()
    }
    pub(super) fn holds(&self, feet: Vec3) -> bool {
        self.away(feet) <= self.radius
    }
}
impl Brain {
    /// Delayed reports and reactions belong to the same life and game as
    /// direct observations. Do not let them repopulate a cleared memory.
    pub(super) fn forget_evidence(&mut self) {
        self.objective_threat = None;
        self.memory = None;
        self.target = None;
        self.resume_scan = None;
        self.perception = perception::State::default();
        self.evidence_search.clear();
    }

    /// Whether it is kept near a spot: a bot from a brick strolls round
    /// its brick and goes back to it. A rules bot has no spot of its own:
    /// it plays the whole map, as a player does, strolls from wherever it
    /// is and follows gunfire it hears (`hear_fighting`).
    /// An intent from its rules (`bot_intent`) anchors it the same way.
    pub(super) fn tethered(&self) -> bool {
        self.spawn_tethered() || self.intent.as_ref().is_some_and(intents::Held::anchors)
    }
    /// Whether its spawn is its brick: a brick's bot that returns home
    /// respawns by the brick. An intent's anchor is no spawn — a follow's
    /// anchor is its leader's feet, frozen where the leader last stood —
    /// or a bot that died holding one would respawn at the end of the
    /// fight rather than at its game's spawn. The anchor still keeps the
    /// bot's stroll and chase (`tethered`).
    pub(super) fn spawn_tethered(&self) -> bool {
        self.brick.is_some() && self.return_home
    }
    /// A rules-authored anchor can bound pursuit. A spawn brick only
    /// supplies the idle home: crossing its radius must not erase a seen
    /// enemy or a still-valid observation. Sight, evidence expiry and
    /// reachable routes limit an ordinary chase instead.
    pub(super) fn leash(&self, driving: bool) -> Leash {
        let (at, radius) = match (driving, self.mount_anchor) {
            _ if !self.intent.as_ref().is_some_and(intents::Held::anchors) => {
                (self.leash, f32::INFINITY)
            }
            (true, Some((_, at))) => (at, DRIVE_CHASE_RADIUS),
            (true, None) => (self.leash, DRIVE_CHASE_RADIUS),
            (false, _) => (self.leash, self.chase_radius()),
        };
        Leash { at, radius }
    }
    pub(super) fn new(
        brick: Option<BrickId>,
        kind: BotKind,
        home: Vec3,
        bot: OwnerId,
        crossed: u64,
    ) -> Self {
        let return_home = kind.return_home;
        Self {
            brick,
            kind: std::sync::Arc::new(kind),
            home,
            leash: home,
            return_home,
            auto_respawn: true,
            seek_players_when_idle: false,
            idle_seek_active: false,
            crossed,
            resting: false,
            rules_locomotion: false,
            rules_facing: None,
            rehome: brick.is_none(),
            sequence: 0,
            rng: 0x2545_F491_4F6C_DD1D ^ bot.wrapping_mul(0x9E37_79B9),
            goal: None,
            plan: Vec::new(),
            bridge: None,
            path_body: None,
            driving: None,
            drive_departure: None,
            vehicle_detour: None,
            search: None,
            blocked_region: None,
            settled: false,
            path_stop: None,
            partial_route: None,
            breach: breach::State::default(),
            home_given_up: None,
            out_of_reach: None,
            reach: (3.0, 2.0),
            chase_feet: None,
            segment_anchor: home,
            next_wander: 0,
            progress: crate::route::Progress::default(),
            replans: 0,
            acted: Default::default(),
            pressed: MoveInput::default(),
            sweep_from: None,
            pinned: None,
            confined: None,
            life: None,
            yaw: 0.0,
            pitch: 0.0,
            target: None,
            resume_scan: None,
            out_of_ammo: false,
            seen_since: 0,
            error: (0.0, 0.0),
            memory: None,
            evidence_search: Default::default(),
            evidence_context: None,
            fire_down: false,
            wind_up_on_target: 0,
            behaviour: Behaviour::default(),
            behaviour_since: 0,
            choice_was: ChoiceWas::default(),
            arming: Default::default(),
            strafe: (1.0, 0),
            strafe_parted: false,
            objective: objectives::State::default(),
            combat: hand_combat::State::default(),
            native_combat_tick: None,
            surprise_player: (0, None),
            gate: None,
            objective_tool: false,
            objective_threat: None,
            spot: None,
            idle: None,
            contest_body: None,
            carry: None,
            next_grab: 0,
            next_bite: 0,
            posed: false,
            dry: 0,
            born: None,
            next_interaction: 0,
            object_cursor: 0,
            push_contact: None,
            push_anchor: None,
            vehicle_headway: Default::default(),
            vehicle_since: None,
            hull: None,
            sweep: None,
            edge_stop: false,
            traffic_pass: None,
            run_up: None,
            jet_leg: None,
            footing: home,
            leap_leg: None,
            climb_since: None,
            drive_gear: crate::route::Gear::Forward,
            mount_anchor: None,
            brick_team: None,
            named: String::new(),
            name_override: None,
            perception: Default::default(),
            surprise: surprise::Mind::new(bot),
            chase_offset: Vec3::ZERO,
            team: team::State::default(),
            extras: Default::default(),
            explore: Default::default(),
            intent: None,
            ability: Default::default(),
        }
    }
    pub(super) fn random(&mut self) -> f32 {
        perception::draw(&mut self.rng)
    }
    /// The way it strafes or weaves this tick (+1 right, -1 left). Each leg
    /// lasts a seeded `mean` × [`leg`] seconds and then usually turns back,
    /// sometimes keeps on; it turns at once from a way that is not open
    /// (`open`), or when an ally stands that way and the other is open
    /// (`parted`). One pattern for the fight's strafe and every weave.
    pub(super) fn strafe_leg(
        &mut self,
        tick: u64,
        mean: f32,
        open: &dyn Fn(f32) -> bool,
        parted: bool,
    ) -> f32 {
        let (mut side, mut until) = self.strafe;
        // One turn at once a leg: the next it makes when the leg is up.
        let parted = parted && !self.strafe_parted;
        if tick >= until || parted {
            self.strafe_parted = parted;
            // The first leg goes the other way when it can; later legs
            // sometimes keep on.
            let turn = if until == 0 {
                parted || open(-side) || !open(side)
            } else {
                parted || !open(side) || open(-side) && self.random() < TURN_BACK
            };
            if turn {
                side = -side;
            }
            let u = self.random();
            until = tick + ticks(leg(u, mean));
        }
        self.strafe = (side, until);
        side
    }
    /// A partial route is useful progress even when its endpoint cannot yet
    /// hurt the target. Do not cancel it merely because planning found that
    /// endpoint. Once it is exhausted, stop chasing an unreachable destination
    /// unless a currently visible elevated enemy warrants holding position.
    pub(super) fn may_pursue(&self, at: Vec3) -> bool {
        (matches!(self.goal, Some(Goal::Chase(_) | Goal::Search(_)))
            && (self.search.is_some() || !self.plan.is_empty()))
            || self
                .out_of_reach
                .is_none_or(|p| p.distance(at) > CHASE_SLACK)
    }
    /// Head for `goal`, unless it already heads for the same kind of goal
    /// within `GOAL_SLACK` of it: a point that drifts a little (an item, an
    /// objective's stand) does not restart its route every tick.
    pub(super) fn set_goal_near(&mut self, goal: Goal) {
        let same = self.goal.is_some_and(|now| {
            std::mem::discriminant(&now) == std::mem::discriminant(&goal)
                && now.point(Vec3::ZERO).distance(goal.point(Vec3::ZERO)) < GOAL_SLACK
        });
        if !same {
            self.set_goal(Some(goal));
        }
    }
    /// Losing or regaining sight changes the evidence, not the route's
    /// geometry. Keep unfinished work toward a nearby pursuit destination.
    /// In particular, noisy allied reports must not restart a large staircase
    /// search every time another warning arrives. Once routing finishes,
    /// ordinary arrival/replanning checks resolve the remaining displacement.
    pub(super) fn set_pursuit_goal(&mut self, goal: Option<Goal>) {
        // Chassis corridors are advisory: their oriented hull/turn controller
        // must retain its existing retarget/replanning behavior. Reusing a
        // pedestrian frontier cannot also freeze those steering waypoints.
        let walking = self
            .path_body
            .as_ref()
            .is_none_or(|body| !body.conservative);
        if walking
            && (self.search.is_some() || !self.plan.is_empty())
            && let Some(Goal::Chase(old) | Goal::Search(old)) = self.goal
            && let Some(Goal::Chase(new) | Goal::Search(new)) = goal
            && old.distance(new) <= CHASE_SLACK
        {
            // The frontier still targets `old`; keep the reported goal honest
            // about that destination while updating the pursuit state.
            self.goal = goal.map(|g| match g {
                Goal::Chase(_) => Goal::Chase(old),
                _ => Goal::Search(old),
            });
            return;
        }
        self.set_goal(goal);
    }
    /// Search can remain committed to an old observation while navigation
    /// progresses, without making that observation fresh again.
    pub(super) fn search_knowledge(&self, tick: u64) -> Option<Knowledge> {
        self.memory
            .filter(|k| tick < k.expires)
            .or_else(|| self.evidence_search.retained(tick))
    }
    /// The goal of going after an enemy: standing its ground in its band
    /// (`fight`), at the place it chose to fight from (`spots`), after the
    /// enemy in sight, or to where one was. Whether it stands.
    /// `reach`: how near its body counts as at a search point.
    pub(super) fn pursue(
        &mut self,
        enemy: Option<Seen>,
        fight: bool,
        near: f32,
        feet: Vec3,
        reach: f32,
        tick: u64,
    ) -> bool {
        match (enemy, self.search_knowledge(tick)) {
            (Some(_), _) if fight => {
                self.set_goal(self.spot.map(|a| Goal::Stand(a.at)));
                true
            }
            (Some(seen), _) => {
                // The chase heads for where it really stands, and the path
                // finds the way there.
                let to = seen.real + self.chase_offset;
                // A goal is kept while the enemy stays near it, unless the
                // search to it came back empty well short of it: then the
                // goal follows the enemy wherever it now stands, so the bot
                // searches again rather than stand settled out of reach.
                // While its route there is still being found, a goal the
                // enemy has moved a little from is kept: starting the
                // search over for every step it takes, the bot would
                // stand there and never get a route.
                let routing = self.search.is_some() && self.plan.is_empty();
                let moved_on = match self.goal {
                    Some(Goal::Chase(p)) => {
                        let slack = if routing {
                            CHASE_SLACK.max(CHASE_SEARCH_SHARE * p.distance(feet))
                        } else {
                            CHASE_SLACK
                        };
                        p.distance(to) > slack
                            || self.settled
                                && self.plan.is_empty()
                                && flat(p - feet).length() > near
                                && self
                                    .out_of_reach
                                    .is_none_or(|at| at.distance(to) > CHASE_SLACK)
                    }
                    _ => true,
                };
                if moved_on {
                    if self.settled
                        && self
                            .out_of_reach
                            .is_some_and(|at| at.distance(to) > CHASE_SLACK)
                    {
                        self.settled = false;
                        self.path_stop = None;
                        self.out_of_reach = None;
                    }
                    self.set_pursuit_goal(Some(Goal::Chase(to)));
                }
                false
            }
            (None, Some(knowledge)) => {
                // Settled short of the spot (no route, or one that ends
                // short of it walked to its end) is as near as it gets: on
                // to the next spot, not standing there.
                let failed = matches!(self.goal, Some(Goal::Search(_)))
                    && self.settled
                    && self.plan.is_empty();
                // Route computation and actual traversal both precede
                // searching the destination. A long staircase must not spend
                // the local probe timeout before the bot reaches that floor.
                // The dated evidence expiry and physical stall recovery still
                // bound the pursuit.
                let walking = self
                    .path_body
                    .as_ref()
                    .is_none_or(|body| !body.conservative);
                if self.search.is_some() && self.plan.is_empty() || walking && !self.plan.is_empty()
                {
                    self.evidence_search.routing(tick);
                }
                let next = self
                    .evidence_search
                    .next(knowledge, feet, tick, failed, reach);
                self.set_pursuit_goal(next.map(Goal::Search));
                next.is_none()
            }
            (None, None) => false,
        }
    }
    /// The goal of strolling: somewhere near its brick, or for a rules bot
    /// (no brick to return to) near wherever it is (Slayer's bots,
    /// `hReturnToSpawn` off), now and then.
    pub(super) fn wander(&mut self, feet: Vec3, tick: u64, swimming: bool) {
        if !matches!(self.goal, None | Some(Goal::Wander(_))) {
            // A fight or a carry is over.
            self.set_goal(None);
        }
        // A goof's or an extra's walk: up to a door, a mate, somewhere new;
        // or a stop for its moment.
        match self.idle.take() {
            Some(Idle::To(to)) => {
                if !matches!(self.goal, Some(Goal::Wander(at)) if at.distance(to) < 1.0) {
                    self.set_goal(Some(Goal::Wander(to)));
                }
            }
            Some(Idle::Stop) => self.set_goal(None),
            None => {}
        }
        if !self.tethered() {
            self.home = feet;
        }
        // A patrol walks its round: on to the next point once there.
        if let Some(point) = self.patrol_point(feet) {
            self.set_goal(Some(Goal::Wander(point)));
            if self.settled
                && self.path_stop.is_some_and(|(_, stopped)| {
                    tick.saturating_sub(stopped) >= bri_world::TICKS_PER_SECOND
                })
            {
                self.reset_navigation();
            }
            return;
        }
        if self.goal.is_none() && tick >= self.next_wander {
            let around = if self.tethered() { self.home } else { feet };
            let angle = self.random() * std::f32::consts::TAU;
            let radius = self.random() * self.stroll_radius();
            // A swimmer roams up and down too (the water bounds it).
            let rise = if swimming {
                (self.random() * 2.0 - 1.0) * self.kind.wander_radius * 0.5
            } else {
                0.0
            };
            let point = around + Vec3::new(angle.sin() * radius, rise, angle.cos() * radius);
            self.set_goal(Some(Goal::Wander(point)));
            self.next_wander = tick + 240 + (self.random() * 480.0) as u64;
        }
    }
}
/// A goof's or an extra's ask of an idle bot's stroll ([`Brain::wander`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Idle {
    /// Walk up to here.
    To(Vec3),
    /// Stop where it is.
    Stop,
}
