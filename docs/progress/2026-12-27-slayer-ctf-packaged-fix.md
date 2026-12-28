# 2026-12-27 Packaged Slayer/CTF scripts carry both fixes (surgical update; pipeline blockers documented)

Dot rejected the staged `v0.5.2-preview.1` candidate because its packaged
`server/slayer.rhai` / `server/ctf.rhai` predated the branch's two gameplay
fixes (the fixes live in the port templates `crates/addon-import/ports/`,
commits `09a6c3931` and `1d78a69a5`, verified by the 52 slayer session tests).
This note records how the packaged grouped content was brought up to date and
the two pipeline blockers that remain unresolved.

## What was done (surgical update, not a fresh import)

The full import pipeline cannot regenerate these add-ons (blockers below), so
the exact `on_tick` fix hunk from each corrected port template was inserted
directly into the packaged grouped content:

- `content/addons/misc-pack/gamemode_slayer/server/slayer.rhai`: inserted the
  victory-check gate `if !running(g.id) { continue; }` (with its comment) in
  `on_tick`, so the victory/time checks do not run during the fly-through intro
  with the previous round's stale clock. 4713 → 4720 lines.
- `content/addons/misc-pack/gamemode_slayer_ctf/server/ctf.rhai`: inserted the
  `else if f.state == "carried" && player(f.carrier) == () { ... flags.send_home(b); }`
  branch in `on_tick`, so a flag whose carrier is gone is sent home instead of
  staying `"carried"` forever. 859 → 866 lines.

The port templates themselves are unchanged (they already carry the fixes and
are the authoritative source); only the rendered packaged copies were updated.

## Proof of derivation (why this equals what the pipeline would render)

The port `rules/*.rhai` files are `{{placeholder}}` templates; the packaged
`server/*.rhai` are their rendered output. In the diff of packaged-content vs
template, the **only** hunk touching `on_tick` in each file was the +7-line fix
itself — `on_tick` contains no placeholder. After the surgical insert,
`git diff --no-index` of the edited packaged file vs the fixed template reports
**0 hunks in `on_tick`** for both files (all remaining hunks are placeholder
substitutions in other functions, unchanged because the source addon is pinned).
Line counts now match the templates (4720 / 866). So the packaged `on_tick` is
byte-identical to the fixed template `on_tick` modulo line endings (content LF,
template CRLF) — i.e. exactly what rendering the fixed template produces.

## Receipts

Each grouped addon's `import-generation.json` keeps its original import
`files` map and `recipe_sha256` unchanged (provenance) and gains a `derivation`
record: the surgical summary, the new physical file SHA-256, the diff proof, and
the blockers below. New hashes:

- `server/slayer.rhai` `5de6e8f78d5d5ccc1996d9d3d6bd6775ca42c5b337edb5a9c2543bf401bc810e`
- `server/ctf.rhai`   `59336a348782af11b4bb1f300fc94dac135ec62465c5c9bd2b45187ee89dffb3`

## Verification

- 52 slayer session tests pass (`cargo test -p bri-addon-import --test slayer`),
  including the CTF regression `a_carrier_who_disappears_sends_their_flag_home`.
  These exercise the port templates; because `on_tick` has no placeholder, the
  packaged `on_tick` is the same code.
- `bri-addon-check` on the candidate's own packaged add-ons (the shipped files,
  co-located layout) validates both the way the game loads them — manifest,
  files, sounds, HUD bindings, scripts: `gamemode_slayer` and
  `gamemode_slayer_ctf` each report `ok: true` with 0 errors and 0 warnings.
- `bri-client --check` on the worktree content and on the candidate's own
  content both pass: "Startup validation passed: 21 maps, 1843 brick
  definitions" (227 known fallbacks).
- Candidate re-staged with the existing playtest binaries (all five match the
  prior candidate's SHA-256; code unchanged since `6d34df0e3`):
  `tools/package_playtest.ps1 -RepoRoot . -ExecutablePath target/playtest/bri-client.exe
  -Version v0.5.2-preview.1 -ExpectedExecutableSha256 6D31FD09…DB66 -SkipArchive
  -PreviousImportsForPrivatePreview`.
- `dist/BlocklandReImagined-v0.5.2-preview.1-windows` now carries the fixed
  scripts (packaged `slayer.rhai`/`ctf.rhai` hashes equal the source content's).
  `-VerifyPackage` (private-preview mode) verified 14008 files, 71 Add-Ons
  credited, 10 menu images; `--check` on the candidate's content passed.
  Executable SHA-256 unchanged: `6D31FD0988E21CC4468F46A9E7165C619C6A9A00E767646167068A5224EDDB66`.
- The prior (stale) candidate is preserved as
  `dist/BlocklandReImagined-v0.5.2-preview.1-windows.pre-fix` (not deleted: the
  old content is overwritten on disk, so it is not rebuildable; left for Max).

## Unresolved pipeline blockers (NOT fixed — do not treat regeneration as done)

1. **Incomplete decompiled v20 core (input).** The port's `covers` require
   vanilla functions such as `AiPlayer::useRandomTool`. The available core
   (`.research/v20-dso`, 15 `.cs` files) lacks them and the designated v20
   reference (`E:/Downloads/B4v21Launcher/versions/Blockland v20`) is a stripped
   install (16 `.dso` / 13 `.cs` in `base`, no server game scripts). A test
   import confirmed the port does not apply (`applied: false`, reason "this copy
   has no `AiPlayer::useRandomTool`", `needs_behaviour_ported: 0` vs the
   original import's 70, `values: {}`). Regenerating through the importer
   therefore needs a complete decompiled core from a full v20 install.
2. **Grouped co-located layout divergence.** The content tree groups add-ons
   into carrier folders (`content/addons/misc-pack/<id>/{content,server}` +
   `addon.json`) by manual registry surgery on 2026-12-15
   (`docs/audits/no-folder-addons-engine-plan.md`). `tools/addon_bundle.py
   install` writes a flat layout (`content/addons/<id>` + `<id>-rules>`), so it
   cannot update the grouped content the game (`packages-disabled.json` `dir`)
   and the packager (copies all of `content/addons/`) read; running it would
   create a duplicate. Re-wiring the pipeline to emit the grouped layout (or a
   documented regroup step) is still open.

Because of these, the packaged scripts were updated surgically and proven
equivalent to the fixed-template render; a fresh end-to-end import regeneration
remains blocked on the two items above.

## Next

- Direct validation of the shipped packaged scripts is done structurally
  (`bri-addon-check` on the candidate's own add-ons: `ok: true`, 0 errors —
  manifest, files, sounds, HUD bindings, scripts all check the way the game
  loads them). A direct *behavioral* run of the packaged `on_tick` in the
  session harness remains optional: `on_tick` contains no placeholder, so the
  packaged and template `on_tick` are the identical code the 52 tests already
  exercise, and the diff proof shows the packaged file matches the fixed
  template exactly. The stand-in harness defines its own datablock values, so
  a value-matched behavioral scenario would need the real content packs loaded.
- Maxwell's interactive playtest is the acceptance gate
  (`docs/audits/claude-first-principles/playtest-handoff.md`). Matched GPU/load
  perf measurement needs an idle machine; the scale-targeted optimisations need
  the million-brick workload. The audit stays incomplete until those gates are
  satisfied. No merge, no release.
