# Review: motor-physics-world

## Intent

This slice is the game's physical foundation: the v20-faithful player motor
(`bri-motor`: a fixed-tick kinematic box moved through a per-tick polygon "soup"
ported from TGE's `updatePos`/`findContact`, plus tether ropes, ladders, crouch,
momentum, hit bones, archetypes and Add-On WebAssembly movement controllers),
the Rapier adapter (`bri-physics`: collision-group masks, content colliders,
streamed terrain tiles, portal contact splitting, a full-pipeline collision
refresh), the portable authoritative world (`bri-world`: bricks, trust levels,
storage budget, packed save/wire encoding, build load planning), the `.bls`
importer (`bri-bls`), and the support crates (`bri-console`, `bri-crash`,
`bri-files`, `bri-progress`). From scratch I would keep the shape: one motor
mechanism shared by players and mounts, data-driven archetypes, a packed column
encoding for a million bricks, atomic crash-safe writes, and a controller seam
that is pure and fuel-bounded so host and client agree. The design broadly
earns its existence; the findings below are cost churn and small state/permission
edges, not a wrong architecture.

## Findings

### 1. [perf] [medium] [likely] — every player rebuilds the collision soup from scratch every 32 ms tick
`crates/motor/src/player.rs:2705` (`Soup::gather`), `crates/motor/src/torque.rs:201-256`.
Each tick, per player (and bot), `torque_tick_among` gathers every collider in
the region: a fresh `Vec` of `Vec<Vec3>` points (one allocation per polygon,
`torque.rs:512-539`), a fresh `Vec<Poly>`, an AABB query, a sort of all found
colliders (`torque.rs:229`), and for merged chunk colliders `object_parts`
(`torque.rs:83-113`: BVH intersect plus a per-part tag walk) per compound. On
top of that the tick also runs `players_inside` (`player.rs:3247`, a query plus
an `compute_aabb` per candidate) and the end-of-tick touch scan
(`player.rs:3158-3188`, an `intersect_aabb_conservative` plus a `contact()`
query per collider). Frequency: 30 ticks/s per body; scale: players + bots,
and cost grows with colliders near each body — exactly the million-brick,
many-bots target where "performance is the headline". Nothing is reused between
ticks even though the region only moves a fraction of a unit per tick.
Smallest correct fix: keep the `Soup` (its `points`/`polys` vectors) on the
`Player` and reuse it across ticks (clear and refill instead of allocating),
and skip the re-sort when the gathered collider set is unchanged. What it
deletes: nothing — it is churn, not a duplicate mechanism. (Marked `likely`
because the win needs a profile; the allocations and the per-tick query count
are confirmed in code.)

### 2. [perf] [low] [question] — controller bodies gather the soup twice per tick
`crates/motor/src/player.rs:2597-2603` and `crates/motor/src/player.rs:2705`.
When an archetype has a movement controller, the tick gathers one soup for the
controller's `Probe` around the body box expanded by `MAX_SWEEP * scale + 0.2`
(8.2 units at scale 1), and moments later gathers a second, smaller soup for
the motor itself (reach `(‖v‖+30)·dt+0.2 ≈ 1.2` plus step). The probe's region
is a strict superset of the motor's on every axis, so one gather could serve
both; the second gather repeats the AABB query, sort and polygon build for the
same colliders. Frequency: 30 ticks/s per controller-driven body (Mario-style
games with many bots). The catch that keeps this a question: the motor's
per-poly AABB overlap tests (`torque.rs:691`) and contact-slab clipping would
run over a several-times-larger polygon list, so merging trades gather cost
against sweep cost — measure before rewriting. Smallest correct fix if it wins:
gather once at the probe's region and hand the same soup to `update_pos` and
`body_contact`.

### 3. [bug] [medium] [question] — the wrench trust gate watches four fields but applies nine
`crates/world/src/authority.rs:288-302` (`edit_level`), applied at
`crates/world/src/authority.rs:314-339`.
`Edit::Properties` needs only `trust::BUILD` when `raycast`, `colliding`,
`rule_region` and `visible` are unchanged — yet the same edit unconditionally
applies `name`, `light`, `emitter`, `item_spawn`, `sound` and `vehicle`
(`authority.rs:316-335`). An actor with BUILD trust on someone else's bricks
(LAN is `Trust::Everyone`, so everyone; or an owner who granted BUILD) can
change another player's light, emitter, item spawner, music and vehicle-spawn
contents without ever touching the four gated fields. The doc comment at
`authority.rs:286-287` lists what needs FULL trust (rendering, collision,
raycasting, events, paint) and says nothing about light/emitter/item/sound/
vehicle — either those should be gated (they change what other players see,
hear and can ride, which the platform decision "anything that could change what
a player can do is synced" leans toward protecting) or the gate's field list is
accidentally narrow. I could not settle the v20 mapping from this slice, so it
stands as a question. Smallest correct fix: gate on any changed field outside
the BUILD-allowed set (compare old vs new for all nine), not on four.

### 4. [bug] [low] [confirmed] — a seated rider keeps its pre-mount collider shape
`crates/motor/src/player.rs:2039-2056` (`Player::place`).
`place` forces `state.crouched = false` every tick for vehicle riders (called
per tick from `crates/sim/src/session/vehicles.rs:2915` and
`crates/sim/src/session/riding.rs:372`), but unlike `restore`
(`player.rs:1816-1828`) and `teleport` it never resizes the collider. A player
who crouches and then mounts keeps a crouch-height collider while the state and
`world_bounds` (`player.rs:1787-1794`, the authoritative contact box weapons
use) report standing height — the pose is set for the standing height, so the
crouch-shaped collider sits inside a box that queries believe is taller. The
stale shape persists for the whole ride. Smallest correct fix: in `place`, when
`crouched` changed, set the collider shape from `tuning.shape(false)` as
`restore` does (or carry the crouch flag through mounting). What it deletes:
the pose/shape disagreement window.

### 5. [perf] [low] [confirmed] — `is_terrain_collider` scans every active tile per call
`crates/physics/src/terrain.rs:140-142`.
`active.values().any(|h| *h == handle)` is O(active tiles) (up to 4096). It is
on per-hit paths: the ray predicate for map contact resolution
(`crates/sim/src/simulation.rs:819-825`, called per shot contact) and plant
validation (`crates/sim/src/simulation.rs:2774-2776`, per collider a placement
query meets). A `BTreeMap` key lookup or a `HashSet` of active handles makes it
O(log n)/O(1) with no behavior change. (The terrain tiles share the map's
`user_data` tag with interiors, so the tag cannot identify them — the handle
scan is the only current way, which is why this is a fix and not a redesign.)

### 6. [perf] [low] [confirmed] — terrain streaming redoes all focus work every tick
`crates/physics/src/terrain.rs:245-291` (`update`), `crates/physics/src/terrain.rs:308-345` (`body_foci`).
`TerrainStream::update` runs on every server tick (`crates/sim/src/map.rs:887-892`,
"step refreshes it automatically"): `body_foci` scans every non-fixed body
(players, bots, items, vehicles — and two foci per kinematic body), `update`
builds two fresh `BTreeSet`s per call and iterates every active tile key to find
stale ones, even when the loaded set is unchanged. With `BODY_MARGIN = 160`
(`map.rs:851`) each focus spans several tiles, so cost is O(bodies × tiles) per
tick with allocations. For stationary bodies (sleeping, parked) the work is pure
waste. Smallest correct fix: early-out when no focus center/radius changed since
the last update and no collider was added or removed; keep the hysteresis logic
as is.

### 7. [bug] [low] [confirmed] — `sweep_stale` deletes other processes' staging files
`crates/files/src/lib.rs:64-89`.
The doc says it removes staging files "named for it (`.<name>.<pid>.<n>.tmp`)",
but the match is `file.starts_with(&format!(".{name}."))` — any PID. A second
process writing the same target whose staging file is older than `min_age`
(a stalled or very slow write) gets its temp file deleted; its `rename`/`hard_link`
then fails and the save errors out. Old contents survive (the write is atomic),
so this is recoverable, but the age-only guard contradicts the documented PID
guard. Smallest correct fix: include the current PID in the prefix (stale files
of dead PIDs are then removed by a separate pass), or correct the doc and rely
on age alone deliberately.

### 8. [perf] [low] [question] — `detect_collisions` is a full pipeline step over every body per call
`crates/physics/src/lib.rs:37-72`.
Each call collects every kinematic target and every dynamic body's full state
(two `Vec` allocations over all bodies), runs Rapier's whole pipeline at
`REFRESH_DT`, then restores positions and velocities. It is called from
`Player::spawn`/`despawn` (`crates/motor/src/player.rs:1519, 2110`) and from
~20 brick-change sites in `bri-sim`. The sim batches bulk changes under
`holding` (`crates/sim/src/simulation.rs:1234-1242`) and the client's own
comment admits the refresh "on a large build costs more than the rest of the
call put together" (`crates/sim/src/prediction.rs:991-992`). At the million-brick
target each refresh is a whole-world pass, so the open question is whether any
load path (build load, duplicator paste, damage waves) can trigger more than one
refresh per tick; if so, batch them. The function's own design (full step, not
the collision-only pass) is deliberate and documented (`lib.rs:23-36`) — I keep
it; only the call frequency needs the check.

## Retained exceptions

- **`torque.rs` constants and the 5-retry give-up** (`torque.rs:26-29, 1393-1396`):
  resetting to the tick's start position with zero velocity after `MOVE_RETRIES`
  blocking hits looks harsh, but it is cited v20 `sMoveRetryCount` behaviour and
  the whole file is an address-referenced port; challenged, kept.
- **Per-tick soup sort by tag** (`torque.rs:227-229`): host and client must
  resolve near-ties identically; traversal-order determinism earns the sort.
- **`Player::restore` clears `contacts`** (`player.rs:1835`): the host only
  restores on teleport/attach/map load, where re-emitting every contact as a new
  `touched` (onEnter) is the correct semantics for a body that jumped to a new
  place; client-side restores do not fire events.
- **Wasm controller instantiated fresh every step** (`crates/controller/src/lib.rs:6-9, 240-266`):
  purity enforced by construction rather than trust; the per-tick instantiation
  is the price of deterministic prediction.
- **`Archetypes::resolve` falls back to the standard player** (`archetype.rs:807-809`):
  tables are validated on receipt (`archetype.rs:922-952`), so the fallback only
  papers over a desync that validation should have caught.
- **`detect_collisions` runs the full pipeline, not the collision-only pass**
  (`physics/src/lib.rs:23-36`): island bookkeeping breaks otherwise, with a
  documented panic; kept.
- **`content_probe`'s 136-body pin** (`crates/physics/src/bin/content_probe.rs:97-100`):
  a stock-library completeness check with an explicit catalog escape hatch for
  Add-Ons; not a brittle test nobody wants.
- **Crouch re-press does not restart the sequence** (`crouch.rs:14-17`): a
  documented, intentional deviation from v20's legacy snap to avoid a hip/eye pop.
- **`names.rs` confusable skeleton** (`names.rs:86-122`): anti-impersonation for
  lookalike names; the aggressive mappings (Cyrillic/Greek → Latin) are the point.
- **Tether snap/pull/reel constants** (`player.rs:371-383`): each bound is tied
  to a named v20/UE behaviour (grapple hook 800-unit rope, gentle reeled landing);
  challenged, kept.
- **`update_bricks` rebuilds the whole persistent map** (`model.rs:24-32`):
  structural sharing has no `values_mut`; documented, and only used at capture/
  import time, never per tick.
- **Corpse/pass-group two-call API** (`player.rs:1965-1993`): the session pairs
  `set_corpse`/`set_solid` correctly on death and respawn
  (`sim/src/session.rs:2379-2408`); the motor owns the mechanism, the session
  owns the transition policy, per platform principles.

## Coverage

```
crates/bls/src/bls.rs	full
crates/bls/src/effect_bindings.rs	full
crates/bls/src/events.rs	full
crates/bls/src/lib.rs	full
crates/console/src/clamp.rs	full
crates/console/src/fallback.rs	full
crates/console/src/lib.rs	full
crates/console/src/log.rs	full
crates/console/src/names.rs	full
crates/console/src/registry.rs	full
crates/controller/src/lib.rs	full
crates/crash/src/dialog.rs	full
crates/crash/src/lib.rs	full
crates/crash/src/windows.rs	full
crates/files/src/lib.rs	full
crates/motor/src/archetype.rs	full
crates/motor/src/bones.rs	full
crates/motor/src/climb.rs	full
crates/motor/src/controller.rs	full
crates/motor/src/crouch.rs	full
crates/motor/src/lib.rs	full
crates/motor/src/momentum.rs	full
crates/motor/src/player.rs	full
crates/motor/src/player_types.rs	full
crates/motor/src/torque.rs	full
crates/physics/src/bin/content_probe.rs	full
crates/physics/src/bin/map_collision_probe.rs	full
crates/physics/src/blocks.rs	full
crates/physics/src/content.rs	full
crates/physics/src/lib.rs	full
crates/physics/src/portal.rs	full
crates/physics/src/terrain.rs	full
crates/progress/src/lib.rs	full
crates/world/src/authority.rs	full
crates/world/src/build.rs	full
crates/world/src/lib.rs	full
crates/world/src/model.rs	full
crates/world/src/packed.rs	full
crates/world/src/persistence.rs	full
crates/world/src/regions.rs	full
```

All 40 listed files were read end to end with the Read tool (several in
multiple chunks); cross-crate claims were verified by reading `bri-sim`
callers (`session.rs`, `prediction.rs`, `simulation.rs`, `map.rs`,
`vehicles.rs`, `tools.rs`) and `bri-content` (`water.rs`, `passage.rs` usage).
No files in the slice were skipped; no build, test or game run was performed.
