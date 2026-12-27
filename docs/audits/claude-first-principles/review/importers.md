# Review: importers (Torque DTS / content conversion tooling)

## 1. Intent

These crates convert the read-only Blockland v20 installation (and recovered
TorqueScript) into native content packs offline: bricks/BLB, DTS/DSQ shapes,
DIF interiors, TER terrain, missions, audio, UI, weapons, vehicles, weather,
effects, avatars, foliage. Nothing here links into the runtime game dependency
graph (settled: "Torque readers/conversion tooling stay outside"), scripts are
never executed, and every pack carries SHA-256 provenance plus an independent
verifier. From scratch I would design: one shared string-aware TorqueScript
reader, per-domain lowering, evidence-gated outputs, and a single
validate-before-write output guard. The slice achieves most of this; the
findings below are where it deviates.

## 2. Findings

### [bug] [medium] [confirmed] `environment_pack` deletes its output and can delete inside the source install
`crates/convert/src/bin/environment_pack.rs:34-36` — `if out.exists() { std::fs::remove_dir_all(&out)?; }`, and
no check anywhere in `main` that `out` is outside `args[0]` (the Steam install). Every other tool in this
slice refuses an existing output and canonicalizes parent vs. root
(`crates/ui-import/src/lib.rs:102-130`, `crates/convert/src/bin/brick_material_bundle.rs:55-78`,
`crates/weapons-import/src/lib.rs:664-680`). Running
`environment_pack <install> <install/some-folder>` deletes that folder inside the read-only installation,
violating the AGENTS rule that the install is never written. Scenario: a typo in the output argument while
the install argument is the Steam directory. Smallest correct fix: reuse the `output_destination`-style guard
(canonicalize parent, reject `starts_with(root)`, require a fresh directory) instead of `remove_dir_all`;
deletes the destructive path and the asymmetry with the rest of the slice.

### [bug] [medium] [confirmed] `stock::declare` applies the name table to Add-On images, contradicting its own doc
`crates/weapons-import/src/stock.rs:11-16` promises "This table is the only name list left; it applies to the
vanilla import only, so an Add-On image never picks up stock behaviour by sharing part of a name." The call
site `crates/weapons-import/src/lib.rs:852` runs `declare` over the whole pack, which includes every
community Add-On definition pulled in from `Weapon_/Item_/Projectile_/Vehicle_/Emote_` zips
(`crates/weapons-import/src/lib.rs:742-787`). `on_fire` matches any image whose name contains `keyimage`
(`stock.rs:194`), and `sport` matches substrings `football`/`soccer`/`dodgeball`/`basketball`
(`stock.rs:201-211`). A community image named e.g. `MyFootballImage` silently receives stock throw speed,
keys and ball class, and an addon `...KeyImage` receives `OnFire::Key`. Root cause: no origin filter.
Smallest correct fix: pass the set of core-root/core-script definition names into `declare` and apply the
table only to those, or fix the doc to state that name collisions are honored as Torque honors them
(a same-name datablock override is faithful; a *substring* match is not — keep exact matching for the
table). What it deletes: the gap between the documented invariant and the code.

### [bug] [medium] [likely] brick catalog silently drops guarded/nested datablock declarations
`crates/convert/src/catalog.rs:113-175` — `declarations()` only recognizes `datablock fxDTSBrickData` at
brace depth 0 (line 114); a declaration inside `if(!isObject(X)) { ... }` or a function body is skipped
with no record and no diagnostic. The rest of the ecosystem says guarded declarations exist:
`crates/ui-import/src/torque.rs:4-6` makes guards transparent "because v20 defines its standard profiles
that way", and `crates/convert/src/effect_script.rs:127-131` emits "conditional datablock declarations
require explicit adaptation" for exactly this case. Scenario: a community Add-On guards its brick
datablock; the brick vanishes from the catalog, and `import_saves` later reports an unknown brick with no
cause. Impact is likely (I could not confirm a real guarded brick declaration inside the reference — the
install is off-limits), the code path is confirmed. Smallest correct fix: when `depth > 0` and a
`datablock fxDTSBrickData` token is seen, push a diagnostic (effect_script's pattern), or treat
`if(!isObject(...))` guards as transparent like ui-import; deletes the silence.

### [design] [medium] [confirmed] nine independent TorqueScript readers with divergent hostile-input semantics
Lexers: `crates/audio-import/src/tscript.rs`, `crates/convert/src/catalog.rs:23`,
`crates/convert/src/tscript.rs:155`, `crates/ui-import/src/torque.rs:182`. Regex extractors:
`crates/fx-import/src/main.rs:145-148`, `crates/vehicles-import/src/main.rs:35-37`,
`crates/weapons-import/src/lib.rs:125-128`, `crates/weather-import/src/main.rs:85-104`,
`crates/events-import/import_events.py:6-12`. Concrete divergences I traced:
- `vehicles-import/src/main.rs:37` strips `//[^\n]*` from the whole script *before* parsing, so `//` inside
  a quoted field value (a URL, a path) is destroyed; `weapons-import` uses the string-aware
  `bri_convert::tscript::without_comments` (`lib.rs:124`) instead.
- The regex datablock body `\{([^{}]*)\}` (fx, weapons) and the non-greedy `(.*?)\};` (vehicles) both
  truncate at a nested `datablock` declaration or a brace inside a string; the lexer-based readers do not.
- Field-value regexes break on `;` inside quoted strings; the lexers do not.
- Coercion differs per importer with different failure modes: `vehicles` `number()` evaluates `"28 * 90"`
  (`lib.rs:14-23`), `weapons` `num()` silently defaults on any non-numeric (`lib.rs:28-30`), `weather`
  errors on non-literals (`main.rs:89-92`). Same authored field, three outcomes.
Root cause: each importer grew its own reader. Smallest correct fix that respects the settled boundary:
keep all of it offline, but converge the regex extractors on `bri_convert::tscript`'s string-aware
tokenizer (already a library dependency of weapons-import), leaving per-domain default/coercion tables.
What it deletes: four ad-hoc lexers/regex pairs and the `//`-in-strings bug class.

### [bug] [low] [confirmed] `map_bundle` leaves a half-written bundle when it fails at the end
`crates/convert/src/map_bundle.rs` writes scene JSON, textures and baked lightmaps into `output` as it goes
(`:272`, `:280`, `:365`, `:408`, `:465-468`) and only fails afterwards on unresolved textures
(`:476-480`). The project already holds the opposite standard in the same slice: `environment.rs:330-367`
validates every resource before writing, with a test asserting "refusal wrote partial resources: 0"
(`environment.rs:507-511`), and `audio-import/src/main.rs:131-138` stages into a `.partial` sibling then
renames. Scenario: a map naming a texture nobody shipped — the operator is left with a bundle directory
that looks converted but is incomplete, and must discover it by reading the error. Smallest correct fix:
collect `unresolved` during the pass and bail before `create_dir_all(output)`, or stage-and-rename like
audio-import.

### [bug] [low] [likely] foliage pack emits one texture id per node
`crates/foliage-import/src/main.rs:79-86` pushes a `Texture` per foliage node with a fixed id
(`v20.foliage.texture.grass` / `.foliage`). Two replicators using different images produce two entries with
the same id and different files; any id-keyed consumer collapses them to one. Today's scope is one image per
class (verified: `ensure!` restricts to Map_Bedroom, `:52-55`), so it works; the second grass image breaks
it silently. Fix: derive the id from the source path or hash.

### [dead] [low] [confirmed] unreachable duplicate `~/` branch
`crates/weapons-import/src/lib.rs:71-73` — the second `else if let Some(rest) = p.strip_prefix("~/")` is
unreachable; line 57 already handled that prefix. Delete.

### [dead] [low] [confirmed] unreachable `None` precipitation arm
`crates/convert/src/bin/environment_pack.rs:434-467` — `Some(texture(...)?.with_context(...)?)` already
unwraps to `Some`, so the `None => None` arm at `:465` is dead. Collapse to `Some(Precipitation { ... })`.

### [question] [low] unbounded reads of trusted-but-possibly-corrupt inputs
- `crates/audio-import/src/vfs.rs:240` — `Vec::with_capacity(f.size() as usize)` trusts the zip
  central-directory size before any bound; a corrupt archive can request a huge allocation. `convert_root`
  bounds members (`convert_root.rs:327-331`); this Vfs does not.
- `crates/convert/src/bin/import_saves.rs:46` — reads each `.bls` save whole with no size limit; saves are
  user-supplied files, unlike the reference install.
Reference/trusted inputs make these questions, not bugs; the fix where wanted is the `bounded_read` pattern
already used three files over.

### [question] [low] brake branch divides by `delta_time`
`crates/ue2-rules/src/velocity.rs:109-127` — with `dt == 0`, `remaining * (1.0 / dt)` yields inf/NaN in the
averaging. Callers presumably guarantee `dt > 0`, but the crate documents itself as the engine's rules with
no guard; a one-line `if dt <= 0 { return ... }` or a doc note settles it.

## 3. Retained exceptions

- `scene_lighting.rs:30` `LIGHTMAP_BORDER = 10` — magic threshold, but the comment records the measurement
  against reference caches (mean error 90 → 2.8 levels); evidence-backed, keep.
- `brick.rs:110-135` `c_float` strtod emulation and lenient `Lines` scanner — reproduces v20's `%f` scan
  (`0.5.5` = two numbers), verified against emulated blocklandv20 output; keep.
- `shape.rs:669-679` additive-without-translucent draws opaque — mirrors Torque `TSMesh::setMaterial` with
  the Rallypack P90 evidence recorded; keep.
- `audio-import/src/convert.rs:1883-2177` curated trigger table and `:1782-1784` music rule (1 MiB, mono,
  filename patterns) — hand-curated v20 behavior with stale entries diagnosed (`:2227-2236`) and every rule
  recorded in the inventory; keep.
- `interior.rs:130-142` extended-then-TGE dual layout attempt with strict fallback error — verified against
  real `.dif` files; keep.
- `weather-import`/`events-import` pinned counts (16 inputs, 65 outputs, 2 placements) — evidence gates
  against the designated reference, not gameplay logic; keep.
- `vehicles-import/src/lib.rs:45-59` `v20_wheel` and the TankVehicle special cases — mirror the recovered
  `WheeledVehicleData::onAdd`; keep.
- `ue2-rules` binary-derived constants with RVA provenance — the established-evidence pattern the brief
  asks for; keep.

## 4. Coverage

```
crates/addon-import/build.rs	full
crates/audio-import/src/bin/audio_evidence.rs	full
crates/audio-import/src/convert.rs	full
crates/audio-import/src/main.rs	full
crates/audio-import/src/model.rs	full
crates/audio-import/src/report.rs	full
crates/audio-import/src/tscript.rs	full
crates/audio-import/src/vfs.rs	full
crates/convert/src/archive.rs	full
crates/convert/src/avatar.rs	full
crates/convert/src/bin/avatar_bundle.rs	full
crates/convert/src/bin/avatar_material_bundle.rs	full
crates/convert/src/bin/bind_world_events.rs	full
crates/convert/src/bin/brick_material_bundle.rs	full
crates/convert/src/bin/effect_bundle.rs	full
crates/convert/src/bin/environment_pack.rs	full
crates/convert/src/bin/import_saves.rs	full
crates/convert/src/bin/lighting_compare.rs	full
crates/convert/src/bin/map_bundle.rs	full
crates/convert/src/bin/stock_catalog.rs	full
crates/convert/src/bin/tutorial_pack.rs	full
crates/convert/src/brick.rs	full
crates/convert/src/catalog.rs	full
crates/convert/src/collision.rs	full
crates/convert/src/convert_root.rs	full
crates/convert/src/effect_script.rs	full
crates/convert/src/effects.rs	full
crates/convert/src/environment.rs	full
crates/convert/src/interior.rs	full
crates/convert/src/lib.rs	full
crates/convert/src/main.rs	full
crates/convert/src/map_bundle.rs	full
crates/convert/src/mission.rs	full
crates/convert/src/replicator.rs	full
crates/convert/src/scene_lighting.rs	full
crates/convert/src/shape.rs	full
crates/convert/src/terrain.rs	full
crates/convert/src/tscript.rs	full
crates/convert/src/tutorial.rs	full
crates/convert/src/water.rs	full
crates/events-import/import_events.py	full
crates/events-import/test_import.py	full
crates/events-import/verify_catalog.py	full
crates/foliage-import/src/main.rs	full
crates/fx-import/src/main.rs	full
crates/fx-import/verify_pack.py	full
crates/ue2-import/src/lib.rs	full
crates/ue2-import/src/projector_bake.rs	full
crates/ue2-import/src/projector_props.rs	full
crates/ue2-rules/src/ground.rs	full
crates/ue2-rules/src/lib.rs	full
crates/ue2-rules/src/velocity.rs	full
crates/ui-import/src/data.rs	full
crates/ui-import/src/gft.rs	full
crates/ui-import/src/layout.rs	full
crates/ui-import/src/lib.rs	full
crates/ui-import/src/main.rs	full
crates/ui-import/src/torque.rs	full
crates/ui-import/src/vfs.rs	full
crates/vehicles-import/src/lib.rs	full
crates/vehicles-import/src/main.rs	full
crates/weapons-import/src/foley.rs	full
crates/weapons-import/src/lib.rs	full
crates/weapons-import/src/main.rs	full
crates/weapons-import/src/stock.rs	full
crates/weather-import/src/main.rs	full
crates/weather-import/verify_pack.py	full
```