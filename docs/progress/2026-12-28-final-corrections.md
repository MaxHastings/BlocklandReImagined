# 2026-12-28 Targeted final corrections

Scope: `audit-final-corrections` at `03034fecf`, following the independent
review of `e2461b8d0`. No merge, release, install, push, GPU benchmark, or
interactive playtest was performed. The original `first-principles-audit`
worktree was not edited.

## Corrections

- **Quota admission:** multi-brick wrench copies now carry accepted pending
  per-owner environment/item deltas and a pending static-item delta. Later
  bricks in the same batch cannot consume the same final slot; batched physics
  publication is unchanged.
- **Audio decoding:** `DecodeBudget` bounds initial allocation and every output
  append by decoded bytes and/or duration. Add-On sounds use the existing clip
  limits, music uses its duration limit, and the bank uses remaining resident
  budget. The separate scratch allocation was removed.
- **Gate receipts:** Add-On files contribute relative paths and SHA-256 hashes
  to gate inputs, so Add-On-only and same-size/mtime-preserving edits invalidate
  reused passes. Complete Add-On path records are sorted after traversal so
  filesystem-dependent `os.walk` ordering cannot change gate inputs.
- **Slayer/CTF:** the Slayer stale-clock regression now expires a timed round
  before a real fly-through. CTF stores the carrier transform on pickup and
  refreshes it while carried; a disappeared carrier's flag drops at the last
  known transform instead of being sent home. Legacy entries without a
  transform retain the bounded home recovery path.
- **Map audio:** refresh is staged, admission-checked, and committed as a map +
  rules directory transaction with in-process failure rollback. Failed refresh
  leaves the seed unchanged and retryable; crash/power-loss atomicity is not
  claimed.
- **Reproducibility:** exact Slayer and CTF Git patches are tracked under
  `overrides/`, with a test that applies them to their pinned original revisions
  (including CTF base `03034fecfcca03cdaa04cf8b3766d6f2718e2983`) and compares
  the resulting templates byte-for-byte. No generated original content was
  committed.

## Verification

- `python tools/test_gate.py`: 60 passed.
- `python tools/test_derived_overrides.py`: 1 passed.
- `cargo test -p bri-audio --test wav_headers --locked`: 3 passed.
- `cargo test -p bri-audio --lib --locked`: 52 passed.
- `cargo check -p bri-audio-import --locked`: passed.
- `cargo test -p bri-audio-import --bin bri-audio-import --locked`: 7 passed.
- `cargo test -p bri-sim --test advanced_duplicator --locked`: 24 passed,
  including cumulative environment/item and static-item regressions.
- Full importer library run at `93bfa8631`, before transaction hardening: 89 passed.
- `cargo test -p bri-addon-import --test slayer --locked`: 53 passed.
- `cargo check -p bri-sim -p bri-addon-import -p bri-package-runtime --locked`: passed.
- `cargo clippy -p bri-sim -p bri-audio -p bri-addon-import --lib --tests --locked -- -D warnings`: passed.
- `cargo clippy -p bri-audio-import --bin bri-audio-import --locked -- -D warnings`: passed.
  The combined lint including `bri-audio-import`'s test binary additionally
  reports two pre-existing warnings in untouched `src/main.rs` (`items_after_test_module`
  and `cloned_ref_to_slice_refs`); they were not changed in this correction batch.
- `cargo clean -p bri-addon-import` was used before Slayer/CTF tests because
  nested port templates are embedded and do not reliably trigger rebuilds.
  Rust formatting and `git diff --check` were also run; no full workspace or
  release gate was claimed.

## Independent evidence and follow-up

Dot independently observed the actual `24/24` advanced-duplicator test output
and reviewed the source hunks for cumulative quota admission and audio decode
budgets. Those observations are retained as independent review evidence for
commit `93bfa8631`; no scale benchmark was rerun. The follow-up gate regression
forces reverse nested traversal and checks deterministic Add-On path records.

## Map-audio transaction hardening

- Backup containers are unique and persisted until explicit cleanup. Rollback
  returns installed directories to staging before restoring originals; it does
  not recursively delete either side. Recovery errors include the failing paths.
- Staged and destination paths must be real, non-link directories, and
  transaction paths must not overlap.
- `cargo test -p bri-addon-import --lib map_audio::tests --locked`: **5 passed**,
  including actual second-install failure/restoration, recovery-failure
  reporting with backup recovery, unsafe path guards, and existing refresh tests.
- `cargo check -p bri-addon-import --locked` and
  `cargo clippy -p bri-addon-import --lib --tests --locked -- -D warnings`: passed.
- This is in-process rollback only. Power loss between renames, external path
  mutation, and post-commit backup cleanup failures are not automatically
  crash-atomic/recovered. Cleanup errors are returned explicitly as a committed
  transaction with cleanup failure and require manual inspection. No full suite
  or scale benchmark was rerun for this follow-up.

## Override checkout line-ending correction

- Preserved the existing `.gitattributes` rules and appended LF pins for
  `overrides/*.patch` and the exact Slayer/CTF template paths. No broad
  renormalization or global Git config change was made.
- `tools/test_derived_overrides.py` now uses index blobs for attributes, patches,
  bases, and expected templates, runs both `core.autocrlf=false` and `true`, and
  includes Git stdout/stderr in failures. `python tools/test_derived_overrides.py`:
  **1 test, 4 subcases passed**.
- A temporary-index `checkout-index` verification with local
  `core.autocrlf=true` materialized only the attributes, two patches, and two
  templates. All four payload files were LF and matched their Git blobs; both
  actual patch applications passed byte equality. A shared-clone attempt was
  abandoned because this worktree's existing alternates/packed refs are not
  clone-safe; the temporary-index checkout was used instead.

## Required-prefix selected-take correction

- The selected-held-item baseline failed with `A required inventory batch
  cannot unmount the held item`. The planner now follows selected slot
  clearing and reserves cumulative command-event admission using the
  runtime's exact selected-take event count. Equipped grants and other
  non-inventory prefixes remain refused; deferred notifications and arbitrary
  world/callback rollback are not claimed solved.
- `selected_take_event_count_matches_real_event_delta`: ordinary, kept-left,
  and dual-hand unmount deltas passed (2, 4, and 3 events respectively).
- `selected_held_item_trade_and_failed_replacement_are_atomic`: valid selected
  trade, unknown later replacement, near-full double-take failure, and exactly
  fitting double-take success passed with inventory/selection/image/drop/
  notice/charge assertions. The existing unmounted/shared-slot control also
  passed. Full `item_hooks`: **18/18 passed** with four build jobs.
- Remaining limits: equipped grants, deferred non-inventory notifications,
  and arbitrary world transaction rollback are outside this scoped correction.
  No production package or reference was changed.

## Coverage and remaining limits

The ledger now reports its actual inventory: 1,054 reviewed files and 489,971
shipping lines, with 571 test/harness files outside full-read scope. It no
longer claims full-line coverage; `ui-screens/options.rs` and `wrench.rs` are
explicit partial reads, and other reports retain stale-line-count notes.

The Slayer source/core and grouped co-located layout still prevent a fresh
end-to-end import regeneration. No packaged content was regenerated or
repackaged in this worktree. Full v20 fidelity, million-brick performance,
interactive playtest acceptance, and the complete alpha contract remain open.
