# 2026-12-21 SpeedKart: fair passing and recovery

Follow-up to PR #515 and [the driving contract](../architecture/npc-driving.md).
The last desktop pass left an uncommitted narrower controller. Keep the shared
path, typed crossing verdict and grounded recovery from #515; keep ordinary
braking and launch allowances rather than style-dependent flight allowances.
Recovery chooses either braking or retreat torque. No package, course, scorer,
tire, gravity, impact or reset changes.

Driver preference breaks near ties for a centered slower vehicle; an off-center
vehicle still favors the shorter move. Either side must satisfy the same live
traffic, surface, hull clearance and merge checks. No noise, catch-up boost or
special case for a named map. The focused case observes opposite choices in
open space and fallback to the only clear side when a wall blocks one lane.

## Same-input comparison

Existing PR binary from 621fac757 vs the follow-up on the same Windows PC,
using the same local converted kart pack, center-route fixture, owner slots,
grid and 41,000-tick ceiling. Scoring uses the authoritative host's result;
progress below is maximum section per entrant, not a finish claim for everyone.
The race stops at the first official finish.

| Course / rivals | PR #515 | Follow-up |
| --- | --- | --- |
| Red Raceway / 3 | Finish in 163.925 s; 91, 88, 88 of 91 | Finish in 173.617 s; 91, 90, 90 of 91 |
| Cavern Cross / 2 | Survival ended; 46, 59 of 82 | Finish in 206.367 s; 82, 15 of 82 |
| Cavern Cross / 3 | Timeout; 47, 46, 25 of 82 | Finish in 198.708 s; 82, 15, 15 of 82 |
| Hydro Plant / 3 | Survival ended; 5, 5, 5 of 82 | Timeout; 16, 13, 13 of 82 |
| Descent / 3 | Survival ended; 29, 29, 29 of 96 | Survival ended; 29, 29, 29 of 96 |

The candidate restored a Cavern finisher at both pack sizes, but its remaining
drivers got less far than on #515. Red was slower, with the two trailing karts
two sections closer at race end. Hydro cleared the first drop but still did not
finish. Descent reached the same section and ended sooner (164.850 vs
178.967 s). One conflicting pedal sample in the prior Cavern three-kart run,
none in the candidate sample; the dedicated run-up test checks every tick of
its own scenario. These runs do not isolate the effect of the lane preference
from the preceding controller changes. The focused traffic test does.

## Local verification

- bri-sim --lib: 565 passed, five existing ignores.
- bri-chaos bot_racing, bot_interactions, bot_physical_objectives and
  bot_physics_interactions with the real kart catalog: 69 passed, including
  external kart probes. Scoped Clippy with warnings denied passed.
- Changed-file Rust formatting and git diff --check passed. Local diagnostics
  use the ignored preview assets and private harness described in the earlier
  evidence log; no fixtures, raw logs, installers, or game assets are included.

Next: trace the two stalled Cavern outer lanes against wheel contacts and actual
takeoff speed, then reproduce the earliest Hydro and Descent failures without
traffic. Separate route reachability from traffic or a true controller defect
before changing the landing margin. Vary owners and larger grids only after the
focus cases hold. No full 18-track claim, release, or human playtest.
