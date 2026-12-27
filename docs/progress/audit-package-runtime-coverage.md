# Package runtime and client sandbox — first-principles audit

Baseline ae82c8549; audit branch shared with other review areas. This is a
source-driven coverage ledger, not a claim that every runtime line has been
executed or that every native host operation is transactional.

## Read coverage (baseline line ranges)

- `package-runtime/src/script.rs`: 1–70 (budget contract), 720–925
  (invocation, raw world lifetime, operations), 1760–1915 (state/entity API),
  2920–2975 (placed item), 5019–5131, 5140–5205, 5490–5681
  (sandbox, compilation, invocation/diagnostics).
- `package-runtime/src/script/interop.rs`: 1–348 (entire baseline).
- `package-runtime/src/state.rs`: 1–260 (state limits, identity, persistence).
- `package-runtime/src/package.rs`: 1–238, 478–531 (load and hot reread).
- `package-runtime/src/manifest.rs`: 1–334 (entire baseline).
- `package-runtime/src/ops/mod.rs`: 1–165; `ops/entity.rs`: entire.
  `content.rs`: 160–203 (per-kind byte limits).
- `sim/src/session/packages.rs`: 442–565 (allowances), 1600–1930
  (snapshot, calls, commit), 3460–3635 (tick/policy), 4128–4185 (player
  hooks), 4600–4758 (vet, required diagnostics). Elsewhere searched call
  site and entity/share references, not claimed line-complete.
- `sim/src/session/packages/perform/mod.rs`, `entity.rs`: entire;
  `build.rs`: 1–260; `player.rs`: 234–366, 591–629.
  `addon_events.rs`: entire; `item_hooks.rs`: 420–490.
  `sim/src/session/script_world.rs`: 275–296; `blueprints.rs`: 909–943;
  `inventory.rs`: 145–205; `map_movers.rs`: 345–386.
- `weapons/src/runtime.rs`: 1210–1395, 1761–1793, 1854–1915,
  3325–3355 (actual slot semantics, event admission).
- `client-sandbox/src/addon.rs`, `capability.rs`: entire baseline;
  `trust.rs`: 1–220; `host.rs`: 58–145, 204–371, 452–585,
  695–1819 (Wasm startup, callbacks, layer/physics/capabilities).
  `bodies.rs`: 1–110, 180–244, 245–325.
  `client/src/client_code.rs`: 375–423, 591–787 (actual callback adapter).
- `package/src/path.rs`: entire baseline (portable path/share boundary;
  link hardening by other auditor).
- Tests read around real inventory/required operations, Add-On interop,
  sandbox camera/body fixture and hardening loader/entity tests; no claim of
  reading all fixture rows.

Unreviewed here: remainder of generated/call-registration scripting APIs,
individual operation implementations outside sampled modules, full content
schema, shader/GPU/backend and world record paths, full client adapter and
every host lifecycle hook. Other team members overlap some of these areas.

## Confirmed findings and implemented invariants

| Finding | Evidence / correction | Verification |
|---|---|---|
| Competing required operations | Host previously checked all against original slots, committed entity vars/events before execution, continued following late refusal. Multiple non-equipping give / unmounted take operations now reserve the ordered inventory prefix and unsupported preceding irreversible combinations refuse before effects. Required failure stops subsequent operations; events are published only after success, entity vars rolled back if unchanged since commit, namespace byte growth corrected without erasing unrelated reentrant changes. Arbitrary world rollback explicitly not promised; former weakness was documented in rules.md. | Actual one-free-slot purchase + ordered full-inventory trade regression passed; item_hooks 16/16 and required_operations 6/6. |
| Placing an item on unknown mover | Existing PlaceItem published loose drop before pin validated mover. Shared mover check before both optional and required creation. | Real Session drop-count fixture passed (required and optional unknown mover). |
| Event work starvation | Event fan-out could execute 256 × listeners × 200k Rhai ops despite work-share debt. Pending event now keeps exact unserved listeners, bounds callback count and actual share, preserves per-listener ordering across ticks; unblocked listeners advance. In-flight events reserve queue slots and emitted events wait next tick. A preserved operation charge restores the original VM count after reentrant op commits. | Real expensive listener vs fast listener flood passed with per-recipient ordered eventual completion (addon_interop 15/15). |
| Nested output budget | Every export reset per-call op/event counters, concatenated results into an unbounded call transaction; chain-wide op/event caps check nested return + current prefix and roll back failed nested call, output line cap per part. | 40-event export twice: first 40 retained, second refused, no duplicate delivery; passed addon_interop. |
| Entity variable lifecycle | Spawn op checked variable count; later entity_set only checked value and ownership, permitting unbounded persistent keys and repeated snapshot copies. Reuse existing 16-key entity admission ceiling when growing, allow updating existing keys. Narrow float conversion rejects f64→f32 overflow. | Cross-callback growth and existing foreign ownership tests passed. |
| File byte budgets | Package manifest/file/hot script reads checked after full allocation; repeated same path unique IDs multiplied owned bytes. Shared bounded reader checks per-kind and remaining total before allocation; duplicate portable provide paths refused. 0 duplicate paths in 68 tracked package manifests. Client module/shader/sound read uses same helper and refuses excessive lists before loading. Trust state bounded + crash-safe replacement. | Existing oversized/file-path + duplicate alias and oversized sound fixtures passed. |
| Client Wasm callback lifecycle | init and camera_frame mutated live body handles then discarded their nonlog output during ordinary frame reset. One pending frame retains all outputs once through ordinary frame under existing common caps. | Actual Wasm init creates body, camera removes same handle, ordinary frame receives exact create/remove once; passed initial and full focused suites. |

## Retained constraints / limitations

- Required operation batches outside the reservation-backed inventory prefix
  are intentionally refused; existing code used single required operations.
  One required world operation can still fail at runtime due to actual
  physics/host state. This is not an ACID transaction over the game world.
- Existing grouped nested Add-On operation order (parts committed by Add-On,
  not arbitrary source-interleaving) retained. Per-part emitted logs remain
  diagnostic; no external execution rollback. Multi-part state snapshots can
  still be large; transient namespace growth checks remain at commit and
  should be profiled/strengthened separately rather than change declared-key
  diagnostics without coverage.
- Synchronous policy/join/loadout/death/hit callbacks have semantic ordering
  obligations and may bypass the asynchronous event-share gate. Do not simply
  drop or delay them. The event queue fix only touches asynchronous Add-On
  messaging; remaining lifecycle budget paths require separate scheduler design.
- Capability gates check declared operations then actual owner at host commit;
  client linking checks imports and availability, no elevated HTTP/file/native
  functions exist. Cross-Add-On body share is enforced at final actual adapter
  (unshared bodies cannot be moved by others). Wasm linear memory, fuel,
  epoch and host output limits retained. Presentation local physics never
  writes gameplay authority.
- Portable file-path rule refuses traversal/device/ADS/symlink or junction;
  considered trusted local configuration distinct from downloaded bytes.
  Trust hash covers executable module, shaders and capabilities, not ordinary
  sound data. No change to existing trust scope.

Local targeted suite results: bri-sim item_hooks **16/16**,
required_operations **6/6**, addon_interop **15/15**; bri-package-runtime
hardening_sandbox **36/36**, co_located **4/4**; bri-client-sandbox sandbox
**35/35**, red_team **5/5**. Total 117 passed, zero failures/ignored in
these targeted executions. Sandbox suite includes actual offscreen GPU
validation; no independent GPU benchmark or live server deployment. No
main/remote edits.

## Overnight follow-up review (pre-change tree e06d009a0)

Second manual pass, using the current audit branch, not generated file lists
as a claim of reading. `R` = read contents; `P` = selected regions traced.
Line numbers refer to current source before the second patch.

| Status | File(s) | Exact source coverage |
|---|---|---|
| R | `client-sandbox/src/host.rs` | 1–2075, including all callback startup/stop, memory reads, imports, output budgets, ownership and pose requests |
| R | `client-sandbox/src/bodies.rs` | 1–498 |
| R | `client-sandbox/src/addon.rs`, `trust.rs`, `capability.rs` | 1–332; 1–315; 1–190 |
| R | `client-sandbox/src/world.rs`, `wasm_imports.rs`, `shader.rs`, `lib.rs` | 1–578; 1–67; 1–547; 1–31 |
| R | `package-runtime/src/package.rs`, `state.rs` | 1–1351; 1–296 (content loading, catalog/mode filtering, persistence) |
| R | `package-runtime/src/script/interop.rs`, `view.rs`, `physics.rs`, `movers.rs`, `volumes.rs`, `lint.rs`, `math.rs`, `bots.rs`, `games.rs` | 1–369; 1–196; 1–392; 1–58; 1–44; 1–235; 1–200; 1–287; 1–1099 |
| R | `package-runtime/src/ops/mod.rs`, `chat.rs`, `bots.rs`, `minigame.rs` | 1–718; 1–354; 1–233; 1–291; `entity.rs` 1–70 previously reviewed and rechecked |
| P | `package-runtime/src/script.rs` | 1–68; 258–350; 351–441; 440–530; 718–925; 1720–2050; 5015–5095; 5530–5660 |
| P | `sim/src/session/script_world.rs`, `packages.rs` | data-row adapter 278–307; state admission 4760–4840 (not new general sim review) |
| P | `client/src/client_code.rs`, `avatar.rs`, `controls.rs`, `app/render.rs` | 290–342, 385–446, 610–811; 2030–2088; 446–471; 836–887 (actual callback output, valid pose and camera adapters) |

The remaining unsampled production regions of `script.rs`, other typed
operation families, `content.rs`, bot objectives/timing, report/panel/check
modules, and client-sandbox GPU rendering internals remain partial or
unreviewed in this sub-ledger. Other audit areas cover some downstream host
implementations. Reading a file here does not mean its every possible
runtime state was tested.

### Confirmed follow-up defects / corrections

- Repeated pose requests previously capped each request and number of posed
  players but appended unlimited records for a single player across camera
  and ordinary frame. Bound records per player per frame using `MAX_NODES`.
  Preserve chronological last-valid semantics: the actual avatar adapter
  rejects out-of-reach nodes, so naive host deduplication of final record
  would incorrectly erase an earlier valid pose. Blank log entries now spend
  one byte of the existing output allowance; empty text cannot allocate a
  limitless queue of records within VM fuel. No new cap on valid camera
  behavior; reject overflowing finite forward lengths that normalized to a
  zero vector and produced the wrong rendered camera direction.
- Duplicate client asset aliases had escaped the first package file fix.
  Before reading any listed module/shader/sound, refuse duplicate portable
  case-insensitive paths. One 4 MiB sound listed 256 times formerly created
  up to 1 GiB of owned byte buffers for one physical file. Use shared wire
  package byte ceiling cumulatively as well; the existing unique-sound and
  shader count/per-file limits remain tighter (no novel content ceiling).
- `data_line_count` / `data_line` previously collected all lines and cloned
  the whole 1 MiB data file into a Vec of Strings per *individual* lookup,
  including count. This native work was not charged per line by Rhai fuel.
  Replace obsolete collection API (no other callers) with count/index in
  Package, World, and actual ScriptWorld. Index checked source once, keeping
  a u32 byte start every 64 rows; count reads no text, indexed query scans at
  most one block and clones only the requested row. At worst 1 MiB of blank
  lines needs 16,384 offsets = 64 KiB (not a per-line owned map). Retain
  short/full data ids, Rust `lines()` / `trim_end()` semantics and missing
  values; hot script updates cannot mutate data assets. Long single lines
  still cost their actual size, as required by API.
- Signed player/team score bounds used `i64::abs`, panicking for `i64::MIN`
  under overflow checking and permitting that value in unchecked builds.
  Both Rhai registration and final operation authorization use an inclusive
  signed range check. Normal positive/negative scores unchanged.

### Reviewed retained boundaries and limitations

- Shader interface rejects unapproved storage/resource/compute, validates
  and rewrites every loop with shared invocation budget, rejects user budget
  accesses, checks expanded helper cost and type size; no new shader or GPU
  runtime behavior changed in this pass. Actual GPU backend was not reread
  line-complete. World records are presentation and public state only;
  `reachable_body` is a request candidate, the final adapter rechecks actual
  share before applying external physics; own removes/freezes require live
  ownership. Session-stop drops all running physics and layer state.
- `input.focused` and `net.message` are implemented at host/ABI level only.
  The live client constructs its frame with default focus=false, keys and
  incoming messages empty, and never forwards `frame.outbox` to a network
  transport (only test introspection). No shipped manifest declares either;
  standalone sandbox fixtures prove host functions, not end-to-end UX or
  transport. This is an incomplete product capability, not a current leak.
  Do not implement a new transport/focus system during this maintenance pass.
- Namespace `set`/`set_player`/`add_player` create native Rust map entries
  within a call before the host validates declared keys and persistent
  quotas. Current commit/persistent growth limits stay authoritative, but
  peak transient host memory can exceed them; a future bounded per-call
  write admission should preserve diagnostics for undeclared keys and
  existing over-budget-state shrink policy. Nested view expansion and other
  host query cost need dedicated measured design, not blanket script limits.
- Existing server package selectors load/check actual content side, declared
  capabilities, dependency version, visible HUD keys, mode closure and
  entity model relationships. A failed package is removed from runtime;
  catalog selection/diagnostics remain intentionally separate from
  authoritative runtime operation permission and ownership. No rewrite of
  valid mode selection or capability checks in follow-up.

Follow-up verification, exact frozen integrated compile/run: client sandbox
15 lib + 5 red_team + 39 sandbox; package runtime 54 lib + 4 co_located +
38 hardening_sandbox = **155 passed, 0 failures, 0 ignored** in these scopes.
Includes all six new regression tests and the prior callback/loader hardening.
The wider integration run is coordinated separately; no global pass claim.

### Subsequent read-only review during frozen test run

| Status | File(s) | Exact coverage (current source) |
|---|---|---|
| R | `package-runtime/src/panel.rs`, `report.rs` | 1–928; 1–264 |
| R | `package-runtime/src/timing.rs`, `bot_objectives.rs`, `check.rs` | 1–561; 1–639; 1–1020 |
| P | `package-runtime/src/bin/bri-addon-check.rs` | startup flags, check and pack entry point (1–95; not line-complete after output truncation) |
| R | `sim/src/session/packages/panels.rs`, `reports.rs` | entire files (actual UI event and report flush boundary) |
| P | `ui/src/screens/panel.rs`, `client/src/app/net_events.rs`, `app/mod.rs` | 536–557; 1328–1343 and selected item conversion references; 1408–1456 (control dispatch and report mapping) |
| P | `addon-import/ports/gamemode_slayer/rules/slayer.rhai` | 1741–1828 (actual authored report columns and cells) |
| P | `weapons/src/lib.rs` | 4747–4775 (state timing validation used by checker) |

Confirmed issues approved for the next narrow edit window: a list named
`close` passes definition checks but a real selection emits the reserved
close event and removes the host panel; local-only action buttons are
accepted by server validation despite UI only executing the local action,
never sending it. List `color` escapes RGBA range validation. Report row
cells can name arbitrary non-column keys; valid base report and valid
column overrides compose into more cells than the report's own cap.
`Report::apply` needs its input contract to validate unique actual columns
and matching row keys (Slayer/CTF source uses actual column keys). Client
presentation ignores hidden cells, so this is a bounded wire/definition
invariant, not a demonstrated visible scoreboard crash. Corrections applied in coordinated next window: reserve `close` in the
common control-id gate, reject local-only action events while allowing their
button widgets, share Text/List RGBA validation, and require unique actual
columns and matching cell keys before report override composition. No new
UI behavior for normal controls or valid Slayer reports. Regression passed (package-runtime 56 unit + 4 co_located + 39 hardening tests).

Further recorded limits, no speculative fixes:

- A newly shown panel with the same owner/package/panel id has no revision
  in `PanelEvent`. An old row selection arriving after replacement is
  checked against the newest row indexes. The server comment describing
  dragged text "as the player saw it" refers to the latest host panel,
  not a versioned client presentation. Solving this requires a protocol
  revision or stable action identity and a delayed-event fixture; not part
  of the narrow panel control/bounds fix.
- Authoring checker (`check.rs`) has direct file rereads after Catalog
  problems and separate file joins for sibling manifests, weapon/vehicle/
  behaviour/map assets, model material textures, brick catalogs and map
  dependency assets. It does not always use the existing confined and
  bounded reader; map dependency lookup still accepts filenames with
  colon/device syntax and follows links. Checker UI image reads check
  metadata then read whole file. Repeated map model nodes redundantly
  reread/decode a shared asset. This was sent to the ingestion audit owner
  for native-loader-aligned correction, rather than invent new byte caps.
- The authoring checker validates manifests, native content and Rhai rules,
  but does not invoke `AddOnCode::load`/Wasm and shader validation. Its
  `OK` is not an end-to-end client-code check. The actual client independently
  validates code before executing it, so this is checker scope, not a trust
  bypass; do not link Wasmtime into the server runtime merely for a new
  checker feature without design review.
- Bot objective descriptors validate bounded count, identities, physical
  locations, counter bindings and explicit claim weights; live admission
  belongs to sim (separate reviewer). No changes to read-only query or
  objective success authority here. Weapon timing is a data diagnostic,
  not runtime state-machine execution, and issues warnings about possible
  loops rather than promising each condition is reachable.

Selected further typed content review: `content.rs` 1–260 and 1090–1815
(pre-change current tree), including kind sides and byte limits, command and
state schema, zones, interop, declared settings and mode/world validation.
Unreviewed remainder stays P. Weapon cycle diagnostic arithmetic is bounded
by the actual weapons loader limit of 64 states and 36,000 ticks/state in
`weapons/src/lib.rs:4513,4762`, not an unconstrained sum.

Further `R`: `ops/storage.rs` (entire), `ops/world_edit.rs` (entire),
`ops/brick_events.rs` (entire). Signed-coordinate check uses an inclusive
range for `PlaceVoxel.position: [i64;3]` instead of `i64::abs`; direct
`can_place_voxel` uses same guard in Session::voxel_fits. GeneratedWorld
in_bounds uses signed comparisons, so a chunk coordinate of i64::MIN cannot
panic (chunk_voxels=1 is allowed). Actual query source traced
`script.rs:3547`, `script_world.rs:150–152`, `packages.rs:299–325,2326–2420`.
Prepared direct authorization boundaries for all axes and real generated
world command/fit fixture for normal/extreme coordinates; passed (3/3 mode_and_voxels).

Unresolved view expansion detail: `script/view.rs:114–125 plain()` recursively
expands each Arc-backed View into plain maps at return, to_json and nested
export boundaries. Existing MAX_VIEWS counts distinct construction and
MAX_VIEW_WRITES mutations, not repeated aliases in one Rhai array; native
expansion may clone far more host data than those limits represent. A
fallible, aggregate expansion budget must preserve legitimate large world
view results and be shared across all plain consumers. This is a peak
resource concern, not a permission bypass; deferred rather than adding an
unmeasured limit during this freeze.
