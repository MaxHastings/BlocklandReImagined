# Review: vehicles-weapons

## 1. Intent

Two crates carry everything gameplay-facing about vehicles and weapons.
`bri-vehicles` is host-owned native vehicle simulation at 120 Hz: spawn/mount/
dismount, Torque-derived wheel/tyre physics ported from blocklandv20.exe,
player-type mounts running the player motor, damage sections and healing,
checkpoint save/restore, and an intent list the host turns into world actions.
`bri-weapons` is the versioned weapons content pack plus a host-authoritative
fixed-tick runtime: image state machines, magazines, hitscan/projectiles,
explosions, guards, sports balls, drops, and the save format. The from-scratch
design I would want is the same split — one authority, data-owned policy,
cosmetics derived locally — and both crates largely are that. The findings
below are holes inside an otherwise coherent design, not calls to redesign.

## 2. Findings

### [bug] [medium] [confirmed] `crates/vehicles/src/world.rs:3061`, `:1717` — `seats[0]` panics on a seatless Skis definition

`post_step` evaluates `d.family == Family::Skis && v.seats[0].is_some() && airborne`
for every live vehicle every tick, and `wreck_skis` reads `v.seats[0]` likewise.
`v.seats` is `vec![None; d.seats.len()]`, and `Pack::validate` (schema.rs) caps
seats at 32 but never requires a Skis definition to have one. A malformed or
hostile Add-On vehicle pack with `family: Skis` and zero seats crashes the host
(one bad tick, one panic, whole server down) rather than being refused at load.
Smallest correct fix: in `Pack::validate`, `ensure!(!d.seats.is_empty()` for
`Family::Skis)` (matching what the family's code paths assume), or index with
`v.seats.first()`. Deletes nothing; the crash path goes away.

### [perf] [medium] [confirmed] `crates/weapons/src/runtime.rs:2391-2396` — `burn_fuse` clones the whole `Image` every tick

While a cooked grenade burns in hand, `burn_fuse` runs per tick per actor and
does `self.pack.images.get(&cooking.image).and_then(|i| Some((i.clone(), i.cook.clone()?)))` —
a full `Image` clone (states vec, three BTreeMaps, every Option field) at 120 Hz.
The crate states its own rule two screens later (runtime.rs:3486-3489: "a
definition is read in place, never cloned per tick (an `Image` … is tens of heap
allocations)"). Only the `Cook` fields are needed to run the fuse; the image is
needed only to test `held == cooking.image` and to find `projectile` at burst.
Fix: borrow the image, clone just `cook` (or its fields). Deletes the clone.

### [perf] [medium] [confirmed] `crates/weapons/src/runtime.rs:3583-3702` — every drop queries the world every tick, resting or not

The per-tick drop loop runs, for each of up to `MAX_DROPS` (1024) drops: a
`q.liquid` query (bounded items), a rest-probe `sweep`/`sweep_box` when nearly
still, a `q.mouth` query, a `q.passage` query and a move `sweep` — 2-5 world
queries per drop per tick at 120 Hz. Sports balls settle into drops
(runtime.rs:5011-5058), so a minigame with a hundred lying balls costs up to
~500 queries/tick (~60k/s) with nothing moving. There is no sleep path: a drop
at rest on the ground still re-probes support and re-asks `mouth` every tick.
Fix: give resting drops a settled flag cleared by velocity, `push_drop`,
`set_drop_pose`, passage/mouth hits or world changes — the same trick the
vehicle `settle()` uses (world.rs:3306) — and skip the queries while settled.
Deletes the recurring per-tick query cost, not any behavior.

### [perf] [low] [confirmed] `crates/vehicles/src/world/tires.rs:128,312` — `opposites()` recomputed per vehicle per tick

`opposites(d)` is a pure function of the immutable definition (O(wheels²) plus a
Vec allocation), yet `tires::update` calls it every tick for every wheeled
vehicle, and allocates the `surfaces` Vec each time too. Wheels cap at 16, so
the arithmetic is small, but it is per-tick work that never changes. Fix:
compute `opposites` once in `spawn` and store it on `Instance` (or on the
catalog entry); pass it in. Deletes the per-tick rebuild.

### [perf] [low] [confirmed] `crates/vehicles/src/world.rs:3151-3217` — snapshot clones strings per vehicle per tick

`snapshot_of` clones `d.id` and every seat's `s.pose` String into each
`VehicleSnapshot`, and the seat transforms go through `effective_seat_pose`
(math only, fine). Snapshots are the replication payload; at a tick rate this
is per-tick string churn proportional to seats. The ids and poses are stable
per definition; a snapshot could carry them by reference or let the sender
intern them. Low — real but small next to the physics.

### [perf] [low] [confirmed] `crates/weapons/src/runtime.rs:5364-5392` — `guard_hurt` scans the whole event buffer every tick

`guard_hurt()` iterates all events (budgeted up to 8192) every tick to adjust
Damage events for held guards, even on a server where nobody holds a shield.
The per-event work is cheap, but it is unconditional O(events) at 120 Hz. Fix:
track a world flag (any actor whose right-hand image has a `guard` in a guarding
state) and skip the scan when clear, or only scan when a Damage event exists.

### [dead] [low] [confirmed] `crates/weapons/src/runtime.rs:3979-3983` — misplaced doc comment

The doc "Play each of the holder's state cues whose time has come." sits above
`assisted_aim` (two stacked doc comments attach to it), while `play_cues`
(runtime.rs:4030) — the function it describes — has none. Misleading for anyone
reading the firing path. Fix: move the one line to `play_cues`.

### [question] [low] [likely] `crates/vehicles/src/world/checkpoint.rs:256-274` — `.expect()` on restore from a save file

`restore_checkpoint` validates the checkpoint thoroughly, but `Player::adopt`
and `actor.restore` are fallible and their results are `.expect()`-ed ("validated
mount"). If either can reject a state whose fields passed `validate_checkpoint`
(e.g. a degenerate hull after `prepare_spawn`, or a motor invariant the
validator does not check), a crafted or corrupt 16 MiB checkpoint panics the
host instead of failing the restore. I did not trace `bri_motor`'s failure
modes, so this is `likely/question`: confirm what `adopt`/`restore` can reject
post-validation and turn those into `?` errors — the function's contract is
"All returned validation errors leave this component AND physics untouched,"
which a panic after partial insertion would violate anyway.

### [perf] [low] [confirmed] `crates/vehicles/src/world.rs:993`, `:2834-2837` — linear instance scan per contact pair

`share_contacts` and the smash loop resolve "which vehicle owns this contacting
body" with `self.instances.values().find(|v| v.body == body)` — O(vehicles) per
contact pair, per tick, for every smash vehicle in contact. With a handful of
vehicles this is noise; it is the kind of scan that scales wrong if vehicles
become common. A `BTreeMap<RigidBodyHandle, VehicleId>` side index would make
it O(log n); hold off until vehicle counts demand it.

### [design] [low] [confirmed] `crates/weapons/src/runtime.rs:1713-1728` — `remove_actor` leaves per-projectile bookkeeping to the next `step`

Removing an actor drops its projectiles but not their `fuses`/`homed`/
`reflected`/`sounded` entries; those are only pruned by the `retain` scans in
`step` (runtime.rs:3565-3580). Correct today (the scans run every tick), but
the pruning is spread across two places and depends on `step` always running —
a checkpoint taken between `remove_actor` and the next `step` saves fuse state
for dead projectiles (`persistence.rs:194-199` filters on live projectiles, so
it is handled there too). Three places now agree a projectile is dead. Not a
bug; noting the triplication as a cleanup candidate: prune in one place.

## 3. Retained exceptions

- **Seeded per-(tick, id) randomness** (`unit_random`, `stray`, `partpop_sound`,
  decal `for_surface`): host and every client compute the same draws with no
  wire bytes and no PRNG state to sync. Earns its place for determinism.
- **`MAX_EXPLOSIONS_PER_TICK = 8` and the 8192-event / 1024-projectile budgets**
  (runtime.rs:15-29): deterministic budgets, exactly what STATUS.md's
  "Budgets, not pacing" decision calls for; excess is refused and noted.
- **`Damage` as one optional tail field** (world.rs:333-373): rmp writes structs
  positionally, so a skipped field would shift everything after it. The odd
  shape is the wire format's, documented.
- **Byte quantization of wheel/section damage on the wire** (tires.rs:63-78,
  world.rs:390-405): 255 levels is all the eye can tell apart; a quarter of the
  bytes at 40 Hz poses. Keep.
- **`WHEELED_SPEED_CAP` rescale to 199** (world.rs:104-105, 2472-2475): v20 bit
  fidelity, cited to 0x575bd5. Keep.
- **Unstick / settle / brake-release heuristic constants** (world.rs:114-146,
  tires.rs:605-623): each carries the playtest failure it exists for in its
  comment; challenging them without a playtest would be guesswork. Keep.
- **`scope_names` dependency-based damage-type replacement** (weapons merge.rs:332):
  reproduces v20's single datablock namespace, with scoped fallbacks otherwise.
  Keep.
- **`prepare_weapon_patch`'s borrow guard** (runtime.rs:1243-1380): exotic, but
  it is the seam that lets a host command compare-and-set rounds/state without
  a second authority; the compile_fail docs pin the contract. Keep.
- **`hitscan` cloning `ProjectileDef` per ray** (runtime.rs:5400): per shot, not
  per tick; the clone is what lets a hitscan override `damage` without touching
  the pack. Keep.
- **Exclusive foley slots nulling all providers on conflict** (weapons
  merge.rs:69-98): fails closed and names every involved package; better than
  picking one silently. Keep.

## 4. Coverage

```
crates/vehicles/src/accel.rs	full
crates/vehicles/src/aim.rs	full
crates/vehicles/src/bin/vehicle_probe.rs	full
crates/vehicles/src/contact_push.rs	full
crates/vehicles/src/lib.rs	full
crates/vehicles/src/merge.rs	full
crates/vehicles/src/muzzle.rs	full
crates/vehicles/src/schema.rs	full
crates/vehicles/src/testing.rs	full
crates/vehicles/src/world.rs	full
crates/vehicles/src/world/checkpoint.rs	full
crates/vehicles/src/world/tires.rs	full
crates/weapons/src/brick_audio.rs	full
crates/weapons/src/debris.rs	full
crates/weapons/src/lib.rs	full
crates/weapons/src/merge.rs	full
crates/weapons/src/muzzle.rs	full
crates/weapons/src/references.rs	full
crates/weapons/src/rotation.rs	full
crates/weapons/src/runtime.rs	full
crates/weapons/src/runtime/persistence.rs	full
crates/weapons/src/runtime/sports.rs	full
crates/weapons/src/settings.rs	full
crates/weapons/src/testing.rs	full
```

(Slice line counts are slightly stale; every file was read to end-of-file, so
coverage is full regardless.)