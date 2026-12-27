# Import/content ingestion first-principles coverage

This is one lane of PR #531, not a claim of complete importer coverage. Shipping source ranges below were read against the current audit checkout before this batch; tests and integration remain separate evidence. Other format-specific import crates are assigned to a separate reviewer.

| File | Manually read | Ownership / decision |
| --- | --- | --- |
| crates/files/src/lib.rs | Whole production implementation and existing test section | One generic bounded reader for stream/file; errors preserve NotFound, actual reads uphold limit. Shared symlink/reparse predicate for untrusted trees. Atomic writes retained. |
| crates/package/src/path.rs | Whole file | Canonical portable member vocabulary retained; reject root/nested links and metadata errors other than genuine missing components. |
| crates/addon-import/build.rs | Whole file | Embedded port walk must fail loudly on unreadable entries or nonregular/link paths. Deterministic ordering retained. |
| crates/addon-import/src/source.rs | Whole file | Before: expanded-byte budget was checked only after accumulating every member; raw ZIP was held in RAM. Stream archive digest, bound raw input and remaining actual decoded bytes before each member, refuse junctions and alternate aliases rather than silently replacing a virtual member. Preserve source raw digest and Torque case-insensitive lookup. |
| crates/addon-import/src/asset_paths.rs | 1–122 | Existing stable source identity, portable output allocation and parent collision rules are appropriate. Caller-provided dir and extension are internal literals; no speculative redesign. |
| crates/convert/src/archive.rs | Whole file | RAR output pipe already per-asset bounded; extend cumulative/member budget before reading next selected asset. No filesystem extraction. |
| crates/convert/src/convert_root.rs | 1–120, 230–350 | Replace local repeated read cap with shared primitive. Legacy converter streams ZIP entries directly; scanner/report path remaining sections not yet completely read. |
| crates/gltf/src/lib.rs | Whole file | Keep codec distinct from authored import policy. |
| crates/gltf/src/read.rs | Whole file | Bound referenced buffers cumulatively and physical regular file reads; canonicalized relative URIs cannot escape root via symlink/junction; check strided/sparse arithmetic and materialized row allocation before indexing. Exact unsigned accessors no longer round via f32; reject invalid types / non-increasing sparse indices. Preserve float behavior. |
| crates/gltf/src/native.rs | Whole file | Native packed accessor disjointness is legitimate to prevent expansion aliases; shape.validate remains authority. Potential avoidable temporary index and transform arrays require actual profiling before change. |
| crates/gltf/src/write.rs | Whole file | Writer uses type-width mapping and deterministic GLB chunk order. Internal caller contracts, not arbitrary simulation override. |
| crates/addon-import/src/lib.rs | 500–670, import entry and report assembly | Remaining importer orchestration, output staging, converter selection and manifest generation require further source inspection. |

## Explicit remaining coverage

Inventory only (unless covered in other ledgers): addon-import behaviour, coverage, gltf authored model/map/terrain/decals/zones/static lighting modules, reference/load precedence, ports/authored rules and reporting; convert archive callers, brick, catalog, collision, terrain, shape, interior, water, mission, environment, tscript, scene lighting, all CLI bundles; gltf testing fixtures and callers; package-runtime content and scripting (separate reviewer). No claim of all lines read. Raw archive size, package network, expanded reference graph and decoded model allocation have different ownership limits; review boundaries against the same resource/lifecycle vocabulary rather than force mismatched limits.

Focused regressions added: actual bounded read and NotFound distinction, Windows junction root and nested rejection, ZIP wrapper/case alias first owner and raw SHA, aggregate-budget preflight, oversized/overflowed accessor metadata rejection, exact unsigned index above 2^24. No real source uploads or installed package writes part of these tests.

## Next lens

Trace every source entry through conversion to package write, including custom authored map manifest paths, asset fallback, archive/reference import and final output. Check a failed ingest cannot silently publish partial content or write outside its selected destination; ensure source-specific parsing gates can justify themselves. Run local importer tests and real authored reference fixture before claiming parity. Verify package/code capability rules independently. Performance improvements require matched workload, not just smaller allocations. All work belongs PR #531 and must not merge before real human playtesting.
## Source addendum (second ownership pass, before test completion)

Read `addon-import/src/main.rs` whole (320 lines); `lib.rs` 1–670 (Options, ID normalization, context ownership, output validation, map/ordinary dispatch); `gltf/mod.rs` 380–660 (import path, output and transform conversion); `gltf/map_regions.rs` whole; `gltf/map_decals.rs` 170–256. Concrete follow-up: ordinary addon `check_output` creates missing parents *before* canonical protection and omits installed content root; glTF import accepts an existing empty directory without checking reparse or source confinement. These are filesystem ownership inconsistencies. Need path prospective validation before writing, shared with other importers where exact contract matches. Authored map picture/scatter resources use direct joins/fs::read rather than common guarded resource path; inspect their specific input grammar and validate paths before attempting a read/write. Test output-under-source with a nonexistent parent (must create nothing) and installed roots. No change yet while source batch compiles.
## First ingestion batch, verified

Windows worktree, `cargo test --locked -p bri-files -p bri-package -p bri-gltf -p bri-convert -p bri-addon-import --lib`: **236 passed, zero failures** (80 addon-import, 58 convert, 5 files, 4 glTF, 89 package). Real Windows junction fixture successfully created and removed only the junction, leaving the outside file intact. ZIP alias fixture verifies first virtual owner and original archive SHA. This covers local codec/parser/ownership regression tests, not a new actual published package nor full gameplay. Additional format-specific importer review and authored reference integration continue.
