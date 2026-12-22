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

## Evidence

GPU times are from `lighting_probe` on Maxwell's PC.

| View | Before | After |
|---|---|---|
| Crazy Collage Madness, 187,762 bricks, 1080p, MSAA4, AO | 24.6 ms | 9.8 ms |
| Beta City bedroom, spawn, Soft Shading's share | 3.24 ms | 1.03 ms |
| Beta City bedroom, overview, Soft Shading's share | 4.63 ms | 1.46 ms |

A rebuild costs about 3 ms per direction on Crazy Collage (measure with
`BRI_STAGED=1`). The bedroom looks the same before and after, with no leaks.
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
- Walls thinner than about a unit could leak a little sky.
- The tint catches up a few seconds after brick edits or a long move.
- About 36 MB of GPU memory. Not measured on Intel or midrange hardware.
