# 2026-12-28 Full-gate transaction evidence

Scope: `audit/full-gate-corrections`, using the existing gate log
`f0de1a9391dc.log`. No full gate was rerun, and no push, merge, release, or
live content edit was performed.

## Scoped sim correction

- Merge base `96c0ed387f51dcc9d98dec07a35c5428ee13de55` passed the original
  animation target **15/15**. Candidate `f0de1a939` passed **2/15**, with 13
  failures caused by the required-prefix planner error `Multiple operations
  before the last require must be non-equipping inventory transfers`.
- The correction retains the reservation-backed inventory planner. Non-inventory
  required prefixes use independent admission checks, restoring legal sequential
  compositions and predictable invalid-target rejection. This is not a general
  transaction or rollback mechanism.
- The new active regression
  `required_composition_rejects_invalid_target_before_effects` remains in the
  test suite. No existing test was ignored or weakened.

## Late-cue known-defect evidence (not active)

The exact runnable fixture patch is retained separately at
`docs/progress/2026-12-28-late-cue-reproducer.patch`. It adds the
`cmd_body_cue_fail` fixture, registers that command, and appends
`required_composition_late_cue_failure_reproducer` to
`crates/sim/tests/authoritative_animation_completion.rs`. It is not applied to
the active test suite.

From a clean checkout of the original revision, with this evidence file available
at the repo-relative path above, reconstruct and run it with:

```sh
git apply --check --recount --cached docs/progress/2026-12-28-late-cue-reproducer.patch
git apply --recount docs/progress/2026-12-28-late-cue-reproducer.patch
cargo test --locked -p bri-sim --test authoritative_animation_completion required_composition_late_cue_failure_reproducer -- --exact --nocapture
```

Recorded baseline and candidate output for that same fixture: both revisions
failed at the first snapshot-equality assertion, with identical before/after
snapshot hashes across revisions. The snapshot comparison showed archetype 9
before the call versus archetype 8 after it; later assertions were not reached.
The cue-budget error was expected, but this is evidence of a pre-existing lack
of atomicity for late non-inventory effects, not a passing atomicity claim.

## Verified scoped tests

`cargo test --locked -p bri-sim --test authoritative_animation_completion --test required_operations`

- Animation target: **16 passed, 0 failed, 0 ignored** (the original 15 plus the
  new invalid-target regression).
- Required-operations target: **6 passed, 0 failed, 0 ignored**.
