# sim-core: first-principles review

## Intent

`crates/sim` is the server-authoritative simulation core: brick world authority
(bri_world adapter), rapier physics with chunk-shared brick colliders and a
"parking" scheme for removals, the player motor, weapons/vehicle/bot bridges,
session admission and commands, the client prediction/collision mirror, replay
tape, navigation, gaits, water and static items. From scratch I would keep the
same shape: one authority owns world state, physics derives colliders from it,
the session owns players and commands, and the client mirror predicts without
deciding anything. The design largely earns its existence; the findings below
are recurring costs, one rate-limit asymmetry and one fragile workaround, not a
wrong architecture.

## Findings

### 1. [perf][medium][confirmed] — every player brick edit runs a full physics pass

`crates/sim/src/simulation.rs:1955-1956` (`edit`). `edit` discards
`sync_flags`' result (`let _ =`) and calls `detect_collisions()` unconditionally;
`detect_collisions` (1234-1242) flushes chunks and runs
`bri_physics::detect_collisions`, which is a full rapier pipeline step with
kinematic/dynamic pose save-restore (crates/physics/src/lib.rs:37-72). The
trusted path `mutate` (2043-2045) already gates correctly:
`if self.sync_flags(id) { self.detect_collisions(); }`. `Edit` (crates/world/src/authority.rs:66-74)
carries no position/size/definition change, and `solid` (simulation.rs:324) is
`colliding && !water`, so collision state can only change through the
solid↔sensor flip `sync_flags` reports. Cost: every wrench paint/name/event
edit, every undo re-apply (session/undo.rs:370), every SetEvents
(session/blueprints/extras.rs:83) and every wrench send
(session/tools.rs:713,1075,1567) pays a whole-physics step plus an O(bodies)
walk, while builders edit continuously. Smallest correct fix: gate on
`sync_flags` exactly as `mutate` does. Deletes: the unconditional physics pass
on non-collision edits.

### 2. [perf][medium][confirmed] — `validate_edit` rescans every brick per item-setting edit

`crates/sim/src/item_spawners.rs:120-128`. When an edit sets a resolved
`item_spawn` and the server has item bounds, `validate_edit` counts every brick
in `world.bricks` with a resolved item — O(all bricks) per call. Callers: per
wrench edit (session/tools.rs:712,1545), per brick of a copy job
(session/copy_edits/jobs.rs:459-462) and per blueprint extras edit
(session/blueprints/extras.rs:108). A duplicator filling items across an N-brick
copy in a W-brick world is O(N×W): a 1,000-brick copy in a 100k-brick world is
10^8 BTreeMap visits — minutes of stall on the tick. Even a single wrench item
edit costs one full-world scan (milliseconds at 100k bricks). Root cause: the
capacity count is derived by scanning instead of being maintained. Smallest
correct fix: keep an incremental count of bricks with resolved `item_spawn`
(wherever plant/edit/remove/load mutate it) and compare against it; the scan
then disappears. Deletes: the O(world) scan in `validate_edit`.

### 3. [perf][medium][confirmed] — every changed-brick batch rebuilds and invalidates all water

`crates/sim/src/prediction.rs:353-359` (`CollisionMirror::sync_changes`). On any
non-empty batch the mirror clones every water volume (map waters plus all brick
waters) into `self.waters` and bumps `water_generation`
(200-203, a global counter) unconditionally — even when no changed or removed
brick was a water brick. The client caches tinted waters on that generation
(crates/client/src/app/frame.rs:1245-1262, whose own comment notes the old code
cloned "textures' names and all several times every frame"), so every building
batch invalidates the cache and the next frame rebuilds the full list. During
ordinary building (batches essentially every tick, crates/client/src/motion.rs:516)
this is a per-tick clone of all waters plus a per-frame rebuild — exactly the
cost the cache exists to avoid. Smallest correct fix: track whether
`brick_waters` membership actually changed during the batch (the insert/remove
sites at 324-344); rebuild `self.waters` and bump the generation only then.
Deletes: the per-batch full-water clone and the spurious cache invalidation.

### 4. [perf][medium][confirmed] — `RoleClips::resolve` per body per tick in footfall noise

`crates/sim/src/gait.rs:404` calls `RoleClips::resolve` on every `advance`.
`resolve` (crates/content/src/body.rs:877-924) walks all 31 `Role::ALL` entries
(body.rs:187), each doing a linear case-insensitive search of `animations`, a
`to_ascii_lowercase()` allocation, then builds a BTreeMap and, per missing role,
a BFS with `queue.remove(0)` (O(n) shifts) and `seen.contains` — dozens of
allocations per call. It runs every tick via `Session::step` →
`footfall_noise` (session.rs:3841 → session/bots/hearing.rs:12,40) for every
alive, non-sitting peer while any bot brain exists (hearing.rs:13) and the
archetype declares step sounds (hearing.rs:36): with 64 players that is up to
64 resolves × ~50 allocations × 120 ticks/s. The result depends only on
`(look.animations, the body's clip set)`, which change rarely. Smallest correct
fix: resolve once per distinct (archetype, model) pair per tick — group peers in
`footfall_noise` and pass `&RoleClips` into `advance` (or cache per owner,
invalidated on archetype/model change). Deletes: the per-tick per-body resolve
allocations.

### 5. [perf][medium][confirmed] — `vehicle_frame` scans every collider per call

`crates/sim/src/weapon_query.rs:551-560` finds a vehicle's collider by
linearly scanning `physics.colliders` for the `user_data` tag. Callers in the
weapons runtime: every projectile stuck to a vehicle re-queries its frame each
tick (crates/weapons/src/runtime.rs:4750-4751 → 4691), every homing missile
aims at its vehicle target each tick (4729), and sticky projectiles resolve the
frame on hit (4950). With chunk and map colliders numbering in the thousands,
each stuck/homing vehicle-targeting projectile pays O(colliders) per tick — a
salvo of rockets on a vehicle multiplies it. Root cause: no handle index for
vehicle tags. Smallest correct fix: maintain a `vehicle id → ColliderHandle`
map in the query implementation (vehicles register/unregister through the
session's vehicle system) and look up in O(log n). Deletes: the per-call full
collider scan.

### 6. [bug][low][confirmed] — admin commands suppress the build/save/ghost budget roll

`crates/sim/src/session.rs:2722-2726` (Admin branch) rolls the 120-tick window
by resetting `window_tick`, `actions` and `chats`, but not `plants`, `saves` and
`ghost_reports`; the ordinary branch (2741-2748) resets all six. An administrator
who sends any admin command refreshes `window_tick` without clearing the other
counters, so a following `Plant`, `SaveBuild` or `GhostBrick` within the next 120
ticks sees a "fresh" window carrying stale counts — the plant limit, the single
non-admin save slot and the 30-report ghost budget refuse early ("Build save
rate exceeded", plant `Limit`, "Ghost brick report rate exceeded") for up to two
minutes after one admin action. Direction is only false refusals, never excess.
Smallest correct fix: one window-roll helper that resets the same fields in both
branches. Deletes: the asymmetry between the two reset sites.

### 7. [perf][low][confirmed] — `wake_resting` scans all bodies per removed brick

`crates/sim/src/parking.rs:63,69-86` scans every physics body (and allocates a
`Vec`) per parked collider; `Simulation::detach` calls it per chunked brick
removed (simulation.rs:724-728), and `remove_many` (1970-2002) detaches/parks
one brick at a time, so chain-killing or copy-deleting N bricks is
O(N × bodies) plus N allocations. The client mirror does the same per removed
chunked brick (prediction.rs:304-323). N reaches thousands on big removals and
bodies reaches hundreds (players, projectiles, debris, vehicles): a one-off few
milliseconds, not per-tick, but it is pure repetition — the same bodies are
rescanned per brick while one pass over all removed AABBs answers identically.
Smallest correct fix: collect the removed AABBs for a removal batch and wake in
a single body pass. Deletes: the repeated per-brick scans.

### 8. [perf][low][confirmed] — handle→index lookups are linear scans in two hot paths

`crates/sim/src/map.rs:152` (`WheelSurfaces::kind`) finds a map collider's index
with `map_handles.iter().position` per wheel-ray hit — called per wheel contact
per vehicle per tick (crates/vehicles/src/world/tires.rs:289).
`crates/sim/src/simulation.rs:770-772` (`map_collider_index`) does the same per
predicate candidate and per result of a shot contact (808-835, reached from
weapon_query.rs:334 `map_surface_at` and session/breakables.rs:72). Map
bundles carry hundreds to thousands of colliders, so each wheel hit and each
map shot contact pays O(map colliders). Smallest correct fix: one
`FxHashMap<ColliderHandle, usize>` built when `map_handles` is installed (rare),
shared by both sites. Deletes: two linear scans.

### 9. [design][low][confirmed] — the empty loop at simulation.rs:1241 is load-bearing but reads as dead

`for _ in self.physics.bodies.iter_mut() {}` has no visible effect, and the
comment above (1229-1233) is the only thing preserving it. It is not dead: in
rapier 0.36 `RigidBodySet::iter_mut` clears `modified_bodies` and re-pushes
every body through the mapped iterator (rapier3d-0.36.0
src/dynamics/rigid_body_set.rs:408-413); the field is `pub(crate)` (line 76), so
no direct API exists. The loop therefore marks every body modified after
`bri_physics::detect_collisions`, which commit `da5668e1a` ("keep new bodies in
islands") added to stop a Rapier consistency panic ("touching pair not linked in
the persistent islands", crates/physics/src/lib.rs:23-36). The risk is purely
maintainability: the loop is shaped exactly like deletable no-op code, and
removing it silently reintroduces a crash-class bug. No public-API fix exists;
the smallest correct change is to keep the loop inside a named helper (e.g.
`mark_all_bodies_modified`) whose comment states the side effect, so a future
cleanup hits the name rather than the empty body. Deletes: nothing — it removes
the accidental-deletion risk.

## Retained exceptions

- `parking.rs:16-24` (`BATCH=16`, `CROWDED=8`, `MOST=65536`, `DEPTH=-100000`,
  `SPACING=64`): measured 25 ms broad-phase refit per removal at a million
  colliders; parking moves colliders instead, and the batch thresholds pay the
  refit once past the share where the tree refits anyway.
- `simulation.rs:3018,3026` `FLOOR_DIP=0.1`: v20 plant rule tolerance — loaded
  layouts sit a few thousandths into the floor, so the floor probe must allow a
  dip (documented at 3130-3135).
- `simulation.rs:2871-2877` bucket-span cap with `SUPPORT_QUERY_LIMIT`: a dense
  build packs hundreds of bricks into one bucket; charging bucket traversal
  refused ordinary plants in a 20k-brick city as a brick limit.
- `simulation.rs:2171-2176` `stranded_by` lowest-first heap: a hit near the top
  of a big build reaches ground in the build's height instead of flooding
  everything between (Destructo Wand/hammer swing cost).
- `simulation.rs:2620-2640` slab test before the duplicate guard plus an FxHashSet:
  keeps long sight lines through large builds cheap and avoids SipHash per
  candidate.
- `simulation.rs:3070-3090` `buried_bounded` with `ABOVE=1000`: documented
  approximation of v20's terrain-buried test, whose exact engine test is not
  available.
- `session.rs:270-297` `InputDrain`: adaptive input buffer (Overwatch-style,
  tested at 3966-4001); a standing backlog otherwise adds a tick of latency per
  queued input forever.
- `session.rs:1080` `LOAD_ENTRY_FALLBACK_TICKS`: a client that never reports its
  load still enters after 60 s, so a stuck loader cannot sit out the game.
- `item_spawners.rs:278-294` 128-cell bucket cap with the `large` fallback:
  oversized untrusted bounds go to a bounded set instead of expanding into
  millions of buckets.
- `session.rs:3888-3895` `etard_word` word-bounded list: v20 `$Pref::Server::ETardList`
  fidelity; matching only as whole words is tested ("you are there" passes).
- `simulation.rs:1478-1517` `plant_each` baseplate retry loop: v20 duplicator
  plant order; it terminates because each failed retry removes one brick from
  the floating pool (traced).

## Coverage

crates/sim/src/archetype.rs	full
crates/sim/src/bin/bri-addon-run.rs	full
crates/sim/src/bin/building_probe.rs	full
crates/sim/src/bin/player_probe.rs	full
crates/sim/src/blueprint.rs	full
crates/sim/src/chunks.rs	full
crates/sim/src/cpu_time.rs	full
crates/sim/src/crouch.rs	full
crates/sim/src/definitions.rs	full
crates/sim/src/drop_later.rs	full
crates/sim/src/gait.rs	full
crates/sim/src/ghost.rs	full
crates/sim/src/grid.rs	full
crates/sim/src/id_map.rs	full
crates/sim/src/item_spawners.rs	full
crates/sim/src/lib.rs	full
crates/sim/src/links.rs	full
crates/sim/src/map.rs	full
crates/sim/src/map_catalog.rs	full
crates/sim/src/mirror.rs	full
crates/sim/src/nav.rs	full
crates/sim/src/parking.rs	full
crates/sim/src/player.rs	full
crates/sim/src/player_types.rs	full
crates/sim/src/prediction.rs	full
crates/sim/src/presentation.rs	full
crates/sim/src/replay.rs	full
crates/sim/src/rewind.rs	full
crates/sim/src/route.rs	full
crates/sim/src/session.rs	full
crates/sim/src/simulation.rs	full
crates/sim/src/simulation/damage.rs	full
crates/sim/src/simulation/scan.rs	full
crates/sim/src/simulation/sections.rs	full
crates/sim/src/simulation/support_probe.rs	full
crates/sim/src/spawn.rs	full
crates/sim/src/testing.rs	full
crates/sim/src/tool_catalog.rs	full
crates/sim/src/tuning.rs	full
crates/sim/src/tutorial.rs	full
crates/sim/src/water.rs	full
crates/sim/src/weapon_query.rs	full

Note: slice line counts are stale (e.g. session.rs is 4006 lines, not 3897;
gait.rs 799, nav.rs 4964, map.rs 1281, blueprint.rs 1173, prediction.rs 1588 as
listed). Coverage above reflects files read to end-of-file, not slice counts.