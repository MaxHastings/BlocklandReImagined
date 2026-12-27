# Review: content-addon-import-1

Slice: `crates/addon-import` — the legacy Add-On importer (`bri-import-addon`),
the glTF importer (`gltf`), the ports/porting machinery and the import report.

## 1. Intent

One shipped command turns a player's legacy Blockland Add-On (zip/folder) or a
Blender glTF model into a native package directory plus an honest report:
Torque data is read (never executed), lowered through the same importers the
vanilla packs use, and everything a script run would know is reported as
`needs_behaviour` with the source location. Ports are verified native rewrites
of specific script functions, matched by regex patterns against each copy's own
bodies and checked before any file is written ("all or nothing"). From scratch
I would keep: the read-never-run boundary, per-copy pattern capture, the
worst-of item coverage model, and the report-as-evidence design. The design is
broad but coherent; the findings below are mostly failure-recovery and
ordering defects, not a wrong architecture.

## 2. Findings

### [bug][medium][confirmed] `map-audio refresh` commits before it checks, and a failed refresh cannot be retried — `crates/addon-import/src/map_audio.rs:98-125`

`refresh` runs `export` (line 98), which writes `assets/weapons.json`, the clip
files and the rules folder (`:539-549`, `:588-609`), then writes the updated
`package.json` with the companion attached (`:116`), and only then runs the
native admission check and bails on failure (`:117-125`). A seed whose rules
fail admission is left: manifest naming a companion the runtime refuses,
weapons.json present, rules folder present-but-unaccepted. Retry is
impossible — `export` bails "must not overwrite an existing native sound pack"
(`:536-538`) because weapons.json now exists, and the companions guard
(`:111-114`) would also fire. The user's private copy is corrupted with no
recovery path. Root cause: commit-then-validate ordering in a command that
mutates a shipped package. Smallest correct fix: build and admission-check the
rules package in memory (or a staging dir) before writing anything, and write
manifest/report last; on any failure leave the seed untouched. Deletes nothing.

### [bug][low][likely] Scripts are processed in path order, not v20's load order, so "the last declaration wins" picks the wrong copy — `crates/addon-import/src/lib.rs:618-634`, `:1335-1381`

`read_scripts` iterates `cx.src.files` (a `BTreeMap`, path-sorted). Function
bodies (`:619-629`), top-level globals (`:632-634`) and datablock ownership
(`:1343-1379`, "Torque keeps the last declaration") all resolve duplicates by
last-in-path-order. In v20 the load order is `server.cs` first, then each
`exec`ed file in the order written — so an exec'd module loads *after*
server.cs. In the common layout (`Add-Ons/X/modules/foo.cs` exec'd by
`Add-Ons/X/server.cs`), path order puts `server.cs` last and its declarations
win; v20 gives the win to `foo.cs`. An Add-On that redeclares a datablock,
redefines a function or re-sets a global across two files therefore converts
to the wrong copy's fields — converted-data correctness, feeding ports'
captures too. The mechanism is confirmed; a concrete Add-On doing this is
unverified, hence `likely`. Smallest correct fix: order `scripts` by exec
reachability from `server.cs`/`client.cs` (the BFS in `inventory` already
computes the graph; use its order, files first then exec'd) instead of path
order everywhere downstream. Deletes nothing.

### [bug][low][confirmed] `shots.rs` re-strips comment-unaware text that was already stripped string-aware — `crates/addon-import/src/ports/shots.rs:159-164`

`lib.rs:622` builds `code.bodies` with `tscript::without_comments`, which is
quote-aware (`crates/convert/src/tscript.rs:112-153` keeps strings intact).
`shots.rs` then applies its own line-based `uncommented` to those bodies,
truncating every line at the first `//` — including inside string literals.
A body line like `echo("http://x"); %obj.setVelocity(...)` loses everything
after `"http:`, so the `%projectile/%spread/%shellcount` block regex
(`:193-198`), the recoil pattern (`:181-189`) and the `parent::onfire` check
(`:780-783`) can silently miss real code. The module's contract is that a gun
the readers cannot place stops the port; silent code loss degrades that to a
wrong "no shot" reading. `behaviour.rs:194-198` (`owned_body`) has the same
naive split, with smaller impact (emptiness check only). Smallest correct fix:
delete `uncommented` and read `bodies` as given (they are already stripped);
drop the per-line split in `owned_body`. Deletes the duplicate stripper.

### [bug][low][confirmed] Scatter placements file is read without the path checks used everywhere else — `crates/addon-import/src/gltf/map_scatter.rs:114`

`instances` comes from the glTF scene's `bri_scatter` extras and is joined
onto the glTF's folder with no component check: `"instances": "../../../x.bin"`
reads any file. The rest of the slice hardens exactly this — `export.rs:63-73`
(Normal components only), `map_audio.rs:36-50` (canonicalize + inside root),
`map_decals.rs:122` (no `/` or `\` in picture names), `source.rs:47-53`
(refuses `..`). A crafted placements file that happens to decode would have
its bytes embedded into the bundle. Self-import threat model keeps this low,
but the inconsistency is the finding. Smallest correct fix: apply the same
`bri_package::path::problem`/Normal-component check to `file` before reading.

### [bug][low][confirmed] `refresh` panics on a malformed seed package — `crates/addon-import/src/map_audio.rs:97`, `:105-106`, `:147`

`manifest["provides"].as_array().unwrap()`, `.as_object_mut().unwrap()` and
`report["unsupported"].as_array().unwrap()` panic on a hand-edited or corrupt
seed instead of reporting an error. The command is documented to run on a
private copy the user may have touched. Smallest correct fix: `.context(...)`
each; deletes the panics.

### [dead][low][confirmed] Duplicated handles loop — `crates/addon-import/src/ports.rs:800-806`

`for (what, how) in &port.handles { handle(&mut applied.handled, what, how); }`
appears twice, identically, with `applied.replaces` between them. The second
loop is dead (a `BTreeSet` insert is idempotent). Delete lines 804-806.

### [bug][low][confirmed] Top-level-write detection matches inside function bodies — `crates/addon-import/src/lib.rs:1134`, `:1237-1272`

The regex `(?m)^\s*([A-Za-z_]\w*)\.(\w+)\s*=\s*([^;=][^;]*);` allows leading
whitespace, so an assignment inside a function body (`function Foo() {
   SomeItem.uiName = "x"; }`) is reported as "changes a datablock at load" —
a false `unsupported` finding that can later be "resolved" by a port handle.
It also takes only the first match per line, so two writes on one line report
one. Report-only impact. Smallest correct fix: track the reader's top-level
statement context (the `tscript` reader already distinguishes), or at minimum
require column 0 and use `find_iter`.

### [bug][low][confirmed] Decal picture dedup ignores the source folder — `crates/addon-import/src/gltf/map_decals.rs:212-247`

`copied` is keyed by bare picture name and shared between node-borne projectors
(read from `opts.input.parent()`, `:217`) and the `--projector-pictures` set
(read from the JSON file's folder, `:233`). The same filename in both folders
silently reuses the first folder's bytes for the second — the wrong picture
ships. Smallest correct fix: key `copied` by `(folder, name)`.

### [bug][low][confirmed] `event_params` saturating casts silently change script values — `crates/addon-import/src/ports.rs:1483-1491`

`string length` `as u32`, `width` `as i32`, `paintColor default` `as u8`
saturate instead of rejecting: a script writing `paintColor 300` ships 255,
`string 999999999` ships the max. These values come from Add-On scripts
(semi-hostile input) and land in `behaviour.json` brick outputs. Smallest
correct fix: `try_into`/range-check and bail with the field name, as the
rest of the function does for missing numbers.

### [question][low] `.npy` dtype is parsed but ignored — `crates/addon-import/src/gltf/static_lighting.rs:102-119`, `:236-246`

`npy` extracts `descr` and every caller discards it: masks are assumed one
byte per vertex-bit row, vertex maps assumed i32 little-endian. A lane output
with another dtype would be misread silently rather than rejected. The inputs
are generated by this repo's asset lane, so this is a note, not a live bug.

### [question][low] `<b>` under an already-bold face hardcodes size 15 — `crates/addon-import/src/help.rs:50-54`

When the current face already contains "bold", the emitted font is
`"arial bold:15"` — the current size and face are dropped, unlike the
non-bold branch which keeps `{size}`. I cannot verify what Slayer's parser
did here; the internal inconsistency looks unintended.

## 3. Retained exceptions

- `assets/bricks.json` beside `assets/brick-catalog/` looks like two sources
  of truth for the same bricks, but `package-runtime/src/check.rs:567-609`
  exists to cross-check the declarations against the generated catalog, and
  the runtime loads only the catalog. Kept.
- `gltf/mod.rs:1535` `report.height = max.y - min.y.min(0.0)` measures from
  the ground plane, not the lowest vertex; maps use it for the default spawn
  height and bodies get a warning when feet are not at 0. Kept.
- `asset_paths.rs:65-77` flat-path fallback loop: every attempt differs and
  `path::problem` bounds length, so it terminates; it preserves source
  identity when a directory is already claimed. Kept.
- `ports.rs` apply is genuinely all-or-nothing in the common case: rules are
  syntax- and manifest-checked (`rules_package`/`check_rules`, `:1268`,
  `:1292-1329`) before any write; only raw IO failure mid-write can leave
  partial output, and the output dir must be fresh. Kept.
- `lib.rs:1952-1967` drops only the one image whose state exceeds 300 s and
  reports it, rather than failing the whole pack (the documented lpsroo
  Stunt Plane fix). Kept.
- `map_terrain.rs:183-188` non-power-of-two side becomes `next_power_of_two/2`
  with a resample warning; keeps terrain tile streaming bounded at 1024. Kept.
- `static_lighting.rs:21` the magic node name `aa25_pipeline_generated` is
  the asset lane's contract constant, defined once and compared once. Kept.
- `behaviour.rs:344-353` compiles its two regexes per function: the importer
  runs once per Add-On, no per-tick cost. Kept.
- `coverage.rs` worst-of composition and `LEVELS` ordering match the stated
  item-coverage contract; the sort-then-dedup at `:253-254` is correct. Kept.
- `hole_bots.rs:14-20` the `brickToRadius`/`brickToMetric` conversions are
  quoted from Bot_Hole's `support.cs` and pinned by tests. Kept.

## 4. Coverage

Note: the slice's line counts are stale for several files (actual counts are
higher, e.g. `ports.rs` is 1832 lines, `help.rs` 136); every file below was
read to end-of-file.

```
crates/addon-import/src/asset_paths.rs	full
crates/addon-import/src/behaviour.rs	full
crates/addon-import/src/coverage.rs	full
crates/addon-import/src/gltf/brick.rs	full
crates/addon-import/src/gltf/export.rs	full
crates/addon-import/src/gltf/lod.rs	full
crates/addon-import/src/gltf/map.rs	full
crates/addon-import/src/gltf/map_backdrop.rs	full
crates/addon-import/src/gltf/map_decals.rs	full
crates/addon-import/src/gltf/map_environment.rs	full
crates/addon-import/src/gltf/map_regions.rs	full
crates/addon-import/src/gltf/map_scatter.rs	full
crates/addon-import/src/gltf/map_terrain.rs	full
crates/addon-import/src/gltf/map_zones.rs	full
crates/addon-import/src/gltf/mod.rs	full
crates/addon-import/src/gltf/static_lighting.rs	full
crates/addon-import/src/gltf/vertex_lights.rs	full
crates/addon-import/src/help.rs	full
crates/addon-import/src/hole_bots.rs	full
crates/addon-import/src/lib.rs	full
crates/addon-import/src/main.rs	full
crates/addon-import/src/map_audio.rs	full
crates/addon-import/src/player_types.rs	full
crates/addon-import/src/porting.rs	full
crates/addon-import/src/ports.rs	full
crates/addon-import/src/ports/datablocks.rs	full
crates/addon-import/src/ports/settings.rs	full
crates/addon-import/src/ports/shots.rs	full
crates/addon-import/src/reference.rs	full
crates/addon-import/src/report.rs	full
crates/addon-import/src/rtb.rs	full
```

Supporting reads (outside the slice, for verification): `crates/convert/src/tscript.rs:95-164`,
`crates/package/src/path.rs`, `crates/package-runtime/src/check.rs:540-609`,
`crates/addon-import/src/source.rs:20-79`, `crates/weapons/src/lib.rs:4160-4299`,
`docs/STATUS.md:134-253`.