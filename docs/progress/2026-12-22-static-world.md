# One versioned snapshot of the fixed world

Work that rehearses moves in a physics world of its own (the kart planner on
PR 515's branch) copied the colliders itself and guessed staleness from the
brick count, which misses edits that keep the count, and it had no surface
grip or openings.

- `Simulation::static_world()` gives an `Arc<StaticWorld>`: every solid fixed
  collider (bricks and map), terrain fields, liquids, linked openings and what
  the map's surfaces are made of. The same `Arc` until something changes.
- `StaticWorld::build()` makes a private physics world with the same scenery,
  a `WheelSurfaces` resolver that answers as the live one does, and a terrain
  stream to run around its own bodies.
- `Simulation::collision_changes_since(version)` gives the boxes changed, or
  None for "assume everything". The journal behind it (`changes.rs`) also
  serves `take_collision_changes`, so bot walk grids are unchanged.
- Fixed on the way: a part turned or reshaped inside the same box was not
  reported as a change.
- A map collider bots walk through is journalled for snapshots only, so a
  door swinging does not empty a bot's route (caught in review).
- The journal lives on `Simulation`, which is what it describes.

Checked: `bri-sim` lib and the collision, building, vehicle and navigation
tests (`tests/static_world.rs` is new). Not checked: the kart planner using
it, or its cost on a large save.
