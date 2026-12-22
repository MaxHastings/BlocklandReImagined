# NPC driving design

**Paused 2026-12-22.** Maxwell made kart racing the lowest priority. The
design below is decided and not built.

Decided 2026-12-22 (Maxwell): each track carries its road, and a bot drives it
by looking a short way down the road and correcting every tick. Nothing is
searched, rehearsed or remembered.

## Where it stands

The branch still holds the replaced design: a racing line proved in a private
copy of the world and then replayed (`interactions/line.rs`, `lines.rs`), and
under it the older random move search (`planner.rs`, `wheeled.rs`). Delete
both when the new driver is built. Keep the carried road
(`Drive::road` in `bot_objectives.rs`).

Why the line was dropped: the live kart left lines that had held in practice,
also after practice was given margins and the player's input path. In the last
headless run Cavern Cross finished (82 of 82 checkpoints) and North Pole ran
out of time at 51 of 92.

Left to know when resuming:

- The road reaches the driver only through a change to the private SpeedKart
  add-on, which exists in a local test copy, not in the shipped pack: each
  drive offer sets `road` to the track's route points, take-offs included,
  then the finish and the point beyond it.
- North Pole's road needs three points added between (103, 93) and (105, 34):
  (105.5, 81), (107, 69), (107, 55), all at height 8.
- A checkpoint counts within 6 units, so a driver must not cut corners by
  more than that.
- The track harness that measured all this is local and uncommitted.

## What we want

A rival that is fun to race on any track anyone builds from bricks, and later
in any mode that drives. It uses a player's controls and physics, takes a
player's consequences, has a recognisable style, and behaves the same on every
computer. Nothing is recorded from a human and nothing names a map.

## The road

The road is data the track carries, placed by its builder or, later, proposed
by a tool the builder can correct. It is never a recorded run.

- Points on the road, dense enough that the straight run between neighbours
  is road. A jump's take-off is one of the points.
- It may later split and rejoin for alternative routes and shortcuts. A
  shortcut nobody marked is not taken.
- A mode hands the whole road to the driver with its driving objective. A
  mode that gives no road gives the next few points, which are driven the
  same way.

SpeedKart's point lists are the first such data. Some stretches are too sparse.

## The driver

One controller, run every tick, from where the kart is now:

1. **Where am I on the road?** The nearest place on it, searched on from last
   tick's, so a road that crosses over itself is not confused. Knocked far
   off, it searches the whole road.
2. **Where do I steer?** At a point on the road a short way ahead, further
   the faster it goes. The wheel is turned toward it and damped by the spin
   the kart already has, so a slide is caught.
3. **How fast?** Every bend within braking distance limits the speed to what
   the chassis's measured handling can take it at and still slow down in
   time. Gas below that, brake above.
4. **Stuck or facing the wrong way?** Back out with the wheel the other way
   and carry on.

It presses the keys and mouse a player presses. There is nothing to prepare, so
brick changes, moving obstacles and bumps need no special handling: the next
tick starts from where the kart really is.

Not in the first version: going round or leaning on other karts, style,
branches, water, timed obstacles, and a run-up for a jump too short to reach
speed.

## When building roads

None of the in-game editor is built. A builder will mark points as they would
checkpoints; the road is saved with the track. It is held until the driver
passes its gate.

## Gate and stop rule

With the live game and a road checked against the track:

- one bot completes whole laps of Cavern Cross and North Pole, from several
  grid places;
- knocked sideways mid-lap, it rejoins the road and finishes.

The design is wrong, and work stops to report it instead of patching, if
passing needs a fix for a particular place, random trying, or constants tuned
per track. Improving the road data is not such a fix.

## After the gate

Packs (passing, avoiding, contact by style), branches, then every track.

## Done

- Bots finish all 18 tracks, alone and in packs, from varied grid places.
- They pass, avoid and fight for position, with recognisably different styles
  and believable mistakes.
- Same controls and physics as a player; no resets or map-specific fixes.
- A driving task that is not a race still passes.
- Thinking never stalls the game.
- A newly built or edited track works once it carries a road.
- Max wants to race them again.
