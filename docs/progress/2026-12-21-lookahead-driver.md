# 2026-12-21 A look-ahead wheel driver (unfinished)

Goal (Max): rivals as fun as Mario Kart, from one generalized driver that
cheats neither the physics nor the player. No recorded runs: a new or
changed track must work from the world alone. Max playtests only once the
work is finished.

## State

Branch commit "WIP: a new wheel driver..." replaces `ramp.rs`, `road.rs`
and `traffic.rs` with `pilot.rs` (line and speed to pedals), `practice.rs`
(look ahead on a private copy of the scenery with the same pedals) and
`wheel.rs`. **Not mergeable**: it does not beat PR #515 across the 18
tracks, its old tests were not run or replaced, and passing is a stub.

## Evidence

18 tracks, three rivals, one grid, one seed, private center routes,
`df240bd32` as baseline. Furthest driver's route points; "finish" is a
verified win.

- Baseline: finishes Cavern Cross (198.7 s) and Red Raceway (173.6 s).
  Three tracks crashed in `bri-vehicles` (fixed). Elsewhere the driver
  brakes at a declared jump ("no-touchdown", "flat-runs-on"), stops,
  gets out and never drives again.
- Throwaway full throttle at every declared jump: Green Hills finished and
  several tracks went much further, others got worse.
- Continuous practice run, no path following: finishes Green Hills, After
  Dark, Cavern Cross; Red Raceway 75/91.
- Following the practice path: far worse (deaths in the first few points).
- Live look-ahead (in the WIP commit): finishes Glacial Run only. Predicted
  position after 1 s: median 0.48, p80 0.92, p95 3.95 units on Hydro Plant.
- Removing passing and per-driver nerve, or driving 12% under the chosen
  pace: no material change. Several tracks stop at the same point in every
  variant (Descent 29, Lighthouse 38, After Dark 45, Neolith Cross 21).

## Are the stubborn spots drivable?

A private probe tried 300 combinations (run-up, entry offset, aim offset,
speed) per leg with the real kart from a standstill:

| Leg | Got through |
| --- | ---: |
| Cavern Cross 15 | 300 |
| Neolith Cross 21 | 238 |
| Harbor 37 | 73 |
| Lighthouse 38 | 64 |
| Descent 29 | 39 (long run-up only) |
| After Dark 45 | 37 (long run-up only) |
| Eskimo Raceway 11 | 0 |

So the driver, not the route, fails at six of seven. Putting the probe's
plain steering into a race was far worse (no cornering or traffic sense).

Trying three lines as well as five paces in the look-ahead helped (Sierra
Castle 22 to 66 of 72, Neolith Cross 21 to 54) with one finish (Glacial
Run).

## Next

1. Run-up: back up when the look-ahead finds no pace that clears.
2. Let the look-ahead choose among more lines, from further back.
3. Check Eskimo Raceway leg 11 as route data.
4. Only then passing, styles and mistakes, a non-racing scenario, more
   grids and seeds. Replace the old driver's tests with tests of behaviour.

## Running it

`target/cavern-followup/harness.rs` copied to
`crates/sim/tests/driver_rotation_local.rs` (not committed), built with
`--release`; env `BRI_SPEEDKART_CONTENT`, `BRI_KART_VEHICLES`,
`BRI_COURSE`, `BRI_RIVALS=3`. A single rival ends the race at once.

## Crash fix

`cargo test --release -p bri-vehicles` and clippy with warnings denied on
`bri-vehicles` passed. `removed_contact` failed before the fix with the
same panic the races hit.

## Update: a planner per stretch of road (branch tip)

`practice.rs` is gone. `planner.rs` finds and remembers a move per stretch
by trying moves with the kart on a private copy of the scenery;
`wheeled.rs` holds everything specific to wheels (move, pedals, failure),
so another kind of vehicle needs its own moves and not a new search.

Offline proof (one kart, private `driver_solve_local` test): 13 of 18
tracks solved end to end; Descent 90/95, Sand Castle 102/107, Volcano
44/70, Lighthouse 48/86, Voyage 18/63. Replays from fresh starts finish
6 to 30 of 30 on the solved tracks.

In game (three karts) it is far weaker: one finish seen (After Dark,
141 s). Two real faults were found and fixed: rehearsals built before the
scenery was copied (empty world, kept), and a live check looking only two
points ahead on 10-unit stretches. Still open:

- The planner tests moves from its own arrivals; a racing kart arrives
  otherwise, and the live check has one stretch boundary to react.
- Moves ignore other karts; side-stepping is crude. Max wants bots to
  avoid each other by default, aggressive ones to bump on purpose.
- Planning runs on the server tick (hitches); it needs its own thread.
- Old driver tests not run or replaced; no styles; no brick-change
  invalidation beyond clearing on a brick-count change.

## Update: one bot finishes in game (2026-12-22)

The planner now plans from the kart's real state each time it takes a new
point, through up to 120 units of road, taking back moves that lead
nowhere. It replaces the background "road" solving described above.

One bot driving, the other two held in their bays by a private test switch,
on a private copy of the mode with last-survivor wins turned off (the mode
otherwise removes parked karts and ends the race at 46 s):

| Track | Bay 1 | Bay 2 | Bay 3 |
| --- | ---: | ---: | ---: |
| After Dark | 98.6 s | 114.8 s | 172.5 s |
| Sierra Castle | 185.8 s | fell at 17/72 | 170.2 s |
| Green Hills | 246.9 s | 212.7 s | time ran out, 82/92 |

Cliffside Cruise reaches 79/80 and misses the line. Red Raceway and Harbor
did not finish in the last runs that included them.

Changes that made the difference: rehearsals judge a point from the
driver's seat, as the mode does; a backing move that hits something drives
forward; a drive along a road no longer times out and gets the bot out of
its kart; the end of a road is aimed through closely.

`bri-sim` lib tests: 560 passed, 5 ignored. Not run: the chaos bot suites,
clippy (dead code from the old driver remains). Three-bot races, passing,
styles, off-thread planning and brick changes are still to do.

## Update: three-bot races, off-thread planning (2026-12-22)

- Rehearsals include the karts nearby (moving ones carry on as they are,
  parked ones anywhere along the stretch). A careful driver prefers room, a
  bold one contact. Styles come from this preference; nobody has judged
  them by eye yet.
- A move may hold the nose up or down in the air, tried only when level
  driving has no answer.
- A live host plans on its own thread. At real speed, 1 to 5 ticks per race
  ran over 8.3 ms (worst 37 ms); decisions take 16 ms median, 439 ms max.
- Private test copy of the mode (last-survivor win off), three bots, one
  grid: best full run finished 8 of 18 tracks (the old driver: 2). Results
  vary between versions and, at real speed, between runs.
- Voyage and Volcano have a climb nothing gets over, offline or in game.

Tests: `bri-sim` lib passed earlier in the day; `bot_physical_objectives`
and `bot_physics_interactions` passed; `bot_interactions` 23/24;
`bot_racing` 7 passed, 12 failed. Some of the 12 assert the removed
driver's internal verdicts. Others are behaviour still missing: stopping
short of an unreachable or blocked landing. Not run: clippy (dead code from
the old driver remains), protocol and history gate.

Next: stop at a landing that cannot be reached; replace the internal-verdict
tests with behaviour tests; the failing tracks; a normal-rules playtest
build; PR.

## Update: current state (2026-12-22)

Head of the branch. `bot_racing` 17/17, `bot_interactions` 24/24,
`bot_physical_objectives` 15/15, `bot_physics_interactions` 11/11 (with the
converted kart), `bri-sim` lib 560 passed, clippy clean with warnings denied
on the changed crates, history check ok. Jump tests now assert that a driver
never falls and arrives or waits; two tests of a give-up rule were removed.

Three bots, one grid, one run each, blocking planner:

| Rules | Races with a finisher |
| --- | --- |
| Last-survivor win off (test copy) | 10 of 18 |
| Normal | 7 of 18; 9 more end by survival, Sand Castle and Red Raceway time out |

PR #515 at `df240bd32` finished 2 (Cavern Cross, Red Raceway). Red Raceway
is a regression under the 5 minute limit. Not covered: several grids and
seeds, all 18 tracks solo, styles by eye, any human playtest.
