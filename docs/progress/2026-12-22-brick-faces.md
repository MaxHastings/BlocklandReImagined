# 2026-12-22 Ready-made faces for chunked bricks

The player motor gathers the polygons around a body every tick
(`torque::Soup::gather`). For bricks it rebuilt them from their physics
shapes each time: rotate every corner, and re-derive every face. All bricks of
one kind turned one way have the same polygons about their own origin, so
`sim::chunks` now builds them once per (shape, rotation), shares them, and
the soup only moves them into place (`torque::Faces`, `PartTags::faces`).

Box face normals now come from the box's own axes, not from the placed
corners, and a hull's face is wound about the hull's origin. Before, both
picked up rounding that depended on where the soup's origin was. This is a
change of at most a few ulps.

## Evidence

- `ready_made_faces_give_the_same_soup_as_the_shapes`
  (`crates/sim/tests/chunk_colliders.rs`): boxes and ramps at every quarter
  turn, near and far from the origin, bit-identical soups with and without.
- `cargo test --release -p bri-motor`, `-p bri-sim --lib`, and `-p bri-sim`
  `--test chunk_colliders building blocks vehicles breakables`: pass.
- A throwaway harness (release, 4-core cloud VM, synthetic bricks, not
  committed), one player walking a turning path:

| Scene | gather before | after | `step_body` before | after |
| --- | ---: | ---: | ---: | ---: |
| flat floor, 2,048 bricks | 6.72 us | 1.39 us | 7.10 us | 3.15 us |
| floor and walls, 6,976 bricks | 26.06 us | 4.69 us | 23.03 us | 7.52 us |

Not measured: a real save, or a whole server tick with bots.

## Next

This is the first piece of one brick collision store: a versioned, immutable
snapshot that worker threads can hold (first user: the kart planner), then
walkable and drivable surfaces derived from the same data.
