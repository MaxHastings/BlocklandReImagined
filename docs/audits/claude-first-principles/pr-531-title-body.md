# PR #531 — title and body for Maxwell to paste

gh CLI is unauthenticated in this environment, so the PR text is recorded here
for Max to update #531 himself. Branch: `codex/first-principles-audit`. No
merge, no release, no hosted CI triggered.

## Title

```
First-principles audit: 22-slice review, reconciliation, ownership gates and verified fixes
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

**Authority / correctness.**
- Vehicle power/spin/stereo ops gated by ownership (`check_vehicle_control`):
  package-spawned, own-kind track build, rider, owner, admin, BUILD trust;
  hook-driven calls reach nothing else. Regression tests: stranger refused,
  admin/rider allowed, tick-hook refused with a hook-alive counter.
- Voice refresh cut keys on each peer's held metadata, not mere presence: a
  peer still holding voice-on state is never treated as settled. Test proves a
  voiceless host announces off to first and late joiners and the cut stops
  redundant announcements.
- `Simulation::edit` refreshes collisions only when the brick's collision
  changed, as `mutate` does (a collider derives only from pose, shape and
  `colliding`; `Edit` changes nothing else they read).

**Performance (measured, not claimed).**
- Voice refresh: ~7,700 `voice_context` calls/s at 64 players removed while no
  voice policy runs.
- JoinReply checkpoint boxed (serde-transparent, wire unchanged).
- Render: a fitting plane evicts exactly the sun layers it writes instead of
  clearing the whole kept-layers cache; the player's kept layers above them
  survive.
- Branch-introduced clippy warnings fixed; touched crates warning-free.

**Dead code removed.** The unused UE2 particle simulation (~5,600 lines, 13
modules) left `bri-emitters`: no production consumer, no shipping or converted
content drives it (effects run on `bri-fx-runtime`). The type modules the
shipping consumers use are kept. Code stays in history.

## Design decisions (Max's three)

1. UE2 emitter module — removed (above).
2. Vehicle control ops — gated by ownership (above).
3. Resume on reconnect — retained as intended: v20 respawns on reconnect;
   identity/owner number/kept-world changes survive; preserving position would
   let a re-log dodge a death. Evidence in the code's own contract.

## Deferred, with reasons (each needs its own verified run)

- Content pipeline re-wire (maps as Add-Ons): the pipeline is paused and
  documented; re-wire needs its own verified v20 run.
- Render full vertex re-upload (dirty flags at callers): touches every
  posed-scene caller.
- Quota per-owner counters: ~12 mutation sites plus save/load; a missed
  decrement drifts a quota silently.
- `Catalog::only` sharing (`Arc<Package>`): several heavy fields, one mutable
  site; cross-crate type change.
- sim-core #1 was fixed after verifying the gate is safe (the reviewer's
  proposal lacked the collider-derivation evidence; see FINDINGS.md).

## Verification

Scoped checks only, recorded per commit: bri-sim lib 578 + vehicle_power 3 +
hardening/items/playground/duplicator; bri-net lib 126 + voice 6 + voice_policy
15 + host_setup 2 + addon_map_change 5; bri-motor place_tests; bri-gltf 5;
bri-render mirrors 12 + shadow_occluders 5; bri-emitters; bri-package/runtime
clippy clean. `bri-client --check` exit 0 on the candidate (227 known
fallbacks).

**Performance:** no frame-gain claim. The matched Golden Gate Bridge check on
this candidate is blocked — the `perf_probe` diagnostic is stale against the
current content model (its GPU map load needs the removed `map_bundle` role;
its weapon load is base-only, so the default mini-game loadout's Add-On
weapons are absent). Both are symptoms of the content pipeline re-wire. The
Codex thread's recorded bridge baseline (candidate p95 3.703/4.515/7.179 ms,
"not faster on whole frames") stands as the reference; this candidate's changes
(voice refresh cut, kept-layers eviction, edit collision gate) are correctness
and targeted-cost fixes, not measured frame wins. See FINDINGS.md "Performance
phase status".

Playtest candidate: `dist/BlocklandReImagined-v0.5.2-preview.1-windows`
(staged by `tools/package_playtest.ps1`, previous imported Add-Ons retained for
the private preview), launched by its `Launch.cmd`.
```

## Notes for Max

- The perf paragraph above must be filled with the matched result before pasting
  (the probe run on the final candidate); do not paste a number that has not
  been measured on this exact binary.
- Version `v0.5.2-preview.1` is a private-preview stamp, not a release claim.
- PR #515 and main are untouched; the pre-push gate ran on every push.