# NPC driving contract

**Every wheeled driver uses the same controls and pays for its mistakes.**
Modes supply objectives, permissions and completion facts. A map name, bot
name or match type cannot grant a manoeuvre. A lost race, wreck or death
is a valid outcome. Only the host awards progress.

For Speed Kart the feel target is a competitive, playful pack with
recognizable driving styles. A tank escorting a carrier and a kart
defending a lead can both exploit a clear passing lane. Whether the
manoeuvre makes sense depends on the objective, available space, the
vehicle's measured response and nearby people. Race position confers
no physics advantage. Fix repeated bad choices in the shared mechanism
and leave authored goals and scoring in the package.

## From intention to motion

Paths below are relative to [the simulation](../../crates/sim/src).

| Owner | Responsibility |
| --- | --- |
| `session/bots/{perception,sight,hearing,team,claims}` | Observe actors, threats and occupied resources. Coordinate seats, boarding and friendly movement. |
| `session/bots/{package_objectives,work_objectives,objectives,planning}` | Ground offers in provider facts. A drive can specify a seat, point, exit, preview and launch. Keep the completion counter separate from steering progress. |
| `session/bots/{behaviour,navigation,interactions}`, `route` | Select a goal, choose whether to board, derive a path for the chassis and a steering target. A chase may end in a runover or a dismount. A delivery may require staying mounted. |
| `reach/handling`, `route` | Measure acceleration, stop distance, turn radius and arc speed per vehicle and scale. Select gear, pursuit speed and bounded preferences. |
| `session/bots/interactions/{road,traffic,ramp}` | Preview bends, follow or pass with room to merge, plan a run-up and check the actual takeoff and receiving surface. |
| `interactions::bot_seated_input`, `session/vehicles`, `bri-vehicles` | Apply ordinary throttle, reverse, steering and brake. Recovery must never command throttle and brake together. Physics owns traction, flight, collisions and damage. No extra forces, uprighting, teleport or reset. |
| `session/bots/{combat,harm,tactics}` | Predict shots with moving occupants. Protect teammates who share the vehicle and cannot independently dodge. Preserve the normal damage trade for other actors. |
| `interactions/recovery`, `objectives`, `why` | Measure headway toward the same goal, attempt a supported retreat, release failed assignments and expose the decision in bot thoughts. |

## Decisions that must stay distinct

- A preview can set pace. It cannot authorize crossing an edge. Brake for
  unmarked drops, blocked landings and missing support in every mode.
  Recheck the actual lane, flight and hull. A known exit allows a shorter
  landing reserve. An endpoint needs stopping room. These estimates can fail.
- Faster cruisers allow more space for braking. The takeoff uses measured
  handling, with the same limits for every driver. When a centered leader
  can be passed on either side, stable driver style breaks the tie. Both
  choices have the same support, traffic and merge requirements. Repeating
  a run with the same owners does not generate new personalities.
- `edge_stop` carries braking across a shrinking observation range.
  `RunUp.missed_speed` remembers a failed flight during that stop.
  `SpentRunUp` prevents immediately reclaiming the failed assignment.
  A blocked lane does not prove insufficient runway.

## Evidence

Use [focused probes and the rotation handoff](../progress/2026-12-21-driver-evidence.md)
before changing thresholds. Compare the same route revision, vehicle, grid
and owners. Check every entrant's progress, recoveries and losses alongside
the official result. Separate a bad decision from an impossible line or a chassis
that cannot execute it. Sampled decisions alone cannot establish causality.
Human feel and fairness require Maxwell's playtest.
