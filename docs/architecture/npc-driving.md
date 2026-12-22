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

### Speed and heading

Being able to reach a place depends on how fast and which way you arrive. So
the route is a corridor of places (left and right limits at each station, not
a bare line, so there is room to pass and to recover), and speed and heading
are solved along it, backwards from each corner and jump. A jump is its own
kind of link, found from the edges of the surface and the chassis's ballistics
rather than from walking adjacency, and it carries a take-off speed range. If
the corridor behind it is too short to reach that speed, the route includes
backing up for it.

### What a proof measures and when it stops

The real vehicle drives the corridor from several entry states (to the side,
slower, faster). At each station it must be inside the corridor and within the
speed range. At the first station that fails, one fixed correction is applied
to the stretch before it: slower for running wide or overshooting, faster for
falling short of a jump, line moved away from the side it left. After a fixed
number of corrections the link is made costly, not removed, and the route is
sought again. If there is no other way, the best attempt is kept: the bot
drives it and may fall, as a player would, and the log says the stretch is
unproven. Nothing is retried at random.

### Where a route may go

Anywhere the surface connects and the mode's points allow. A brick track does
not mark its road, so a shortcut a player could take is allowed to a bot.

### Changes during a race

The world has a version and reports the boxes that changed. Only cached
stretches whose corridor touches a box are proved again. Doors on timers and
brick events are not part of a proof, which has no session to run them; the
driver notices it has left its line and re-routes, and timed obstacles are
unsupported until a proof can run them.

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
- The game never waits for bot thinking. An answer is taken up at the first
  tick after it is ready, and until then the driver steers by eye. The same
  question gets the same answer on any computer; only when it arrives differs.
  Roads are worked out when the mode starts, ahead of the race. Blocking is
  for tests only.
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

## Proof order and when to give up on the design

Each must pass with the real vehicle before the rest is built:

1. The road can be found from geometry. Probed with the walking grid and a
   kart-sized body: on Voyage it finds 140 places winding the way the track
   goes, but stops short of the point after 13 s and 860,000 samples.
2. The kart follows that road on Voyage's long stretch.
3. A jump that needs a run-up (Descent point 29 or After Dark point 45).
4. The climb on Voyage or Volcano.
5. A place where an elevated road crosses over another.

The design is reconsidered, not patched, if any of these still fails once the
corridor, speed and correction rules above are built as written (not after
tuning their constants), or if preparing a track takes more than a minute on
the development machine.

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
