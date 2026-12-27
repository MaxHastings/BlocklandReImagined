# Review: tooling (~19,000 shipping lines)

## 1. Intent

This slice is everything the repo runs to produce, verify and ship the game:
setup and content regeneration (`bootstrap.py`, `regenerate_content.py`,
`content_packs.py`, `addon_bundle.py`), the tiered local checks and the push
gate (`check.py`, `gate.py`, the pre-push hook, `clean_targets.py`), the
release pipeline (`release.py`, `release_build.py`, `publish_release.py`,
`sync_release_record.py`, the three workflows, the three packagers), and a
large family of content-generation, audition and independent-audit tools
(ambience, NPC reactions, Rallypack ports, brick/UI/world verifiers, v20
audits, asset generators), plus their unit tests.

From scratch I would keep the two ideas that dominate this slice and that
earn their place: every generated artifact carries a hash-pinned receipt
against its exact inputs (recipes, ports, credits, content snapshots), and
every destructive or publishing step fails closed (refuse non-empty output,
refuse overwrite, verify before publish, v20 read-only). The from-scratch
design would differ in one respect: a single authority per decision. The
slice's real defects are exactly that — the regeneration pipeline's second
source of truth for which packs exist (stale), the Add-On `side` rule
restated in four places, and two "passed" receipts in the gate with
different keying.

## 2. Findings

### [bug] [high] [confirmed] The advertised one-command setup cannot run on the current tree
`tools/regenerate_content.py:841-844`, `tools/bootstrap.py:214`,
`crates/package/base-packages.json` (all 15 rows).

`regenerate()` fails with "Pipeline steps and base packages disagree"
because `STEP_INPUTS` still contains a `map_bundle` step while
`base-packages.json` has no `map_bundle` role (the 14 reference maps moved
to Add-On folders; the Rust side is consistent — `packages.rs` tests assert
exactly 15 packages). `bootstrap.py` calls `regenerate()` unconditionally,
so the AGENTS.md setup command, `release.py` step 1 (content refresh,
`release.py:78-91`) and every "rerun bootstrap to fix missing packs"
instruction fail deterministically — after `reference_view()` has already
copied the whole reference file set into `content/_regeneration/` (heavy
work, then failure). `docs/content-regeneration.md:3-13` acknowledges the
pipeline "must be re-wired" but describes the hazard as resurrecting the
bundle; the actual behavior is a hard error, so the doc understates it.
Root cause: the content restructure updated the package list and the Rust
consumers but not the Python pipeline's step table. Smallest correct fix:
re-wire `map_bundle` to the Add-On map flow (`bri-import-addon map` per
`Map_*` folder, enrich, bake, list) or remove the step from `STEPS` and make
bootstrap report that regeneration is unavailable until re-wired; correct
the doc note either way. What it deletes: the stale bundle-era step
expectation.

### [bug] [high] [confirmed] `worlds`/`tutorial` still demand a `vehicles` pack that no longer exists
`tools/regenerate_content.py:742-745` (`bind()`), `:730-731` (`Pipeline.vehicles`).

`bind()` passes `self.pack('vehicles') / 'vehicles.json'` to
`bind_world_events`, but no package fills the `vehicles` role (removed
2026-12-15, recorded in `docs/content-regeneration.md:454-457`), so
`self.packs['vehicles']` raises `KeyError`; the `vehicles()` method is dead
too. `bind()` runs for both `worlds` and `tutorial`, so even after fixing
the `map_bundle` mismatch above, two of the sixteen pack steps crash —
and `bind_world_events` still requires 7 arguments including that file
(`crates/convert/src/bin/bind_world_events.rs:16-19`). Masked by the first
finding, independent of it. Fix: drop the vehicles argument from `bind()`
(and from the Rust binary's usage or pass a sentinel the Rust side accepts
as "no vehicles"), delete `Pipeline.vehicles`.

### [design] [medium] [confirmed] Two "passed" receipts with different keying; the bare one ignores inputs
`tools/gate.py:994-997` (`already_passed`), `:1202-1203`
(`passed.write_text`), `:755-763` (`record_pass`).

`PASSED_TREES` records are keyed by `gate_inputs` (platform, pinned
toolchain, content fingerprint) and `reusable_pass` honors them, but
`already_passed` first checks a bare `passed/<sha>` file with no inputs.
Scenario: a commit passes; content is regenerated or the reference changes
(the fingerprint moves); the same commit is gated again (rebase, retry,
hook) → the bare receipt says "already passed" and the changed-content
validation never runs. Two places decide the same fact with different
rules. Fix: delete the bare `passed/` fast path (`reusable_pass` already
covers the same-tree case with inputs attached) or key `passed/` by
`gate_inputs` too. What it deletes: the second source of truth.

### [design] [medium] [confirmed] The Add-On `side` rule is restated in three packagers and diverges from the engine
`crates/package/src/library.rs:264-280` (authority) vs
`tools/package_playtest.ps1:159-161`, `tools/package_playtest.sh:122-127`,
`tools/package_mac.sh:149-153`.

The Rust rule returns `None` for a mix of server and client kinds (and for
client code riding a server Add-On) — "no side can load" — and
`bri-addon-check`/package-runtime enforce it. The three packagers
reimplement the rule in PowerShell/sh/Python and have no `None` case:
mixed kinds fall through to `'shared'` and get written into the shipped
`packages.json`. An Add-On the engine rejects would be packaged as a
valid shared Add-On. Today only `-StressLab` entries go through this path,
so the exposure is small, but each packager comment claims "same rule" /
"keep in step", which is exactly the duplication that drifts. Fix: have
the packagers derive `side` from the engine (the shipped
`bri-addon-check` already computes it) or refuse mixed-kind Add-Ons
locally; delete the three copies.

### [bug] [low] [confirmed] Standalone `install` misses duplicate ids inside one ZIP
`tools/port_addon.py:428-433`.

`install_zip` computes `known` once before swapping and checks each new
folder's id against it, but never against the other folders in the same
ZIP: `port_addon.py install` with a ZIP holding two folders that both
declare `id: weapon_a` installs both, and the game would load two Add-Ons
with one identity (the exact failure the check exists to prevent). The
build path catches this via `verify_identity`, but the `install`
subcommand (`:570-574`) does not. `test_port_addon.py` covers only the
across-ZIP clash. Fix: also reject repeats within `folders` (or update
`known` as folders are staged).

### [design] [low] [question] Lock reclaim does not stop the original holder
`tools/gate.py:440-447` (reclaim), `:1039-1044`, `:550-563`.

The lock is reclaimed after 10 minutes without a heartbeat (or a dead
holder), but the suspended original process — laptop sleep, a stalled CI
step — resumes and keeps running `prepare_worktree`/`trim_target`/builds in
the same gate worktree and target dir that the reclaiming run is now using.
`tree_intact` and the worktree's own checks may catch the collision late;
two runs can still interleave `git checkout --force` and `shutil.rmtree`
in the same folder. Rare (needs a >10 min suspension), but the failure
mode is corrupt gate state, not a clean error. Fix: re-check `lock.owned()`
before each destructive step and abort when the lock was taken; deletes
nothing.

### [design] [low] [confirmed] `addon_closure --apply` deletes manifest-named files without bounding them
`tools/addon_closure.py:316-319`.

`prune_package` unlinks `assets/<name>` for every `file` string the
weapons/presentation manifests name. A crafted or corrupted manifest
(`"file": "../../outside.png"`, or an absolute path) deletes files outside
the package. The inputs are a modder's own packs, so severity is low and
the tool is dev-only — but every other tool in this slice that unpacks or
deletes by manifest name bounds the path (`ci_content.verify`,
`verify_brick_materials.inside`, `port_addon._safe_name`), so this is the
odd one out. Fix: resolve each target and require it under `assets` before
unlinking.

### [dead] [low] [confirmed] Dead detail-layer code in the ambience builder; one-off tools pinned to the owner's PC
`tools/build_map_ambience.py:191-193,235`; `tools/rule_workshop_content.py:17-18`;
`tools/prepare_map_ambience_playtest.py:131,135-136`.

`detail_rows` is built from an empty list and then indexed in the clip loop
(`detail_rows[key]`) — unreachable leftover from the removed details layer
(`selection()` never returns detail entries). `rule_workshop_content.py`
is pinned to the v0.1.15 release and one SHA-256 for a documented
disposable experiment; `prepare_map_ambience_playtest.py` hardcodes
`E:/Downloads/...`, `S:/SteamLibrary/...`, `C:/Users/Maxwell/...` and a
v0.4.1 seed. These shipping files run on exactly one machine and no longer
describe current releases. Keep them only as explicitly marked history (or
delete); the dead `detail_rows` should go regardless.

### [bug] [low] [likely] `bootstrap.py` crashes on a Cargo.toml without `rust-version`
`tools/bootstrap.py:70-71`.

`re.search(...).group(1)` raises `AttributeError` instead of the intended
"install these first" report if the workspace manifest ever drops
`rust-version`. The file has it today, so this is latent; fix with a
fallback message.

## 3. Retained exceptions

- **Pre-push hook runs `origin/main`'s `gate.py`, not the local copy**
  (`gate.py:1789-1806`): a locally edited gate cannot bypass itself; the
  hook stays enabled per policy. Earns its place.
- **`Gate-Allow-Undo` / `Revert ` / `Reapply ` skips** (`gate.py:311-314,
  200-207`): intentional-undo escape hatch, documented, forgeable only by
  someone who could already push. Keeps.
- **History window of 4 days / 200 commits** (`gate.py:66-67`): bounded
  cost for the stale-tree check; older undos are out of scope by design.
- **`oversized_blobs` exempting `crates/` paths from the target/ rule**
  (`gate.py:305`): source trees legitimately contain `target`-named dirs;
  the 25 MiB blob cap still applies. Keeps.
- **`prune_stale_artifacts` / `trim_target` deleting old test executables**
  (`gate.py:612-657`): destructive but confined to the gate's own target
  dir, motivated by a recorded 296 GB incident; cargo relinks what it needs.
- **`clean_targets.py` dry-run default, keep rules, target-only rmtree**
  (`clean_targets.py:80-112`): guarded destructive operation matching
  AGENTS.md's disk policy; never touches source or the main checkout.
- **Packagers refusing to overwrite an existing release folder/zip, and
  rolling back partial output** (`package_playtest.ps1:389-393,444-452`,
  `package_playtest.sh:280-282,336-341`, `package_mac.sh:231-233`): the
  right shape for a shipping step.
- **`ci_content` zip-slip guards, per-file hash manifest, draft-only
  upload, published-refusal** (`ci_content.py:137-146,193-228`): private
  content stays private; snapshot integrity is checked byte-by-byte.
- **Docs-only push skip in `gate_commit`** (`gate.py:1303-1306`): excludes
  `crates/` (the net build script counts protocol-changes/*.md), so the
  one doc path that matters stays gated.
- **CI bot push to main from `sync_release_record.py`** (ungated): validated
  to touch only the generated `<!-- latest-release -->` block of
  `docs/STATUS.md` (`sync_release_record.py:54-62`), and gate.py itself
  would skip it as documentation. Acceptable exception to the hook policy.
- **Gate content-check rewriting `content/addons` through the junction**
  (`gate.py:1078-1088`, `CONTENT_DERIVED`): documented, serialized by the
  lock, and the fingerprint deliberately excludes what the check rewrites.
- **The rhai policy scripts** (rallypack, p90, ambience, NPC reactions):
  content-owned policy with bounded state (one pending cue per bot, fixed
  queues, no per-tick allocation beyond the queue); they are data/policy,
  not engine mechanics, and match the "Add-Ons can change the game through
  generic hooks" decision.
- **`test_gate.py`'s git-repo fixtures and retry/flaky reporting**: tests
  exercise real functions (receipt reuse, shard math, crash naming, corpus
  coverage validity) rather than mirroring names; the flaky-retry path
  reports rather than hides, per policy.

## 4. Coverage

One line per file; `full` means read end to end with the Read tool.

```
.github/workflows/linux-release-asset.yml	full
.github/workflows/mac-release-asset.yml	full
.github/workflows/release.yml	full
tools/Launch-Playtest.ps1	full
tools/addon_bundle.py	full
tools/addon_closure.py	full
tools/analyze_bot_audio.py	full
tools/analyze_bot_match.py	full
tools/audit_v20_fields.py	full
tools/audit_v20_poses.py	full
tools/audit_v20_prefs.py	full
tools/bootstrap.py	full
tools/brick_reference.py	full
tools/build_map_ambience.py	full
tools/build_npc_reactions.py	full
tools/build_rallypack.py	full
tools/build_rallypack_p90.py	full
tools/check.py	full
tools/check_docs.py	full
tools/check_format.py	full
tools/check_windows_imports.py	full
tools/ci_content.py	full
tools/clean_targets.py	full
tools/compare_v20_references.py	full
tools/compile_model.py	full
tools/content_packs.py	full
tools/drive_route.py	full
tools/export_map_ambience_review.py	full
tools/fetch_dxc.py	full
tools/fetch_shader_compiler.ps1	full
tools/fixture_copies.py	full
tools/gate.py	full
tools/generated_addons.py	full
tools/imported_addons.py	full
tools/inspect_interior_lights.py	full
tools/inventory_vanilla.py	full
tools/launch_playtest.sh	full
tools/make_commando_sounds.py	full
tools/make_playground_assets.py	full
tools/make_showcase_icons.py	full
tools/make_showcase_sounds.py	full
tools/make_steel_ball_assets.py	full
tools/map_ambience/ambience.rhai	full
tools/map_ambience/approvals.py	full
tools/map_ambience/original-overlay.rhai	full
tools/map_ambience/original_policy.py	full
tools/map_ambience/processing.py	full
tools/map_ambience/sources.py	full
tools/npc_reactions/reactions.rhai	full
tools/package_guides.py	full
tools/package_mac.sh	full
tools/package_playtest.ps1	full
tools/package_playtest.sh	full
tools/port_addon.py	full
tools/prepare_brick_audio.py	full
tools/prepare_map_ambience_audition.py	full
tools/prepare_map_ambience_details.py	full
tools/prepare_map_ambience_followup.py	full
tools/prepare_map_ambience_playtest.py	full
tools/prepare_tool_swishes.py	full
tools/publish_release.py	full
tools/rallypack/rallypack.rhai	full
tools/rallypack_bot_use.py	full
tools/rallypack_p90/p90.rhai	full
tools/regenerate_content.py	full
tools/release.py	full
tools/release_build.py	full
tools/release_credits.py	full
tools/render_bot_match.py	full
tools/rule_workshop_content.py	full
tools/setup_ci_gpu.ps1	full
tools/shader_compiler.ps1	full
tools/sky_shading_verify.py	full
tools/sync_release_record.py	full
tools/test_addon_closure.py	full
tools/test_analyze_bot_match.py	full
tools/test_check.py	full
tools/test_ci_content.py	full
tools/test_docs.py	full
tools/test_drive_route.py	full
tools/test_gate.py	full
tools/test_generated_addons.py	full
tools/test_imported_addons.py	full
tools/test_inspect_interior_lights.py	full
tools/test_map_ambience_approvals.py	full
tools/test_map_ambience_original_policy.py	full
tools/test_map_ambience_package.py	full
tools/test_map_ambience_sources.py	full
tools/test_package_mac.py	full
tools/test_port_addon.py	full
tools/test_preview_packaging_guard.py	full
tools/test_publish_release.py	full
tools/test_rallypack_bot_use.py	full
tools/test_regenerate_content.py	full
tools/test_release_build.py	full
tools/test_release_coordinator.py	full
tools/test_release_credits.py	full
tools/test_release_package_defaults.py	full
tools/test_tool_swishes.py	full
tools/verify_brick_conversion.py	full
tools/verify_brick_materials.py	full
tools/verify_effect_bindings.py	full
tools/verify_ui_pack.py	full
tools/verify_world_conversion.py	full
```