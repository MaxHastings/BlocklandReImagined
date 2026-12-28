# Adversarial review of the combined PR #531 candidate (2026-12-27)

Fresh review of the reconciled branch `codex/first-principles-audit` (head
`ce0027fd3`), assuming each reconciled item is wrong until the code proves
otherwise. Read-only; no builds, tests or game launches were run. File:line
evidence below; verdicts: sound / gap / bug, with severity.

## 1. Rider collider merge (`crates/motor/src/player.rs` `place()`)

**Verdict: kept test sound; prone-rider path untested — gap (low, test only).**

- Merged semantics: `place()` sets `let crouched = self.state.posture.prone`
  (player.rs:2057) and resizes the collider only when the flag changes
  (player.rs:2058-2061). A seat releases ordinary crouch but keeps a rule's
  prone posture — the documented merge decision.
- The kept test `place_tests::a_crouched_rider_stands_into_a_standing_collider`
  (player.rs:3386-3409) sets ordinary crouch (`state.crouched = true`,
  `posture.prone` left false) and asserts `place()` clears `crouched` and
  resizes to `stand_height * 0.5`. Under merged semantics it passes and still
  pins the behavior the audit fix added (collider resize on seat placement);
  it would fail on the pre-merge branch (no resize) — a real regression test.
- **Gap**: nothing tests the merged line itself. The prone rider path —
  `posture.prone == true` through `place()` — has zero coverage:
  - `crates/motor/tests/posture.rs` covers `set_prone` + `teleport`
    (posture.rs:252-283) and crouch-through-`place` (posture.rs:217-249), but
    never `place()` with prone set.
  - `crates/sim/tests` has no `prone` references at all (grep: 0 matches).
  - The ride tick calls `place()` every tick and never touches posture
    (`crates/sim/src/session/riding.rs:381-388`), and `set_prone` refuses
    while mounted (player.rs:1887), so a rule-driven prone rider before
    mounting rides with the prone collider held — untested.
- **Smallest correction**: add to `place_tests` (player.rs:3379-3410):

```rust
/// A rule's prone rider keeps the prone collider in a seat: the seat
/// releases ordinary crouch only (the merged rule).
#[test]
fn a_prone_rider_keeps_the_prone_collider_in_a_seat() {
    let mut physics = PhysicsWorld::new();
    let mut tuning = PlayerTuning::default();
    tuning.prone = Some(Prone {
        height: 0.5,
        eye: 0.4,
        seconds: 0.0,
        forward: 1.0,
        backward: 0.5,
        sideways: 0.5,
    });
    let mut player =
        Player::spawn(&mut physics, 1, Vec3::ZERO, tuning).unwrap();
    assert!(player.set_prone(&mut physics, true));
    player.place(&mut physics, Vec3::ZERO, 0.0, Vec3::ZERO);
    assert!(player.state().crouched);
    let half = physics.colliders[player.collider]
        .shape()
        .as_cuboid()
        .unwrap()
        .half_extents
        .y;
    assert_eq!(half, 0.25, "the seat must hold the prone box, not stand up");
}
```

  (`Prone` fields are pub, player.rs:1157-1170; default `crouch_height` 1.0
  so `height: 0.5` validates, player.rs:1342; `set_prone` must run before
  mounting, player.rs:1887.)

## 2. Vehicle control gate (`crates/sim/src/session/movables/perform.rs`)

**Verdict: sound against the listed bypasses; two low notes.**

Bypass hunt, with evidence:

- **Caller None (tick hook)**: hooks run with `caller: None`
  (`crates/sim/src/session/packages.rs:3538-3546` → `run_package(..., None,
  ...)`). `check_vehicle_control` (perform.rs:393-428) then admits only
  (a) the package's own spawned vehicles (perform.rs:399-401) and (b)
  track-brick builds whose kind the package owns (perform.rs:410-414); a
  built vehicle of anyone else requires a caller (perform.rs:415). This
  mirrors `check_remove_vehicle` (perform.rs:357-378) exactly — intended.
- **Lobby peer**: package commands require a game peer
  (`crates/sim/src/session/packages.rs:3107` "Unknown connection"); a lobby
  session has no vehicle world, so the snapshot branch fails closed
  (perform.rs:402-407). Cannot reach a vehicle.
- **Bot**: caller is `Some(bot)`; the gate applies rider/owner/admin/trust
  identically (perform.rs:417-426). `may_move`'s bot special-casing applies
  to *player* targets (movables.rs:616-627); its vehicle branch uses plain
  `trusted(owner)` (movables.rs:675) — `check_vehicle_control` matches that.
- **Stale vehicle id**: the spawned map is swept every tick
  (`crates/sim/src/session/movables.rs:1357-1367`), and all three setters
  require `is_alive` (`crates/sim/src/session/vehicles.rs:567-572`,
  584-589, 603-608) — a stale id fails closed in `perform`, not just `check`.
- **Snapshot failure**: `.with_context(|| "No vehicle …")?`
  (perform.rs:402-407) fails closed on any error.
- **Package depending on another package's kind**: `owns_kind`
  (movables.rs:879-884) → `Catalog::uses` admits own namespace, declared
  dependencies and *enabled* optional dependencies
  (`crates/package-runtime/src/package.rs:1349-1356`). Correct kind rule for
  track builds: it is the same rule `check_spawn_vehicle`/`check_remove_vehicle`
  use, so a dependent Add-On managing its dependency's map-built vehicles is
  the established policy, not a new leak.
- **Rider exception**: bounded to the vehicle actually ridden
  (`self.ridden(by) == Some(VehicleId(vehicle))`, perform.rs:418;
  `ridden` = occupant, movables.rs:511-517). The regression test asserts a
  stranger rider may toggle the car it rides
  (`crates/sim/tests/vehicle_power.rs:331-356`) — intended per the decision
  doc. Note (low): *any* seat occupant, passenger included, may toggle the
  driver's power/spin/stereo; `may_move` excludes the ridden vehicle entirely
  (movables.rs:667). Accepted design, worth a sentence in STATUS.
- Both `check` and `perform` re-run the gate (perform.rs:496-531), so no
  check/perform TOCTOU within an op.

**Notes (low, not bugs):**

1. The doc comment claims it "mirrors `may_move`'s vehicle rule"
   (perform.rs:386-392), but it omits `may_move`'s minigame damage decision
   (`crates/sim/src/session/vehicles.rs:1430-1454`, consulted at
   movables.rs:673-676), the alive/teleport-lockout checks (movables.rs:602-606)
   and the spawn-brick owner mapping `brick_group_owner_for`
   (vehicles.rs:1436-1441 vs raw `found.owner.0` at perform.rs:419-420).
   Inside a minigame that forbids vehicle damage, a trusted user could still
   toggle power/spin on a stranger's vehicle. Control is not damage, so this
   is a defensible divergence — but the comment overstates the mirror. Fix:
   soften the comment or route through `vehicle_damage_decision`.
2. **Test gap (low)**: the motivating threat — a tick hook (caller None)
   freezing a stranger's vehicle — has no test. `vehicle_power.rs:281-357`
   only drives player commands (stranger refused, admin and rider allowed).
   Smallest correction: add an `on_tick` behaviour to the test catalog that
   calls `set_vehicle_power(car, false)` and assert the stranger's car keeps
   its engine (diagnostic warning printed), plus one where the package spawned
   the car and the hook may control it.

## 3. `crates/emitters` deletion

**Verdict: sound in code; two stale-reference gaps (low).**

- No dangling Rust references: `lib.rs:14-21` declares exactly the eight kept
  modules; the crate doc records the removal (lib.rs:8-12). Consumers use only
  kept modules: `crates/ue2-import/src/projector_props.rs:5-6` (projector,
  rotation), `crates/effects-render/src/lib.rs:6-10`,
  `crates/effects-render/src/projector_runtime.rs:9-10`,
  `crates/effects-render/tests/adapter.rs:2-3,80-81`. Kept tests reference
  only kept modules (`crates/emitters/tests/{sprite,projector,projector_geometry}.rs`).
  `Cargo.lock` still lists `bri-emitters` correctly (crate survives); no other
  crate depends on it (grep `bri_emitters::`: only the two consumers).
- **Gap 1 (low)**: `docs/architecture/seams.md:216` still describes
  `bri_emitters` as providing "particle, spark, mesh, beam, trail and rope
  emitters, coronas, sun lens flare, laser … fog" — modules deleted in
  `7192a0dde`. AGENTS.md makes seams.md the living owner registry, so a stale
  row misleads future seam work. Fix: rewrite the row to the kept modules.
- **Gap 2 (low, cosmetic)**: `tools/ci-timings.json:70-75` keeps entries for
  deleted test targets (`bri-emitters/corona`, `bri-emitters/emitter`,
  `bri-emitters/spark_mesh_rope`). `tools/gate.py:1583-1585` only looks up
  weights by existing labels, so these are inert, but should be pruned when
  the file is next regenerated.
- Historical audit records listing old files
  (`docs/audits/claude-first-principles/slices/fx-audio-env.txt:19-40`,
  `FINDINGS.md:73`) are records, not claims of current existence — fine.

## 4. Voice routing early-out (`crates/net/src/server.rs`)

**Verdict: bug (medium). No peer is guaranteed to learn voice is off.**

The early-out (server.rs:1709-1722, added by `18cb1ac5d`) fires when
`!session.voice_chat() && self.sources.is_empty()` and every peer already has
a `sent` entry. The commit comment and the integration doc claim "the first
rebuild after voice switches off still tells every peer it is off" — that is
only true when `sources` is **non-empty** at the moment voice switches off.

Counterexample, traced end to end:

1. Voice on, nobody speaking: `voice_selections` returns no selections
   (`crates/sim/src/session/packages/voice.rs:79-104` per-speaker provider
   query), so `audiences`/`sources` stay empty (server.rs:1756-1788). Each
   peer gets a `sent` entry with `metadata.enabled = true` via the
   full-path send (server.rs:1859-1903); unchanged peers are skipped at
   server.rs:1844-1846. **This is the normal idle state of a voice server.**
2. Voice package uninstalled → `voice_chat()` false (voice.rs:10-21). Next
   tick: `sources` is empty → early-out fires → **return** (server.rs:1719-1721).
   No rebuild ever runs; no peer is told voice is off.
3. Consequence: the client keeps `active = true` because it gates on
   `control.metadata.enabled` (`crates/client/src/voice.rs:460-465`) — the
   microphone stays open and the voice UI wrong — while the server silently
   drops every frame (`session.voice_chat()` gate, server.rs:2460). Stale
   state persists until an unrelated membership change forces the full path.
4. The early-out also bypasses the mute comparison (server.rs:1728) and the
   per-peer metadata rebuild (server.rs:1802-1809), so an admin mute/unmute
   or a map change (`connection_conversation`, server.rs:1806-1808) while
   voice is off leaves stale `metadata.muted`/`conversation` too — the mute
   set is player-list UI (voice.rs:94-95).

What is sound: a peer **joining** while voice off does get its first state —
`covered != total` forces the full path, and server.rs:1812-1828 sends a
default `Control` with `enabled: false` (`source_epoch: 0`, valid per
`crates/net/src/voice.rs:71-89`). Lobby peers are included via
`VoicePeers::iter` (server.rs:1431-1437) and counted correctly; the
`sent.retain` + coverage accounting (server.rs:1710-1719) is internally
consistent (`sent.len() <= total` after retain, so the conjunction is exact).
The on→off transition **with** an active source is handled: full path sends
`enabled: false` to every peer (server.rs:1830-1857 metadata-mismatch branch
or 1859-1903).

**Smallest correction** — make coverage mean "holds current facts", still
without any `voice_context` call (the perf goal survives):

```rust
if !session.voice_chat() && self.sources.is_empty() {
    self.sent.retain(|id, _| peers.contains_key(id));
    let muted = session.voice_mute_set();
    let mut total = 0;
    let mut covered = 0;
    for (id, _) in peers.iter() {
        total += 1;
        let conversation = session
            .connection_conversation(*id)
            .map(|(game, title)| crate::voice::Conversation { game, title });
        if self.sent.get(id).is_some_and(|s| {
            s.metadata.enabled == session.voice_chat()
                && s.metadata.muted == *muted
                && s.metadata.conversation == conversation
        }) {
            covered += 1;
        }
    }
    if covered == total && self.sent.len() == total {
        return;
    }
}
```

Add a test: voice on with no speakers, one peer covered, flip voice off,
assert the peer receives a `Control` with `enabled: false`.

## 5. JoinReply boxing (`crates/net/src/client.rs`)

**Verdict: sound.**

- `JoinReply` is private to client.rs (client.rs:37-48) with exactly one
  matcher (client.rs:834-845) — grep across `crates/` finds no other
  constructor or matcher. `Box<Checkpoint>` is serde-transparent: the encoded
  shape is identical, so the server side (unchanged by `18cb1ac5d`, which
  touched only client.rs and server.rs) needs nothing: the server sends
  `Message::Welcome { owner, administrator, resume, checkpoint }`
  (server.rs:2388, protocol.rs:1686) and the client decodes the same JSON into
  the boxed variant. No wire change → no `crates/net/protocol-changes/` entry
  required (AGENTS.md rule applies to wire changes only).
- The doc's end-to-end evidence (host_setup, addon_map_change join tests)
  exercises this decode path (`crates/net/tests/host_setup.rs:124-196`).

## 6. `set_addon_settings` atomicity (`crates/minigames/src/teams.rs`)

**Verdict: sound.**

- All validation runs before any mutation: count (teams.rs:154-156), key/text
  length, team existence (teams.rs:157-171).
- The staging loop works on cloned maps in locals `staged`/`keys`
  (teams.rs:172-196); the mid-loop `Capacity` refusal (teams.rs:186-188)
  returns `Err` with those locals dropped — `self.games` is untouched because
  the first `get_mut` and the commits happen only after the loop succeeds
  (teams.rs:197-210). No `Effect` is emitted on the error path (effects are
  built only in the `Ok` arm, teams.rs:211-218). The `expect("validated team")`
  at teams.rs:179-180/205-206 cannot panic mid-commit: teams were validated
  at teams.rs:166-170 and nothing mutates teams between validation and commit.
- The test drives exactly this: `addon_settings_capacity_rejection_does_not_publish_partial_changes`
  (`crates/minigames/tests/teams.rs:621-673`) fills a team to `MAX_ADDON_SETTINGS`,
  then submits `[game_change, team_overflow]`, asserts `Err(Error::Capacity)`
  (line 645-648), asserts the whole game clone is unchanged (line 649), then
  proves the next valid call commits both maps (lines 650-672).

## 7. glTF decoded budget (`crates/gltf/src/read.rs`)

**Verdict: sound (one weak-assertion note, low).**

Order inside `read()` (read.rs:274-373): layout/count cap (read.rs:282 →
accessor_layout, `count <= 1 << 24` at read.rs:192) → **decoded-budget check**
(read.rs:289-295) → base-view range validation via `accessed()` (read.rs:299-307,
378-391) → sparse validation (read.rs:311-338) → row allocation (read.rs:342).
The budget therefore fires before any allocation.

Crafted class proof: `count = 2^24` over a 4-byte buffer. Per-row decoded cost
is `size_of::<Vec<T>>() + width * size_of::<T>()` ≥ 24 + 1 = 25 on 64-bit for
the cheapest T, so decoded ≥ 2^24 · 25 = 419,430,400 > MAX_BYTES
(256 MiB = 268,435,456, read.rs:9) for **every** supported type — the budget
refuses the class before the view check even matters. The committed test uses
MAT4/F32 (2^24 · 88 ≈ 1.48 GB) at read.rs:554-561.

Sparse paths bounded: sparse `count ≤ count` (read.rs:317), both sparse views
range-checked before use (read.rs:336-337), row writes bounds-checked
(`rows.get_mut … context`, read.rs:365), indices strictly increasing
(read.rs:360-363), and the row allocation itself is under the same budget
(read.rs:289-295 before read.rs:342). `packed_rows` (compiled path) checks the
span with `checked_mul`/`checked_add` before the lazy slice (read.rs:172-179) —
no allocation before refusal.

Note (low): the test asserts `is_err()` (read.rs:558-560), not the budget
message, so it does not pin *which* check fired first — if the order ever
inverted, allocation-then-view-failure would still pass the test (slowly).
Smallest correction: assert the error contains "decoded byte budget" (as
read.rs:567 does for the aggregate budget), and add one sparse-only crafted
accessor.

## 8. Save keys (`crates/net/src/host_setup.rs`)

**Verdict: sound (two residual notes, low).**

- `save_path` uses `save_file_name` (host_setup.rs:186-190); both the reader
  (`package_save`, host_setup.rs:264-268) and the writer (host_setup.rs:381)
  go through the same `save_path`, so read/write agree.
- Encoding injectivity: percent-encoding of `%`, `:`, `/` (host_setup.rs:172-183)
  is injective — every other char passes through, and the escape set is
  unambiguous, so distinct keys map to distinct names. Keys in practice: base
  map id, package map id `pkg:map/name`, and mode-map key `"{mode}-{map}"`
  (host_setup.rs:99-132) — all covered. Tests pin the motivating collisions:
  dash-vs-colon and encoded-vs-raw (host_setup.rs:522-539).
- Both test modules coexist: `save_tests` (host_setup.rs:492-514, read/write
  absence-vs-invalid) and `tests` (host_setup.rs:516-540, naming) — distinct
  names, no clash, both compile.
- Residual 1 (low): characters outside the escape set are not encoded —
  Windows-invalid chars (`\ ? * " < > |`) would fail the join, and on a
  case-insensitive volume two keys differing only by case would share a file.
  Map ids come from validated package manifests/base content, so this is
  residual, not observed; worth a manifest-side charset rule if ever hit.
- Residual 2 (low, cosmetic): the integration test rebuilds the name without
  the encoding — `format!("{key}.save.json")`
  (`crates/net/tests/host_setup.rs:191`) — correct only for its
  special-character-free keys "fixture"/"other". `save_file_name` is private
  to the src module; if a future key gains a colon the test would silently
  diverge. Consider exposing the helper or adding a colon-bearing key.

## Summary

| # | Item | Verdict | Severity |
|---|------|---------|----------|
| 1 | `place()` prone rider | kept test sound; prone path untested | gap, low (test) |
| 2 | vehicle control gate | sound vs listed bypasses; comment overstates "mirror may_move"; hook path untested | notes, low |
| 3 | emitters deletion | code clean; seams.md + ci-timings stale | gap, low (docs/tooling) |
| 4 | voice early-out | stale `enabled=true` when voice goes off with no active source | **bug, medium** |
| 5 | JoinReply boxing | sound | — |
| 6 | `set_addon_settings` | atomic, tested | sound |
| 7 | glTF budget | refuses before allocating; sparse bounded | sound (weak assertion, low) |
| 8 | save keys | injective, coexisting tests | sound (residuals, low) |

The only item that contradicts its own documentation is #4: the early-out's
comment and the integration receipt's claim hold only when a voice source was
active at the moment voice switched off — the common idle case skips the
off-announcement entirely.