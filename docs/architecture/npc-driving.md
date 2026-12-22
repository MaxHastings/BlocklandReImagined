# NPC driving design

Status: design for the rewrite. The line-and-proof code exists
(`interactions/line.rs`) and is not wired into the live bots.

Decided 2026-12-22 (Maxwell): each track carries its road. The driver reads
it; it does not find it.

## What we want

A rival that is fun to race on any track anyone builds from bricks, and later
in any mode that drives. It uses a player's controls and physics, takes a
player's consequences, has a recognisable style, and behaves the same on every
computer. Nothing is recorded from a human and nothing names a map.

A track says where its road goes. A mode says what counts.

## Why the current driver cannot get there

It does not know where the road is. It aims along a straight line between
sparse points and tries random variations of that line in a private copy of
the world.

## The road

The road is data the track carries, placed by its builder or, later, proposed
by a tool that the builder can correct. It is never a recorded run.

- A graph of points on the road, dense enough that following it between
  neighbours stays on the road. It may split and rejoin: alternative routes
  and shortcuts are branches.
- A jump is a marked link with its take-off point.
- No map name appears in code. A new track needs only its road.
- A shortcut that is not on the road is not taken.

SpeedKart's per-track point lists are the first such data. They have no
branches yet and are too sparse on some stretches.

### Making and changing a road

None of this is built yet, and it is game and builder work beside the driver.

- A builder places road points in game, in order, as they would checkpoints:
  drive or walk to a spot and mark it, split from a point to add a branch,
  mark a jump's take-off. The points can be moved and removed.
- The road is saved with the track, so a copied or shared track keeps it.
- When bricks change, the touched stretches are proved again. A stretch that
  no longer passes is reported to the builder and host by place. A change that
  opens a better way adds nothing until it is marked.
- On a track with no road the bots drive by eye toward the mode's points, as
  they do off a course today, will often fail, and the host is told the track
  has no road.
- A tool that proposes a road, for the builder to correct, comes after the
  one-track proof. It is not promised to find every road.

## Parts

Each part has one job and can be tested alone.

| # | Part | Takes | Gives |
| --- | --- | --- | --- |
| 1 | Line and speed | road, the chassis's handling | where to be and how fast, slowing before corners |
| 2 | Proof | line and speed, the real vehicle | the same, confirmed by driving it in private; a stretch that fails is re-timed |
| 3 | Driver | proven lines, karts nearby | pedals and mouse: choose a branch, follow, pass, give room or lean, recover |

Parts 1 and 2 run in the background when a mode starts and where bricks
change, and are kept by road, chassis and world version. Only part 3 thinks
every tick. It rehearses a short way ahead only to deal with other karts and
to get back on the line.

At a split a driver chooses among the branches its proof got through, by
their time, the traffic on them and its style. A branch its kart cannot make
is not offered. Another kind of vehicle brings its own parts 1 and 2.

### Speed and heading

Being able to reach a place depends on how fast and which way you arrive, so
speed is solved along the line backwards from each corner and jump. A jump
carries a take-off speed range; if the road behind it is too short to reach
it, the line includes backing up for it.

### What a proof measures and when it stops

The real vehicle drives the line. At each station it must be near the line
and not fallen or stuck. At the first station that fails, the stretch before
it is slowed. After a fixed number of corrections at the same place the
branch is not offered; if it is the only way, the best attempt is kept, the
bot drives it and may fall as a player would, and the log says the stretch is
unproven. Nothing is retried at random.

### Changes during a race

The world has a version and reports the boxes that changed. Only stretches a
box touches are proved again. Doors on timers and brick events are not part
of a proof; the driver notices it has left its line and recovers, and timed
obstacles are unsupported until a proof can run them.

## Ownership

The road belongs to the track. The driver needs no surface search of its own:
the fixed world it rehearses in is the engine's versioned snapshot
(`Simulation::static_world`).

## Rules every part keeps

- Work is budgeted in candidates and simulated ticks, never in cores or
  seconds. A computer with fewer cores thinks longer, not differently.
- The game never waits for bot thinking. An answer is taken up at the first
  tick after it is ready, and until then the driver steers by eye. The same
  question gets the same answer on any computer; only when it arrives differs.
  Lines are worked out when the mode starts, ahead of the race. Blocking is
  for tests only.
- The proof steps the vehicle through the same code as the live game: water
  forces, surface grip, openings and brick events included.
- Scores come from the live arrangement (background thinking, several karts).
- No resets, boosts, uprighting or forces that a player does not have.

## Gaps to close before any tuning

1. The road is too sparse on some stretches and has no branches.
2. Turns are met too fast: one stretch is decided at a time. (Part 1.)
3. Search effort depends on core count. (Budget rule.)
4. Live answers arrive whenever the machine finishes, one question shared by
   all karts. (Lines are shared work, not per kart.)
5. The rehearsal ignores water forces, openings, surface grip and brick
   events. (One vehicle step for both.)
6. Its arrival distance differs from the mode's. (The mode states it.)
7. No committed way to repeat a measurement. (Commit the track harness.)
8. The follower cannot turn round or reverse to rejoin its line.

## Old code to delete in the same work

- `interactions/planner.rs`: the stretch-by-stretch random search and its
  memory by point pairs.
- `interactions/wheeled.rs`: `Move`, `Move::guess`, run-ups and offsets as
  the way to describe a road.
- `interactions/wheel.rs`: the stretch ("leg") bookkeeping and the
  straight-line road.
- `interactions/pilot.rs`: its own look-ahead over sparse points, merged into
  the one line follower.

There is no fallback to the old search. If a part fails its proof, this design
is reconsidered.

## First proof, and what would show the design is wrong

One bot finishes a whole track in the live game, following a proven line on a
road that has been checked against the track. Then packs and the other tracks.

The design is wrong, and work stops to report it instead of patching, if:

- on a track with a correct road, getting through still needs a fix for a
  particular place, random trying, or constants tuned per track; or
- the live kart leaves a line that held in the proof, for reasons other than
  another kart or a changed world.

So far the proof (not the live game) has driven the existing point lists to
the end on 2 of 18 tracks, North Pole and Cavern Cross. That the rest fail
mainly because their points are sparse is not yet checked.

## Done

- Bots finish all 18 tracks, alone and in packs, from varied grid places.
- They pass, avoid and fight for position, with recognisably different styles
  and believable mistakes.
- Same controls and physics as a player; no resets or map-specific fixes.
- A driving task that is not a race still passes.
- Thinking never stalls the game.
- Tracks not used while building this (a newly built or edited save) work
  without changes.
- Max wants to race them again.

Earlier evidence: [2026-12-21 look-ahead driver](../progress/2026-12-21-lookahead-driver.md).
