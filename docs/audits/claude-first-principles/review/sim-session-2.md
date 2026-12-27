# Review: sim-session-2

Reviewer: Claude (subagent, read-only). Date: 2026-12-27. Branch `audit/claude-first-principles`.
Slice: `docs/audits/claude-first-principles/slices/sim-session-2.txt` (~23,900 shipping lines, 60 files).
All files read in full (coverage below). Findings verified by tracing code paths; call frequency
confirmed against `session.rs`, `packages.rs` and the cited callers.

## 1. Intent

This slice is the Add-On rules layer on top of `Session` (`session/packages/*`: typed hooks,
operations via the `Perform` boundary, settings, saved games, host data) plus the player-facing
sim systems it sits beside: stock tools (hammer/wrench/printer/spray), the weapons adapter, the
vehicles adapter, riding players on players, undo, trust lists, rule regions/workshop, tutorial,
special bricks, quotas and the script world view.

From scratch I would design the same shape: hooks are declared capabilities, delivered from
bounded queues with per-package work charges; operations go through one authorized `Op` path with
`check`/`perform` split; engine owns mechanisms, packages own policy. That is largely what exists.
The weak spots are (a) quota bookkeeping computed by full-world scans instead of maintained
counts, (b) watcher state that survives map changes with stale indices, (c) occupancy tracked in
two places, and (d) a few unbounded queues and per-transition recomputations.

## 2. Findings

### F1. [perf] [high] [confirmed] Quotas are recomputed by full-brick scans per event row, per wrench send, per copied brick
`crates/sim/src/session/quotas.rs:34-68` (`environment_used`, `items_used` iterate every brick);
callers: `crates/sim/src/session/events.rs:1490-1500` reached per applied row output at
`events.rs:1591-1609` (light/emitter/item/spawn-item/projectile rows), `tools.rs:1420` (every
wrench Send), `copy_edits/jobs.rs:445` (every brick of a wrench-copy job).
Scenario: on a 1-million-brick world, one brick event row that gives a light or spawns an item
scans 1,000,000 bricks; a projectile spawner firing every second pays it every second. A wrench
copy of N bricks pays N × O(bricks) (1000 bricks × 1M = 10^9 scans), and the per-brick job budget
(`work::EDIT * 2`) does not charge for these scans, so they land outside the budget.
Root cause: usage is a derived fact recomputed from the whole world instead of a maintained
per-owner count.
Smallest correct fix: keep `owner → (lights, emitters, items)` counters updated wherever a brick
gains/loses one (plant, remove, wrench edit, copy job), making each check O(1); delete the two
scan functions and their loops. This also removes the "quota" special case from the per-tick cost
model entirely.

### F2. [bug] [medium] [confirmed] Volume watch keeps stale indices across a map change
`crates/sim/src/session/packages/volume_hooks.rs:51` (`volume_watch.inside` stores volume
indexes); `crates/sim/src/session/volumes.rs:15-28` (`set_volumes` replaces `map_volumes` and
never clears the watch; grep confirms `volume_watch` is only initialized at install,
`packages.rs:1027`).
Scenario: a package hears `on_volume`; the server changes map to one with a different (or shorter)
volume list. The next tick, remembered index 3 now means a different volume: players get spurious
`enter`/`leave` events for volumes they never touched, and real transitions on the new map are
missed until membership changes again.
Root cause: watcher state keyed by an unstable index outlives the list it indexes.
Smallest correct fix: clear `volume_watch.inside` wherever `set_volumes` installs a new list (and
reset on map load like the other watch state). What it deletes: the stale-event window.

### F3. [bug] [medium] [confirmed] `load_world_save` reads up to 1 GiB synchronously on the tick thread
`crates/sim/src/session/packages/perform/build.rs:479-503`. `MAX_BUILD_BYTES` is 1 GiB
(`crates/world/src/persistence.rs:10`). A rules call does `std::fs::read` + `build::decode`
inside `perform`, blocking the whole simulation for the duration and allocating up to 1 GiB per
call; there is no `check`, no work-budget charge, and nothing stops a script from calling it
repeatedly.
Root cause: file IO and decode placed in the engine's synchronous op path instead of the host's
IO path (the surrounding code already has one: `start_world_save_load` takes a decoded build).
Smallest correct fix: hand the resolved path to the host's existing async world-load task (which
decodes off-thread and reports), or gate the sync path behind the package's work budget with a
much smaller bound. What it deletes: the tick-thread IO and the unbounded allocation.

### F4. [perf] [medium] [confirmed] `refresh_trust` recomputes everyone's trust on every join, leave and public-domain minute
`crates/sim/src/session/trust.rs:540-566` and `trust.rs:493-537`. Called from
`session.rs:1442/1876/2348`, `trust.rs:600` (every disconnect) and every minute when the
public-domain timeout is on (`session.rs:3533`, `tick.is_multiple_of(60 * 120)` at 120 Hz).
Cost: per refresh, `actor_trust` runs per peer over `peers ∪ departed ∪ owners`, calling
`principal_of` (32-byte hex parse, `trust.rs:95-109`) for every owner each time —
O(P × (P + departed + owners)) parses — then rebuilds and clones a per-viewer row map
(`trust.rs:554-561`), O(P²) entries. The `owners` table grows for the server's whole life (every
builder ever), so churn (players joining/leaving) and the per-second refresh get progressively
more expensive on a long-lived server.
Root cause: trust levels are rebuilt from scratch instead of maintained incrementally, and
principals are re-parsed per lookup.
Smallest correct fix: parse principals once (store `Principal` with the owner record or cache by
owner), and on change recompute only the actors whose levels can differ plus the viewers whose
rows changed. What it deletes: the O(P²) rebuild per transition and the repeated hex parsing.

### F5. [design] [medium] [confirmed] Vehicle occupancy has two sources of truth
`crates/sim/src/session/vehicles.rs:73` (`Vehicles.mounted`, the session's index) versus the
bri-vehicles world's seat occupants. The code itself documents the drift it causes:
`vehicles.rs:638-639` ("The Session mount index may still contain a jet-ejected rider"),
`vehicles.rs:1072-1076` (`clear_vehicle_ride`: "a ghost occupant keeps `follow_seats` seating the
rider ... the wreck's late `Dismounted` intent would fling them"). Every occupancy change must
remember to update both, and `eject`/`clear_vehicle_ride`/`switch_seat` exist largely to patch
mismatches. The same pattern exists between `riding.rs` seats and vehicle seats (`seated()`
checks both, `riding.rs:158-160`).
Root cause: the session keeps a derived index as if it were authoritative.
Smallest correct fix: derive `mounted` from the world's seats once per tick (or index by the world
and drop the parallel map), per the product contract's "World state owns the game". What it
deletes: the ghost-occupant repairs and the dual-update discipline. (Larger rewrite; flag now so
the next vehicle change does not add a third patch point.)

### F6. [bug] [low] [likely] `brick_watch.pending` grows without bound
`crates/sim/src/session/packages/brick_hooks.rs:111-113`: `pending.extend(events)` then drains at
most `MAX_EVENTS_PER_TICK` (2048) with no cap on `pending` itself, unlike every other queue in
this slice (game events `MAX_PENDING_EVENTS`, addon events `MAX_PENDING`, copy reports
`MAX_PENDING`). Scenario: with `on_brick` declared, sustained edits generating more than 2048
events per tick (large copy jobs, mass paints) grow the queue of `BrickView` clones forever.
Fix: cap `pending` (drop oldest, note the drop) like the sibling queues.

### F7. [bug] [low] [confirmed] `specials.swapped` never forgets removed bricks
`crates/sim/src/session/special.rs:43` and `:347`: insert-only map of click-swap cooldowns; grep
confirms no removal anywhere. Over a server's life every brick ever click-swapped leaves a
permanent entry. Fix: forget on brick removal, or reclaim in the periodic sweep `rules.rs:822-837`
already runs for rule state.

### F8. [bug] [low] [confirmed] Teleport sound is silently lost on map (re)load
`crates/sim/src/session/teleporters.rs:62-65`: `set_teleporters` rebuilds with
`..Default::default()`, dropping the `sound` a package set with `set_teleport_sound`
(`perform/effects.rs:126-132`). A rules package that sets the teleport sound hears nothing after a
map change. Fix: carry `sound` across `set_teleporters` (it is host policy, not map content).

### F9. [bug] [low] [confirmed] `ray_box` misses axis-parallel rays through the slab plane
`crates/sim/src/session/use_object.rs:150-156`: `direction.recip()` makes a zero component
`inf`; `(min - origin) * inf` is `NaN` when the origin lies exactly on that slab boundary
(`0 * inf`), so `near <= far` fails and a hit is reported as a miss. Use-key on a drop while
looking exactly along an axis, starting exactly on its bounds plane, silently does nothing.
Fix: handle zero direction components without multiplying (test the origin against the slab on
that axis), the standard slab method.

### F10. [question] [low] Fill/vehicle-paint undo skips the trust check the colour-can undo requires
`crates/sim/src/session/undo.rs:417-448` (`undo_fill`: "whoever's it is now") and `:453-479`
(`undo_vehicle_paint`) revert without any trust check, while the single-brick colour undo at
`undo.rs:365` requires `FULL` trust on the brick's owner. A fill only painted bricks the painter
fully trusted at fill time (`paint_fill.rs:91`), but if ownership changed afterwards (a copy
planted elsewhere, an admin move), undo can revert another builder's brick that happens to still
hold the fill's colour/effect. The comment claims v20 fidelity; I could not trace v20 to confirm.
If it is not fidelity, route both through the same `trusted` check as `undo.rs:365`.

### F11. [perf] [low] [confirmed] Per-tick watcher costs while hooks are declared
All gated on a declared hook, so a server without them pays nothing — but with them:
- `object_hooks.rs:116-126`: rebuilds the full object map every tick and clones it
  (`std::mem::replace(&mut seen, now.clone())`); the clone is avoidable with a swap, and
  `objects_now` takes a full vehicle snapshot per tick.
- `volume_hooks.rs:31-49`: players × volumes AABB tests per tick.
- `game_hooks.rs:404-427` (`step_zones`): clones each due `ZoneDef` (Vec of kind strings) and
  `package.clone()` per zone per check, every tick.
- `contacts.rs:51+`: O(P²) body pairs per tick plus a rapier contact scan over all vehicles
  (`package_vehicle_crashes`, `session.rs:3793-3794`).
- `session.rs:3837`: `return_abandoned_vehicles` per tick over every brick-spawned vehicle.
At 64 players these are bounded and fine; at the stated scale the concern is the per-tick
allocations (zone clones, object map clone) rather than the comparisons. Smallest fixes: hoist the
zone list once per catalog revision, swap instead of clone in object_hooks.

### F12. [perf] [low] [likely] Vehicle reconciliation pays a full-brick scan on the first tick and a full snapshot per spawn
`crates/sim/src/session/vehicles.rs:1294-1300`: the first `reconcile_vehicle_bricks` after a load
collects every brick id and does a definition lookup, `reconcile_bot_brick` and a
`spawn_definition` physics lookup per brick — one-time O(1M) on a million-brick map, inside the
first tick after load (the 5-second load budget). `vehicle_room` (`vehicles.rs:1009`) takes a full
vehicle snapshot per spawn attempt during reconciliation. Fix: reconcile only spawn bricks (the
catalog's vehicle-brick set or a dirty-brick filter for bricks with a `vehicle` property), and
count live vehicles once per reconcile instead of per spawn.

### F13. [perf] [low] [confirmed] `set_host_data` re-saves the whole package map on every set
`crates/sim/src/session/packages/host_data.rs:118-120`: `AddOnData::save` takes the package's
entire map (`host_data.rs:16`), so every key set re-saves everything — the in-memory store clones
the whole map (`host_data.rs:37`) and a disk store would rewrite/re-serialize it. A script setting
many keys per tick pays O(keys) per set. Fix: save on a change boundary (tick end) or store per-key.

### F14. [design] [low] Name-matching behaviour keeps appearing in this slice
`tools.rs:386-403` (`paint_edit` strips `v20.projectile.` and suffix-matches can names),
`weapons.rs:738-741` (`brickdeployprojectile` by name), `special.rs:14` (sword projectile id).
This is the settled P1 class ("vanilla behaviour selected by datablock names", door-closers
§11) — not re-reported as new, but these files were touched and added instances; when the
declared-behaviour pilot lands, these should move onto declared properties.

### F15. [perf] [low] [confirmed] `Rule::check` clones the whole mini-game world per `require` operation
`crates/sim/src/session/packages/perform/minigame.rs:70-73`: every `require`-marked mini-game op
clones `session.minigames` (all games, settings, teams) to test it. Scripts using `require` on
score/team ops in a loop pay a full clone per call. Fix: test against the live world with a
rollback, or clone only the touched game.

## 3. Retained exceptions

- `game_hooks.rs:736-738` — `set_brick_definition` skips the edit-trust check for bricks whose
  definition is a native special: mirrors v20's ungated special handling (chest opening, pumpkin
  faces) and packages are server-trusted code; the bypass is narrower than "any brick".
- `game_hooks.rs:755-772` — a package may hide/show bricks of its own definition provider (and
  companions) without edit trust: it is controlling its own mechanism's visibility, documented.
- `item_hooks.rs:57-62` — `owns()` grants every package `v20.`-prefixed content: the settled
  two-id-grammar situation (door-closers P0); not a new finding.
- `undo.rs:196-209` — the undo ring silently evicts a single-brick oldest entry without
  `drop_later`: single entries hold only ids, nothing to return; QueueSO fidelity.
- `vehicles.rs:185` — `DEFAULT_STEERING = (false, false)`: host assumes the reference client's
  shipped prefs until `SteeringPrefsEvent` arrives so prediction agrees; documented tradeoff.
- `vehicles.rs:2771-2786` — run-over credit: driver outranks mover credit, victim excluded; keeps
  a victim's own bump from turning the driver's kill into a suicide; traced, deliberate.
- `brick_hooks.rs:70-76` — first delivery reports every standing brick as `loaded`: the only way
  late-installed rules hear the world; bounded by the watch having just started.
- `special.rs:18` teledoor 4-tick cooldown and `:23` 30-tick swap cooldown: click-rate limits the
  comments justify; kept.
- `paint_fill.rs:76-79` — fill requires FULL trust on the start brick's group and flows around
  untrusted bricks (`:91`): the trust model is per-brick, correct.
- `tutorial.rs` name-based brick lookups (`named_brick`, full scans): Tutorial replaces the world
  with its own small layout and hooks go inert after completion; not worth an index.

## 4. Coverage

One line per file; all read in full with the Read tool (line counts in the slice file exclude
tests where they differ from file length; I read the tests too).

```
crates/sim/src/session/packages/addon_events.rs	full
crates/sim/src/session/packages/bot_objectives.rs	full
crates/sim/src/session/packages/brick_events.rs	full
crates/sim/src/session/packages/brick_fields.rs	full
crates/sim/src/session/packages/brick_hooks.rs	full
crates/sim/src/session/packages/chat_hooks.rs	full
crates/sim/src/session/packages/contacts.rs	full
crates/sim/src/session/packages/copy_hooks.rs	full
crates/sim/src/session/packages/game_hooks.rs	full
crates/sim/src/session/packages/host_data.rs	full
crates/sim/src/session/packages/item_hooks.rs	full
crates/sim/src/session/packages/object_hooks.rs	full
crates/sim/src/session/packages/panels.rs	full
crates/sim/src/session/packages/perform/bots.rs	full
crates/sim/src/session/packages/perform/brick_events.rs	full
crates/sim/src/session/packages/perform/build.rs	full
crates/sim/src/session/packages/perform/chat.rs	full
crates/sim/src/session/packages/perform/damage.rs	full
crates/sim/src/session/packages/perform/effects.rs	full
crates/sim/src/session/packages/perform/entity.rs	full
crates/sim/src/session/packages/perform/environment.rs	full
crates/sim/src/session/packages/perform/lighting.rs	full
crates/sim/src/session/packages/perform/log.rs	full
crates/sim/src/session/packages/perform/minigame.rs	full
crates/sim/src/session/packages/perform/mod.rs	full
crates/sim/src/session/packages/perform/movers.rs	full
crates/sim/src/session/packages/perform/physics.rs	full
crates/sim/src/session/packages/perform/player.rs	full
crates/sim/src/session/packages/perform/storage.rs	full
crates/sim/src/session/packages/perform/world_edit.rs	full
crates/sim/src/session/packages/reports.rs	full
crates/sim/src/session/packages/saved_games.rs	full
crates/sim/src/session/packages/settings.rs	full
crates/sim/src/session/packages/state_defaults.rs	full
crates/sim/src/session/packages/vehicle_hooks.rs	full
crates/sim/src/session/packages/voice.rs	full
crates/sim/src/session/packages/volume_hooks.rs	full
crates/sim/src/session/paint_fill.rs	full
crates/sim/src/session/quick_use.rs	full
crates/sim/src/session/quotas.rs	full
crates/sim/src/session/riding.rs	full
crates/sim/src/session/round_results.rs	full
crates/sim/src/session/rules.rs	full
crates/sim/src/session/script_world.rs	full
crates/sim/src/session/special.rs	full
crates/sim/src/session/spray.rs	full
crates/sim/src/session/teleporters.rs	full
crates/sim/src/session/tools.rs	full
crates/sim/src/session/trust.rs	full
crates/sim/src/session/tuning.rs	full
crates/sim/src/session/tutorial.rs	full
crates/sim/src/session/undo.rs	full
crates/sim/src/session/undo/jobs.rs	full
crates/sim/src/session/use_object.rs	full
crates/sim/src/session/vehicles.rs	full
crates/sim/src/session/voice.rs	full
crates/sim/src/session/volumes.rs	full
crates/sim/src/session/weapon_settings.rs	full
crates/sim/src/session/weapons.rs	full
crates/sim/src/session/world_shapes.rs	full
```

Cross-reads used to verify claims (not part of the slice): `session.rs` (step order, refresh_trust
call sites, public_domain), `packages.rs` (step_packages delivery order), `events.rs` (quota_full
call sites), `copy_edits/jobs.rs` (per-brick quota_wrench), `crates/world/src/persistence.rs` and
`crates/world/src/build.rs` (MAX_BUILD_BYTES), `tools.rs:1420` (wrench Send), `trust.rs` call
sites, `vehicles.rs` spawn/reconcile paths.
