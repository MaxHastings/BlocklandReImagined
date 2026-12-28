# package-runtime — first-principles review

## Intent

This slice is the package layer: reading and validating Add-On packages from
disk (`package.rs`, `content.rs`, `manifest.rs`, `check.rs`), the rule-script
runtime packages author against (`script.rs` and `script/*`), the operations
scripts queue for the host (`ops/*`), panel declarations (`panel.rs`), state
budgeting (`state.rs`), and the client sandbox that runs Add-On Wasm code,
shaders and GPU layers (`client-sandbox/*`). From scratch: one immutable,
Arc-shared package catalog built once per host; one declarative hook table
instead of parallel boolean/registration lists; budgets that bound aggregate
retention, not just per item; and ops gated once, at the boundary, with no
second gate downstream.

## Findings

1. `[perf]` `[medium]` `[confirmed]` — `crates/package-runtime/src/package.rs:1080`
   `Catalog::only` deep-clones every retained `Package` (`p.clone()`), copying
   all `assets: Vec<Asset>` bytes; packages may be up to `MAX_PACKAGE_BYTES`
   (2 GiB, package.rs:49). Reached from `for_mode`, `for_base_map` and
   `for_world`, which run at every host creation
   (`crates/net/src/host_setup.rs:106,129`) — i.e. every map or server load,
   the exact work the 5-second first-load target fights. Root cause: `Catalog`
   owns packages by value although they are immutable after inspection. Fix:
   hold `Arc<Package>` in `Catalog::packages`; `only` clones Arcs. Deletes the
   per-load full copy of every retained package's bytes.

2. `[perf]` `[medium]` `[confirmed]` — `crates/package-runtime/src/package.rs:590-627`
   `Catalog::skipping` re-runs `inspect(&items)` on the whole remaining set on
   every loop iteration, and `inspect` re-reads and re-parses every package
   from disk (package.rs:630 onward). N bad Add-Ons cost N full re-reads of
   the set at startup. Fix: inspect once, then drop the named packages from
   the already-loaded set, or give `inspect` the loaded packages. Deletes the
   repeated disk reads and parses.

3. `[perf]` `[medium]` `[confirmed]` — `crates/package-runtime/src/script/interop.rs:234,248,257-262,277`
   every cross-Add-On call clones the entire transaction (`before`, line 234),
   the target Add-On's full `Namespace` (`input: state.clone()`, 248), all its
   entity vars (257-262), then clones state again into the `Call` (277).
   Deep copies proportional to players × state size per interop call, and a
   chain of calls nests them. Fix: clone the transaction once and journal the
   changed keys for rollback; share namespace state through `Arc` where the
   callee only reads. Deletes the duplicated whole-state copies per call.

4. `[design]` `[medium]` `[confirmed]` — `crates/client-sandbox/src/addon.rs:192-217`
   client sound bytes are capped per file only (`MAX_SOUND_BYTES` = 4 MiB ×
   `MAX_SOUNDS` = 256, addon.rs:35,37): one Add-On may retain ~1 GiB of sound
   at load, while package textures get an aggregate 16M-pixel budget
   (package.rs:385). The two retention policies disagree. Fix: add an aggregate
   sound-byte budget next to the per-file cap. Deletes the unbounded retention
   asymmetry.

5. `[bug]` `[low]` `[confirmed]` — `crates/package-runtime/src/ops/effects.rs:90`
   `SoundAt::Player(_) => true` admits id 0, while `Speech` requires
   `actor > 0` (line 89) and `Attached` requires `object.id() > 0` (line 91),
   and this module's own test asserts id 0 is invalid (effects.rs:433-438).
   `script.rs:879` `id()` accepts `i >= 0`, so `play_sound(0, ...)` passes
   `bounded()`, spends the package's cue (the sim takes the cue before
   matching, `crates/sim/src/session/packages/perform/effects.rs:166`), then
   fails the host-side peer lookup (perform/effects.rs:171). Fix:
   `SoundAt::Player(p) => p > 0`. Deletes the wasted cue and the inconsistent
   gate.

6. `[perf]` `[low]` `[confirmed]` — `crates/package-runtime/src/package.rs:380-385`
   the texture pixel budget re-sums every already-inserted texture for each
   new one: O(n²) over a package's textures at load. Fix: carry a running
   pixel count in `Content`. Deletes the per-texture re-sum.

7. `[design]` `[medium]` `[question]` — `crates/package-runtime/src/content.rs:199-687`
   with `crates/package-runtime/src/script.rs:5217-5384`: the ~60 hook
   booleans live on `Behaviour`, and each needs a hand-written
   `need(name, arity)` in `Runtime::compile`. Arity is encoded twice and the
   two lists are kept in sync by hand; a new hook that forgets its `need`
   leaves the script function silently absent. Fix: one `(name, arity)` table
   driving both the hook flag and the registration. Deletes the duplicated
   hook list.

8. `[design]` `[low]` `[likely]` — `crates/package-runtime/src/content.rs:1072`
   (`MAX_COMMANDS = 4096`) vs `crates/package-runtime/src/script.rs:5076`
   (`engine.set_max_functions(512)`): commands are registered as `cmd_<name>`
   engine functions (script.rs:5212), so a package declaring more than 512
   commands passes content validation and then fails to compile its script at
   load. Fix: cap `MAX_COMMANDS` at the engine's function budget, or raise the
   engine cap deliberately and say why. Likely: I did not trace that *every*
   command becomes an engine function, only the registration path.

9. `[dead]` `[low]` `[confirmed]` — `crates/package-runtime/src/ops/effects.rs:212`
   and `crates/package-runtime/src/ops/build.rs:192`: both re-check
   `abs() <= 1_000_000.0` after `limits::finite`
   (`crates/package-runtime/src/ops/mod.rs:622-624`) already enforces
   `is_finite && abs <= 1e6`. Fix: delete the redundant clause.

10. `[design]` `[low]` `[question]` — `crates/client-sandbox/src/trust.rs:186-213`
    when both tiers are pending, `decide` returns only the sandboxed prompt,
    and `accept` (trust.rs:216-224) records grants only for the codes the
    prompt showed; `host.rs:265` refuses an elevated Add-On without an
    Elevated grant. On a mixed-tier server a single accepted prompt silently
    drops every elevated Add-On unless the caller re-invokes `decide` for a
    second round — nothing in this slice enforces or documents that. Question:
    the join caller lives outside the slice, so I could not confirm which
    behaviour ships.

11. `[perf]` `[low]` `[question]` — `crates/client-sandbox/src/host.rs:226-229`
    a dedicated thread wakes every `EPOCH_TICK` (1 ms, host.rs:44) to advance
    the Wasmtime epoch for the client's whole lifetime, including while no
    Add-On runs. Fix: tick only while Add-Ons are loaded, or a coarser tick
    backed by fuel. Question: epoch ticking is the deliberate interruption
    mechanism; only the always-on 1 ms wake earns challenge.

12. `[perf]` `[low]` `[question]` — `crates/package-runtime/src/state.rs:27-31`
    `stored_size` serializes the whole value map (serde_json) to measure it;
    the sim calls it per state commit
    (`crates/sim/src/session/packages.rs:4677-4707`) and on player removal
    (packages.rs:1285), re-serializing what the writer just built. Scale is
    bounded by `MAX_GLOBAL_STATE_BYTES`/`MAX_PLAYER_STATE_BYTES`, so this only
    matters if commits are frequent. Question: the measurement is deliberate;
    the commit rate lives outside the slice.

13. `[bug]` `[low]` `[question]` — `crates/package-runtime/src/script/view.rs:129-138`
    `same()` documents "the same id with the same fields" but never compares
    field *values* — only id, map length and key names — and is exposed to
    scripts as `==`/`!=` (view.rs:179-180). Two views with the same id but
    different values compare equal. Question: if entity identity is the intent
    the doc is wrong; if field equality is the intent the check is wrong.

## Retained exceptions

- `crates/package-runtime/src/script.rs:467-471` — `erase_world` transmute:
  Rhai closures cannot hold a typed world reference across the dynamic
  boundary; the SAFETY note argues the pointer outlives the outermost call,
  and every use re-derives it from the same thread-local. Earns its place.
- `crates/package-runtime/src/script.rs:1829` — `state_of` returning `()` for
  a gone body: presentation-only degradation to a script-visible empty value,
  not a silent wrong number. Earns its place.
- `crates/package-runtime/src/script/games.rs:1001` — whole-world
  `brick_by_name` scan: name lookup has no index, and the scan is bounded by
  the per-call op budget. Earns its place until an index exists.
- `crates/client-sandbox/src/capability.rs:127` — elevated capabilities
  granted but not runnable: native plugins are deliberately deferred (STATUS);
  `host.rs:270` refuses with a clear message, so no silent gap. Earns its
  place.
- `crates/client-sandbox/src/host.rs:41` — 256 KiB Wasm stack: bounds Add-On
  stack growth so a recursive Wasm module cannot exhaust the host thread.
  Earns its place.
- `crates/package-runtime/src/noise.rs:29` — wrapping lattice adds:
  deterministic periodic noise without overflow UB. Earns its place.

## Coverage

crates/client-sandbox/src/addon.rs	full
crates/client-sandbox/src/bin/bri-addon-preview.rs	full
crates/client-sandbox/src/bodies.rs	full
crates/client-sandbox/src/capability.rs	full
crates/client-sandbox/src/gpu.rs	full
crates/client-sandbox/src/host.rs	full
crates/client-sandbox/src/lib.rs	full
crates/client-sandbox/src/shader.rs	full
crates/client-sandbox/src/trust.rs	full
crates/client-sandbox/src/wasm_imports.rs	full
crates/client-sandbox/src/world.rs	full
crates/package-runtime/src/bin/bri-addon-check.rs	full
crates/package-runtime/src/bot_objectives.rs	full
crates/package-runtime/src/check.rs	full
crates/package-runtime/src/content.rs	full
crates/package-runtime/src/lib.rs	full
crates/package-runtime/src/manifest.rs	full
crates/package-runtime/src/noise.rs	full
crates/package-runtime/src/ops/bots.rs	full
crates/package-runtime/src/ops/brick_events.rs	full
crates/package-runtime/src/ops/build.rs	full
crates/package-runtime/src/ops/chat.rs	full
crates/package-runtime/src/ops/damage.rs	full
crates/package-runtime/src/ops/effects.rs	full
crates/package-runtime/src/ops/entity.rs	full
crates/package-runtime/src/ops/environment.rs	full
crates/package-runtime/src/ops/lighting.rs	full
crates/package-runtime/src/ops/list.rs	full
crates/package-runtime/src/ops/log.rs	full
crates/package-runtime/src/ops/minigame.rs	full
crates/package-runtime/src/ops/mod.rs	full
crates/package-runtime/src/ops/movers.rs	full
crates/package-runtime/src/ops/physics.rs	full
crates/package-runtime/src/ops/player.rs	full
crates/package-runtime/src/ops/storage.rs	full
crates/package-runtime/src/ops/world_edit.rs	full
crates/package-runtime/src/package.rs	full
crates/package-runtime/src/panel.rs	full
crates/package-runtime/src/report.rs	full
crates/package-runtime/src/script.rs	full
crates/package-runtime/src/script/bots.rs	full
crates/package-runtime/src/script/games.rs	full
crates/package-runtime/src/script/interop.rs	full
crates/package-runtime/src/script/lint.rs	full
crates/package-runtime/src/script/math.rs	full
crates/package-runtime/src/script/movers.rs	full
crates/package-runtime/src/script/physics.rs	full
crates/package-runtime/src/script/view.rs	full
crates/package-runtime/src/script/volumes.rs	full
crates/package-runtime/src/state.rs	full
crates/package-runtime/src/timing.rs	full