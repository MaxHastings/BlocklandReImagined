# PR #531 — title and body for Maxwell to paste

gh CLI is unauthenticated in this environment, so the PR text is recorded here
for Max to update #531 himself. Branch: `codex/first-principles-audit`. No
merge, no release, no hosted CI triggered.

## Title

```
First-principles audit: 22-slice review, reconciliation, correctness fixes and a measured perf baseline
```

## Body

```markdown
Consolidates the first-principles engineering audit onto one branch (PR #531's
real head `codex/first-principles-audit`). Nothing here is merged or released;
the playtest gate is Maxwell's.

## What landed

**Review and reconciliation.** All 22 shipping slices reviewed read-only
(`docs/audits/claude-first-principles/review/`, `ledger.tsv`: 1,054 shipping
files marked). The Claude thread's audit branch (18 root-cause fixes) was
merged onto the branch; five conflicts resolved by first principles, not
recency (rider collider keeps the prone rule; atomic settings; glTF
decoded-budget; voice-mute carry; save-key collision). A fresh adversarial
re-review of the combined result (`review/merge-reconciliation.md`) found one
real bug — fixed below — and four gaps — closed.

**Authority / correctness (earlier batches).**
- Vehicle power/spin/stereo ops gated by ownership (`check_vehicle_control`):
  package-spawned, own-kind track build, rider, owner, admin, BUILD trust;
  hook-driven calls reach nothing else. Regression tests: stranger refused,
  admin/rider allowed, tick-hook refused with a hook-alive counter.
- Voice refresh cut keys on each peer's held metadata, not mere presence.
- `Simulation::edit` refreshes collisions only when the brick's collision
  changed, as `mutate` does.

**Correctness triage of the confirmed findings (this pass).** Every high/medium
finding on the priority list was triaged; each is fixed or carries evidence for
why it is legitimate/invalid (`docs/audits/claude-first-principles/FINDINGS.md`):
- **Splash u32 underflow** (`ui/screens/splash.rs`): a malformed Add-On snow
  speed range (max < min) underflowed the u32 width — debug panicked, release
  wrapped — crashing the client on the main menu before the game. The range is
  now ordered with saturating arithmetic. Regression test added.
- **Stale gate receipts** (`tools/gate.py`): the bare `passed/<sha>` receipt was
  keyed by nothing, so a content change let a commit reuse a stale pass. Deleted;
  only the keyed `PASSED_TREES` record (toolchain+content) reuses a pass.
- **Audio decode pre-allocation** (`audio/decode.rs`): `with_capacity` took the
  container's untrusted declared frame count, which cannot fail softly — a
  crafted count aborts the process. Clamped to the 8 MiB per-clip decoded bound.
- **Slayer fly-through round clock** (`slayer.rhai`): `check_points`/`check_time`
  ran during the fly-through intro on the previous round's stale clock, so a
  time-ended round could fly→end→reset loop with "won this round" messages while
  nobody plays. The victory checks now run only when `running(g.id)`.
- **CTF stuck carrier flag** (`ctf.rhai`): a flag carried by a player who
  disappears stayed `carried` forever (no item on its stand, no drop, nothing
  reclaims it until the round reset). `on_tick` now sends a carrier-less flag
  home. Regression test fails without the fix and passes with it.
- **Stale-generation command** (`net/server.rs`): a reply routed to the new
  connection was attempted and then **reverted as unsafe** — a resumed client is
  a new `Client` whose sequence restarts at 0, so a stale reply can collide with
  an unrelated new command. The old connection closes on replacement, so the
  waiter ends on `Closed`; the silent discard is correct. Disposition recorded.

**Performance: re-wired probe, frozen baseline, honest dispositions.**
- `perf_probe` re-wired to the authoritative content mechanism (weapons via
  `paths.weapon_content()`, map via `MapCatalog`), and the measurement protocol
  (2560x1440, 180 frames/view) pinned so the baseline is one command.
- **Frozen baseline** `docs/audits/claude-first-principles/baseline-bridge-perf.json`
  (Golden Gate Bridge, 44,465 bricks, RTX 4070 SUPER): server tick p95 4.43 ms
  (5/2400 over the 8.33 ms budget), GPU main-loop frames p95 spawn 1.11 /
  overview 0.55 / near 0.50 ms, load server map+world 10.27 s.
- **Reproduction on this branch** (`artifacts/perf/bridge-repro-2026-12-27.json`):
  the world and simulation reproduce the baseline exactly — 44,465 bricks,
  pixel-identical rendered output, identical replication, one-brick upload
  1.5404 ms (baseline 1.5403), server tick p95 4.05 ms. So the probe re-wire and
  this branch's changes did not alter the measurement semantics.
- **The three named high-impact items carry evidence, not a rushed change**
  (FINDINGS.md): render vertex re-upload is **already dirty-gated** for
  stationary scenes (avatar/world-items/brick-fade skip the upload when the pose
  or work is unchanged); quota scans are **event-driven** (wrench/copy), not the
  tick bottleneck at baseline, and the ~10^9-visit case is the 1M-brick copy-job
  target needing the counter refactor with drift tests; `Catalog::only` cloning
  is a cross-crate `Arc<Package>` refactor with a modest win at the 0.8 GB
  shipped-content scale. None yields a safe, measurable baseline-scale win; the
  "performance is the headline" target (a million bricks at 60 fps) is a
  workload the 44k-brick baseline does not exercise.
- **No frame-gain claim is made.** The GPU/load numbers in the reproduction run
  are far slower than the baseline (spawn_eye p95 51 ms vs 1.11) because the
  machine was under active desktop load while Maxwell was at the monitor —
  contention, not a code change (pixels and server tick match). Per the project
  rule, benchmarks while Maxwell is active distort performance, so a matched
  GPU/load measurement needs an idle machine.

**Dead code removed.** The unused UE2 particle simulation (~5,600 lines, 13
modules) left `bri-emitters`: no production consumer, no shipping or converted
content drives it (effects run on `bri-fx-runtime`). Code stays in history.

## Design decisions (Max's three)

1. UE2 emitter module — removed (above).
2. Vehicle control ops — gated by ownership (above).
3. Resume on reconnect — retained as intended: v20 respawns on reconnect;
    identity/owner number/kept-world changes survive; preserving position would
    let a re-log dodge a death.

## Deferred, with reasons (each needs its own verified run)

- **Slayer/CTF content regeneration (blocked, documented):** the full import
  pipeline cannot regenerate the slayer/ctf add-ons for two independent
  reasons — (1) the decompiled v20 core (`.research/v20-dso`, 15 `.cs` files)
  lacks `AiPlayer::useRandomTool` and the `server/core` tree the port's
  `covers` require, and the designated v20 reference is a stripped install, so
  the port check fails (`applied: false`); (2) the content tree uses a
  manually-grouped co-located layout (`content/addons/misc-pack/<id>/{content,server}`
  + `addon.json`, 2026-12-15 registry surgery) that `addon_bundle.py install`
  does not produce (it writes a flat layout). Both are documented with evidence
  in `docs/progress/2026-12-27-slayer-ctf-packaged-fix.md`. The packaged
  scripts were updated surgically (proven equivalent to the fixed-template
  render) rather than by a fresh import.
- Content pipeline re-wire (maps as Add-Ons): paused and documented; the safe
  fail-before-mutate hazard is fixed; the re-wire needs its own verified v20 run
  (`bri-import-addon map` orchestration + `packages.json` generation + six
  in-place restructures). See `docs/content-regeneration.md`.
- `LIGHT_SHAPES` name-based lamps (`client-app/mod.rs`): a genuine
  platform-principles violation, but the fix needs a content-schema property,
  the two v20 names moved into the v20 package and a map-conversion change —
  content-pipeline work, not a quick client edit.
- Vehicle occupancy dual source of truth (`vehicles.rs`): the reviewer's own
  "larger rewrite; flag now" framing; the drift is already defensively patched.
- Package sound retention (`client-sandbox/addon.rs`): bounded but loose
  (2 GiB package budget + 8 MiB per-clip decoded bound); a tighter aggregate
  risks rejecting legitimate music-heavy packs and needs a measured bound.
- Quota per-owner counters, `Catalog::only` Arc sharing: scale-targeted, each
  needs its own verified run (above).

## Verification

Scoped checks only, recorded per commit. This pass: bri-ui lib 283 + admin
screens 19 (clippy clean); bri-audio all suites (clippy clean); bri-addon-import
slayer 52 + ports 37 (after `cargo clean --package bri-addon-import` — the
embedded ports do not rebuild on nested file changes); `cargo check --workspace`
clean; `bri-client --test launch` 2 passed; `bri-client --check` exit 0 on the
candidate (227 known fallbacks); `python tools/test_gate.py` 58 passed. No full
gate is claimed.

Playtest candidate: `dist/BlocklandReImagined-v0.5.2-preview.1-windows`,
re-staged by `tools/package_playtest.ps1` with the existing playtest binaries
(code unchanged since `6d34df0e3`; executable SHA-256 `6D31FD09…DB66`). The
packaged `server/slayer.rhai` and `server/ctf.rhai` now carry both gameplay
fixes above: the full import pipeline cannot regenerate them (see deferred
below), so the exact `on_tick` fix hunk from each corrected port template was
inserted into the packaged grouped content, and the equivalence was proven by
diff (0 `on_tick` hunks vs the fixed template; line counts match). Receipts
keep their original import provenance and gain a derivation record. Verified:
52 slayer tests pass; `-VerifyPackage` verified 14008 files / 71 Add-Ons /
10 menu images; `bri-client --check` on the candidate's content passed
("Startup validation passed: 21 maps, 1843 brick definitions"). The prior
stale candidate is preserved as `…preview.1-windows.pre-fix`. Launched by its
`Launch.cmd`.
```

## Notes for Max

- The candidate was re-staged after review: the packaged `server/slayer.rhai`
  and `server/ctf.rhai` now carry both gameplay fixes (surgical update, proven
  equivalent to the fixed-template render; the full import pipeline is blocked
  — see deferred). Confirm the candidate's version string and the packaged
  `server/slayer.rhai` / `server/ctf.rhai` carry the fixes before playtesting.
- The perf paragraph is honest: the probe reproduces the baseline's code, the
  named items carry evidence, and no frame-gain is claimed. A matched GPU/load
  measurement needs an idle machine (Maxwell was actively using the PC).
- Version `v0.5.2-preview.1` is a private-preview stamp, not a release claim.
- PR #515 and main are untouched; the pre-push gate ran on every push.