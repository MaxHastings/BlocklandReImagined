# Review: client-core-3

## Intent

This slice is the client's presentation layer: everything that projects
authoritative state into pixels and sound without deciding any gameplay fact.
It covers Add-On packages and HUD panels, save/preview UI, settings and quality,
platform/window plumbing, ragdolls, portal views, vehicles (definitions, body,
camera, lamps, wheel contacts), weapons (debris, effects, item projection),
replicated world geometry (chunked bricks, scene building, world items), voice,
weather, and misc cosmetics (skid marks, sun flare, splash, sound carry).

From scratch, the design I would want: one pure "state in, view out" adapter per
mechanism, all budgets and diagnostics bounded, no debug instrumentation in the
per-frame path, and no per-frame allocation beyond what the frame's content
actually requires. The slice mostly earns its existence — the adapters are
tightly scoped (no physics authority, no guessed mounts, explicit omissions),
and limits are enforced before allocation. The findings below are the places
where shipped code does more than its job requires.

## Findings

### 1. [design] [medium] [confirmed] — vehicle lamp diagnostics echo every frame during play
`crates/client/src/vehicles.rs:851-881`

`VehicleAssets::lamp_lights` runs every render frame (called from
`crates/client/src/app/render.rs:1567`). After stepping each lamp it compares a
6-float state (switch, brake, reverse, jump, head/tail glow) against the last
logged one and, when the glow moved more than 0.02 or any input bit changed,
calls `bri_console::echo` — which prints to stdout **and** pushes to the
in-game console log (`crates/console/src/log.rs:86-88`).

Scenario: a vehicle with ramping headlights lights up over ~0.5 s; the glow
crosses 0.02 roughly every frame, so each ramping vehicle emits ~25 console
lines per ramp. Every brake/reverse/jump toggle on any visible vehicle (bots
included) emits another. During ordinary driving with lamps and braking this
is continuous console spam and per-line stdout writes on the render thread.

Root cause: playtrace debug instrumentation shipped unconditionally on a state
path that legitimately changes every frame of normal play. The comment
("it is how a vehicle's lamps are traced when they misbehave in play") states
the intent, but the trace belongs behind a gate.

Smallest correct fix: gate the `lamp_log` comparison and echo behind the
existing console/debug preference (or behind a `--lamps` probe flag; the
`bin/lamp_probe.rs` already exists for tracing). Delete: the `lamp_log` field
and the echo block; the `PointLight` computation is independent of it.

### 2. [perf] [low] [confirmed] — per-frame clone of every vehicle's sections for one edge check
`crates/client/src/vehicles.rs:2143-2152`

At the end of `prepare()` the code rebuilds `prev_health` and `prev_sections`:
a fresh `BTreeMap` with a `Vec<f32>` clone per vehicle, every render frame.
The only consumer is the "the frame it fell through" edge check at
`vehicles.rs:1961-1967`, which matters only for definitions that declare
`damage_parts` parts. Vehicles without damage ladders pay the clone for
nothing, every frame, at vehicle-count × sections scale.

Root cause: edge-detection state stored as full snapshots instead of only for
the vehicles that can exhibit the edge.

Smallest correct fix: only retain/update previous snapshots for vehicles whose
definition declares damaged parts (the definition index is already at hand in
`prepare`); delete the unconditional per-vehicle clone.

### 3. [perf] [low] [confirmed] — every frame rebuilds all HUD panels and parses every binding twice
`crates/client/src/packages.rs:326-343`, called from `crates/client/src/app/frame.rs:94`

`update_package_hud()` runs every frame and calls `packages::panels()`, which
for every HUD of every catalogued package: parses each row's `Binding` once for
the serves-check (`packages.rs:326-329`) and again for the value
(`packages.rs:340`) — `Binding::parse` is a full `ContentId` string parse
(`crates/package-runtime/src/content.rs:3145-3159`) — then clones every title,
label and key into fresh `Vec`s that are assigned over `ui.core` unconditionally.

Scale: all installed packages' HUD rows × 60 fps of parsing and allocation,
most of it identical frame to frame.

Root cause: no change detection; the panel list is recomputed from raw content
every frame instead of when the package state, held image or keybinds change.

Smallest correct fix: parse each row's binding once into
`Vec<(Option<Binding>, &Row)>` and reuse it for both passes; skip the rebuild
(and the `ui.core` assignment) when the computed panels equal the current ones.
Deletes: the duplicate parse pass and the per-frame clone churn.

### 4. [perf] [low] [confirmed] — per-frame String churn in world-item projection
`crates/client/src/world_items.rs:1045-1048` (also 914-928, 1216-1228)

Three hot spots, all per render frame:
- `moves_drawn()` keys its cache by `(String, String, bool)` and allocates two
  `String`s per call (`world_items.rs:1046`) — called per mounted image per
  frame from `sync` (lines 806, 842) even on cache hits. Players × hands × 60 fps
  of avoidable allocation.
- `prepare()` clones each candidate's `ModelKey` (a `String` plus a `Vec`) twice
  per candidate (`world_items.rs:1218, 1220`) while grouping; candidates run to
  the instance limit (8192 default).
- `sync()` rebuilds `self.skinned` every frame with a `String` clone per
  skinned candidate (`world_items.rs:921`).

Root cause: cache keys and grouping copies built by value where a borrow or an
index suffices.

Smallest correct fix: key `moves_drawn` by `(&str, &str, bool)`; in `prepare`
track model indices against borrowed keys; rebuild `skinned` only when it
differs. Deletes: the per-frame String allocations on the item hot path.

### 5. [design] [low] [confirmed] — panel-picture cap reports the wrong failure
`crates/client/src/panel_textures.rs:49-56`

When the session already holds 256 panel pictures, a successfully decoded
Add-On image is dropped and reported as "its panel picture could not be read".
The picture read fine; the session cap rejected it. An Add-On author chasing
this health report will look for a corrupt PNG that isn't there.

Root cause: one `filter` collapses "decode failed" and "cap reached" into one
message.

Smallest correct fix: split the two cases and name the cap ("more than 256 panel
pictures this session"). Deletes: the misleading report.

### 6. [design] [low] [likely] — unbounded process-global invalid-brick log
`crates/client/src/world_scene.rs:253-263`

`drawable()` keeps a `static` `BTreeMap<u64, String>` of every invalid brick id
ever seen, never pruned across sessions or map changes (an id is removed only
when it becomes valid again, line 275). A long-lived client that joins many
servers accumulates one entry per distinct invalid brick id forever; the sibling
logger in `print_material` (line 312-320) is bounded at 256, so the unbounded
one looks like an oversight rather than a choice. Entries are small, but
"unbounded" is the finding.

Root cause: diagnostic state with process lifetime and no budget.

Smallest correct fix: clear the map on session replacement (the module already
has explicit reset points), or bound it like `print_material`'s.

## Retained exceptions

- `panel_textures.rs:114` / `save_picture.rs:149` / `voice_icons.rs:92` —
  `bytes_per_row: Some(4 * width)` with arbitrary widths: challenged against
  wgpu's 256-byte row alignment, but `Queue::write_texture` validates with
  `aligned: false` (wgpu-core 30 `device/queue.rs:892`), so tight rows are
  accepted. Kept.
- `ragdoll.rs:97,127,144` — up to three `physics.snapshot()` calls per frame:
  the snapshot is an `Arc` clone (`addon_physics.rs:311-313`), O(1). Kept.
- `perf.rs:60-61` — `packet_loss = lost/sent`: `sent_packets` counts every
  datagram transmitted (`crates/net/src/client.rs:176`), so lost ⊆ sent and the
  ratio is right. Kept.
- `splash.rs:29-44` — UTC offset derived by comparing two clocks read apart,
  rounded to quarter-hours, with a tested ±14 h clamp and a documented UTC
  fallback. Kept.
- `sound_carry.rs` EnclosureProbe — 17 rays on a 0.25 s cadence: bounded by
  cadence and ray count regardless of world size. Kept.
- `world_scene.rs:419-478` `v20_temp_brick` — double shell pushed 0.02 along
  normals: documented v20 fidelity (0x52e370/0x52e860), cosmetic-only. Kept.
- `world_items.rs:330,494-502` — `MAX_LOOSE` 512 truncation: bounded cosmetics
  with a one-time explanatory log, never silent. Kept.
- `weapon_effects.rs:27-36` `contact_surface` — requires the same nearest hit on
  the same sweep before borrowing a surface sound: prevents an occluder's face
  choosing the impact sound. Kept.
- `world_chunks.rs:21-25` — chunk membership by origin with bounds from built
  vertices, covered faces recomputed via `neighbours` on every move: the
  incremental path stays atomic and reverts cleanly on failure
  (`cover_stale`). Kept.
- `voice.rs` generation/phase revocation and bounded worker pumping: revocation
  on transport replacement is the trust boundary the voice policy docs define.
  Kept.

## Coverage

```
crates/client/src/packages.rs	full
crates/client/src/panel_textures.rs	full
crates/client/src/perf.rs	full
crates/client/src/platform.rs	full
crates/client/src/playback.rs	full
crates/client/src/portal_view.rs	full
crates/client/src/quality.rs	full
crates/client/src/ragdoll.rs	full
crates/client/src/recovery.rs	full
crates/client/src/rule_regions.rs	full
crates/client/src/save_host.rs	full
crates/client/src/save_picture.rs	full
crates/client/src/saves.rs	full
crates/client/src/servers.rs	full
crates/client/src/settings.rs	full
crates/client/src/shot_origins.rs	full
crates/client/src/skid_marks.rs	full
crates/client/src/sound_carry.rs	full
crates/client/src/splash.rs	full
crates/client/src/sun_flare.rs	full
crates/client/src/system_libraries.rs	full
crates/client/src/testing.rs	full
crates/client/src/testing/content_root.rs	full
crates/client/src/tool_ui.rs	full
crates/client/src/trust_list.rs	full
crates/client/src/tune.rs	full
crates/client/src/tutorial_targets.rs	full
crates/client/src/updates.rs	full
crates/client/src/vehicle_camera.rs	full
crates/client/src/vehicles.rs	full
crates/client/src/vehicles/body.rs	full
crates/client/src/views.rs	full
crates/client/src/voice.rs	full
crates/client/src/voice_icons.rs	full
crates/client/src/weapon_debris.rs	full
crates/client/src/weapon_effects.rs	full
crates/client/src/weather.rs	full
crates/client/src/wheel_contacts.rs	full
crates/client/src/winit_log.rs	full
crates/client/src/world_chunks.rs	full
crates/client/src/world_items.rs	full
crates/client/src/world_scene.rs	full
```

Note: the slice file's line counts are stale against the working tree (e.g.
`packages.rs` listed 602, actual 951; `world_items.rs` listed 1986, actual
2027; `weapon_debris.rs` listed 1026, actual 1533). Coverage above is against
the files as they exist in this worktree; every listed file was read in full.