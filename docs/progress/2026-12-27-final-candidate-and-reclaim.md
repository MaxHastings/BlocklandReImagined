# 2026-12-27 Final candidate staged and audit artifacts reclaimed

The closing step of the first-principles audit on `codex/first-principles-audit`
(PR #531): the playtest candidate is rebuilt from the final source, verified, and
the audit's build artifacts are reclaimed. No merge, no release.

## Final candidate

Rebuilt with the playtest profile from the final source and staged by
`tools/package_playtest.ps1` into
`dist/BlocklandReImagined-v0.5.2-preview.1-windows`:

- Binary reports `v0.5.2-preview.1 (6d34df0e3)` — the final source SHA carrying
  every correctness fix (splash underflow, audio decode, slayer round clock, ctf
  stuck flag, gate receipts). The earlier staged candidate predated these and
  would have playtested a build that crashes on the main menu, so it was replaced.
- Client SHA-256 `6D31FD0988E21CC4468F46A9E7165C619C6A9A00E767646167068A5224EDDB66`.
- Staged with `-SkipArchive -PreviousImportsForPrivatePreview` (the project's
  private-preview mechanism): 1428 native content files (217 MB), 10 Add-On
  folders, 71 Add-Ons credited, 10 reference menu images verified, shader
  compiler 1.8.2502 beside the client.
- Verified: `bri-client --check` on the candidate's own content exits 0 —
  "Startup validation passed: 21 maps, 1843 brick definitions", 227 known
  fallbacks (the documented content-adaptation gaps, not regressions).
- All five executables (bri-client, bri-import-addon, bri-server,
  bri-addon-check, bri-addon-run) are from this build.

The candidate is packaged from `6d34df0e3`, the final source SHA carrying every
code fix. This progress note is a documentation-only follow-up committed after
the candidate; it changes no source the candidate is built from, so the candidate
remains the final build. The exact SHA is recorded in the candidate's
`MANIFEST.json` and its `--version` output.

**Content limitation (disclosed).** This candidate preserves the prior imported
Add-Ons, so the slayer/ctf gameplay fixes — which live in the branch's port rules
(`crates/addon-import/ports/`, verified by the 52 slayer session tests) — are not
active in this candidate's content scripts; they apply when the content pipeline
is next run (the deferred re-wire, `docs/content-regeneration.md`). The engine
fixes (splash crash, audio decode, gate) are in the binary and active. The
splash-crash fix is the critical one: the candidate no longer crashes on the main
menu.

## Disk reclaimed

Measured and reclaimed at this safe checkpoint (no build running; source,
content, saves, the playable `dist/` package and evidence all retained):

- `claude-audit` worktree `target/` (merged, work preserved in git): **42.8 GB**.
- Stale candidate backup (0.84 GB) + `target/debug/incremental` (60.8 GB,
  regenerable incremental cache, no dependent process): **58.3 GB**.
- **Total reclaimed: ~101 GB.** C: free went from ~963 GB to **1053.9 GB**.

Retained for current/follow-up work: `target/debug` deps (31.9 GB) and
`target/playtest` (31.2 GB) build caches, the shared sccache server, and the
playable `dist/` package. The remaining ~63 GB of build caches is reclaimable at
the true final handoff once Maxwell confirms no further builds are needed; it is
not purged now merely to force a full rebuild.

## Commands

- `cargo build --profile playtest --bin bri-client --bin bri-import-addon
  --bin bri-server --bin bri-addon-check --bin bri-addon-run` with
  `BRI_VERSION=v0.5.2-preview.1` — finished, binaries report the final SHA.
- `tools/package_playtest.ps1 -RepoRoot . -ExecutablePath
  target/playtest/bri-client.exe -Version v0.5.2-preview.1
  -ExpectedExecutableSha256 6D31FD09… -SkipArchive
  -PreviousImportsForPrivatePreview` — exit 0.
- `dist/…/bri-client.exe --check dist/…/content <temp state>` — exit 0, 227
  fallbacks.
- `cargo check --workspace` — clean; `bri-client --test launch` — 2 passed.

## Next

Maxwell's interactive playtest is the gate (`docs/audits/claude-first-principles/
playtest-handoff.md`). A matched GPU/load perf measurement needs an idle machine
(the reproduction run was contended); the scale-targeted optimisations need the
million-brick workload. The audit stays incomplete until the playtest gate is
satisfied.