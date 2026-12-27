# First-principles review: client-app

## 1. Intent

This slice is the `bri-client` application crate's `app/` module: the one place
that owns the whole client session. `mod.rs` declares the `App` and its ~40
sub-states; `frame.rs` runs the fixed per-frame order; `session.rs` hosts and
joins; `net_events.rs` drains the worker's events and moves the replica into
the app; `render.rs` draws the frame; the rest are the subsystems' state and
their per-frame adapters (building, mounts, lighting, fx, hud, scenery, saves,
addons, view, perf, probes, tune).

The from-scratch shape this converges on: the server owns truth, the client
owns prediction and presentation; every background job is a channel polled once
per frame and never blocked on; every cosmetic system is bounded by a budget;
GPU state lives in one struct that a device loss can wipe; session teardown is
one function. The architecture earns its existence — there is no duplicated
gameplay authority here (the client decides nothing the server also decides;
`assist_slowdown`, `drawn_life` and the tumble whiteout are explicitly local
guesses over authoritative state), and the join/host/map-change/reconnect
transitions I traced are mostly complete. What it does not earn: several
per-frame recomputations of values that change far less often, one teardown
block written three times, and two name-based special cases where the codebase
already has the right predicate.

## 2. Findings

### F1. `[bug] [high] [confirmed]` — `crates/client/src/app/fx.rs:540`

`update_screen_flash` is called every frame with `first_person = !third_person`
(`frame.rs:206`). When a `ScreenFlash` is showing and the view leaves first
person — the player toggles the view, dies, or an Add-On takes the camera — the
code clears `self.fx.flash_showing` and sets `update = Some(None)` at
`fx.rs:533-539`, then **returns at `fx.rs:541` before the `self.ui.apply` at
`fx.rs:565-567`**. `UiUpdate::ScreenFlash` is applied nowhere else in the tree
(only `fx.rs:566`; `crates/ui/src/ui.rs:2363` is the sole consumer, and it
stores what it is given). So the flash picture stays painted over the screen
for the rest of the session, until the next first-person flash happens to
overwrite it. Death is the common case: a rocket-jump flash, then death, and
the screen is white for the whole respawn.

Root cause: the early return sits between computing the update and applying
it. Smallest correct fix: move `if !first_person { return; }` below the
`if let Some(draw) = update { … }` block (the queue-taking above it is already
correct — cues arriving in third person are dropped, as intended). Deletes:
nothing; it is a three-line move.

### F2. `[design] [medium] [confirmed]` — `crates/client/src/app/session.rs:406`, `:414`, `:492`

Two mechanisms decide "is this the Tutorial", in the same file.
`force_tutorial_add_ons` (`session.rs:364`) uses `bri_sim::tutorial::is_map`,
which is exact and tested against the near misses
(`crates/sim/src/tutorial.rs:423-427`: `other:map/map_tutorial` and
`map_tutorialx/tutorial.mis` are **not** the Tutorial). `host()` substring-matches
`map.contains("map_tutorial")` twice — once to force `ServerMode::SinglePlayer`
(`:406`) and once to drop the host colorset (`:414`) — and filters the
admin Change-Map list with the same test at `:492`.

A package world or Add-On map whose id merely contains the string
(`mytutorialpack:map/map_tutorial_beach`, or a v20 mission path with
`map_tutorial` anywhere in it) is silently forced to single player with no
colorset and hidden from Change Map. That is also the platform rule
(`docs/architecture/platform-principles.md`, scope table: "A world/map
abstraction, not `if map == "Slate"`") broken by the engine crate doing a
vanilla name match. Smallest correct fix: `bri_sim::tutorial::is_map(&map)` in
all three places. Deletes: the two `contains` tests and the divergence between
them.

### F3. `[bug] [medium] [likely]` — `crates/client/src/app/net_events.rs:667-669`

The chunk-rebuild task starts with
`let Ok(permit) = load_limit.acquire_owned().await else { return; };`. On that
path it returns **without sending on `send`**, so `self.scene.world_job` stays
`Some` with a disconnected receiver. `poll_network` only matches
`Ok((source, revision, log, result))` at `:564`, and the next rebuild is gated
on `self.scene.world_job.is_none()` at `:606` — so the world would stop
rebuilding chunks for the rest of the session, silently, with no error shown.
Today this is latent: the semaphore (`load.rs:409`) is never closed anywhere in
the tree, so `acquire_owned` cannot fail. It is still a trap: any future
`close()` on the load limiter turns a transient condition into a permanent
freeze.

The file already has the right helper — `mod.rs:175 finished()` exists exactly
for "waiting on a job that can never answer would leave its slot stuck".
Smallest correct fix: send an error instead of returning (`send.send((world,
revision, log, Err(...)))`), or poll this receiver with `finished()`. Deletes:
the silent-return branch.

### F4. `[bug] [medium] [likely]` — `crates/client/src/app/net_events.rs:274`

`poll_network` takes the attempt out of `self.net` (`let Some(mut a) =
self.net.attempt.take()`), and **every** failure path returns without putting
it back (`:370`, `:380`, `:440`, `:531`, `:601`, `:732`). `disconnect()` →
`clear_gameplay()` collects the worker's task into `self.closing` only via
`if let Some(mut attempt) = self.net.attempt.take()` (`session.rs:209-212`),
which now finds nothing. So `App::drop`'s 15-second wait for a hosted game to
stop and keep its world (`mod.rs:751-758`) never covers a game that ended on a
client fault — including the host-error path at `:356-362` that offers the
recovery question. `Worker::drop` still cancels, so the host does begin to
stop, but nothing waits for the keep.

Root cause: the attempt is moved out of `self` for the drain and not restored
on the error paths. Smallest correct fix: restore `self.net.attempt = Some(a)`
before each `self.disconnect()`, or call `a.worker.finish()` into `closing`
there. Deletes: the gap between "the game failed" and "the build was kept".

### F5. `[perf] [medium] [confirmed]` — `crates/client/src/app/lighting.rs:639-664`, called from `crates/client/src/app/render.rs:245`

`LightVolumeState::tint` runs unconditionally every frame. It calls
`map_light_tints`, which calls `bri_render::map_lighting::fixture_owners`
(`crates/render/src/map_lighting.rs:296`) — O(lights × shapes) with **two**
distance passes per light — then `MapLightRule::tint_at(rules, …)` per light
(O(rules)), allocates a fresh `Vec<Vec3>`, `clone_from`s it into
`self.lamp_tints`, and calls `renderer.set_map_light_tints`
(`crates/render/src/scene.rs:5104`), which writes the uniforms every time.
The doc comment at `lighting.rs:637-638` says "uploads only when a tint
changed"; nothing implements that. On a map with a few hundred lights, shapes
and rules this is per-frame O(lights × (shapes + rules)) plus a uniform write
that almost never differs — the only per-frame input is the animation phase,
which changes the tint continuously in Dynamic mode but not at all in
Classic/Unified.

Smallest correct fix: keep the last `(broken, rules, phase-bucket)` and skip
the recompute when nothing moved; when it does run, compare `tints` with
`lamp_tints` before uploading. Deletes: the per-frame allocation, scan and
uniform write on the overwhelming majority of frames.

### F6. `[perf] [medium] [confirmed]` — `crates/client/src/app/lighting.rs:188-226`, called from `crates/client/src/app/render.rs:1573`

`actor_lamps` runs every frame. It walks **every** map lamp, computes a
distance, and inside the loop does `self.spots.iter().find(|(s, _)| *s == i)`
— O(spots) per light, so O(lights × spots) — filters, collects into a `Vec`,
sorts the whole thing, and truncates to `room`. The result changes only when
the eye moves far enough to reorder the nearest `room`, or a tint changes.
Smallest correct fix: keep the lamps in a distance-sorted order rebuilt when
lights, spots or tints change, and `select_nth_unstable`/partial-sort the top
`room`; or cache the last answer against the eye's cell. Deletes: the per-frame
full scan, sort and allocation.

### F7. `[perf] [medium] [confirmed]` — `crates/client/src/app/hud.rs:327-335`

`update_combat_presentation` runs every frame (`frame.rs:191`). It builds a
fresh `MiniGameUiState` (`crates/ui/src/api.rs:1845`: ~15 `Vec`s, `String`s and
`Option`s, several nested) at `:287-326`, then compares it with the stored one
by cloning **both**:

```rust
MiniGameUiState { revision: 0, ..old.clone() } != MiniGameUiState { revision: 0, ..state.clone() }
```

Two deep clones of a large struct per frame, purely to ignore one field.
Smallest correct fix: compare the fields that matter without cloning — a small
`fn same(a: &MiniGameUiState, b: &MiniGameUiState) -> bool` that skips
`revision`, or store the state and compare in place. Deletes: two deep clones
per frame.

### F8. `[perf] [medium] [confirmed]` — `crates/client/src/app/addons.rs:841`, via `crates/client/src/app/hud.rs:75-84`

`update_package_hud` runs every frame (`frame.rs:94`) and always evaluates
`lines: self.combat.feed_lines()`. `feed_lines` clones every kept line — up to
`KEPT_LINES = 64` (`hud.rs:35`), each with a `String` feed, a `String` text and
an `Option<String>` icon — whether or not any Add-On HUD region claims a feed.
The same function also rebuilds `crate::packages::binds`, `profiles`,
`profile_hides`, `help` and `panels` from the catalog every frame
(`addons.rs:710-742`) and pushes them into the UI unconditionally.
Smallest correct fix: compute `lines` only when a region asks for it, and
gate the catalog-derived state on `view.package_state`'s revision. Deletes:
the per-frame clone burst and catalog re-derivation on frames where no Add-On
HUD changed.

### F9. `[perf] [medium] [likely]` — `crates/client/src/app/view.rs:281`, called from `crates/client/src/app/frame.rs:1754` **and** `crates/client/src/app/render.rs:733`

`Self::view_camera` is resolved twice per frame with identical arguments —
same `controls`, `presented`, `building`, `collision`, `assets`, `vehicles`,
`view`, `local`, `first_person_eye` (`frame.rs:1763`'s
`self.local_eye().unwrap_or(…)` is exactly `render.rs:728-732`'s
`posed_eye.or(local_eye()).unwrap_or(…)`), `passages` and `drawn_offset`. Each
call walks the observer/chase boom and, near an opening, casts a camera
collision ray (`mod.rs:1198-1201`: `portal_camera_position` or
`building.camera_position`). The presentation call needs the eye for the audio
listener and the underwater tint; the render call needs it for the camera.
Smallest correct fix: resolve it once in `advance_world_presentation` and keep
it in `ViewState` beside `rendered_camera` and `drawn_controls`; `render_frame`
reads the stored one. Deletes: one full camera resolution and one possible
ray cast per frame.

### F10. `[perf] [medium] [likely]` — `crates/client/src/app/net_events.rs:289` and `:385`

`a.view = a.worker.view.borrow_and_update().clone()` deep-clones the whole
replicated `View`. `crates/client/src/network.rs:27-110` shows only `world`,
`archetypes`, `entities`, `brick_events`, `mods`, `weapon_settings`,
`package_state` and `addon_settings` are `Arc`; `weapons`, `tools`, `names`,
`loading`, `avatars`, `poses`, `pose_history`, `chat`, `minigames`, `vitals`,
`vehicles`, `vehicle_poses`, `orbs`, `targets`, `map_lights`, `map_movers` and
`broken_shapes` are copied. The check runs twice per drain (`:288` and `:384`),
so a delta that lands between them is cloned twice. At the host's 20 Hz with
many players and bots, that is a full copy of all player state ~20–40 times a
second. Smallest correct fix: publish `Option<Arc<View>>` from the worker and
clone the `Arc`; consumers already take it by reference. Deletes: the deep
clone entirely.

### F11. `[dead] [medium] [confirmed]` — `crates/client/src/app/mod.rs:2173-2184`

In `gpu_stopped`, `self.gpu.hidden_lines`, `selection_lines` and `world_shapes`
are set to `None` at `:2156-2160`. Lines `:2173-2184` then do
`if let Some(lines) = &mut self.gpu.hidden_lines { lines.clear(); }`, the same
for `selection_lines` and `world_shapes` — all three are always `None` there,
so the block never runs. The identical teardown block exists three times:
`gpu_ready` (`mod.rs:2068-2095`, live), `gpu_stopped` (`:2161-2185`, half dead)
and `clear_gameplay` (`session.rs:188-204`, live). They will drift.
Smallest correct fix: delete the dead half of `gpu_stopped` and keep one
`fn clear_uploaded_world(&mut self)` called by all three. Deletes: ~12 dead
lines and two copies of a list that must stay in sync.

### F12. `[dead] [medium] [confirmed]` — `crates/client/src/app/frame.rs:2147-2169`

A leftover debugging block ships in the per-frame path. Every frame with a game
entered, it walks `model_shells` and `eprintln!`s up to eight lines of
`"Casing thrown for actor {actor} ({image}): eject node at {start:?}, owner's
feet {owner:?}, {:?} apart"` straight to stderr — bypassing the session log
(`bri_console::echo` at least records it; this does not). `Effects::casings_told`
(`fx.rs:41`) exists only to bound it, and is reset only in `clear_gameplay`
(`session.rs:182`). Smallest correct fix: delete the block, the field, its two
initialisations and the reset. Deletes: per-frame stderr writes in a shipped
build, and a counter that exists only for them.

### F13. `[perf] [low] [likely]` — `crates/client/src/app/net_events.rs:1690-1743` (and `:1661`)

`present_session` runs every frame (`:722`) and rebuilds the entire
`UiUpdate::Players` row list unconditionally: for every named and loading
player it runs `plain_chat` (a `String` allocation), a trust label, a score
clamp and a linear `admin_snapshot.players.iter().find(|p| p.name == name)`
per row — O(players × admin rows). `UiUpdate::Talking` at `:1661` allocates a
`Vec<String>` every frame too. Nothing here changes between host updates.
Smallest correct fix: rebuild only when `names`, `loading`, `vitals`, `trust` or
the admin snapshot changed (compare by revision or contents); keep the last
rows otherwise. Deletes: the per-frame row construction and its linear name
search.

### F14. `[perf] [low] [likely]` — `crates/client/src/app/frame.rs:886-957`, `:1287-1591`

Two per-frame allocation bursts in the presentation loops, per player:

- `:886-911` builds a `BTreeMap` of image loops with `sound.to_string()` and
  `eye.to_array()` per holder, and resolves the state with a linear
  `image.states.iter().find(|s| s.name == mounted.state)`. `:912-957` builds
  another `BTreeMap` of engine loops, cloning `info.stereo` (`track.clone()`)
  per vehicle. The same linear state scan repeats at `:1379-1385` for every
  body.
- `:1287-1736` calls `self.avatar.avatars.get_mut(owner).unwrap()` about nine
  times per body per frame, and clones `threads[0]`, `threads[1]`, `threads[3]`
  (each a `String`), `avatar_actions`, `hidden_nodes` and `seat_overlays` per
  body per frame (`:1377`, `:1577`, `:1587-1591`).

Smallest correct fix: one `get_mut` per body held across the block; pass the
threads and node lists by reference; resolve the image state once per (image,
state) pair. Deletes: several allocations per player per frame.

### F15. `[perf] [low] [likely]` — `crates/client/src/app/mounts.rs:224-234`

`pose_mounts` clones every horse `VehicleInfo` per frame
(`.cloned().collect()`), clones each frame (`vehicles.frame(info.id).cloned()`),
and then `mount_meshes.retain(|id, _| horses.iter().any(|h| h.id == *id))` is
O(meshes × horses). Smallest correct fix: collect horse ids into a
`BTreeSet<u64>` once and `retain(|id, _| ids.contains(id))`. Deletes: the
quadratic scan and the cloned infos.

### F16. `[design] [low] [confirmed]` — `crates/client/src/app/addons.rs:683-694` and `:696-707`

`update_package_hud` writes the same twelve-line "no catalog: clear every
Add-On HUD state" block twice in a row (no view, then no catalog), differing
only in the guard. Smallest correct fix: one `fn clear_package_hud(&mut self)`
and `let Some(view) = … else { self.clear_package_hud(); return; }`. Deletes:
the duplicate.

### F17. `[design] [medium] [confirmed]` — `crates/client/src/app/mod.rs:1715`, used at `crates/client/src/app/lighting.rs:626-636`

`const LIGHT_SHAPES: &[&str] = &["lightBulbA", "fluorescentLight"]` decides,
by v20 datablock name, which breakable map shapes are lights whose breaking
puts their lamp out (`set_light_shapes` filters breakables by
`datablock.eq_ignore_ascii_case`). An Add-On's own light bulb — any other
datablock name — never switches off when smashed, and the client cannot be
told otherwise. This is the platform rule again ("Behaviours keyed by
capability, not by vanilla IDs or names", `platform-principles.md` scope
table), enforced by a two-name list in the client app. Smallest correct fix:
a property on the breakable/static-shape definition ("this shape's break turns
its light off") read from content, with the two v20 names coming from the v20
package rather than from engine source. Deletes: the hardcoded list.

### F18. `[perf] [low] [confirmed]` — `crates/client/src/app/frame.rs:281-294` vs `:385-407`

`advance_local_game` computes the same two values twice: `mounted` from
`vitals` at `:281` and again at `:385`, and `driven` through
`driven_vehicle(...)` with an identical closure at `:288-294` and `:401-407`.
Each `driven_vehicle` closure does two hash lookups per seat. Smallest correct
fix: compute `mounted` and `driven` once at the top of the `if let Some(view)`
block. Deletes: the second copy of each.

## 3. Retained exceptions

- **`WORLD_TRIANGLE_BUDGET = 16_000_000` (`mod.rs:2262`)** — challenged as a
  magic threshold; kept. It is the stated headline target ("a million bricks at
  60 fps") expressed as the chunker's cap, and the comment gives the byte cost.
- **`BODY_UPLOAD_BUDGET = 4 ms` (`render.rs:2555`)** — challenged as wall-clock
  pacing; kept. `STATUS.md` decides "Budgets, not pacing", and this is a
  per-frame work budget with a guarantee that one always goes, not a rate limit.
- **`GHOST_REPORT_INTERVAL = 100 ms` (`mod.rs:580`)** — kept: a bandwidth bound
  on a replicated ghost, with an immediate send when the ghost disappears.
- **`finished()` (`mod.rs:175-186`)** — kept and correct: it is the one place
  that turns a dropped sender into a visible failure. F3 is the place that does
  not use it.
- **Pipeline-cache device guard (`mod.rs:1894-1901`, `:2110-2122`)** —
  challenged as over-cautious; kept. The reasoning is right: a cached handle
  names an entry in the creating device's registry, and a fresh `wgpu::Instance`
  can reuse numbering, so keeping it across a device loss could hand a dead
  cache to a live device.
- **`read_small_json`'s 1 MB cap and damaged-copy move-aside (`mod.rs:2346-2377`)**
  — kept: hostile/corrupt local state file recovery, and first-impressions
  items 4 and 7 depend on it.
- **`pins.len() < 1024` (`session.rs:1414`)** — kept: bounds a state file a
  server can grow by answering many addresses.
- **`trim_effect_partitions`'s O(excess × partitions) loop (`render.rs:2612-2641`)**
  — challenged; kept. `excess` is bounded by the sprite budget
  (`fx-runtime/src/gpu.rs:62`, 1,004,096) and by the worlds' own particle
  limits, so the loop is small in practice; a heap would be cleaner but is not
  a cost today.
- **The `disagreed` warn-once diagnostics (`render.rs:1120-1126`, `:1137-1139`,
  `:1165-1170`, `:1176-1183`)** — challenged as debug noise; kept. Each fires
  at most once per body per session, and they are the only evidence that a
  culled body disagrees with its presented pose.
- **`clear_gameplay`'s long field-reset list (`session.rs:140-313`)** —
  challenged as a smell; kept. Every field is real session state and none is
  owned elsewhere; the alternative (each subsystem clearing itself) would
  spread the same knowledge further.
- **`map.contains("map_tutorial")`** — *not* retained; see F2.

## 4. Coverage

```
crates/client/src/app/actions.rs	full
crates/client/src/app/addons.rs	full
crates/client/src/app/avatars.rs	full
crates/client/src/app/building.rs	full
crates/client/src/app/frame.rs	full
crates/client/src/app/fx.rs	full
crates/client/src/app/gpu.rs	full
crates/client/src/app/hud.rs	full
crates/client/src/app/lighting.rs	full
crates/client/src/app/load.rs	full
crates/client/src/app/lobby.rs	full
crates/client/src/app/mod.rs	full
crates/client/src/app/mounts.rs	full
crates/client/src/app/net_events.rs	full
crates/client/src/app/perf.rs	full
crates/client/src/app/probes.rs	full
crates/client/src/app/render.rs	full
crates/client/src/app/saves.rs	full
crates/client/src/app/scene.rs	full
crates/client/src/app/scenery.rs	full
crates/client/src/app/session.rs	full
crates/client/src/app/tune.rs	full
crates/client/src/app/view.rs	full
assets/blockhead-footsteps/make_landing.py	full
assets/blockhead-jets/make_jet.py	full
```

All 25 listed files were read in full with the Read tool (shipping lines only;
the `#[cfg(test)]` modules below each file's shipping count were not read, and
`frame.rs`/`render.rs` tests beyond the slice's line counts are unread). Claims
were traced into `crates/net/src/network.rs`, `crates/net/src/protocol.rs`,
`crates/net/src/replica.rs`, `crates/ui/src/ui.rs`, `crates/ui/src/api.rs`,
`crates/render/src/scene.rs`, `crates/render/src/map_lighting.rs`,
`crates/sim/src/tutorial.rs`, `crates/sim/src/map_catalog.rs`,
`crates/client/src/vehicles.rs` and `crates/console/src/log.rs`.
