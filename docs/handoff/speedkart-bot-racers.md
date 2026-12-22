# SpeedKart bot racers: handoff

This branch is a starting point to read and borrow from. **Do not merge it.**
Its driver did not beat the one on `main`.

Read first: the NPC guard rails (`docs/architecture/npc-guard-rails.md`, added by pull
request 529), which apply to any new racing work.

## Where to start

Start from current `main`. This branch is from before the bot's tick was split
into phase files (#528), so it will not merge cleanly. Take ideas and pieces
from it.

## What was tried

1. Searching by trying moves in a copy of the physics. It stuttered and needed
   special cases.
2. Replaying a practised line. It was brittle and close to learning each track.
3. **What is here:** each track carries its road as points. One live driver
   looks a short way down the road, brakes from the kart's measured handling,
   goes back for a missed checkpoint and brakes before it expects to fly.

## Where the code is

In `crates/sim/src/session/bots/interactions/`:

- `course.rs`: the road as stations every 3 units, each with a safe speed.
- `wheel.rs`: chooses the way ahead and the recovery move.
- `pilot.rs`: steering and pedals.

A mode supplies the road as `road` on its drive offer (up to 1024 points),
read in `crates/package-runtime`.

## Results

One bot, three starting grids, headless, last-kart-standing win switched off.
`main` here is c105222bd.

| | `main` | This branch |
| --- | --- | --- |
| Cavern Cross checkpoints of 82 | 15, 82, 82 | 46, 82, 46 |
| North Pole checkpoints of 92 | 38, 38, 38 | 38, 38, 38 |
| Races finished of 6 | 2 | 1 |

Only these two tracks were compared. Five driving tests in `bot_racing` or
`bot_physical_objectives` fail on this branch, mostly ones about refusing a
jump that cannot be made.

A last experiment (not in the branch) cast rays down to find the real ramp
surfaces. The surfaces it found were right, but the bot drove worse: 0 of 6
finished. The cause was not found.

## What the road needs

- The road points are **not in this repository**. They belong to the private
  SpeedKart Add-On. Ask Maxwell for the test copy (`speedkart.rhai` and
  `behaviour.json`).
- In that copy the road is each lane's route points, with each jump's take-off
  point before it, then the finish. North Pole has three extra points.
- That copy turns the race win off so runs do not end early. Do not ship that.
- `behaviour.json` must stay under 131072 bytes.

## Open problems

- The road says nothing about ramp shape or width.
- No driver here decides whether a jump can be made.
- Recovery after hitting a wall is weak.
- On `main`, the bot never passed checkpoint 38 of North Pole in these runs.

## Ideas not tried

- Path node bricks a builder places in the map, to guide racing bots. Keep a
  fallback: with no nodes, bots behave as they do today.
- Improve `main`'s driver one track at a time, starting with North Pole
  checkpoint 38, and find why it stops there before changing it.
