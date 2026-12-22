//! One living bot's tick, in order: it senses, appraises what is at stake,
//! chooses a behaviour, sets that behaviour's goal, routes to it, adds what
//! happens beside the route, looks, moves, and carries the result out. Each
//! phase is a file, and what one hands the next is the struct it returns. A
//! phase that returns `None` has ended the bot's tick.
// Each phase takes by name exactly the earlier phases it reads.
#![allow(clippy::too_many_arguments)]
use super::*;

mod appraise;
mod choose;
mod perform;
mod sense;
use perform::Act;
mod aim;
mod finish;
mod gaze;
mod motion;
mod play;
mod route;

use aim::Aim;
use appraise::Stakes;
use choose::Choice;
use gaze::Gaze;
use motion::Motion;
use play::Play;
use route::Route;
use sense::Senses;

/// The pitch that looks along `delta`.
fn pitch_to(delta: Vec3) -> f32 {
    delta.y.atan2(flat(delta).length()).clamp(-1.5, 1.5)
}

/// Whether a peer's body overlaps these bounds in height: one rule for
/// walking round allies and for telling a jam from a stall.
fn on_level((lo, hi): ([f32; 3], [f32; 3]), p: &Peer) -> bool {
    let (a, b) = p.player.world_bounds();
    a[1] < hi[1] && b[1] > lo[1]
}

impl Session {
    pub(super) fn bot_turn(
        &mut self,
        bot: OwnerId,
        tick: u64,
        changes: &[(Vec3, Vec3)],
    ) -> Result<()> {
        let Some(senses) = self.bot_sense(bot, tick, changes)? else {
            return Ok(());
        };
        let Some(stakes) = self.bot_appraise(bot, tick, &senses)? else {
            return Ok(());
        };
        let Some(choice) = self.bot_choose(bot, tick, &senses, &stakes)? else {
            return Ok(());
        };
        let Some(aim) = self.bot_aim(bot, tick, &senses, &stakes, &choice)? else {
            return Ok(());
        };
        let Some(route) = self.bot_waypoint(bot, tick, &senses, &stakes, &choice)? else {
            return Ok(());
        };
        let Some(play) = self.bot_play(bot, tick, &senses, &stakes, &choice, &aim, &route)? else {
            return Ok(());
        };
        let Some(gaze) = self.bot_look(bot, tick, &senses, &stakes, &choice, &aim, &play)? else {
            return Ok(());
        };
        let Some(motion) = self.bot_motion(bot, tick, &senses, &stakes, &choice, &aim, &play)?
        else {
            return Ok(());
        };
        self.bot_finish(
            bot, tick, senses, &stakes, &choice, &route, &play, &gaze, motion,
        )
    }
}
