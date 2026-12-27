# 2026-12-27 First-principles audit: reviews, fixes, disposition (PR #531)

The audit branch `audit/claude-first-principles` (PR #531) had only its
scaffolding when this session picked it up: inventory, 22 slice files, the
reviewer brief, and nothing else. This pass executed the audit.

## What changed

- **All 22 slices reviewed.** One read-only reviewer per slice read every
  listed shipping file (~207k lines) and wrote
  `docs/audits/claude-first-principles/review/<slice>.md` with intent,
  findings, retained exceptions and honest per-file coverage. `ledger.tsv`
  now marks all 1,054 shipping files `reviewed`.
- **18 fixes committed** on the branch, each verified by trace and checked:
  trust gate on world-affecting wrench properties, voice mutes and trust
  invites surviving the right resets, volume-membership invalidation, seatless
  ski packs refused, one shared rate-window roll, rider collider resize on
  mount, glTF accessor range-check before allocation, per-save-key state
  files, no lamp console flood, no delete inside the source install, stock
  name table restricted to vanilla, screen flash cleared when leaving first
  person, casing debug trace removed, Tutorial identity by tested check,
  atomic add-on settings, pipeline failure message, dead teardown blocks.
  Every fix that changes behaviour carries a regression test.
- **Disposition recorded** in
  `docs/audits/claude-first-principles/FINDINGS.md`: fixed table, prioritized
  follow-ups with exact locations and smallest correct fixes, and the
  performance phase status.

## Decisions and deviations

- `AGENTS.md` requires GPT-6.3 Astra subagents; that model is not available in
  this deployment, so reviewers ran on the default subagent model. Recorded in
  FINDINGS.md and the PR.
- The content pipeline re-wire (tooling #1/#2: `map_bundle` role gone,
  `bind()` `vehicles` KeyError) is a known documented pause
  (`docs/content-regeneration.md`, 2026-12-15); `AGENTS.md`'s one-command
  bootstrap promise is false until it lands. The audit made the failure
  message actionable and recorded the re-wire as the top follow-up instead of
  attempting it blind.
- The UE2 emitter module (~4,400 dead lines, `seams.md:216`) needs a
  wire-or-park decision from Maxwell; the audit did not delete it.
- Large performance fixes (render dirty flags, quota counters, soup reuse,
  catalog clone removal) are catalogued with locations but **not measured**:
  no matched before/after numbers are claimed in this branch. They are the
  next work package, each to carry its own matched measurement.

## Commands and evidence

Scoped checks per touched crate (fmt, warning-free clippy `--all-targets`,
affected targets): bri-world (19 unit incl. new trust test), bri-sim (lib 564;
tools/vehicles/showcase/playground/item_lifecycle/server_settings/hardening_
session/volume_hooks integration incl. three new tests), bri-motor (17 incl.
new rider test), bri-vehicles (40 incl. new ski test), bri-gltf (3 incl. new
crafted-accessor test), bri-minigames (42), bri-client, bri-net lib (incl. new
save-key test), bri-weapons-import (13 incl. new stock-table test),
bri-addon-import slayer (51), bri-ui runtime_input (incl. new invite test),
bri-convert bin. No full-workspace gate run; this is a scoped pass, not a
full one. Nothing was merged; nothing was hosted- CI triggered.

## What is next

1. The follow-up list in FINDINGS.md, highest first: content pipeline re-wire,
   render kept-layers/vertex-upload fixes, quota counters — then the medium
   performance package with matched measurements.
2. Maxwell's decisions: emitter wire-or-park; `SetVehiclePower` ownership
   asymmetry (v20 fidelity question); resume-position drop on reconnect.
3. Playtest acceptance of the fixed transitions (map change with voice mutes,
   trust invites across servers, screen flash across view toggles) is still
   open — the fixes are code-verified, not playtest-verified.
