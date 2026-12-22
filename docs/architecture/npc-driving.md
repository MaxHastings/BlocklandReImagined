# NPC driving design

Status: design for the rewrite. The road finding is probed (below); nothing
else here is built. Written from what we want, not from the current code.

## What we want

A rival that is fun to race on any track anyone builds from bricks, and later
in any mode that drives. It uses a player's controls and physics, takes a
player's consequences, has a recognisable style, and behaves the same on every
computer. Nothing is recorded from a human and nothing names a map.

A mode says only where to go (points to reach) and what counts.

## Why the current driver cannot get there

It does not know where the road is. It aims along a straight line between the
mode's points and tries random variations of that line in a private copy of
the world. On Voyage the line between two points runs through walls while the
road winds east, south and back; 501 of 520 searches there found nothing.

## Parts

Each part has one job and can be tested alone.

| # | Part | Takes | Gives |
| --- | --- | --- | --- |
| 1 | Surface | the brick collision snapshot and its changes | where a body of a given size can be, and what joins to what |
| 2 | Route | surface, two points, a chassis | the road as a line of places, with any gaps to jump |
| 3 | Line and speed | route, the chassis's handling | where to be on the road and how fast, slowing before corners |
| 4 | Proof | line and speed, the real vehicle | the same, confirmed by driving it in private; a stretch that fails is re-timed or struck out and routed round |
| 5 | Driver | proven line, karts nearby | pedals and mouse: follow, pass, give room or lean, recover |

Parts 1 to 4 run in the background when a mode starts and where bricks
change, and are kept by place, chassis and world version. Only part 5 thinks
every tick. It rehearses a short way ahead only to deal with other karts and
to get back on the line.

Another kind of vehicle brings its own parts 2 to 4 (a flyer routes through
air, not over surface). Parts 1 and 5 do not change.

## Ownership

Part 1 is shared with bots on foot. The engine-flaws work owns the brick
collision store and its versioned snapshot; surfaces are derived from it once,
in one module, and each consumer adds its own check (the player motor for
walking, the real vehicle for driving). Today `nav.rs` derives walkable
surfaces and already follows brick changes. It is the starting point for that
module, not a second extraction beside it.

## Rules every part keeps

- Work is budgeted in candidates and simulated ticks, never in cores or
  seconds. A computer with fewer cores thinks longer, not differently.
- A background answer takes effect a fixed number of ticks after it was asked
  for, whatever machine computed it. If it is late the tick waits.
- The proof steps the vehicle through the same code as the live game: water
  forces, surface grip, openings and brick events included.
- Scores come from the live arrangement (background thinking, several karts).
- No resets, boosts, uprighting or forces that a player does not have.

## Gaps to close before any tuning

1. No road: straight lines between mode points. (Parts 1 and 2.)
2. Turns are met too fast: one stretch is decided at a time. (Part 3.)
3. Search effort depends on core count. (Budget rule.)
4. Live answers arrive whenever the machine finishes, one question shared by
   all karts. (Fixed-delay rule; routes are shared work, not per-kart.)
5. The rehearsal ignores water forces, openings, surface grip and brick
   events. (One vehicle step for both.)
6. Its arrival distance differs from the mode's. (The mode states it.)
7. No committed way to repeat a measurement. (Commit the track harness.)
8. Worlds edited in place were missed. (Fixed: follows the change log.)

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

## Proof order

1. The road can be found from geometry. Probed with the walking grid and a
   kart-sized body: on Voyage it finds 140 places winding the way the track
   goes, but stops short of the point after 13 s and 860,000 samples, so the
   sampling must be coarser for vehicles or shared and kept.
2. The real kart drives that road on Voyage's long stretch.
3. Only then parts 3 to 5 in full, the deletions, and measurement of all
   tracks.

Earlier evidence: [2026-12-21 look-ahead driver](../progress/2026-12-21-lookahead-driver.md).
