# NPC driving contract

**Every wheeled driver uses the same controls and pays for its mistakes.**
Modes supply objectives, permissions and completion facts. A map name, bot
name or match type cannot grant a manoeuvre. A lost race, wreck or death
is a valid outcome. Only the host awards progress.

A driver is not told how a road goes. It tries it: from where its chassis
is, it simulates moves with that chassis on a private copy of the scenery
and drives the one that works. A new or rebuilt track needs nothing
authored beyond the points the mode asks it to reach, and nothing is
recorded from a player.

## From intention to motion

Paths below are relative to [the simulation](../../crates/sim/src/session/bots).

| Owner | Responsibility |
| --- | --- |
| objectives, behaviour, navigation | Choose what to drive to: a road's points and any declared jump, or a walking path. |
| `interactions/wheel` | Note the road and the karts nearby, ask for a move, press its pedals. Without a move, steer a walking path, and never drive off an unproven edge. |
| `interactions/planner` | Search moves stretch by stretch up to 120 units ahead, taking back moves that lead nowhere. Remember what worked by place. Knows nothing about wheels. |
| `interactions/wheeled` | What a wheeled move is (run-up, line, pace, arrival speed, nose in the air), how it presses a driver's controls, and what counts as arriving, falling or crashing. Another kind of vehicle needs its own of this. |
| `interactions/pilot` | Plain steering for paths with no rehearsal: chases, errands, getting out of a start bay. |

## Rules the search keeps

- Rehearsal and race go through the same controls. No forces, uprighting,
  resets or boosts exist for either.
- A move is committed to only if it also works from slightly rougher starts.
- Other karts are in the rehearsal: moving ones carry on as they are,
  still ones are obstacles. A careful driver prefers room; a bold one may
  choose contact.
- A driver with no way through creeps and waits. A driver on a road stays
  in its kart and keeps trying.
- A live host plans on its own thread (`set_bot_planning_in_background`).

## Known gaps

- Worlds that change mid-race only drop what was learned when the brick
  count changes.
- Flying vehicles have no moves of their own.
- Some climbs have no move the search can find.

Evidence: [2026-12-21 look-ahead driver](../progress/2026-12-21-lookahead-driver.md).
