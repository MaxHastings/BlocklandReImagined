# 2026-12-27 Audit integration, decisions and first fixes (PR #531)

Continuation of the first-principles audit. Max's direction: all reviewed work
consolidates into PR #531 (`codex/first-principles-audit`), main and #515
untouched, no merge/release/hosted CI, isolated playable candidate for a human
playtest.

## Integration (merge `e44d17244`)

The Claude thread's audit branch (`audit/claude-first-principles`: 22-slice
review, 18 fixes, FINDINGS/ledger/progress docs) was merged onto the PR's
actual head. Before merging, the interrupted Codex worker's 33 dirty files
(+1110/-592: replication arithmetic, `public_clone`, importer bounds,
save-thumbnail ownership) were reviewed, workspace-checked and preserved as
checkpoint `2c5024605` — nothing was discarded.

Five conflicts resolved by first principles, not by recency:

- **Rider collider**: the branch's prone-following fix wins (a rule's prone
  rider stays prone while riding); the audit's forced stand-up would drop that
  rule. The audit's resize regression test is kept and passes under the merged
  semantics.
- **`set_addon_settings` atomicity**: both threads wrote the same copy-then-commit
  fix; the branch's committed version is canonical.
- **glTF accessors**: the branch's decoded-budget + sparse-validation
  implementation subsumes the audit's range check and its test class.
- **Voice mutes / save keys / test duplicates**: both fixes kept where they
  coexist; duplicate tests retired in favor of the branch's broader ones.

The merged tree passes the workspace check and the cross-thread tests (world
23, motor 18, gltf 4, weapons-import 14, minigames 47, sim hardening 44,
vehicle_power, net lib, ui runtime_input).

## Design decisions (Max's three)

1. **UE2 emitter module — removed** (`7192a0dde`). Evidence: only
   `effects-render` and `ue2-import` depend on `bri-emitters`, and both use
   only the type modules (draw/projector/sprite/rotation/particle records);
   the particle simulation half had no production consumer and no shipping or
   converted content drives it (the game's effects run on `bri-fx-runtime`).
   Per Max's rule — no feature scope merely to keep dead code — the 13 unused
   simulation modules (~5,600 lines) are deleted; the code stays in history.
   All remaining emitters tests pass; both consumers compile clean.
2. **Vehicle power/spin/stereo — gated by ownership** (`554ced8a2`). The three
   control ops had no authority check while `RemoveVehicle` had one; any
   physics-capable Add-On could freeze or flip anyone's vehicle, including from
   a tick hook (caller None). `check_vehicle_control` now mirrors `may_move`'s
   vehicle rule plus the rider exception: package-spawned, track-brick builds
   of the package's own kind, the rider, the owner, an administrator, or the
   owner's BUILD trust; hook-driven calls reach nothing else. Regression test
   `vehicle_control_respects_ownership` (stranger refused, admin and rider
   allowed); the V21 fidelity test and the chaos racing suite still pass.
3. **Resume on reconnect — retained as intended** (no change). `resume_verified`
   requires a departed record and places the player at a spawn point by design:
   identity, owner number and kept world changes survive (`kept` mechanism),
   the body does not — matching v20's reconnect-respawns and keeping the
   death/respawn loop coherent. Preserving position would let a re-log dodge
   a death. The reviewer's question is answered with the code's own contract.

## Performance and lint

- **Voice refresh cut** (`18cb1ac5d`): with no voice policy running and every
  connection already holding its voice state, the 120 Hz ticker no longer
  rebuilds the per-peer context map (~7,700 `voice_context` calls/s at 64
  players). Proximity re-evaluation while voice runs is unchanged; the first
  rebuild after voice switches off still tells every peer it is off.
- **JoinReply checkpoint boxed** (`18cb1ac5d`): serde-transparent, wire shape
  unchanged; verified end-to-end by the host_setup and addon_map_change join
  integration tests.
- Branch-introduced clippy warnings fixed (map_movers stride, packages entry,
  nav test tuning, health.rs borrows, package-runtime stride) — the touched
  crates are warning-free.
- Matched Golden Gate Bridge measurements from the Codex thread stand
  (44,481 bricks, 16 bots, RTX4070 SUPER; the candidate was not faster on whole
  frames in that one comparison — recorded honestly in
  `audit-five-lens-checkpoint.md`). A matched check on the final combined
  candidate is pending; `perf_probe` is the harness.

## Adversarial re-review and its response

A fresh reviewer challenged the combined result
(`review/merge-reconciliation.md`). Outcomes:

- **Voice refresh cut bug (medium) — fixed (`88c84609e`).** The cut keyed on
  `sources.is_empty()`, which is true whenever nobody speaks; a peer whose
  held metadata still said voice-on (or stale mute/conversation) would be
  treated as settled and never told voice is off. The cut now checks each
  peer's stored metadata against the current state (enabled, source epoch,
  mute set, conversation — all cheap, no `voice_context`), so the perf goal
  survives and no peer is stranded. Reachability note, recorded honestly:
  `voice_chat()` is catalog-derived and constant for a server session's life
  in current shipping code, so the on→off flip is latent rather than active;
  the per-peer check future-proofs map-change re-hosting and any runtime
  toggle. The new test proves the contract that is reachable: a voiceless
  host announces off to the first peer, the settled cut stops redundant
  announcements, and a peer joining after the cut engages is still told.
- **Prone rider untested (gap) — closed (`d7a4b1ecb`).** `place_tests` now has
  `a_prone_rider_keeps_the_prone_collider_in_a_seat`: the seat holds the
  prone box, the merged rule's actual line.
- **Tick-hook caller-less rejection untested (gap) — closed (`d7a4b1ecb`).**
  `a_tick_hook_cannot_freeze_a_strangers_vehicle`: an `on_tick` Add-On with
  a `fired` counter (proving the hook ran) and an `armed` gate attempts the
  freeze every tick; the ownership gate refuses, the stranger's car keeps
  its engine. The vehicle id is pinned so a missing vehicle cannot pass for
  the wrong reason. The `may_move`-mirror comment is softened to name the
  divergences (minigame damage decisions, spawn-brick owner mapping).
- **Stale emitter references (gap) — retired (`d7a4b1ecb`).** `seams.md`'s
  Emitters row now describes what `bri-emitters` actually is; the deleted
  test-target entries left `tools/ci-timings.json`.
- **glTF test ordering (note) — pinned (`d7a4b1ecb`).** The crafted
  count=2^24 accessor now asserts the decoded-byte-budget message (the check
  that runs before materialization), and a sparse-only accessor with no base
  buffer proves its index range is bounds-checked before any row exists.
- **JoinReply boxing, settings atomicity** — verified sound by the reviewer.
- **host_setup encoding residuals (note)** — accepted: Windows-invalid chars
  and case-insensitive-volume collisions are possible in principle; the
  encoding is injective for the map ids and mode keys that occur in practice.
  Recorded, not changed.

## Commands run

`cargo check --workspace` (after merge and after each batch), scoped clippy and
tests per touched crate as listed above; `cargo test --package bri-net --test
host_setup --test addon_map_change`; chaos `bot_racing` 17 passed. After the
review response: bri-sim lib 578, vehicle_power 3, hardening_session 44, items
11, playground 19, advanced_duplicator 21; bri-net lib 126, voice 6,
voice_policy 15; bri-motor place_tests 2; bri-gltf 5; bri-render mirrors 12 +
shadow_occluders 5; bri-package/bri-package-runtime clippy clean. Playtest
profile builds of `bri-client` (twice: after the review response and after the
render/sim fixes) and the four companion executables; `bri-client --check`
exit 0 on both (227 known fallbacks).

## Fixed after the re-review (same branch)

- **Render kept-layers cache (render #1, high) — `401cf0207`.** A fitting
  plane now evicts exactly the sun layers it writes (its cascades' caster and
  occluder layers, plus the map layers when it draws a map) instead of clearing
  the whole cache; the player's kept layers above them survive. Verified by
  reading every target a plane pushes (lamp/cube/tile and far-page blocks are
  player-only) and by the mirrors + shadow-occluder suites. The test gap: a
  fixture whose plane fits fewer cascades than the player cannot be forced by
  the current harness — recorded, not a behaviour gap.
- **sim-core #1 (`Simulation::edit`) — `5a4cd0228`.** The reviewer's "gate like
  `mutate`" proposal was checked against the collider derivation before being
  applied: a collider derives only from pose, definition shape and `colliding`
  (`brick_shape`/`brick_collider`), and `Edit` changes `colliding` and nothing
  else they read (`rule_region` shapes bounds/regions; `flush_chunks` rebuilds
  from `brick_shape`). The gate is therefore safe and a paint/name/event edit
  costs no chunk rebuild or physics pass. (An earlier attempt was reverted when
  `rule_region` first looked collider-relevant; the derivation check settled
  it.) Sim lib 578 + hardening/items/playground/duplicator pass.
- **Deferred with reasons (FINDINGS.md updated):** render vertex re-upload
  (dirty flags touch every posed-scene caller), quota per-owner counters (~12
  mutation sites plus save/load; a missed decrement drifts a quota silently),
  `Catalog::only` sharing (several heavy fields, one mutable site,
  cross-crate type change). Each needs its own verified run, not a pre-handoff
  refactor.

## Next

1. ~~Matched perf verification on the final candidate~~ — **done**. The probe
   was re-wired to the authoritative content mechanism (Add-On weapons via
   `paths.weapon_content()`, map via the `MapCatalog` resolution the sim and
   loaders use) and the audit protocol (2560x1440, 180 frames/view) pinned. The
   frozen bridge baseline is `baseline-bridge-perf.json` (`b6852a87a`); the Codex
   thread's earlier numbers are not comparable (probe/renderer changed since,
   44,481 vs 44,465 bricks). No frame-gain claim. FINDINGS.md "Performance phase
   status" carries the numbers.
2. Content pipeline re-wire (one-command bootstrap against the modern
   maps-as-Add-Ons model, verified against isolated v20 inputs) — next.
3. Playable candidate handoff: staged `dist/BlocklandReImagined-v0.5.2-preview.1-windows`
   (checkpoint); the final candidate gets re-staged and re-verified against the
   exact final SHA before handoff. Launch steps and checklist:
   `playtest-handoff.md`; human playtest gate remains Maxwell's.
4. Remaining follow-ups from `docs/audits/claude-first-principles/FINDINGS.md`
   (the deferred items and the medium list) and the Codex lenses' open
   residuals — triage and fix, not park.
