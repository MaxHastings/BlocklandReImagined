# Bot brain split by phase

`step_bot` was one function of about 2,200 lines in a 6,100 line `bots.rs`.
A bot's tick is now nine phases under `session/bots/step/`, each a file that
names what it reads and returns what it hands on: sense, appraise, choose, aim,
route, play, gaze, motion, finish (`step/mod.rs` shows the order). The brain's
own state, path following, the weapon bands and the tests moved to their own
files too, leaving about 1,350 lines in `bots.rs`.

The code inside the phases is the old code; nothing about how bots act changed.
Proof: each run of `bot_act` logged its input, waypoint, behaviour, trigger,
facing, position and goal (temporary code, not committed). Over `cargo test -p
bri-sim`, the 121,153 decisions from 57 test threads are identical before and
after.

Next, if a phase gets hard to work in: `appraise`, `choose` and `motion` are
still long single functions.
