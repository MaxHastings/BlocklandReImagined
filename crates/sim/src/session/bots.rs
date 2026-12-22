//! Server-side bots placed by vehicle spawn bricks.
//!
//! v20 makes an `AIPlayer` for a player-type choice on a Vehicle Spawn brick
//! and gives it no brain. Bots that walk, find their way and fight are this
//! engine's mechanism; the kinds that exist, their names and how they play
//! come from Add-Ons (`bot_kind`). Without such an Add-On there are none.
//!
//! A bot is an ordinary session player without a connection: it has a body,
//! inventory, health, minigame membership and replicated pose, so every
//! gameplay rule applies to it unchanged and it costs no traffic of its own.
//! Its brain produces one movement input per tick: it strolls near its brick,
//! walks paths the walk grid (`crate::nav`) finds, turns its aim at a limited
//! rate, fires after a reaction delay with a little error, keeps the distance
//! its weapon wants, turns on whoever hurts it and searches where it last saw
//! an enemy. Bots follow the minigame of their spawn brick's owner and are
//! harmless outside minigames.
//!
//! Add-On rules add bots too (`add_bot`, Slayer's Preferred Player Count):
//! those belong to a mini-game rather than a brick. They spawn where the
//! game's members do, roam from wherever they are rather than a brick, fight
//! whoever the game lets them hurt, rest while the rules hold them still
//! and leave with their game.
//!
//! Portals (linked bricks) are part of the world a bot knows: it sees and
//! aims through an opening at what stands beyond its partner, its paths
//! lead through openings where that is the way (`crate::nav`), and it
//! follows an enemy it watched go in. Its leash to its brick stretches the
//! way it walked, through openings included.
use super::*;
use crate::bot_kind::{BotKind, Moves};
use crate::nav::{Body, Found, Ground, Mode, Nav, Search, Waypoint};
use behaviour::{Behaviour, Situation};
use bri_console::Clamp;
use bri_content::passage::{Way, carried_yaw};
use bri_package_runtime::ops::{BotIntent, FacingTarget, ObjectRef};
use bri_weapons::ActorId;

mod ability;
mod brain;
mod path;
mod weapon;
use brain::*;
use weapon::*;
mod act;
mod arming;
mod breach;
pub use breach::BreachWork;
mod behaviour;
pub(crate) mod cadence;
mod charged_control;
mod controls;
pub(super) use charged_control::FireAdmission;
mod claims;
mod combat_objectives;
mod contest;
mod cooldown;
mod explore;
mod extras;
mod fire;
mod harm;
mod navigation;
use fire::{Hand, Shot};
#[path = "bots/combat.rs"]
mod hand_combat;
mod hearing;
mod intents;
mod interactions;
mod lifecycle;
mod looks;
mod objectives;
mod package_objectives;
mod perception;
mod reports;
mod work_objectives;
pub use perception::BotNotice;
pub(super) use perception::Stimulus;
pub(super) use reports::Report;
mod physical_objectives;
mod planning;
mod search_memory;
mod shove;
mod sight;
mod sightlines;
mod spots;
mod step;
pub(super) use sightlines::{Subject as SightSubject, Urgency as SightUrgency};
mod surprise;
pub use surprise::{BotCandidate, BotDecision, BotDrive, BotSurpriseView};
mod tactics;
mod tuning;
pub use tuning::{BotReload, BotTuning};
mod team;
mod why;
pub use team::BotTeamView;

/// Read-only brain evidence for headless diagnostics and playtest logs. This
/// is derived state, never an input that assigns decisions to a bot.
#[derive(Clone, Debug)]
pub struct BotThought {
    pub bot: OwnerId,
    /// Actor reported by the most recent grounded motor contact, if any.
    /// This is diagnostic evidence and may need revalidation against live state.
    pub support_actor: Option<OwnerId>,
    /// Elapsed attempted-stuck interval and current trap score, diagnostic only.
    pub trap: Option<(u64, f32)>,
    /// It was refused sight rays lately (the tick's share was spent), so
    /// an enemy may have gone unseen for that, not for being hidden.
    pub sight_starved: bool,
    /// A hit lately that named no attacker it could act on, and why.
    pub unnoticed_hit: Option<&'static str>,
    /// Its route could not reach the goal and ends this far short: across (level) and above (the goal over the route's end, below
    /// zero when under it).
    pub route_short: Option<[f32; 2]>,
    /// Where that route ends, when it falls short.
    pub route_end: Option<[f32; 3]>,
    pub behaviour: &'static str,
    /// The leg of its route it is on: walk, swim, jet or drive (none: no
    /// route).
    pub leg: &'static str,
    pub visible: Option<OwnerId>,
    pub remembered: Option<BotEvidence>,
    pub task: Option<BotTask>,
    pub goal: Option<[f32; 3]>,
    pub next: Option<[f32; 3]>,
    /// The actual next traversal, including its measured takeoff and duration.
    pub next_mode: Option<Mode>,
    /// Required jump and crouch at the next point, in that order.
    pub next_actions: Option<[bool; 2]>,
    pub path_steps: usize,
    pub searching: bool,
    /// Nodes retained by the current route search (host diagnostic only).
    pub search_nodes: usize,
    /// Evidence-based search progress; never an unseen actor position.
    pub search_phase: &'static str,
    pub objective: Option<BrickId>,
    pub objective_diagnostic: Option<&'static str>,
    /// Current derived plan evidence, never commands or authored rule state.
    pub objective_detail: Option<BotObjectiveDetail>,
    /// Actual searches and unchanged failed-search reuse, for headless diagnostics.
    pub objective_searches: u64,
    pub objective_reused: u64,
    /// The last glance or reaction and why (`perception`).
    pub noticed: Option<BotNotice>,
    /// Why it chose as it did (`surprise`): its drives and the last
    /// decision at each choice point, every term's contribution.
    pub surprise: BotSurpriseView,
    /// How teammates' intents moved its last choice (`team`).
    pub team: BotTeamView,
    /// What the act stage did (`act::Acted::line`).
    pub acted: String,
    /// The controls it pressed last tick (walk, look and buttons), before a
    /// seat converted them: what a watcher reads for jitter.
    pub input: MoveInput,
    pub driving: Option<BotDriving>,
    /// What the shot it planned this tick would do (`harm`): to its
    /// enemies, to its own side, and whether it would kill a teammate.
    pub planned: Option<BotPlannedHarm>,
    /// What the fire gate last said of a press of its trigger, and the
    /// tick: allowed as planned, refused and why, or a press no plan made
    /// (`hand_combat::validate_unplanned`).
    pub gate: Option<(u64, &'static str)>,
}
/// The actual driver adapter's last controls and stopping evidence. Unlike
/// BotThought::input these have already been converted from walking intent.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct BotDriving {
    pub vehicle: u64,
    pub waypoint: Option<[f32; 3]>,
    pub throttle: f32,
    pub brake: bool,
    pub obstacle: bool,
    pub edge: bool,
    /// Edge braking is latched until rest or a verified crossing.
    pub edge_stop: bool,
    /// Why the declared crossing at the lip was admitted or refused
    /// (`can_land`); `None` while no crossing is in play. Diagnostic
    /// evidence for a stalled run-up at an edge.
    pub crossing: Option<&'static str>,
    pub waiting: bool,
    pub recovering: bool,
    pub idle_ticks: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BotPlannedHarm {
    pub enemy: f32,
    pub ally: f32,
    pub own: f32,
    /// What its push does to its target (`Harm::push`).
    pub push: f32,
    pub kills_ally: bool,
    /// The trade it makes for its side, by the rule the chooser and the
    /// fire gate use (`tactics::trade`); `None` when it would kill a
    /// teammate or the shooter.
    pub net: Option<f32>,
}
#[derive(Clone, Debug)]
pub struct BotObjectiveDetail {
    pub desired: String,
    pub action: String,
    pub provider: &'static str,
    pub phase: &'static str,
    /// Proposed action IDs; bounded by the planner's depth limit.
    pub route: Vec<String>,
}
#[derive(Clone, Copy, Debug)]
pub struct BotEvidence {
    pub subject: OwnerId,
    pub position: [f32; 3],
    pub observed: u64,
    pub expires: u64,
}
#[derive(Clone, Copy, Debug)]
pub enum BotTask {
    Seat {
        vehicle: u64,
        seat: u8,
        subject: OwnerId,
        deadline: u64,
    },
    Push {
        vehicle: u64,
        subject: OwnerId,
        deadline: u64,
    },
}
/// The most bots any server runs: the ceiling of the host's Max bots.
pub const MAX_BOTS: usize = bri_package_runtime::ops::MAX_BOTS;
const _: () = assert!(
    bri_admin::MOST_BOTS as usize == MAX_BOTS
        && bri_admin::DEFAULT_BOTS as usize == bri_package_runtime::ops::DEFAULT_BOTS
);
const TICK: f32 = 1.0 / 120.0;
/// Whole ticks in `seconds` (none for less than one, or a negative time).
fn ticks(seconds: f32) -> u64 {
    (seconds * 120.0) as u64
}
/// Ticks before a bot's failing step is told again.
const BOT_FAILURE_EVERY: u64 = 60 * 120;
/// Failed steps kept for [`Session::bot_step_failures`].
const FAILURES_KEPT: usize = 32;
/// Seconds a rules bot waits past its game's respawn time, as a seeded range.
const RULES_RESPAWN: (f32, f32) = (0.3, 1.5);
/// Seconds a brick bot waits past its respawn time, as a seeded range.
const BRICK_RESPAWN: (f32, f32) = (0.75, 1.75);
/// Ticks a hole bot (`isHoleBot`) waits after death before its brick calls
/// `spawnHoleBot`, when the brick's Item Respawns names no time of its own:
/// V21's floor of one second inside a minigame...
const HOLE_RESPAWN_IN_GAME: u64 = bri_weapons::TICK_HZ as u64;
/// ...and five seconds out of any minigame.
const HOLE_RESPAWN_OUT_OF_GAME: u64 = 5 * HOLE_RESPAWN_IN_GAME;

/// How far off a weapon at full volume is heard as fighting to go and
/// look for (`Session::hear_fighting`)...
const FIGHT_HEARING: f32 = 128.0;
/// ...and within what share of its distance the spot is known.
const FIGHT_HEARD_ROUGHLY: f32 = 0.15;
/// Farthest from its start a path may lead, across.
const SEARCH_BOUND: f32 = 72.0;
/// Nodes a route to a place to stand (`Goal::Stand`) expands before it
/// settles for the closest it reached. Those places are a body's width
/// aside, a hop or a jet up from where it stands (`spots`), scored on that
/// one move. A ledge it cannot get onto from there (a tabletop it stands
/// under) made the search prove every other way up first: on Crazy
/// Collage Madness with 32 bots those searches spent the whole
/// `nav::MAX_EXPANSIONS` 54 times in 30 s, 44% of every node the bots
/// expanded. 90% of the places found at all are found within this.
const STAND_EXPANSIONS: u32 = 1500;
/// How far ahead a step looks for a portal it would go through.
const PORTAL_REACH: f32 = 0.8;
/// The pitch of a bot looking at what it handles (an emote, a tool).
const LOOK_DOWN: f32 = -0.3;
/// How long the grid avoids a place a bot got nowhere walking into.
const AVOID_TICKS: u64 = 120 * 30;
/// How close, past touching, another body counts as holding a stalled bot up.
const CLEARANCE_BODIES: f32 = 0.5;
/// Plans in a row that got stuck before a bot drops its goal.
const MAX_REPLANS: u32 = 3;
/// Ticks between two stall lines of one bot.
const STALL_TELL_TICKS: u64 = 120 * 10;
/// How far a stall line looks for a map mover, in units.
const STALL_DOOR_SIGHT: f32 = 8.0;
/// The mean seconds of one weave leg at an objective or in water.
const WEAVE_SECONDS: f32 = 0.75;
/// A goal that moves less than this keeps its route (`Brain::set_goal_near`).
const GOAL_SLACK: f32 = 0.2;
/// How far a bot that stood at the end of a route home that stops short of it
/// must be moved before it tries that route again.
const HOME_GIVEN_UP: f32 = 1.5;
/// An enemy that moves less than this from where a chase heads keeps its
/// route.
const CHASE_SLACK: f32 = 2.5;
/// While a chase's route is still being found, the enemy may move this
/// share of the way there before the search starts over.
const CHASE_SEARCH_SHARE: f32 = 0.25;
/// A ranged fighter strafes one way about this long before turning back.
/// It stands at a ledge or a wall until then, and turns away from an ally
/// at once. A melee fighter does not strafe: it closes to its band.
const STRAFE_SECONDS: f32 = 3.5;
/// How far a driver follows a fight from where it took the controls.
const DRIVE_CHASE_RADIUS: f32 = 96.0;
/// How often a strafe leg turns back rather than keeps on.
const TURN_BACK: f32 = 0.7;
/// Ticks between the aim error's seeded points; it eases between them.
const ERROR_TICKS: u64 = 48;
/// How much of the kind's aim error stays after a long track.
const ERROR_FLOOR: f32 = 1.0 / 3.0;
/// How far a bot's lead strays from the true intercept, as a fraction.
const LEAD_STRAY: f32 = 0.15;
/// Ticks between the lead's seeded points.
const LEAD_TICKS: u64 = 120;
/// Within this of where it began trying to get away, a bot has got
/// nowhere (`trapped`).
const PINNED: f32 = 2.0;
/// Seconds of trying and getting nowhere before it thinks of respawning
/// itself, and how many more before it is sure: its own unsticking (a
/// hop, plans again, a new goal) has had its turn by then.
const TRAPPED_AFTER: f32 = 10.0;
const TRAPPED_RAMP: f32 = 10.0;
/// Ticks without a try to get away after which it is not trapped.
const TRY_GAP: u64 = 120 * 10;
/// How sure it is that it is trapped, 0 to 1, from how long it has kept
/// trying to get away from one spot (`Brain::pinned`).
fn trapped(pinned: Option<(Vec3, u64, u64)>) -> f32 {
    pinned.map_or(0.0, |(_, since, last)| {
        ((last.saturating_sub(since) as f32 / 120.0 - TRAPPED_AFTER) / TRAPPED_RAMP).clamp(0.0, 1.0)
    })
}
/// Keep a trap interval only while the body has remained near its starting
/// position. Landed height changes and deliberate swimming or jetting count;
/// an airborne hop that returns to the same spot does not.
fn update_pinned(
    pinned: Option<(Vec3, u64, u64)>,
    feet: Vec3,
    tick: u64,
    tries: bool,
    height_progress: bool,
) -> Option<(Vec3, u64, u64)> {
    let retained = pinned.filter(|(at, _, last)| {
        trap_distance(feet, *at, height_progress) <= PINNED && tick.saturating_sub(*last) < TRY_GAP
    });
    if tries {
        let (at, since, _) = retained.unwrap_or((feet, tick, tick));
        Some((at, since, tick))
    } else {
        retained
    }
}
fn trap_distance(a: Vec3, b: Vec3, height_progress: bool) -> f32 {
    if height_progress {
        a.distance(b)
    } else {
        flat(a - b).length()
    }
}
/// A confined-area observation cannot outlive its geometry, actor occupancy,
/// or the bot moving outside the explored region.
fn valid_confinement(
    observation: Option<(Vec3, u64, u64)>,
    feet: Vec3,
    epoch: u64,
    other_near: bool,
) -> Option<(Vec3, u64, u64)> {
    observation.filter(|(at, _, observed_epoch)| {
        *observed_epoch == epoch && !other_near && at.distance(feet) <= 2.0 * PINNED
    })
}
/// How far either way a search sweeps its view (all round), and the
/// ticks between the points it looks to.
const SWEEP: f32 = std::f32::consts::PI;
const SWEEP_TICKS: u64 = 120;
/// Shortest hold before the throw: it holds its catch up a moment.
const LIFT_TICKS: u64 = 90;
/// A roof closer than this over its eyes is one a carried catch must clear.
const CARRY_HEADROOM: f32 = 8.0;
/// How far a carried catch keeps off the floor and the roof.
const CARRY_CLEARANCE: f32 = 0.3;
/// How long the throwing swing turns before it lets go.
const SWING_TICKS: u64 = 36;
/// After a throw, how long before it grabs again.
const REGRAB_TICKS: u64 = 120;
/// Open space for a throw: sky this far up, room this far all round.
const OPEN_SKY: f32 = 16.0;
const OPEN_ROOM: f32 = 6.0;
/// How far round it the sky must be open too: where its catch swings.
const OPEN_SWING: f32 = 3.0;
/// The animation thread a hit with the body plays its action on, the arms'
/// (`playThread(2, activate2)`).
const MELEE_THREAD: u8 = 2;
/// Emotes a kind may strike: those that are only a look.
const BOT_EMOTES: [&str; 4] = ["hug", "love", "hate", "confusion"];
/// Running and gunning, the farthest off its way (cosine) an enemy is shot
/// at: about 50 degrees, so a carrier keeps facing (and running) its way
/// home rather than turning side-on to trade shots.
const GUN_BEHIND_COS: f32 = 0.64;
/// The deepest drop a body whose jets break its fall walks off (its walk
/// grid's `Body::drop`), and the seconds of jetting it must hold for it.
const JET_DROP: f32 = 32.0;
const JET_DROP_SECONDS: f32 = 3.0;
/// Coming down slower than this, no fall is worth braking.
const BRAKE_FROM: f32 = 8.0;
/// Farther than this (flat) on foot from an objective's point, a vehicle
/// may be the way there.
/// How far off an objective must be before a bot's route to it leans its
/// own way (`Costs::veer`); nearer, every bot takes the straight way.
const VEER_FROM: f32 = 24.0;
const OBJECTIVE_DRIVE_FROM: f32 = 32.0;
/// Nearer than this (flat) to an objective's point that needs only its feet,
/// it looks at the point; farther, along its way.
const OBJECTIVE_LOOK_NEAR: f32 = 4.0;
/// The share of its pace a walker keeps while its facing comes round to the
/// way it walks: all of it within 45 degrees, falling to `TURN_PACE_LEAST`
/// facing the other way.
const TURN_PACE_LEAST: f32 = 0.3;
fn turn_pace(cos: f32) -> f32 {
    const FULL: f32 = std::f32::consts::FRAC_1_SQRT_2;
    if cos >= FULL {
        1.0
    } else {
        TURN_PACE_LEAST + (1.0 - TURN_PACE_LEAST) * ((cos + 1.0) / (FULL + 1.0)).clamp(0.0, 1.0)
    }
}
/// Over how many units past the edge of its stroll a brick bot's urge to
/// walk home grows to full.
const STRAY: f32 = 4.0;
/// What a bot's last behaviour choice saw ([`Brain::choice_was`]).
#[derive(Clone, Copy, Debug, Default)]
struct ChoiceWas {
    flee: bool,
    objective: bool,
    committed: bool,
    holding: bool,
    target: Option<OwnerId>,
}
/// How much of a swimmer the water covers for it to swim rather than walk.
const SWIM_COVERAGE: f32 = 0.5;

#[derive(Default)]
pub(super) struct Bots {
    /// Kinds the enabled Add-Ons provide.
    kinds: Vec<BotKind>,
    by_brick: BTreeMap<BrickId, OwnerId>,
    /// Bots a mini-game's rules added: by bot, the package and its game.
    by_rules: BTreeMap<OwnerId, (String, u64)>,
    brains: BTreeMap<OwnerId, Brain>,
    /// The walk grid, one per body size in use.
    navs: Vec<(Body, Nav)>,
    /// Who last hurt each bot, and when.
    hurt: BTreeMap<OwnerId, Knowledge>,
    /// The last hit on each bot that gave it nothing to go on, and why
    /// (the readout's "noticed nothing").
    unnoticed_hits: BTreeMap<OwnerId, (&'static str, u64)>,
    /// Warnings bots gave this tick (`BotKind::alerts_allies`), heard by
    /// their side once every bot has stepped.
    alerts: Vec<Alert>,
    /// What bots noticed this tick, told to the rules once every bot has
    /// stepped (`reports`).
    reports: reports::Reports,
    /// When each bot's failed step was last told (`step_bots`).
    failed_told: BTreeMap<OwnerId, u64>,
    /// When each bot's stall was last told (`tell_stall`).
    stall_told: BTreeMap<OwnerId, u64>,
    /// When each bot's dead-end search was last told.
    dead_end_told: BTreeMap<OwnerId, u64>,
    /// A bot whose every step fails, for tests of that isolation.
    failing: Option<OwnerId>,
    /// Every failed step since the session began, told or not, and the
    /// first few as (bot, tick, error) ([`Session::bot_step_failures`]).
    failed_steps: u64,
    failures: Vec<(OwnerId, u64, String)>,
    /// Geometry observed once per tick; admission still reads live occupancy.
    objects: Vec<bri_vehicles::VehicleSnapshot>,
    claims: claims::Claims,
    interaction_budget: usize,
    objective_budget_tick: u64,
    objective_budget_used: bool,
    objective_cursor: Option<OwnerId>,
    objective_candidate: Option<OwnerId>,
    combat_budget: hand_combat::Budget,
    /// Blasts and sounds since bots last stepped (`perception`).
    stimuli: Vec<Stimulus>,
    /// Sounds players' weapons made since bots last stepped: who, where
    /// and how loud (`Session::hear_fighting`).
    noises: Vec<(OwnerId, Vec3, f32, bool)>,
    /// The tick's shared sight-ray budget (`sightlines`).
    sightlines: std::sync::Mutex<sightlines::Sightlines>,
    /// Who sides with whom, as answered this tick (`sight::bot_allies`):
    /// cleared every tick before the bots step, since every bot asks the
    /// same pairs thousands of times a tick.
    relations: std::sync::Mutex<rustc_hash::FxHashMap<(OwnerId, OwnerId), sight::Relation>>,
    /// Work counts for tests: relation asks, relations derived from the
    /// live state, and goof look-arounds (`surprise::LOOK_TICKS`).
    relation_asks: std::sync::atomic::AtomicU64,
    relation_answers: std::sync::atomic::AtomicU64,
    goof_looks: u64,
    breach_budget: u8,
    breach_work: breach::BreachWork,
    /// Live dials (`/botset`) and where overrides are kept.
    tuning: tuning::Tuning,
    /// CPU time spent in `step_bots` ([`crate::cpu_time`]), for the bot
    /// performance bar.
    pub(super) think_nanos: u64,
    /// Seats left since the session began, by why ([`interactions::Leave`]).
    leaves: BTreeMap<&'static str, u64>,
    /// Bots ignore allies' planned harm (no "get out of the way"), for
    /// tests that measure what heeding it is worth.
    deaf_to_allies: bool,
    /// Set while a spawn brick's bot is being admitted
    /// (`reconcile_bot_brick`): the admission joins the server's game
    /// before the brain exists, and that join is the brick's quiet
    /// business — never a member's announcement.
    pub(super) brick_admission: bool,
}
impl Bots {
    pub(super) fn invalidate_relations(&mut self) {
        self.relations.get_mut().unwrap().clear();
    }
}
impl Bots {
    pub(super) fn is_bot(&self, owner: OwnerId) -> bool {
        self.brains.contains_key(&owner)
    }
    /// The vehicle spawn brick that made this bot.
    pub(super) fn spawn_brick(&self, owner: OwnerId) -> Option<BrickId> {
        self.brains.get(&owner).and_then(|b| b.brick)
    }
    /// Where a brick's bot spawns: by its brick. A rules bot spawns where
    /// its game's members do — an intent's anchor is no spawn (see
    /// [`Brain::spawn_tethered`]).
    pub(super) fn home(&self, owner: OwnerId) -> Option<Vec3> {
        self.brains
            .get(&owner)
            .filter(|b| b.spawn_tethered())
            .map(|b| b.home)
    }
    /// A bot a mini-game's rules added, and the package that added it: it
    /// plays as a member, so the rules' player hooks hear of it.
    pub(super) fn rules_package(&self, owner: OwnerId) -> Option<&str> {
        self.by_rules.get(&owner).map(|(p, _)| p.as_str())
    }
    /// A bot a spawn brick made: it is the brick's, not a member's, and
    /// the rules' player hooks leave it out.
    pub(super) fn is_brick_bot(&self, owner: OwnerId) -> bool {
        self.is_bot(owner) && !self.by_rules.contains_key(&owner)
    }
    fn kind(&self, id: &str) -> Option<&BotKind> {
        self.kinds.iter().find(|k| k.id == id)
    }
    /// A bot was hurt: it turns on whoever did it.
    pub(super) fn note_hurt(&mut self, bot: OwnerId, source: Option<(OwnerId, Vec3)>, tick: u64) {
        if source.is_none() && self.brains.contains_key(&bot) {
            self.unnoticed_hits.insert(bot, ("hit by no one", tick));
        }
        if let Some(source) = source.filter(|(s, _)| *s != bot)
            && self.brains.contains_key(&bot)
        {
            self.hurt.insert(
                bot,
                Knowledge {
                    subject: source.0,
                    at: source.1,
                    observed: tick,
                    expires: tick.saturating_add(ticks(self.brains[&bot].kind.memory_seconds)),
                },
            );
        }
    }
}

fn yaw_to(delta: Vec3) -> f32 {
    delta.x.atan2(-delta.z)
}
/// Easing between seeded points pulls a drift toward zero: its spread is
/// sqrt(0.743) of one uniform draw's (the smoothstep's mean square). The
/// aim error is scaled back up to a uniform draw's spread, so `size` (the
/// kind's aim error, `perception`'s tracking lag) keeps its meaning.
const DRIFT_SPREAD: f32 = 1.08;
/// The aim error in radians (yaw, pitch) at `size`: a smooth seeded
/// drift within about it, so it never jumps and never settles.
fn aim_error(bot: OwnerId, tick: u64, size: f32) -> (f32, f32) {
    let salt = cadence::salt::AIM;
    let size = size * DRIFT_SPREAD;
    (
        cadence::drift(bot, salt, 0, tick, ERROR_TICKS) * size,
        cadence::drift(bot, salt, 1, tick, ERROR_TICKS) * size * 0.5,
    )
}

/// How much of the target's velocity a bot leads by: about all of it,
/// drifting a little under and over, seeded per bot.
pub(super) fn lead(bot: OwnerId, tick: u64) -> f32 {
    1.0 + LEAD_STRAY * cadence::drift(bot, cadence::salt::LEAD, 0, tick, LEAD_TICKS)
}

/// A strafe leg's length, in seconds, from a uniform draw `u`: `mean`
/// × 0.5 to 1.5, so legs keep their mean and vary by over a quarter.
fn leg(u: f32, mean: f32) -> f32 {
    mean * (0.5 + u.clamp(0.0, 1.0))
}

/// Ticks in one melee footwork cycle: in, back out, aside.
const FOOTWORK_TICKS: u64 = 110;
/// About how far a step back carries a melee fighter, in units.
const FOOTWORK_BACK: f32 = 0.6;

/// Where a melee fighter in its band steps this tick: in toward its target,
/// back out, a step aside, then a moment planted, each for a seeded share
/// of its own cycle, so no two bots step alike and none walks a circle.
/// Without `room` to give ground and stay in reach it plants instead of
/// stepping back, so its footwork never carries it out of its band (and
/// its fight into a chase and back).
fn footwork(bot: OwnerId, tick: u64, forward: Vec3, right: Vec3, room: bool) -> Vec3 {
    let salt = cadence::salt::FOOTWORK;
    let (k, f) = cadence::cycle(bot, salt, tick, FOOTWORK_TICKS);
    let lunge = cadence::spread(bot, salt, k, 0.15, 0.3);
    let back = lunge + cadence::spread(bot, salt, k ^ 1 << 32, 0.15, 0.25);
    let aside = back + cadence::spread(bot, salt, k ^ 3 << 32, 0.15, 0.25);
    if f < lunge {
        forward * 0.5
    } else if f < back {
        if room { -forward * 0.35 } else { Vec3::ZERO }
    } else if f < aside {
        let side = if cadence::spread(bot, salt, k ^ 2 << 32, 0.0, 1.0) < 0.5 {
            1.0
        } else {
            -1.0
        };
        right * side * 0.4
    } else {
        Vec3::ZERO
    }
}

/// How far below `at` the floor is, within a step up and a drop `body`
/// walks down: `None` where it would walk off into a fall.
fn floor_below(simulation: &crate::simulation::Simulation, at: Vec3, body: &Body) -> Option<f32> {
    super::admin_players::world_ray(
        simulation,
        at + Vec3::Y * 0.5,
        Vec3::NEG_Y,
        0.5 + body.step + body.drop,
    )
}
/// Whether a bot with `goal` standing at `feet` is at its work, where
/// getting nowhere is not a stall: at the body or brick it works, pressing
/// against it is the work. An item is armed by reaching it, so on the way
/// there (`routed`: a waypoint still ahead, such as a step up near as it
/// is across) getting nowhere is a stall.
fn at_work(goal: Option<Goal>, feet: Vec3, body: &Body, routed: bool, feet_only: bool) -> bool {
    match goal {
        Some(Goal::Objective(p)) => {
            flat(p - feet).length() < body.width + 1.0
                && (!feet_only || (p.y - feet.y).abs() <= body.height)
        }
        Some(Goal::Interact(p)) => flat(p - feet).length() < body.width + 1.0,
        Some(Goal::Arm(p)) => !routed && flat(p - feet).length() < body.width + 1.0,
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PartialRoute {
    Limited,
    Exhausted,
}

/// A long-distance partial route can get the body moving while it replans
/// from the nearer position. Short or backwards detours need the retained
/// frontier instead: repeatedly restarting them can never find the way round.
fn useful_partial_progress(
    feet: Vec3,
    target: Vec3,
    end: Option<Vec3>,
    width: f32,
    height: f32,
) -> bool {
    let threshold = width * 8.0;
    end.is_some_and(|end| {
        let before = flat(target - feet).length();
        let after = flat(target - end).length();
        // Reaching the right column on the wrong floor can mean a long
        // walk away from the stairs. Keep searching from the same frontier.
        if after <= crate::nav::ARRIVAL_RADIUS
            && (target.y - end.y).abs() > crate::nav::ARRIVAL_HEIGHT
        {
            return false;
        }
        (before >= threshold * 2.0 && after >= threshold && before - after >= threshold)
            // A whole body's rise toward another floor is real progress,
            // even when the target remains close in the horizontal plane.
            || (target.y - feet.y).abs() - (target.y - end.y).abs() >= height
    })
}

/// Minimum vertical rise that puts an observed point within a melee reach.
fn support_jump_rise(eye: Vec3, target: Vec3, reach: f32, apex: f32) -> Option<f32> {
    let d = target - eye;
    if !d.is_finite()
        || !reach.is_finite()
        || !apex.is_finite()
        || reach <= 0.0
        || apex <= 0.0
        || d.y <= 0.0
        || d.length() <= reach
    {
        return None;
    }
    let room = reach * reach - d.x * d.x - d.z * d.z;
    if room < 0.0 {
        return None;
    }
    let rise = d.y - room.sqrt();
    (rise > 0.0 && rise <= apex).then_some(rise)
}

/// Horizontal speed, units a second, under which the stall judge's jump is
/// a jump in place (over what its shins catch): faster, it carries the bot
/// on and is judged as a hop.
const STILL_HOP: f32 = 1.0;
/// Seconds a hop from level ground is in the air ([`crate::route::hop_flight`]).
fn hop_flight(tuning: &crate::player::PlayerTuning, jets: f32) -> f32 {
    crate::route::Motion::of(tuning).hop(jets, 0.0)
}
/// A hop keeps the way it was moving: whether it comes down on floor
/// (a bot hopping at a deck's edge went off it), after [`hop_flight`]
/// with `jets` seconds of jets.
fn hop_lands(
    simulation: &crate::simulation::Simulation,
    feet: Vec3,
    velocity: Vec3,
    tuning: &crate::player::PlayerTuning,
    jets: f32,
) -> bool {
    let drift = flat(velocity) * hop_flight(tuning, jets);
    super::admin_players::world_ray(simulation, feet + drift + Vec3::Y * 0.5, Vec3::NEG_Y, 1.5)
        .is_some()
}
fn wrap(a: f32) -> f32 {
    (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}
fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}
/// Turn `from` toward `to` by at most `step` radians.
fn turn(from: f32, to: f32, step: f32) -> f32 {
    wrap(from + wrap(to - from).clamp(-step, step))
}

/// An enemy a bot sees, and by which way.
#[derive(Clone, Copy)]
struct Seen {
    owner: OwnerId,
    /// Its eye and feet as seen along the way (through an opening, where
    /// they would stand were the partner's side right behind it).
    eye: Vec3,
    feet: Vec3,
    /// Where a shot at it aims, as seen along the way
    /// ([`sightlines::aim_point`]).
    aim: Vec3,
    /// Where its feet really are.
    real: Vec3,
    way: Way,
}
/// What one bot sees this tick.
struct Sight {
    target: Option<Seen>,
    resume: Option<OwnerId>,
}

impl Session {
    /// One brain tick per bot: see, choose a goal, find the way, aim and
    /// pull the trigger.
    pub(super) fn step_bots(&mut self) -> Result<()> {
        if self.bots.brains.is_empty() {
            if !self.bots.navs.is_empty() {
                self.bots.navs.clear();
                self.simulation.track_collision_changes(false);
            }
            return Ok(());
        }
        self.simulation.track_collision_changes(true);
        let changes = self.simulation.take_collision_changes();
        let tick = self.simulation.state().tick;
        let crowd = self.bots.brains.len();
        self.bots.breach_budget = 2;
        for (body, nav) in &mut self.bots.navs {
            nav.invalidate_all(&changes, body);
            nav.begin_tick_for(crowd);
            nav.set_now(tick);
        }
        self.observe_bot_objects();
        for brick in self.bot_bricks_pending() {
            self.reconcile_bot_brick(brick, None)?;
        }
        for bot in self.rules_bots_gone() {
            self.drop_bot(bot)?;
        }
        let tick = self.simulation.state().tick;
        if tick.is_multiple_of(30) {
            self.sync_bot_minigames()?;
        }
        // Relations are answered afresh each tick (`sight::bot_allies`).
        self.bots.invalidate_relations();
        self.bots.objective_candidate = objectives::next_turn(
            self.bots.objective_cursor,
            self.bots
                .brains
                .iter()
                .filter(|(bot, brain)| {
                    !brain.resting
                        && self.riding.driver_of(**bot).is_none()
                        && !self.riding.is_riding(**bot)
                        && brain.objective.ready(tick)
                        && brain.kind.weight("objective") > 0.0
                        && self.peers.get(bot).is_some_and(|p| p.combat.alive)
                })
                .map(|(bot, _)| *bot),
        );
        // Bots share the grid's sampling budget; start with a different one
        // each tick so none waits behind the others.
        let mut bots: Vec<OwnerId> = self.bots.brains.keys().copied().collect();
        if !bots.is_empty() {
            let len = bots.len();
            bots.rotate_left(tick as usize % len);
        }
        // One bot's failure is that bot's: it is told and the rest step.
        // Nothing a bot's step does can fail the whole session (its errors
        // are refused controls, commands or embodiment for that bot), so
        // none is passed up.
        for bot in bots {
            if let Err(error) = self.step_bot(bot, tick, &changes) {
                self.bot_step_failed(bot, tick, &error);
            }
        }
        self.bots
            .failed_told
            .retain(|b, _| self.bots.brains.contains_key(b));
        self.bots
            .stall_told
            .retain(|b, _| self.bots.brains.contains_key(b));
        self.bots
            .dead_end_told
            .retain(|b, _| self.bots.brains.contains_key(b));
        self.bots.stimuli.clear();
        self.hear_alerts(tick);
        self.tell_reports(tick);
        self.hear_fighting(tick);
        Ok(())
    }
    /// `bot` is no longer a bot: a rule's hook run inside this tick's
    /// turns (`on_damage` from a hit, `on_drop`, an activated brick's
    /// events) removed it, at once (`remove_bot`). Its turn, or the turn the
    /// tick still had for it, ends there; nothing it held is looked up again.
    fn bot_gone(&self, bot: OwnerId) -> bool {
        !self.bots.brains.contains_key(&bot)
    }
    /// Tell that `bot`'s step failed: to the log and the host's admins as
    /// an Add-On problem (`packages::note`, told at most once a minute per
    /// code), and at most once a minute per bot however often it fails.
    /// The bot stays; it steps again next tick.
    fn bot_step_failed(&mut self, bot: OwnerId, tick: u64, error: &anyhow::Error) {
        self.bots.failed_steps += 1;
        if self.bots.failures.len() < FAILURES_KEPT {
            self.bots.failures.push((bot, tick, format!("{error:#}")));
        }
        let due = self
            .bots
            .failed_told
            .get(&bot)
            .is_none_or(|at| tick >= at.saturating_add(BOT_FAILURE_EVERY));
        if !due {
            return;
        }
        self.bots.failed_told.insert(bot, tick);
        let kind = self
            .bots
            .brains
            .get(&bot)
            .map_or("?", |b| b.kind.id.as_str());
        let message = format!("bot {bot} ({kind}) could not think this tick: {error:#}");
        match self.packages.as_mut() {
            Some(host) => super::packages::note(
                host,
                bri_package_runtime::Diagnostic::warning("bot.step", message)
                    .at(format!("bots/{kind}")),
            ),
            None => bri_console::warn(&message),
        }
    }
    /// One console line when a bot's second walk window in a row has gone
    /// nowhere (the point it plans again): where it is, what it was after
    /// and the nearest map mover with its gap, so a stall at a door can be
    /// told from one at a wall. At most one line a bot every
    /// [`STALL_TELL_TICKS`].
    fn tell_stall(&mut self, bot: OwnerId, feet: Vec3, tick: u64) {
        if self
            .bots
            .stall_told
            .get(&bot)
            .is_some_and(|at| tick < at + STALL_TELL_TICKS)
        {
            return;
        }
        self.bots.stall_told.insert(bot, tick);
        let Some(brain) = self.bots.brains.get(&bot) else {
            return;
        };
        let door = match self.mover_gaps(bot, STALL_DOOR_SIGHT).first() {
            Some((gap, id)) => {
                let opens = self
                    .map_mover_params(id)
                    .is_some_and(|p| p.contains_key("bots_open"));
                format!(
                    "nearest map mover {id} {gap:.2} away{}",
                    if opens { " (bots_open)" } else { "" }
                )
            }
            None => format!("no map mover within {STALL_DOOR_SIGHT}"),
        };
        bri_console::warn(format!(
            "bot {bot} ({}) stalled at ({:.2}, {:.2}, {:.2}): goal {:?}, {} waypoints{}, replans {}, walk {}; {door}",
            brain.kind.id,
            feet.x,
            feet.y,
            feet.z,
            brain.goal,
            brain.plan.len(),
            if brain.partial_route.is_some() {
                " (partial route)"
            } else {
                ""
            },
            brain.replans,
            if brain.acted.held_back {
                "held back by a drop or blast"
            } else {
                "not held back"
            },
        ));
    }
    /// The current native route, borrowed for host diagnostics only.
    pub fn bot_route(&self, bot: OwnerId) -> Option<&[Waypoint]> {
        self.bots.brains.get(&bot).map(|b| b.plan.as_slice())
    }

    /// Work counts for tests: (relation asks, relations derived from the
    /// live state, goof look-arounds) since the session began.
    #[doc(hidden)]
    pub fn bot_work_counts(&self) -> (u64, u64, u64) {
        use std::sync::atomic::Ordering::Relaxed;
        (
            self.bots.relation_asks.load(Relaxed),
            self.bots.relation_answers.load(Relaxed),
            self.bots.goof_looks,
        )
    }
    /// Failed steps and their first bounded diagnostic records.
    pub fn bot_step_failures(&self) -> (u64, &[(OwnerId, u64, String)]) {
        (self.bots.failed_steps, &self.bots.failures)
    }
    /// Work counts of the route grids, for tests and probes: (floor
    /// samples, leap arcs swept, drop and jump edges swept, floor samples
    /// forgotten) since the session began, over every body size.
    pub fn nav_work_counts(&self) -> (u64, u64, u64, u64) {
        self.bots
            .navs
            .iter()
            .fold((0, 0, 0, 0), |(a, b, c, d), (_, nav)| {
                (
                    a + nav.sampled,
                    b + nav.swept,
                    c + nav.edged,
                    d + nav.forgotten,
                )
            })
    }
    /// Seats bots left since the session began, by why: `wrecked`,
    /// `overturned`, `undrivable`, `bail_out`, `stalled`, `walk_the_rest`,
    /// `got_off_to_fight`, `no_driver`, `other_way`, `gun_lost`,
    /// `nothing_to_do`.
    pub fn bot_seat_leaves(&self) -> &BTreeMap<&'static str, u64> {
        &self.bots.leaves
    }
    /// Make bots ignore their allies' planned harm (`true`), to measure
    /// what stepping out of it is worth.
    #[doc(hidden)]
    pub fn set_bots_deaf_to_allies(&mut self, deaf: bool) {
        self.bots.deaf_to_allies = deaf;
    }
    /// Make every step of `bot` fail (None: none), to test that one bot's
    /// failure leaves the others thinking.
    #[doc(hidden)]
    pub fn fail_bot_steps(&mut self, bot: Option<OwnerId>) {
        self.bots.failing = bot;
    }
    /// A new game, round or team: what the bot knew of its old one goes.
    fn bot_note_context(&mut self, bot: OwnerId) {
        let context = self.game_of(bot).and_then(|game| {
            Some((
                game,
                self.minigames.game(game).ok()?.round,
                self.minigames
                    .player(self.peers.get(&bot)?.combat.player)
                    .ok()?
                    .team,
            ))
        });
        if let Some(brain) = self.bots.brains.get_mut(&bot)
            && brain.evidence_context != context
        {
            brain.evidence_context = context;
            brain.forget_evidence();
            self.bots.claims.release_owner(bot);
            self.bots.hurt.remove(&bot);
            self.bots.claims.forget(bot);
        }
    }
    /// A dead bot asks to come back once its wait is up, and starts its
    /// next life knowing nothing of this one.
    fn step_dead_bot(&mut self, bot: OwnerId, tick: u64) -> Result<()> {
        let respawn_tick = self.peers[&bot].combat.respawn_tick;
        // A brick's bot comes back about a second after it may; a rules
        // bot soon after its game lets it (Slayer's bot respawn time).
        // Each death adds its own seeded delay, so bots one blast killed
        // do not all come back on the same tick.
        let (lo, hi) = if self.bots.by_rules.contains_key(&bot) {
            RULES_RESPAWN
        } else {
            BRICK_RESPAWN
        };
        let delay = cadence::spread(bot, cadence::salt::RESPAWN, respawn_tick, lo, hi);
        let wait = ticks(delay);
        // V21's hole bots (`isHoleBot`) ignore the game's player respawn:
        // their brick calls `spawnHoleBot` on its own clock, held or not.
        // The brick's Item Respawns (`%brick.itemRespawnTime`) is that
        // clock when it names one; otherwise a second inside a minigame
        // and five out of any (V21's `holeBotDisabled` floors).
        let hole = self
            .bots
            .is_brick_bot(bot)
            .then(|| self.bots.spawn_brick(bot))
            .flatten()
            .filter(|brick| self.simulation.state().bricks.contains_key(brick));
        let ready = if let Some(brick) = hole {
            let spawn = &self.simulation.state().bricks[&brick].item_spawn;
            let hold = if spawn.respawn_ms != bri_world::ItemSpawn::default().respawn_ms {
                (u64::from(spawn.respawn_ms) * u64::from(bri_weapons::TICK_HZ)).div_ceil(1000)
            } else if self.game_of(bot).is_some() {
                HOLE_RESPAWN_IN_GAME
            } else {
                HOLE_RESPAWN_OUT_OF_GAME
            };
            tick >= self.peers[&bot].combat.died_tick.saturating_add(hold)
        } else {
            tick >= respawn_tick + wait
        };
        if self.bots.brains[&bot].auto_respawn && ready {
            // A bot a bite turned comes back as its own kind.
            if let Some(born) = self.bots.brains.get_mut(&bot).and_then(|b| b.born.take()) {
                self.bots.invalidate_relations();
                self.bots.brains.get_mut(&bot).unwrap().kind = born.clone();
                self.embody_bot(bot, &born)?;
            }
            if hole.is_some() {
                // `spawnHoleBot`: straight back to its brick.
                let player = self.peers[&bot].combat.player;
                let effects = self
                    .minigames
                    .execute(bri_minigames::Command::ForceRespawn { target: player })
                    .map_err(|e| anyhow::anyhow!("Hole bot respawn rejected: {e}"))?;
                let _ = self.apply_minigame_effects(effects);
                // The respawn's loadout emptied the hands; the brick's
                // item comes back with the new life.
                self.equip_brick_bot_item(bot);
            } else {
                let _ = self.request_respawn(bot);
            }
        }
        // Respawn has already reset the new body before running spawn hooks.
        if !self.is_alive(bot) {
            self.reset_bot_life(bot);
        }
        Ok(())
    }

    pub(super) fn reset_bot_life(&mut self, bot: OwnerId) {
        if let Some(brain) = self.bots.brains.get_mut(&bot) {
            // A new life starts knowing nothing of the old one, and a
            // goal change alone cannot promise that: it only resets
            // the route when the goal actually changes. A bot that
            // died on its way home is already headed there, so the
            // change is a no-op and its stalls survive it -- the
            // check that guarded this point killed the host over
            // them. Wipe the route's state directly, whatever the
            // old goal was.
            brain.goal = None;
            brain.reset_navigation();
            brain.replans = 0;
            brain.progress.reset();
            brain.forget_evidence();
            brain.posed = false;
            brain.spot = None;
            brain.combat = hand_combat::State::default();
            brain.native_combat_tick = None;
            brain.objective = objectives::State::default();
            self.bots.hurt.remove(&bot);
            brain.dry = 0;
            brain.rehome = !brain.tethered();
            brain.leash = brain.home;
            self.bots.claims.release_owner(bot);
            self.bots.claims.forget(bot);
            brain.vehicle_since = None;
            brain.hull = None;
            brain.sweep = None;
            brain.edge_stop = false;
            brain.traffic_pass = None;
            brain.run_up = None;
            brain.vehicle_headway.clear();
            brain.fire_down = false;
            brain.objective_tool = false;
            brain.surprise.new_life();
            brain.breach = breach::State::default();
            brain.chase_offset = Vec3::ZERO;
            brain.pinned = None;
            brain.confined = None;
            // A life it ended itself begins where respawning brought it.
            brain.life = brain
                .life
                .filter(|(_, ended)| *ended)
                .map(|_| (Vec3::NAN, true));
        }
    }
    /// The turn a rule holds a held-still bot to (`set_bot_facing`), as
    /// yaw and pitch from its eyes: the same look math as its aim, with no
    /// error. Shots leave the muzzle at eye height, so aiming from the feet
    /// would send every shot over a target's head by the bot's own eye
    /// height. `None` when it has no facing hold, or its target sits right
    /// at its eyes (nothing to turn toward; its heading stays). A tracked
    /// object that is gone releases the hold.
    fn held_gaze(&mut self, bot: OwnerId) -> Option<(f32, f32)> {
        let target = self.bots.brains.get(&bot)?.rules_facing.clone()?;
        // Where the target is now; a gone object takes the hold with it.
        let at = match &target {
            FacingTarget::Point(at) => Vec3::from(*at),
            FacingTarget::Object(o) => match self.object_centre(*o) {
                Some(at) => at,
                None => {
                    let brain = self.bots.brains.get_mut(&bot).unwrap();
                    brain.rules_facing = None;
                    return None;
                }
            },
        };
        let eyes: Vec3 = self.peers.get(&bot)?.player.eye();
        let d = at - eyes;
        if d.length() < 1e-3 {
            return None;
        }
        Some((yaw_to(d), d.y.atan2(flat(d).length()).clamped(-1.5, 1.5)))
    }
    /// A bot the rules hold still, or one a player rides or carries: it
    /// stands (or is moved), holding its fire, and thinks no further — an
    /// anchored intent excepted, which it walks out as pure locomotion.
    /// Whether it was held.
    fn step_held_bot(&mut self, bot: OwnerId, tick: u64) -> Result<bool> {
        // Held still by the rules: it stands, holding its fire — unless an
        // anchored intent has it walking to its anchor first.
        if self.bots.brains.get(&bot).is_some_and(|b| b.resting) {
            // The normal path below is skipped for a held bot, so its anchor
            // moves here: a follow's leader feet, a guard's post, the patrol
            // point it heads for; a flee that has run its time and a leader
            // gone for good are let go. A fleeing intent keeps a held bot in
            // place — it does not run while held.
            self.bot_follow_intent(bot, tick);
            // A rule holds its facing too: turn toward where its target is
            // now, so a moving one stays in view and a gone one is let go.
            let gaze = self.held_gaze(bot);
            let feet = Vec3::from(self.peers[&bot].player.state().feet);
            let brain = self.bots.brains.get_mut(&bot).unwrap();
            // Where it walks now, if anywhere: its anchor once it has strayed
            // past the leash that intent keeps (a follow's distance, a guard's
            // radius), or the next patrol point. Walking owns the turn while
            // it lasts; standing resumes the held gaze.
            let intent = brain
                .intent
                .as_ref()
                .filter(|_| brain.rules_locomotion)
                .map(|h| h.intent.clone());
            let walk_to = match intent {
                Some(BotIntent::Follow { distance, .. })
                    if flat(brain.home - feet).length() > distance =>
                {
                    Some(brain.home)
                }
                Some(BotIntent::Guard { radius, .. })
                    if flat(brain.home - feet).length() > radius =>
                {
                    Some(brain.home)
                }
                Some(BotIntent::Patrol { .. }) => brain.patrol_point(feet),
                _ => None,
            };
            match (walk_to, gaze) {
                // Walking owns the turn: it faces where it is going.
                (Some(at), _) => {
                    brain.yaw = yaw_to(at - feet);
                    brain.pitch = 0.0;
                }
                (None, Some((yaw, pitch))) => {
                    // The stored heading keeps step with the turn: waking or
                    // releasing the facing starts from its last gaze.
                    brain.yaw = yaw;
                    brain.pitch = pitch;
                }
                _ => {}
            }
            brain.confined = None;
            brain.objective.suspend(tick);
            brain.native_combat_tick = None;
            brain.objective_tool = false;
            brain.sequence += 1;
            let sequence = brain.sequence;
            let input = MoveInput {
                yaw: brain.yaw,
                pitch: brain.pitch.clamp(-1.5, 1.5),
                jump: self.vehicles.is_mounted(bot),
                forward: f32::from(walk_to.is_some()),
                ..Default::default()
            };
            let release = std::mem::take(&mut brain.fire_down);
            self.movement(bot, sequence, input)?;
            self.vehicles.set_fire(bot, false);
            if release && !self.abort_bot_hand_charge(bot)? {
                let _ = self.weapon_trigger(bot, false, Vec3::ZERO, false);
            }
            return Ok(true);
        }
        // Ridden by a player who steers it, or carried by one
        // (`mountObject`): its brain rests.
        if self.riding.driver_of(bot).is_some() || self.riding.is_riding(bot) {
            let brain = self.bots.brains.get_mut(&bot).unwrap();
            brain.confined = None;
            brain.objective.suspend(tick);
            brain.native_combat_tick = None;
            brain.objective_tool = false;
            let release = std::mem::take(&mut brain.fire_down);
            self.vehicles.set_fire(bot, false);
            if release && !self.abort_bot_hand_charge(bot)? {
                self.weapon_trigger(bot, false, Vec3::ZERO, false)?;
            }
            return Ok(true);
        }
        Ok(false)
    }
    /// Its kind's own rules each tick: a swimmer out of water in a
    /// mini-game lasts only so long (the Shark's `hFishOutOfWater`), and its
    /// emote plays once each life (a zombie's arms out ahead). Whether it
    /// died of them.
    fn bot_kind_rules(
        &mut self,
        bot: OwnerId,
        wet: bool,
        feet: [f32; 3],
        tick: u64,
    ) -> Result<bool> {
        let gasping = self.bots.brains[&bot]
            .kind
            .out_of_water_seconds
            .filter(|_| !wet && self.game_of(bot).is_some());
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        brain.dry = if gasping.is_some() { brain.dry + 1 } else { 0 };
        if gasping.is_some_and(|seconds| brain.dry as f32 >= seconds * 120.0) {
            brain.dry = 0;
            self.kill(bot, None, combat::DamageKind::Suicide, None)?;
            return Ok(true);
        }
        // Harm on touch, whatever it is doing (`ability`).
        self.bot_contact(bot, tick)?;
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        // Its kind's emote, once each life (a zombie's arms out ahead).
        if !brain.posed {
            brain.posed = true;
            if let Some(name) = brain.kind.emote.clone() {
                self.emote_cue(
                    tick,
                    crate::presentation::CueKind::Emote { actor: bot, name },
                    feet,
                );
            }
        }
        Ok(false)
    }
    fn step_bot(&mut self, bot: OwnerId, tick: u64, changes: &[(Vec3, Vec3)]) -> Result<()> {
        if let Some(brain) = self.bots.brains.get_mut(&bot) {
            brain.driving = None;
        }
        if self.bots.failing == Some(bot) {
            anyhow::bail!("this bot's steps were made to fail");
        }
        // A rule's hook in an earlier bot's turn this tick took it away.
        if self.bot_gone(bot) {
            return Ok(());
        }
        if self.bots.brains[&bot].objective.drive(self, bot).is_none() {
            self.promote_bot_seat(bot)?;
        }
        self.bot_note_context(bot);
        let Some(peer) = self.peers.get(&bot) else {
            return Ok(());
        };
        if !peer.combat.alive {
            return self.step_dead_bot(bot, tick);
        }
        // Zero-delay spawn policy runs in this tick's event phase before
        // this new body may make its first autonomous attack.
        if peer.combat.spawn_tick == tick
            && self.bots.brains[&bot].brick.is_some_and(|brick| {
                self.simulation.state().bricks.get(&brick).is_some_and(|b| {
                    b.events
                        .iter()
                        .any(|r| r.enabled && r.input.eq_ignore_ascii_case("onBotSpawn"))
                })
            })
        {
            return Ok(());
        }
        if self.step_held_bot(bot, tick)? {
            return Ok(());
        }
        if !self.seated(bot) {
            let brain = self.bots.brains.get_mut(&bot).unwrap();
            brain.vehicle_since = None;
            brain.hull = None;
            brain.sweep = None;
            brain.edge_stop = false;
            brain.traffic_pass = None;
            brain.run_up = None;
            brain.vehicle_headway.clear();
            brain.mount_anchor = None;
        }
        self.bot_turn(bot, tick, changes)
    }
}

#[cfg(test)]
mod footwork_tests;
#[cfg(test)]
mod hop_tests;
#[cfg(test)]
mod navigation_body_tests;
#[cfg(test)]
mod strafe_tests;
#[cfg(test)]
mod trap_progress_tests;
#[cfg(test)]
mod work_tests;
