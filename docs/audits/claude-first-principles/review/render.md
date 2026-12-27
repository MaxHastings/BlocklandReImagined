# First-principles review: render slice

Reviewer: Claude (audit/claude-first-principles worktree). Read-only. Date:
2026-12-27. Every file in `slices/render.txt` was read in full; line numbers
below are from the actual files (some exceed the slice's stale counts, e.g.
`kept_shadows.rs` is 713 lines, `sky_visibility.rs` 905).

## Intent

This slice is the whole client renderer: the world scene (static chunks, posed
models, terrain, water, sky, decals, projections, mirrors), the shadow systems
(near cascades, kept brick-shadow layers, far pages, lamp faces), map lighting
(offline bake + dynamic room light), and the per-frame passes (AO, bloom,
upscale, vignette, lens flare, timing). From scratch I would build: one scene
representation uploaded once and mutated only on change; shadow work done only
when the view or sun actually changed; per-frame work limited to uniform writes
and draw submission. The slice's stated goals — v20 fidelity, a million bricks
at 60 fps, engine owns mechanisms / packages own policy — are mostly earned:
the loader validates converted content, the id/identity split is clean, and the
door-closers audit already grades render's engine/policy boundary "clean"
(`platform-door-closers.md:362`). The gap is in the per-frame path: several
mechanisms redo full-set work every frame even when nothing changed.

## Findings

### 1. [perf] [high] [confirmed] — `crates/render/src/scene.rs:5617`

Any non-player shadow pass clears the *entire* kept-layers cache:
`self.shadows.kept_layers.borrow_mut().clear()`. The cache (scene.rs:6338-6346)
lets a player cascade layer skip its redraw while its signature key is
unchanged — the mechanism that makes a still camera cost nothing. But every
mirror plane that fits its own sun shadow (`own_shadows`, reflection.rs:1106-1130)
runs its shadow pass before the player's (`render_views`, reflection.rs:1357-1361),
so with any such mirror on screen the cache is emptied every frame and the
player redraws all cascades from scratch every frame, stationary or not. The
comment at scene.rs:5605-5609 documents the tradeoff ("after it nothing is
known to be kept"), but the cost is asymmetric: the plane draws into a few
targets while the clear discards every kept layer, including ones no plane
touched. Root cause: the clear is global rather than scoped to the layers the
plane actually drew into. Smallest correct fix: record which layers each
non-player pass wrote and remove only those keys (the `remove` at scene.rs:5769
already shows per-layer eviction exists), or give mirror planes a disjoint
layer set. Deletes: the global-clear fallback and the "player never keeps
shadows while any mirror exists" behavior.

### 2. [perf] [high] [confirmed] — `crates/render/src/scene.rs:1970-2010`

`GpuScene::update_vertices` re-uploads *every* float of every vertex every
frame (scene.rs:1990), after an `is_finite` scan of all 18 floats per vertex
(scene.rs:1982-1988, `SceneVertex` at scene.rs:42-52), then recomputes
`vertex_extent` (O(V), scene.rs:1996/2135), `emissive_geometry` (scene.rs:2001/2126)
and a fresh `batch_shadow_extents` vec (scene.rs:1999). Callers are per-frame
posed paths: avatar (client `avatar.rs:3394`), world items (`world_items.rs:1483`),
vehicles (`vehicles.rs:2180`), fading bricks (`brick_fade.rs:497`), contrails
(`contrails.rs:166`), body shell/flash (`body_shell.rs:176`, `body_flash.rs:132`).
There is no "nothing changed" short-circuit: a stationary player, an idle item
or a settled fade still pays the full scan + upload. At the 1M-brick target the
posed-actor count (64 players + bots + items + vehicles) makes this the largest
recurring CPU cost outside the world pass, and the finite check alone is 18
branches per vertex per frame per scene. Smallest correct fix: have callers
pass a dirty flag (pose/topology change) and skip the scan+upload when false;
compute the extent once per upload revision rather than per call. Deletes: the
unconditional full re-upload.

### 3. [perf] [medium] [confirmed] — `crates/render/src/scene.rs:6758-7033` (`record_world`)

Per frame *and per view* (player plus every mirror plane, reflection.rs:1339
calls `render_world` for each), `record_world` allocates six fresh vectors —
`order` (6816), `visible` (6821), `keys` (6972), `compacted` (6992), `runs`
(7009), `args` (7010) — sized by the visible batch count, and sorts `visible`
(6837), `order` (6943), the pooled tail (6971) and the translucent keys
(6972-6986). At million-brick scale with many chunks this is O(B log B) with
several allocations per view per frame, and mirror views multiply it. The work
is mostly unavoidable (draw ordering must be per-view), but the allocations
are not: the same shapes are rebuilt identically every frame. Smallest correct
fix: scratch vectors reused across views and frames (thread-local or
`RefCell`), keeping the sort logic. Deletes: per-frame Vec churn.

### 4. [perf] [medium] [confirmed] — `crates/render/src/reflection.rs:965-1185, 480-506`

Mirror `prepare` runs every frame and: sorts all mirrors by nearest-corner
distance (490-503, up to `MAX_MIRRORS` = 4096, reflection.rs:135); rebuilds
the whole mirror-surface vertex vec from `surface_triangles` per strength
pipeline per group (1133-1167) and re-uploads it (1181-1183); clones group
keys into `held` (986-994). `render_views` then copies each target's picture
into its `previous` texture per frame (1313-1321) — that copy is required for
the one-frame-late echo, but the vertex rebuild is not: a mirror set that has
not moved/changed produces identical vertices every frame. Root cause: no
dirty check on the mirror set before rebuilding. Smallest correct fix: hash or
compare the placed mirror set (planes, strengths, groups) and skip the vertex
rebuild when unchanged; keep the per-frame uniform writes. Deletes: the
unconditional per-frame vertex rebuild.

### 5. [perf] [low] [confirmed] — `crates/render/src/kept_shadows.rs:330-365` (`plan`)

Every frame builds a fresh `HashMap<u64,(Vec3,Vec3)>` of every static caster
scene (340-343), diffs it against the previous map with two `contains_key`
scans (345-350), and counts in-frustum triangles per cascade over all static
scenes (355-365, O(statics × cascades)). Statics are pooled chunk scenes, so
the scale is bounded, but this is a recurring full scan + allocation whose
result changes only when a chunk is added/removed. Smallest correct fix: keep
the previous map and diff incrementally on chunk add/remove events (the scene
already knows when it drops chunk ranges, scene.rs:1961-1965). Deletes: the
per-frame map rebuild.

### 6. [perf] [low] [confirmed] — `crates/render/src/shadow.rs:1413-1542, 1766-1777` (`update`, `set_map_drawn`)

Per fitted view per frame: allocates `previous` (1443), `slots`/`next`
(1444, 1460-1469), `lamp_bytes` (1502), resizes `drawn`/`stale` (1492-1493),
runs `pick_lamps` with a 6-plane frustum test per lamp (1449-1457), and rewrites
the whole lamp-region caster buffer unconditionally when any lamp is picked
(1525-1526) even when every matrix is bit-identical to last frame. `set_map_drawn`
(1766-1777) writes `FITTED_VIEWS` uniform regions every frame (player only,
scene.rs:5602-5603) with a value that changes only when the map set changes.
Lamp counts are small (`settings.lamps`), so scale is modest; the pattern is
"redo when unchanged" rather than a real cost at today's caps. Smallest correct
fix: compare the packed lamp matrices before writing the region, and write the
map flag only on change. Deletes: the unconditional rewrites.

### 7. [perf] [low] [confirmed] — `crates/render/src/far_tiles.rs:445-482` (`assign`)

Every frame compares the full `wanted` slice against `self.requests` (448,
up to `FAR_WANTED_CAP` = 16384 entries, far_tiles.rs:91); on any change it
re-sorts, dedups and binary-searches every slot (449-463); even with an
unchanged request set, a moved eye rebuilds both rank vecs and sorts them
(470-482). Bounded and mostly cheap, but it is per-frame work proportional to
the whole far-want set regardless of what changed. Smallest correct fix: version
the want set (the content path already versions cells, `cell_version` at
shadow.rs:1844) and compare versions instead of contents. Deletes: the
per-frame full comparison.

### 8. [design] [low] [question] — `crates/render/src/ambient_occlusion.rs:216-231`

When SSAO is on, every frame re-renders the whole scene set into the
exclusion-mask texture (`renderer.render_occlusion_mask` with all scenes and
instances, 216-231) before the fullscreen AO pass — a second full geometry
pass, doubling vertex processing while AO is enabled. I could not find a
comment or test explaining why the mask needs geometry rather than being
derived from depth alone (the AO shader already reconstructs world position
from depth, per `ambient_occlusion.wgsl`). If the mask marks surfaces whose
creases must not darken, the question is whether that can be a cheap depth-side
test instead of a re-draw. If the re-draw is genuinely required for quality,
this is a documented cost that earns its place; if not, it is the largest
avoidable per-frame geometry cost in the slice. Flagged as `question`: I did
not trace a caller that constrains the mask's content.

## Retained exceptions

- **SUN_HOLD shadow-sun hold** (`shadow.rs:1422-1431`): shadows follow a held
  sun that snaps only after `SUN_HOLD` drift, while lighting keeps the exact
  live sun. Challenged as a fidelity compromise; kept — it converts every-frame
  day-cycle redraw bursts into one snapped beat, and the doc comment plus the
  far/near lockstep make it a deliberate, bounded staleness.
- **Stale kept-layer blit** (`kept_shadows.rs:404-419`): an older-sun layer
  keeps blitting while re-bakes ride one-per-frame around a snap. Kept — it is
  the same stutter-avoidance idea as SUN_HOLD, applied to cascade re-bakes.
- **Far-tile hysteresis** (`far_tiles.rs:436-444`): a resident page leaves only
  when unwanted, over budget, strictly better classed, or hysteresis-closer.
  Kept — prevents eviction churn while the eye wanders inside one cell.
- **Global color-vision/display-ramp atomics applying to later pipelines only**
  (`color.rs:27-54`): changing a setting mid-game does not rebuild existing
  pipelines. Kept — documented ("pipelines built from now on") and avoids
  per-change pipeline churn; the UI applies it at the right moment.
- **`buffer_init` returning an unfilled buffer on a lost device**
  (`buffer_init.rs:32-38`): turns what wgpu's own helper panics on into a
  visible frame drop before the renderer restart. Kept — tested
  (`buffer_init.rs:56-76`) and it is the recovery hole the comment names.
- **Plain-sky placeholder checksum `"0".repeat(64)`**
  (`environment_choices.rs:374`): an internal fixture image never read from
  disk, so the placeholder is never checked. Kept — no disk path exists for it.
- **`record_world` run compaction** (`scene.rs:6987-7005`): merging adjacent
  ascending instance ranges of the same draw. Kept — the comment's faded-scatter
  case (thousands of identical one-instance draws) is a real draw-call sink.
- **Map-lighting legacy vs Dynamic split** (`map_lighting.rs`): the residual
  compatibility path (DynamicSheet, visibility volume) beside the modern
  Dynamic path. Not re-reported — it is a documented settled split, and alpha
  has no migrations to force a merge.

## Coverage

One line per slice file; `read` is what I actually read (all files were read
in full with the Read tool; actual line counts differ from the slice's stale
counts on `kept_shadows.rs`, `far_tiles.rs`, `light_grid.rs`, `pool.rs`,
`sky_visibility.rs`, `bloom.rs`, `buffer_init.rs`, `shape_material.rs`,
`lighting_parameters.rs`, `shape_scene.rs` — coverage reflects the reads).

crates/effects-render/src/lib.rs	full
crates/effects-render/src/projector_runtime.rs	full
crates/render/src/ambient_occlusion.rs	full
crates/render/src/ambient_occlusion.wgsl	full
crates/render/src/bin/brick_preview.rs	full
crates/render/src/bin/interior_preview.rs	full
crates/render/src/bin/model_preview.rs	full
crates/render/src/bin/prepare_lighting.rs	full
crates/render/src/bloom.rs	full
crates/render/src/brick_preview.wgsl	full
crates/render/src/buffer_init.rs	full
crates/render/src/color.rs	full
crates/render/src/color.wgsl	full
crates/render/src/decals.rs	full
crates/render/src/device_probe.rs	full
crates/render/src/dynamic_sprites.rs	full
crates/render/src/dynamic_sprites.wgsl	full
crates/render/src/environment_choices.rs	full
crates/render/src/environment_planes.rs	full
crates/render/src/environment_probe.rs	full
crates/render/src/environment_scene.rs	full
crates/render/src/far_tiles.rs	full
crates/render/src/fog.wgsl	full
crates/render/src/kept_shadows.rs	full
crates/render/src/lens_flare.rs	full
crates/render/src/lens_flare.wgsl	full
crates/render/src/lib.rs	full
crates/render/src/light_grid.rs	full
crates/render/src/light_volume.rs	full
crates/render/src/lighting_parameters.rs	full
crates/render/src/lighting_report.rs	full
crates/render/src/lines.rs	full
crates/render/src/lines.wgsl	full
crates/render/src/map_lighting.rs	full
crates/render/src/mipmap.rs	full
crates/render/src/mirror.wgsl	full
crates/render/src/offscreen.rs	full
crates/render/src/output.wgsl	full
crates/render/src/pool.rs	full
crates/render/src/projected_textures.rs	full
crates/render/src/projected_textures.wgsl	full
crates/render/src/reflection.rs	full
crates/render/src/scene.rs	full
crates/render/src/scene_loader.rs	full
crates/render/src/shadow.rs	full
crates/render/src/shadow.wgsl	full
crates/render/src/shape_material.rs	full
crates/render/src/shape_scene.rs	full
crates/render/src/sky_links.wgsl	full
crates/render/src/sky_visibility.rs	full
crates/render/src/sky_visibility.wgsl	full
crates/render/src/sun_shadows.wgsl	full
crates/render/src/surface_projections.rs	full
crates/render/src/surface_projections.wgsl	full
crates/render/src/terrain_scene.rs	full
crates/render/src/testing.rs	full
crates/render/src/textured.rs	full
crates/render/src/textured.wgsl	full
crates/render/src/timing.rs	full
crates/render/src/upscale.rs	full
crates/render/src/vignette.rs	full
crates/render/src/vignette.wgsl	full
crates/render/src/water_scene.rs	full
crates/render/src/world/classic.wgsl	full
crates/render/src/world/common.wgsl	full
crates/render/src/world/dynamic.wgsl	full
crates/render/src/world/lightmapped.wgsl	full
crates/render/src/world/no_sky.wgsl	full
crates/render/src/world/shaded.wgsl	full
crates/render/src/world/sky.wgsl	full
crates/render/src/world/unified.wgsl	full
crates/render/src/world_shapes.rs	full
crates/render/src/world_shapes.wgsl	full