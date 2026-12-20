# 2026-12-20 The bugfix batch, in its final state

The December feedback report left two items on `sirdelorus/bugfixes` —
"Shadow acne, weird halos on the ground, shadows sometimes feel brighter
than the sunlight itself" and "Low frame-rate for Intel GPUs" — and the
owner's own reports added the Descent/Speedkart micro stutters, the choppy
day/night cycle, karts wedging on each other, and bots announcing their
joins in chat. Everything below is the state that ships, with the tests
that pin it. The content-side edits (the pack's light dimming, the
Speedkart cycle-off) live in the gitignored on-disk `content/` copies and
are invisible to git.

## Halos were per-vertex lamp light; object point lights now evaluate per pixel

v20 lit bricks, players and items per vertex, and interpolating a lamp's
light across a coarse ground mesh bled it past its radius as a diamond
wash — the report's halos, seen on SpeedKart's Sand Castle track beside a
sign brick light. The shadow bias stack was textbook-complete and was
left untouched. All four scene shader variants now evaluate object point
lights per fragment (`object_point_light`), gated to the materials v20
lit; the per-`colour.w` falloff curves, the quadratic-attenuation glint
and the metal highlights are kept. The track's brightness-9 light assets
are dimmed content-side to 1.8 so daylight pools stop clipping above the
sunlit sand. Pinned by
`point_lights_light_objects_per_pixel_within_their_radius` and
`a_cubic_light_falls_off_along_the_smooth_curve` in `persistent_scene`.

## Dawn shadows soften; they never eat sunlight

At a race-start sun a few degrees up, every shadow edge on a surface
turned edge-on to it runs many times its caster's height, striping the
sand into bands that read as artifacts. While the sun's elevation sine
sits in [0.085, 0.26] (about 5° to 15°), `sun_shadows.wgsl` softens the
live shadow share on edge-on receivers toward full light
(`DAWN_FADE_LOW/HIGH`, graze band `DAWN_GRAZE_IN/OUT`, `mix(1.0, share,
fade)` at `sun_visibility` and the three `scene_sun_mode` returns). The
fade removes shadow, never sunlight, and a face turned to the sun keeps
its shadow at any hour.

## The ground bands: a capped PCSS, a widened sweep footprint, and a dither

Three separate carriers painted parallel bands on lit ground:

- The coarse cascades' PCSS penumbra disc was uncapped in world space, so
  ten texels smeared partial shade into a wide band.
  `PCSS_MAX_PENUMBRA_WORLD` (1.0 world unit) now caps the search ring and
  the filter radius on both cascade PCSS paths — the guard the far pages
  already carried.
- The sky-ambient sweep (`sky_ambient.wgsl`) charged a lone blocked tap
  the whole cone bin, painting a warm band under thin cover. A tap now
  counts as cover only when the stored surface sits a world unit nearer
  the projector — seam steps and self-depth residuals stop flipping it —
  and when cover reads, the verdict averages over the cone's footprint
  disc: radius (path length) × tan(half-angle), widened × 2.5 so the tap
  fraction's texel-scale steps average toward mean coverage instead of
  rippling. Gated on `seen < 1.0`: strictly open ground never enters.
- With no dither anywhere in the renderer, the night's 8-bit write
  rounded every gradient ramp into contour lines. `output.wgsl` now
  dithers the scene passes' final write in display space (interleaved
  gradient noise, −0.5 to +0.5 of a step) through `fogged`/`terrain_passes`
  in all four scene variants.

What survives all three is the cover map's own texel phase-lock — a
coverage field written by the gated map pass and read by the same taps.
Every receiver-side remedy for it was measured and reverted at baseline
cost (densified taps, continuous ramps, thinned taps, neighbour
averaging): none held quality and cost together. The channel that would
actually fix it is the map-side coverage fraction, deferred by the owner.

## Soft shading ships off, permanently

The sky-tinted hemisphere ambient was the carrier of the bands above,
and its only visible effect on lit ground was the banding. It is now a
literal `false` in `graphics.rs` — no pref reads it, so no saved settings
key, not even a stale toggle-era one, can resurrect it;
`soft_shading_stays_disabled_for_now` pins that across every shadow
quality and lighting mode. The renderer needed no change: with the flag
off `set_sky_ambient(false)` zeroes `camera.shading`, `sky_on` goes
false, the nine-direction field is skipped entirely and receivers take
the base shader variants; startup warms the specialized pipelines only
when it is on. `scene_snapshot` still forces it on at Best/High as a
capture tool. "Flat" names only that ambient layer — the directional sun
shading, the relit lightmaps and the lamps draw the same with it off.
Revival is a code flip in `graphics.rs`, and the map-side
coverage-fraction channel must land first, or the ~0.79 ms the sweep
costs comes back with it.

## The shadow sun holds; the lighting sun never lags

Lighting always evaluates the live `camera.sun_direction`; only shadows
hold. `SUN_HOLD` (0.001) is the largest a shadow-sun deviation may grow
before the held direction snaps to the live one on a beat, and the near
and far sides invalidate on the same frames
(`the_near_and_far_shadows_invalidate_on_the_same_frames`), so neither
side can redraw beside the other. There is deliberately no far-only sun
latch; `SUN_HOLD` stays at 0.001. The tradeoff, stated plainly: the held
sun lags the live one by up to `SUN_HOLD`, so the tip of a long ground
shadow at a very low sun can shift a few world units per snap — briefly,
at dawn and dusk.

The snap frame used to re-bake every shadow map at once — the storm was
the stutter. One re-bake rides the snap frame; the rest stale-blit and
re-queue across the frames around it under `FAR_REDRAW_BUDGET` (16).
Every far page owes its redraw until it lands, so the far side can no
longer freeze behind its own queue: distant shadows sweep with the cycle
in lockstep with the near ones.

## The shadow uploads ride four writes

At Best quality `ShadowMaps::update` issued up to 36 `queue.write_buffer`
calls a frame, each costing a fresh staging buffer plus barrier
bookkeeping. Every group is back-to-back slots inside its buffer, so
each rides one write: a view's caster matrices fold into one write and
its map matrices into another (the two groups are not adjacent — the
lamps run between them), all lamp faces fold into one write of the whole
`MAX_LAMPS * FACES` run, and the receiver loop folds its four view slots
(contiguous at `RECEIVER_STRIDE`) into one. Up to 36 writes become 4,
plus `fit_view`'s two per fitting plane and `set_map_drawn`'s four small
patches.

The folds are batching, never gating: every frame writes exactly the
bytes it wrote before, at the same point before the frame's draws, in
disjoint regions. Two invariants carry that:

- An empty lamp slot's caster matrix now rides as zero — safe because
  nothing reads an empty slot: the uniform's `light_slots` table marks
  every unpicked light −1, every shader consumer branches on it, and
  every CPU draw path skips it. The stride padding no binding covers
  rides as the zeros the buffers start with.
- `set_map_drawn` is deliberately not folded into a whole-uniform
  rewrite: `fit_view` may have replaced a plane view's slot with its own
  fitted uniform since `update` last wrote it, and a whole-uniform
  rewrite would clobber it. The surgical 16-byte patch stays.

`merged_write_regions_are_back_to_back` pins the layout the folds lean
on; `caster_slots_are_distinct_and_inside_the_buffer` still pins every
slot's distinctness and bounds.

## Frame-path savings that move no pixels

- The AO pass built a fresh fullscreen bind group every frame. None of
  its three resources changes between frames unless the depth texture is
  rebuilt (frame size or sample count), so the group is now cached keyed
  `((width, height), depth Texture)`; wgpu's `Texture` compares by
  internal identity, so the key changes exactly when the texture does.
  The per-frame uniform write stays — radius and quality can move under
  a stationary camera.
- Two render passes existed solely to clear depth ("backdrop fresh
  depth", "local held image fresh depth"), each paying the full pass
  machinery around a bare `LoadOp::Clear`. `WorldPass` grew a
  `clear_depth` flag that folds both into the passes that follow (the
  world pass carries `clear_depth: backdrop_drawn`, the held image
  passes `true`); the GPU state at every draw is identical to before.
  Every other construction site passes `false` and the compiler flags
  any miss.
- The client's dispatch runs on every input event and snapshotted every
  setting each time. `Prefs` now carries a `revision` bumped by every
  override change, and `App::prefs_synced` gates the graphics, frame-cap
  and precipitation sync on it — typing a chat message no longer re-reads
  settings no control touched.

## Speedkart karts: unstuck push, roomier skids, a still sun

- **Unstuck push.** A ram can leave a driven kart perched on the kart it
  hit: the hulls stack above every wheel's reach — no ray finds ground,
  the motor pushes against nothing — or the nose stays hooked with the
  axles planted, and the pile locks at zero speed for good.
  `VEHICLE_TAG` (2 << 64, the vehicle's id in the low bits) is owned by
  `bri-vehicles`, stamped by the host and the client's prediction mirror
  alike, and the wheel rays skip tagged colliders: a wheel finds the
  map's ground, never another kart's hull, so a ram meets hull to hull
  and pushes both karts. A driven kart that is slow (under
  `UNSTICK_SPEED`, 1.5) and resting on another vehicle gets nudged away
  (`UNSTICK_ACCEL`, 32 — it has to out-push the pack's ~16 m/s² of
  engine): a perched kart leaves at once, a hooked one after
  `UNSTICK_TICKS` (60, half a second) of holding still under throttle.
  The nudge latches — the speed gate starts it, never ends it — and ends
  when the hulls separate, the pedal lifts, or `UNSTICK_MAX_TICKS` (240)
  of shoving frees nothing. A push tick depowers the driven wheels
  (`Drive::depowered`), so the engine's pull — and the brake its
  reversed roll trips — cannot out-push the nudge; a checkpoint restore
  resets `stuck_ticks`, so a respawned kart starts clean.
- **Skid marks.** The decal pool is 4096 (was 512): a drifting kart lays
  hundreds of streaks a second, and the tighter cap evicted its marks a
  second or two after the kart passed. Streaks now live the full five
  seconds; `the_shipped_speedkart_karts_show_their_skids` pins the life.
- **The cycle is off, and each track keeps its own sun.**
  `speedkart.rhai` passes `day_cycle: false` to `apply_environment`,
  which unsets the key and hands the sun back to the map's own — the sun
  each track's environment file authored, at its own azimuth and
  elevation, for the whole race. This reverses an earlier pass in the
  batch, which held every track at `time_passes: false` and `time_of_day`
  6.5/24 (6:30 in the morning) so all races started at sunrise; the pin
  only ever held a consistent hour while the cycle ran. With the cycle
  off, that sun stands still on its own: the re-bake storms never fire
  on these tracks and what remains is the movement-driven upload cost
  above. This edit lives in `content/` and never reaches git.

## Bot joins: rules bots announce, brick bots never

A mini-game that names bots (`announce_bots`) hears a rules-spawned
bot's join in chat; a game that turns the naming off takes the bot but
says nothing. A brick's bot never announces either way, on or off: the
admission join (`reconcile_bot_brick`) happens before the bot has a
brain to mark it as the brick's, so a `brick_admission` flag makes that
join — and any announcement it would carry — the brick's quiet business.
A brick-held bot (the wrench's `setBotPowered false`) stays held through
its respawn: `brain.resting = old.resting`, or every round reset would
wake the track's statues and set them walking.

## The Intel item: an audit, not blind changes

No Intel GPU exists on this machine, so the item got a static audit
(`docs/audits/intel-gpu-frame-rate-2026-12-19.md`): the first-run quality
ladder is verified in code and pinned, the per-tier gates and the
FrameLog/overlay/`time_gpu_passes` telemetry are catalogued with this
machine's baselines, and the gaps that need Intel hardware or a product
decision are listed rather than guessed at. Soft shading's permanent
disable came out of this batch and is reflected there.

## Pre-existing instabilities, bisected not batched

- `shadow_render`'s release binary dies at teardown with glibc's "double
  free or corruption (out)". Bisected to clean HEAD `77774ab94` with all
  WIP stashed out: none of this batch introduced it, the test binaries do
  not inherit the client's mimalloc, and no `unsafe` appears in any diff.
  Root-causing it (ASAN rebuild or gdb at abort) is a separate item.
- `baked_lightmap`'s SIGSEGV under libtest's parallel threads is VRAM
  contention with the running model server (21.5 of 24 GB held at the
  time), not the shader edits: byte-identical binaries passed with more
  headroom and pass with `--test-threads=1`. CI draws on a software
  adapter and is unaffected.

## Where things stand

Verified: `cargo test -p bri-render --lib` 126/126; `cargo check -p
bri-render -p bri-client -p bri-fx-runtime --all-targets` clean; the
client lib 891/891 through the soft-shading change; the release
`bri-client` relinked with no debug binary left. The owner confirms the
stutters are gone. Still open on the owner's side: a Descent recheck on
this build (the far shadows should sweep in lockstep with the near), and
a Speedkart day/night retest on the pinned settings (Best, Dynamic, 85%
render scale with the upscaler). Perf capture stays manual: the F3
overlay visible, then Ctrl+F3 writes
`~/.local/share/blockland-reimagined/captures/perf-<unix>.json`.

Nothing publishes until the owner says so; the house flow (one commit
per PR, amend + `--force-with-lease`, CI green on the exact candidate
sha) applies when it does. These commits stay local on
`sirdelorus/bugfixes`.
