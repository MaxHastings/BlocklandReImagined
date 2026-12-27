# Review: client-core-2

## Intent

This slice is the second half of `crates/client/src/`: the local building
state and placement preview (building.rs), the network bridge to the host
(network.rs, old_saves.rs), the player's own presentation (controls.rs,
motion.rs, motion/health.rs), item/tool presentation and its HUD/icons
(items.rs, item_ui.rs, item_skins.rs, item_icon_render.rs, minigame_ui.rs,
match_hud.rs, hud_regions.rs), map decoration and effects (map_movers.rs,
map_scatter.rs, mirrors.rs, decals.rs, effects.rs, contrails.rs,
explosion_*.rs, foliage.rs, footsteps.rs, foley.rs), and the smaller
platform pieces (main.rs, lib.rs, materials.rs, menu_backgrounds.rs, mods.rs,
colorsets.rs, console.rs, gamepad.rs, firewall.rs, culling.rs, gpu_build.rs,
graphics.rs, hidden_outlines.rs, copies.rs, cosmetic.rs, clip_sounds.rs,
fallbacks.rs, frame_trace.rs, ghosts.rs, local_physics.rs, brick_shards.rs,
client_code.rs, client_code/claims.rs).

From scratch: one authoritative host; the client keeps a replicated world,
predicts its own body, and renders everything else from replicated state.
Presentation state is derived per frame; nothing here decides gameplay facts.
The design largely earns its existence — the code is careful about bounds,
invalidation and transitions — but several places pay recurring cost or
duplicate work that a slightly different shape would not.

## Findings

1. **[perf] [medium] [confirmed]** `crates/client/src/building.rs:716-772`,
   called from `crates/client/src/app/render.rs:329-351`.
   `ghost_blocked()` runs whenever the ghost's key changes — every frame the
   player moves a ghost or a copied build. For a single ghost it is a handful
   of footprint rays; for a copied build (`Notice::Blueprint`) it iterates
   *every* brick of the copy, each doing an index query plus an overlap
   scan plus, when unsupported, one `map_ray` per footprint cell. A v20
   Duplicator copy of a large build makes this O(copy bricks) per frame while
   dragging. The same path also clones the whole copy (`copy.to_vec()`,
   render.rs:334) per rebuild. Root cause: the blocked/supported verdict is
   recomputed from scratch each frame with no memo. Smallest correct fix:
   memoize the result inside `Building` keyed by `ghost_generation` plus the
   world/query revision, and reuse the memoized `Vec` in render.rs instead of
   `to_vec()`. Deletes nothing; removes the per-frame recomputation.

2. **[perf] [medium] [confirmed]** `crates/client/src/content.rs:538-564`,
   `1167-1228`.
   Every `start_world` — Host, Join and Change Map — re-reads and re-validates
   `stock-catalog.json`, `catalog-audit.json` and `native-collisions.json`
   and stats every resolved mesh file (`file(...)` per mesh, lines 1196-1209).
   The same catalog was already validated at startup (line 759). On v20-sized
   catalogs this is megabytes of JSON plus thousands of file stats per map
   load, against the project's 5 s / 3 s load acceptance targets. Root cause:
   validation is treated as per-load freshness rather than per-content
   identity. Smallest correct fix: validate once per `ClientContent` and cache
   the result beside `shared` (same Mutex pattern as `map_content`), so map
   loads reuse it. Deletes the repeated disk reads; keeps the startup gate.

3. **[perf] [medium] [confirmed]** `crates/client/src/item_ui.rs:161-224`.
   `take_drawn()` sets `uploaded = false` when any single drawn icon arrives,
   and `register_icons` then recreates and re-uploads *every* icon in the map
   (fresh `create_texture` + `write_texture` per icon). Icons finish drawing
   on background threads at different times, so with many Add-Ons the startup
   does O(n²) texture uploads for n icons — pure waste, during the
   latency-sensitive load. Smallest correct fix: keep a `dirty: BTreeSet<u64>`
   filled by `take_drawn`, upload only those keys, and clear it when the set
   empties (`uploaded` still resets on `gpu_stopped`). Deletes the full-map
   re-upload loop.

4. **[perf] [low] [confirmed]** `crates/client/src/network.rs:424-477`
   (lines 463, 474-475).
   `publish` deep-clones `weapon_settings`, `entities` and `package_state`
   into fresh `Arc`s on every publish, because the replica holds plain maps.
   Publishes happen on every stale datagram batch (poses, vehicles, orbs), so
   the deep copies recur several times per second and scale with entity count
   and package state size. The other fields are cheap (BTreeMap clones,
   imbl sharing); these three are the deep ones. Smallest correct fix: hold
   `Arc<...>` snapshots in the replica, replaced only when that part of the
   replica changes, and clone the `Arc` in `publish`. Deletes the per-publish
   deep copies.

5. **[perf] [low] [confirmed]** `crates/client/src/client_code.rs:666-678`
   and `718`.
   `run_frame` snapshots each running Add-On's physics twice per frame: once
   inside the `shared`-bodies flat_map, once for `bodies:`. Whatever
   `snapshot()` costs (a full body list copy) is paid double for every
   Add-On every frame. Smallest correct fix: snapshot once per running Add-On
   before the loop and reuse for both. Deletes the second call.

6. **[bug] [low] [confirmed]** `crates/client/src/old_saves.rs:27, 323,
   393-396, 400-407`.
   `sources()` truncates at `MAX_SOURCES` (2000) with no warning, and
   `sync()` then drops index entries for everything outside the window and
   deletes their converted `.world.json` copies. A player with more than 2000
   `.bls` files silently loses saves from Load Bricks — and the deletion pass
   removes their native copies too, so the loss looks like ordinary cleanup.
   Root cause: the bound is enforced by silent eviction rather than reported.
   Smallest correct fix: when `out.truncate` drops entries, `bri_console::warn`
   once naming the count, and skip index retention/cache deletion for sources
   beyond the window (treat them as "not seen", not "gone"). Deletes nothing.

7. **[perf] [low] [confirmed]** `crates/client/src/effects.rs:352-399`.
   `advance_frames` rebuilds a `current` Vec over all attachments plus
   detached metadata and a fresh `selected` BTreeMap every frame while any
   attachment effect is live, sorting when over budget. It is bounded by
   `limits.sources`, and attachments only exist during active effects, so the
   cost is modest — but it is allocation per frame that a retained scratch
   buffer and a retained selection would avoid. Smallest correct fix: reuse
   two member buffers (clear-and-refill instead of collect). Low value; take
   it only if effects at budget become a measured cost.

## Retained exceptions

- `building.rs:140-145, 1194-1331` — `pending_equipment`/`accepted_equipment`
  duplicate the host's tool selection locally. Challenged; kept: bounded at 64
  pending, reply-driven, purged on slot changes, and the host remains the only
  authority (`sync_tools` always re-derives from replicated slots when no
  pending intent). It exists to bridge the reply-vs-next-update tick gap the
  comment documents.
- `local_physics.rs:30, 528` — `MAX_PUSHERS` silently truncates to 32 nearby
  pushers. Kept: cosmetic physics must stay bounded; dropping the far pusher
  is the right failure mode.
- `motion.rs:48, 1250-1256` — `SNAP_DISTANCE`/`relocated` snap instead of
  interpolating. Kept: prevents bodies sliding across the map on teleports;
  pinned by tests.
- `network.rs:500-629` — the `stale`/`behind` publish ordering (a view is
  published before any event queued after it). Kept: the UI must never see an
  older view than the events it receives; the comment states the invariant.
- `network.rs:611-618` — MapChanged publishes without a WorldLog entry,
  forcing consumers to compare whole worlds once. Kept: correct and cheap
  exactly once per map change.
- `materials.rs:80` — `images.retain` against `bundle.images()` is O(n²) at
  load. Kept: load-time only, bounded by the 512 MiB decoded budget.
- `colorsets.rs:306-321` — `selected()` re-runs `discover()` (a directory
  walk) to find one id. Kept: called once per session start, not per frame.
- `menu_backgrounds.rs:34` — only two slides resident regardless of library
  size. Kept: bounds CPU/GPU memory by design.
- `decals.rs` — `make_room`/`attach_order` bounded scans at `MAX_LIVE`. Kept:
  bounded by the live-decal cap.

## Coverage

```
crates/client/src/brick_shards.rs	full
crates/client/src/building.rs	full
crates/client/src/client_code.rs	full
crates/client/src/client_code/claims.rs	full
crates/client/src/clip_sounds.rs	full
crates/client/src/colorsets.rs	full
crates/client/src/console.rs	full
crates/client/src/content.rs	full
crates/client/src/contrails.rs	full
crates/client/src/controls.rs	full
crates/client/src/copies.rs	full
crates/client/src/cosmetic.rs	full
crates/client/src/culling.rs	full
crates/client/src/decals.rs	full
crates/client/src/effects.rs	full
crates/client/src/explosion_debris.rs	full
crates/client/src/explosion_shapes.rs	full
crates/client/src/fallbacks.rs	full
crates/client/src/firewall.rs	full
crates/client/src/foley.rs	full
crates/client/src/foliage.rs	full
crates/client/src/footsteps.rs	full
crates/client/src/frame_trace.rs	full
crates/client/src/gamepad.rs	full
crates/client/src/ghosts.rs	full
crates/client/src/gpu_build.rs	full
crates/client/src/graphics.rs	full
crates/client/src/hidden_outlines.rs	full
crates/client/src/hud_regions.rs	full
crates/client/src/item_icon_render.rs	full
crates/client/src/item_skins.rs	full
crates/client/src/item_ui.rs	full
crates/client/src/items.rs	full
crates/client/src/lib.rs	full
crates/client/src/local_physics.rs	full
crates/client/src/main.rs	full
crates/client/src/map_movers.rs	full
crates/client/src/map_scatter.rs	full
crates/client/src/match_hud.rs	full
crates/client/src/materials.rs	full
crates/client/src/menu_backgrounds.rs	full
crates/client/src/minigame_ui.rs	full
crates/client/src/mirrors.rs	full
crates/client/src/mods.rs	full
crates/client/src/motion.rs	full
crates/client/src/motion/health.rs	full
crates/client/src/network.rs	full
crates/client/src/old_saves.rs	full
```