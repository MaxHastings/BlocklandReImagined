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
