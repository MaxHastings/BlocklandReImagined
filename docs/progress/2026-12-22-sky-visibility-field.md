# 2026-12-22 Soft Shading reads a world-space sky visibility field

Maxwell still saw light bands and halos with Soft Shading after PR 516.

## Root cause

Each pixel sampled the sky hemisphere with nine parallel depth projections.
Nine directions are not a hemisphere: each acts as a faint hard-edged sun, so
every occluder drew up to nine offset copies of its own shadow, and the cubed
tint curve amplified them. Offscreen renders of the Sand Castle gantry with the
sun off showed the copies as crossing stripes and pale quads on flat ground.
Filtering on the receiver (disc sweeps, slack, coverage curves) could not
remove them, because the information was nine samples.

## Change

`render/src/sky_visibility.rs` replaces `sky_exposure.rs`.

- Three cascades of 128x64x128 voxels (1, 4 and 16 units apart) on a
  world-fixed lattice around view 0's eye, recentred every 32 voxels.
- 128 even hemisphere directions, each one orthographic depth map gathered
  into the voxels by compute. A voxel keeps openness to the sky for up, +x,
  -x, +z and -z faces.
- A receiver blends the eight voxels around it, leaving out those behind its
  face. The tint is linear in openness.
- One field per renderer, shared by all views. It rebuilds in the background,
  one direction a frame (eight for the first field).
- Soft Shading is automatic again at Shadow Quality Best and High.

Moving things (players, vehicles) no longer block the sky; ambient occlusion
covers contact darkening.

## Walls (after review)

Review found sky leaking through one-stud walls, and a closed room reading
open from high above. Two causes:

- Blind interpolation blended voxels from the far side of a wall. The field now
  records where surfaces cross each voxel's three edges (`sky_links.wgsl`,
  one pixel per lattice line, three passes per rebuild). A receiver leaves out
  voxels a surface cuts it off from, judged by the lines around its cell; where
  that leaves nothing, by each voxel's own lines.
- The sky depth passes reused the sun casters' slope-scaled bias, which opened
  roofs seen edge-on to the voxels under them. They now have unbiased
  pipelines.

Each cascade also sits a quarter step lower, so the eye is in its upper half.
`stud_walls_keep_the_sky_out_right_up_to_them` covers all four walls and
corners on two grid offsets, from 8 and 90 units up.

## Settling (after review)

The region-lighting test failed under load because `map_lighting_settled` did
not know about the field, which publishes over several frames. The renderer now
reports `sky_visibility_settled`, `map_lighting_settled` includes it, and the
client tests wait on that instead of counting frames. With it, the test passed
12 times in parallel beside the full `bri-client` library suite (894 pass), and
`app_flow`, `graphics_rebuild`, `app_item_render` and `app_soak` pass.

## Evidence

GPU times are from `lighting_probe` on Maxwell's PC.

| View | Before | After |
|---|---|---|
| Crazy Collage Madness, 187,762 bricks, 1080p, MSAA4, AO | 24.6 ms | 9.1 to 9.7 ms |
| Beta City bedroom, spawn, whole frame, Soft Shading on | 3.24 ms | 1.25 ms |
| Beta City bedroom, overview, whole frame, Soft Shading on | 4.63 ms | 1.92 ms |

Soft Shading itself now adds 1.6 to 2.1 ms on Crazy Collage (0.5 ms before the
wall check) and 0.3 to 0.5 ms in the bedroom. A rebuild frame added about
2.3 ms of sky work on Crazy Collage (`BRI_STAGED=1`). The bedroom looks the same before and after, with no leaks.
On the Sand Castle ground the stripes are gone; a faint unevenness of one or
two levels remains, visible only with the contrast stretched.

Checks run:

- `cargo test -p bri-render --test lighting_environment --test
  indoor_reflection --test shader_validation --test mirrors`: pass.
- `bri-render` sky_visibility unit tests and `bri-client --lib graphics`: pass.
- `bri-client` tests `app_flow` and `graphics_rebuild`, synthetic cases: pass
  (content cases not run).
- `cargo clippy -p bri-render -p bri-client -p bri-ui --all-targets -- -D
  warnings` and `cargo fmt`: clean.
- `bri-render --lib`: 126 pass; two `terrain_scene` tests fail on a CRLF
  checkout, as before this change.

## Open

- Maxwell's playtest. Only offscreen renders so far.
- A room narrower than a coarse cascade's spacing (16 units, beyond about 250
  units away) falls between its lines and can read open.
- The tint catches up a few seconds after brick edits or a long move.
- About 76 MB of GPU memory. Not measured on Intel or midrange hardware.
