# sim-session-1 — first-principles review

Slice: `docs/audits/claude-first-principles/slices/sim-session-1.txt` (40 files,
~27,500 shipping lines). Branch `audit/claude-first-principles`, PR #531.

## 1. Intent

`crates/sim/src/session/` is the authoritative server session: connections and
trust, players and bodies, combat and vitals, weapons and items, minigames and
their rules, destruction and debris, blueprints and saved copies, map movers,
bots, the Add-On package host, and map change. It is one `Session` struct with
subsystem modules that all mutate it in a single tick (`Session::step`,
session.rs:3527+). From scratch: the same single-writer design is right for a
server-authoritative game at this scale — the subsystem split is coherent and
most gates (shares, budgets, cooldowns, ownership) are in the correct places.
The problems below are mostly state that fails to cross transitions, one
asymmetric permission gate, and recurring cost that scales with world/player
count instead of being cached.

## 2. Findings

### 1. `[bug]` `[medium]` `[confirmed]` — map change silently lifts every voice mute
`crates/sim/src/session/map_change.rs:42-207` (`Session::adopt`).

Scenario: an admin mutes a player (`voice.rs:33-38` inserts into
`Session::voice_muted` / `voice_muted_principals`, session.rs:1240-1241), then
changes the map. `adopt()` carries admin, trust, chat, peers, arrivals and
owner records into the new session, but neither `voice_muted` nor
`voice_muted_principals` is copied — and `Peer::fresh` + the carried-field list
(map_change.rs:144-167) does not carry per-peer mute either (bots are
disconnected, so only the Session-level sets matter). After the change,
`AdminSnapshot::with_voice` (admin.rs:352-353) reports an empty mute set, so
the admin's panel shows nobody muted while the mute was meant to stand — and
the muted player can speak again on the new map. Root cause: `adopt()` is a
hand-maintained carry-over list; a Session field added after it was written is
dropped with no compile-time or test signal. Smallest fix: copy both sets in
`adopt()` (`self.voice_muted = std::mem::take(&mut old.voice_muted);` likewise
for principals). Deletes nothing. Worth a guard test that a muted principal
stays muted across `adopt`, since this class of omission will recur.

### 2. `[bug]` `[medium]` `[question]` — vehicle physics ops act on any vehicle id, no ownership check
`crates/sim/src/session/movables/perform.rs:452-469`.

`SetVehiclePower`, `SetAngularVelocity` and `SetVehicleStereo` implement
`perform` with no `check` and no ownership/admin verification: any vehicle id a
script names is acted on. The script API
(`crates/package-runtime/src/script/physics.rs:344-391`) passes whatever id the
Add-On gives, so any Add-On holding the vehicle-ops capability can freeze, flip
or mute another player's vehicle. This is asymmetric with `RemoveVehicle`,
which routes through `check_remove_vehicle` (perform.rs:351-385: spawned-by-
package, or own kind, or caller's/admin's), and with Push/Tumble/Hold's
`may_move` checks. Marked `question` because v20's vehicle module was famously
unauthenticated within `setSpeed`-style calls, so this may be deliberate
fidelity; but the asymmetry inside this one file reads like oversight. Smallest
fix: give the three ops a `check` mirroring `check_remove_vehicle`'s rules
(owner / administrator / track-brick kind), or document the deliberate
freedom. Deletes nothing.

### 3. `[perf]` `[medium]` `[likely]` — every blast and every brick-damage event deep-clones the whole minigames world
`crates/sim/src/session/destruction.rs:413-462` (`damage_scope`).

`rules: self.minigames.clone()` (line 444) copies `MinigamesWorld`'s `Catalog`,
every `MiniGame` and every `PlayerState` — plain `BTreeMap`s, no interior
Arc (`crates/minigames/src/lib.rs:12-24`) — and lines 426-439 build an
`aliases` map over **all** owner ids plus all peers. Callers: `queue_blast`
(destruction.rs:470), `queue_knockouts` (522), the events damage path
(events.rs:1133), and bot melee hits (`bots/breach.rs:151,249`). Cost scales
with games × players × owners **per explosion**, per knockouts batch, per
breakable hit (`movables.rs` punch-through smashes one per smash). On a
full server with several running games this is the hottest allocation in the
destruction path. Smallest fix: build one `Scope` per tick (or memoize per
(source, tick)) and share it via the existing `Arc<Scope>`, or give
`MinigamesWorld`'s catalog/games interior sharing so the clone is cheap.
Deletes the per-blast clone and alias rebuild.

### 4. `[bug]` `[low]` `[likely]` — copy load trusts the store's validation before indexing by brick kind
`crates/sim/src/session/copy_store.rs:706`.

`known[b.kind as usize]` indexes without a bounds check. Safety rests entirely
on the `CopyStore` implementation having validated the `SavedCopy`: the client
disk store does (`crates/client/src/copies.rs:125` calls `saved.validate()?`),
but the sim's own `start_load`/`LoadWork::new` never calls `SavedCopy::validate`
itself, so a corrupt or hostile store implementation (a damaged save on disk is
exactly this threat model) panics the host mid-load instead of reporting
"invalid". Smallest fix: validate `found` once in `LoadWork::new` and surface
the same `outcome.error` path (copy_store.rs:665-670) that already exists for
bad loads. Deletes the implicit cross-crate trust assumption.

### 5. `[perf]` `[low]` `[likely]` — camera path legs are recomputed every tick
`crates/sim/src/session/camera_path.rs:80-91` (`legs`).

Each call resamples every leg's spline at 16 points to recompute its length.
`legs()` is reached per tick per path camera through `knots_reached`
(camera_path.rs:300-319) and `control_view` → `sample` (234). Knots are
immutable after a path starts, so every sample is identical work. Smallest
fix: compute `legs` once when the path starts and store it. Deletes the
per-tick resampling.

### 6. `[perf]` `[low]` `[likely]` — `vitals()` clones each path camera; `owner_of` is a linear peer scan
`crates/sim/src/session/combat.rs:1291-1379`, `1260-1265`.

`vitals()` maps `CameraPath` by value per path-camera peer (1357-1361; ≤20
knots each) and is called per tick by the replay digest path
(`crates/sim/src/replay.rs:837-843` via `parts()`). `owner_of` scans all peers
linearly and is used per game member in views and hooks
(combat.rs:1405, 2590-2601, 3299; `packages/game_hooks.rs:132,572,583`), so
minigame views are O(games × members × peers). Smallest fix: `Arc<CameraPath>`
in `Peer`, and an id→owner index or a `combat.player → owner` map kept on
peer insert/remove. Deletes the clone and the scans.

### 7. `[perf]` `[low]` `[likely]` — per-tick O(pins × drops) carry-pin retention
`crates/sim/src/session/map_movers.rs:374-383`.

`carry_pins.retain(|drop, _| self.weapons.drops().any(...))` runs every tick:
for each carried pin it scans every weapon drop. Both sets are small in
practice, but the product is paid every tick regardless of change. Smallest
fix: build the drop-id set once per tick before the retain. Deletes nothing
else.

### 8. `[perf]` `[low]` `[likely]` — full eviction scan on every objective input once the ring is full
`crates/sim/src/session/events.rs:616-625`.

When `objective_inputs` reaches its 1024-row bound, every bot-objective input
fire performs a `min_by_key` scan over all rows to evict the oldest. Under
sustained bot objective traffic that is O(n) per fire forever. Smallest fix:
keep the rows in a `VecDeque` (or track the oldest index incrementally) so
eviction is O(1). Deletes the scan.

### 9. `[perf]` `[low]` `[likely]` — respawn scans the whole definitions index
`crates/sim/src/session/combat.rs:3482-3495` (`spawn_bricks` via
`spawn_choice`/`assign_wave_spawns`).

Each respawn walks the definitions index to find spawn-brick choices. With a
million-brick world the definitions index is large; respawns are frequent in
combat. Smallest fix: cache the spawn-choice list, invalidated on world change
(the session already has a dirty/revision mechanism to hang it on). Deletes
the per-respawn full scan.

### 10. `[perf]` `[low]` `[likely]` — `radius_impulse` event scans all peers, all vehicles, all drops per fire
`crates/sim/src/session/events.rs:1751-1850`.

One fired event with a radius queries `vehicle_snapshot` for **every** vehicle
in the world, plus all peers and drops. Fires can be frequent (bot gunfire
near vehicles). Smallest fix: spatial filtering or a vehicle-id index by
region; at minimum skip the per-vehicle physics snapshot query for vehicles
outside the radius bounding box. Deletes the all-vehicles query.

### 11. `[bug]` `[low]` `[question]` — owner-record carry-over drops failures silently
`crates/sim/src/session/map_change.rs:75-79`.

`self.simulation.claim_owner(*owner, record.clone()).ok()` discards any error:
a player whose owner record fails to carry loses their ownership mapping on the
new map with no report anywhere. The neighbouring code carefully reports
players it cannot place (126-136), so silence here looks unintentional.
Smallest fix: `eprintln!`/diagnostic on error, matching the placement-failure
handling. (If failure is truly impossible, the `.ok()` still hides it; prefer
an explicit unwrap-with-report.)

### 12. `[design]` `[low]` `[confirmed]` — admin requests deep-clone the whole `Administration`
`crates/sim/src/session/admin.rs:483` (candidate/commit path);
`admin.rs:274-293` (`snapshot()` calls `authority.rows()` twice and
`host_authority` up to three times).

Admin actions are rare, so this is low impact, but the clone is of the full
structure (ranks, bans, mute sets) rather than the mutated part. Smallest fix:
mutate in place after checking the candidate, and build the snapshot's authority
rows once. Deletes the double row scan.

### 13. `[perf]` `[low]` `[likely]` — `bot_opens_door` scans all movers before its tick gate
`crates/sim/src/session/map_movers.rs:132-145`.

The full mover-parameter scan runs before the `tick % 8 != bot % 8` gate, so
gated-out calls still pay O(movers). Smallest fix: hoist the gate above the
scan. Deletes the wasted scan.

Bounded-but-noted, not worth a fix line each: `breakables.rs` linear
`shapes.iter().position(...)` per hit (≤4096 shapes); `items.rs`
`drops().find()` per pickup candidate; `build_load.rs:401` picks the first peer
as loader arbitrarily; `animation.rs` per-tick pose-validity re-resolution
(bounded at 128); `copy_edits` plain-brick job creation scans definitions;
`packages.rs:3346-3354` walks the catalog per tick for due `on_tick` hooks and
every hook delivery re-collects declaring packages — all bounded by package or
shape counts and fine at expected scale.

## 3. Retained exceptions

- `events.rs:2136` `permitted()` returning true for `Player`/`Client` sources:
  challenged, kept — matches v20's kill-brick behavior of firing on any source.
- `combat.rs:3368-3401` spawn footprint wider than v21's narrower radius:
  kept — documented shared-spawn fix so overlapping spawns do not eject players.
- `destruction.rs:20-22,1024` capacity holds leaving material standing:
  kept — presentation envelope; the engine does not simulate partial collapse.
- `copy_store.rs` one request per owner with `MAX_REQUESTS=64` busy refusal:
  kept — bounds host memory against a flooding client without dropping others'
  requests.
- `admin.rs:798-807` constant-time `secret_eq`: kept — admin secrets compared
  without timing leakage.
- `fracture.rs:150` `most` bound on cells per fracture: kept — prevents a
  million-cell expansion from one hit.
- `events.rs` respawn cursor rotation bounded at 512/128: kept — bounded retry
  without unbounded loops.
- `packages.rs:465-523` `Allowance` debt-and-repayment model: challenged
  (why allow debt at all?), kept — a single call must complete once started;
  hard caps would strand mid-call work, and debt repays within the window.
- `packages.rs:458-460,2707-2724` per-package entity reserve: kept — one
  Add-On cannot take all 1024 entity slots.
- `packages.rs:362-364,3843-3845` `in_damage_hook` re-entrancy guard: kept —
  a damage hook's own operations must not re-enter the hook chain.
- `packages.rs:2894-2897` last-by-name wins for duplicate typed commands:
  kept — mirrors v20's name-order `exec` where the later `serverCmd` won.

## 4. Coverage

crates/sim/src/session/admin.rs	full
crates/sim/src/session/admin_players.rs	full
crates/sim/src/session/admin_world.rs	full
crates/sim/src/session/animation.rs	full
crates/sim/src/session/blueprints.rs	full
crates/sim/src/session/blueprints/extras.rs	full
crates/sim/src/session/blueprints/plant.rs	full
crates/sim/src/session/blueprints/select.rs	full
crates/sim/src/session/bodies.rs	full
crates/sim/src/session/body_pose.rs	full
crates/sim/src/session/bots.rs	full
crates/sim/src/session/breakables.rs	full
crates/sim/src/session/build_load.rs	full
crates/sim/src/session/camera_path.rs	full
crates/sim/src/session/combat.rs	full
crates/sim/src/session/connections.rs	full
crates/sim/src/session/control.rs	full
crates/sim/src/session/copy_edits.rs	full
crates/sim/src/session/copy_edits/box_jobs.rs	full
crates/sim/src/session/copy_edits/jobs.rs	full
crates/sim/src/session/copy_jobs.rs	full
crates/sim/src/session/copy_store.rs	full
crates/sim/src/session/crossings.rs	full
crates/sim/src/session/death_results.rs	full
crates/sim/src/session/debris.rs	full
crates/sim/src/session/destruction.rs	full
crates/sim/src/session/dirty.rs	full
crates/sim/src/session/environment.rs	full
crates/sim/src/session/events.rs	full
crates/sim/src/session/fracture.rs	full
crates/sim/src/session/grips.rs	full
crates/sim/src/session/highlight.rs	full
crates/sim/src/session/inventory.rs	full
crates/sim/src/session/items.rs	full
crates/sim/src/session/map_change.rs	full
crates/sim/src/session/map_lights.rs	full
crates/sim/src/session/map_movers.rs	full
crates/sim/src/session/movables.rs	full
crates/sim/src/session/movables/perform.rs	full
crates/sim/src/session/packages.rs	full

Verification reads outside the slice: `crates/sim/src/blueprint.rs`,
`crates/client/src/copies.rs:121-137`,
`crates/package-runtime/src/script/physics.rs:344-391`,
`crates/minigames/src/lib.rs:1-60`, `crates/sim/src/replay.rs:815-854`,
`crates/sim/src/session/voice.rs`, `crates/sim/src/session.rs` (field and
`step` locations), `crates/sim/src/session/admin.rs:336-353`.