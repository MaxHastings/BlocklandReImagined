# First-principles review: client-core-1

## 1. Intent

This slice is the client's presentation and local-physics core: the Add-On
physics bridge (`addon_physics`), Add-On management plumbing (`add_ons`,
`add_on_choices`, `add_on_edits`, `add_on_health`, `admin_ui`), the audio
runtime (`audio`), avatar animation and mesh (`avatar`, `avatar_mesh`),
cosmetic actor effects (`actor_effects`: emotes, pain, burn, jets, splashes,
player lights, camera orbs), body cosmetics (`body_flash`, `body_shell`),
`beams`, and brick presentation (`brick_cover`, `brick_fade`, `brick_debris`
with its `sections` subsystem: shards, ghosts, falling bricks, partitioned
section collapse).

The from-scratch shape this code converges on: everything here is derived
locally from authoritative world state plus reliable presentation cues;
cosmetic state never goes on the wire; every mechanism that could grow is
bounded by a quality limit or a fixed work budget; v20 behavior is pinned with
documented offsets and constants, and tested. The design mostly earns its
existence — no duplicated authority, no stale-state or migration holes were
found in the transitions traced (clear/reset on session end, `sync_world`
death reconciliation, section retirement vs. recovery). The findings below are
recurring per-frame costs, not structural problems.

## 2. Findings

### F1. `[perf] [low] [confirmed]` — `crates/client/src/addon_physics.rs:972-977` (same pattern: `crates/client/src/brick_debris.rs:1164-1174`)

Every frame that has Add-On bodies (`app/frame.rs:2283-2286`), `advance()`
builds an `owners: HashMap<RigidBodyHandle, u64>` over all bodies, consumed
only by `shots.strike(&self.world, shots, &owners)`. On frames with no
projectiles — most frames — the strike list is empty and the map is thrown
away. `BrickDebris::shots` repeats it: `chunks: Vec` + `owners: HashMap`
rebuilt every frame while any debris lives (gated by `app/frame.rs:2257`).
Root cause: the ownership mapping is rebuilt unconditionally per frame
instead of when it changes or when it is needed. Smallest correct fix: build
`owners` (and `chunks`) only when `shots` is non-empty; if profiling shows it
matters, cache the map and invalidate it on create/remove/join, where it is
the only thing that changes it. Deletes: the per-frame O(bodies) HashMap
allocation on no-projectile frames, in both systems.

### F2. `[perf] [low] [confirmed]` — `crates/client/src/actor_effects.rs:1486-1515`

Every frame, `advance()` scans `self.placed` twice with a linear search of
`world.pack().library.emitters` per emitter (building `missing` messages and
`missing_nodes`), then `placed.retain(|e| !missing_nodes.contains(&e.node))`.
The effects pack is fixed at `ActorEffects::new` and `placed` is set only at
session/map load (`app/addons.rs:281`, `app/session.rs:165`,
`app/net_events.rs:1383`), so membership cannot change after the first frame:
every later frame re-verifies static content — O(placed × library) string
comparisons, twice, plus a retain against a Vec. Scale that makes it matter:
maps placing many emitters (hundreds) against a large effects library.
Smallest correct fix: compute the missing set once in `set_placed` (or the
first `advance`) and keep it; drop both per-frame passes and the retain.
Deletes: two per-frame full scans and the `missing_nodes.contains` retain.

### F3. `[perf] [low] [confirmed]` — `crates/client/src/audio.rs:2114-2123`

`sync_attached` runs every frame (`app/frame.rs:960`). Its final loop re-checks
`self.attached.values().any(|sound| sound.entity == entity &&
sound.handle.is_some())` for each unique entity in `updates` — O(attached ×
entities) per frame. `attached` is bounded at 128 (`audio.rs:1118`), so worst
case ~16k EntityKey comparisons per frame. The re-check exists because the
`gone` pass (2100-2113) can remove an entity's last sound after `updates` was
built (2084-2099, which only inserts sounds with handles). Smallest correct
fix: after the `gone` pass, collect the entities that still have a live handle
once (O(attached)) and filter `updates` against that set. Deletes: the inner
`any` scan.

### F4. `[perf] [low] [question]` — `crates/client/src/brick_debris/sections.rs:1094` with `crates/client/src/brick_debris/sections/motion.rs:45-102`

While any section chunk is bodyless (`bodyless`, sections.rs:1085), every frame
`RubbleScene::new` clones every unreleased chunk proxy and every loose debris
body's collider, computes AABBs, and builds a fresh `Bvh::from_leaves`
(motion.rs:85-101). That is exactly the heaviest moment: a large collapse with
debris at its cap (Best = 2048 bodies plus ~100 chunks). Loose bodies are
dynamic, so the world query pipeline cannot stand in for them
(`QueryFilter::only_fixed()`, motion.rs:276) — they genuinely must be in the
scene. The current-frame snapshot is deliberate (motion.rs:1-3: no paused query
retains yesterday's moving obstacles) and that constraint is correct; the open
question is whether rebuilding the whole BVH every frame is the right way to
honor it at the target scale. Smallest correct fix, if profiling shows it
matters: persist the scene when the shape set is unchanged and refit leaf AABBs
(rapier's `Bvh` has no refit, so this means a small custom broadphase or a
rebuild only on shape-set change). Deletes: repeated per-frame BVH build and
shape clones during collapses. Marked `question` because the cost is unmeasured
and the design comment argues the snapshot must be current-frame.

### F5. `[perf] [low] [confirmed]` — `crates/client/src/avatar.rs:206-218`

In `follow_anchors`, the nearest-placed-node search uses `min_by` with a
comparator that computes `animated[a].inverse().transform_point3(at)` and the
bounds distance for both operands on every comparison — up to 2P matrix
inverses per node instead of P, where P is the placed-node count. Called per
posed avatar per external pose (`avatar.rs:2084`). Smallest correct fix:
precompute each placed node's gap once per candidate node (P inverses total),
then `min_by_key` over the cached gaps. Deletes: the redundant per-comparison
`Mat4::inverse` calls.

### F6. `[perf] [low] [confirmed]` — `crates/client/src/addon_physics.rs:723-724`, `635-640`, `615-632`

`forces()` runs per physics step (`addon_physics.rs:1039`, up to MAX_STEPS per
frame). Each held body computes `carried_mass` → `jointed()`, a fresh BFS
allocating a `HashSet` + `Vec` that walks the whole joint group — the comment's
"a ragdoll held by one hand" (addon_physics.rs:633-634). A held ragdoll
re-walks its group every step. Scale that makes it matter: Add-Ons holding
many bodies (multi-limb carries) at high step counts. Smallest correct fix:
cache the joint-group mass per body per frame — compute it once when a hold
arrives or when joints change — instead of per step. Deletes: the per-step BFS
allocations.

## 3. Retained exceptions

- `brick_cover.rs` face-proof work bounded by MAX_PROOF_QUADS 64 and
  MAX_COVER_CELLS 16384 — caps worst-case proof cost without culling correctness.
- `brick_debris.rs:697-707` `recent_blasts` scan (≤64 entries, Vec3 equality) —
  gives BrickKill cues a bounded, expiring blast context so delayed members keep
  the wall-exit direction without replaying the impulse (tested at
  brick_debris.rs:2122-2147).
- `brick_debris.rs:708-711` `last_blast` dedupe — one blast shoves flying debris
  once, not once per killed brick (tested at brick_debris.rs:3166-3192).
- `brick_debris.rs:515` `pending_blasts` bounded at MAX_BLASTS 64 — excess
  cosmetic blasts drop rather than grow the queue (tested at 2236-2242).
- `brick_debris.rs:538-539` radius clamped to MAX_BRICK_FORCE — the protocol
  validates radius against the same constant (`crates/sim/src/presentation.rs:319-321`),
  so the shared cap is the schema's bound, not a units mix-up.
- `brick_fade.rs:37,168-176` MAX_FADES 512 with snap-when-full — matches v20's
  unrendered-brick-snaps behavior and bounds easing meshes during mass repaints.
- `brick_debris/sections.rs:24-26,870-876` fixed-step work budgets
  (COLLISION_QUERIES_PER_STEP, WITNESSES 72) — keep the per-second collision
  allowance constant across catch-up frames; budgets are not pacing (settled).
- `brick_debris.rs:1543-1568` DebrisModels MAX_LOOKS 64 LRU with frame-parity
  build direction — a shard stream cannot starve section uploads, and eviction
  never drops a look this frame wears (tested at 1660-1700, 1999-2027).
- `avatar.rs:1580-1590` `interned` Box::leak — names are bounded by loaded
  packs' sequence names (callers filter on `assets.rig.sequence(...).is_some()`,
  avatar.rs:2527, 2556), so the leak cannot grow with play.
- `addon_physics.rs:347-350` `set_gib_impact_speed` early-return — re-arms
  jointed colliders only when the host's speed actually changes, despite being
  "set every frame".
- `brick_debris/sections/motion.rs:1-3` current-frame rubble snapshot — no
  paused query retains yesterday's moving obstacles; correctness over caching
  (cost addressed in F4, not the constraint itself).

## 4. Coverage

```
crates/client/build.rs	full
crates/client/src/actor_effects.rs	full
crates/client/src/add_on_choices.rs	full
crates/client/src/add_on_edits.rs	full
crates/client/src/add_on_health.rs	full
crates/client/src/add_ons.rs	full
crates/client/src/addon_physics.rs	full
crates/client/src/admin_ui.rs	full
crates/client/src/audio.rs	full
crates/client/src/avatar.rs	full
crates/client/src/avatar_mesh.rs	full
crates/client/src/beams.rs	full
crates/client/src/bin/brick_load_bench.rs	full
crates/client/src/bin/debris_probe.rs	full
crates/client/src/bin/entity_probe/main.rs	full
crates/client/src/bin/entity_probe/profiler.rs	full
crates/client/src/bin/lamp_probe.rs	full
crates/client/src/bin/lens_debug.rs	full
crates/client/src/bin/lens_pixel.rs	full
crates/client/src/bin/lighting_probe.rs	full
crates/client/src/bin/map_load_probe.rs	full
crates/client/src/bin/perf_probe.rs	full
crates/client/src/bin/pkg_resolve.rs	full
crates/client/src/bin/saves_host_probe.rs	full
crates/client/src/bin/scene_snapshot.rs	full
crates/client/src/bin/soccer_probe.rs	full
crates/client/src/body_flash.rs	full
crates/client/src/body_shell.rs	full
crates/client/src/brick_cover.rs	full
crates/client/src/brick_debris.rs	full
crates/client/src/brick_debris/sections.rs	full
crates/client/src/brick_debris/sections/motion.rs	full
crates/client/src/brick_debris/sections/partition.rs	full
crates/client/src/brick_debris/sections/proxy.rs	full
crates/client/src/brick_debris/sections/release.rs	full
crates/client/src/brick_debris/sections/shots.rs	full
crates/client/src/brick_fade.rs	full
```