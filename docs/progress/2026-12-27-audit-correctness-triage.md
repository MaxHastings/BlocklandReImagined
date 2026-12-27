# 2026-12-27 Audit correctness triage: slayer, ctf, gate, audio

Continuing the first-principles audit on `codex/first-principles-audit` (PR #531).
This batch fixes four confirmed correctness findings from Max's priority list and
records dispositions for the rest. All checks are scoped (changed crates only);
no full-gate claim.

## Fixed

- **Splash u32 underflow** (`ui/src/screens/splash.rs`): a malformed Add-On
  `holidays_snow` speed range (max < min) underflowed the u32 width — debug
  panicked, release wrapped — crashing the client on the main menu before the
  game. `flake_speed` orders the range (min/max) and uses saturating arithmetic.
  Regression test `a_malformed_speed_range_orders_instead_of_underflowing`
  (`0d4d553fe`). bri-ui: 283 lib + 19 admin tests pass, clippy clean.
- **Stale gate receipts** (`tools/gate.py`): the bare `passed/<sha>` receipt was
  keyed by nothing, so a content change let a commit reuse a stale pass while
  `PASSED_TREES` is keyed by toolchain+content. Deleted the bare fast path
  (check and write); only the keyed record reuses a pass (`c6105ec7f`). 58 gate
  tests pass.
- **Audio decode pre-allocation** (`audio/src/decode.rs`): `with_capacity` took
  the container's untrusted declared frame count, which cannot fail softly — a
  crafted count aborts the process. Clamped the hint to the 8 MiB per-clip
  decoded bound; legitimate larger clips grow the Vec (`2b052233d`). bri-audio:
  all test suites pass, clippy clean. The WAV path already validated sizes, so
  the abort vector was narrower than "likely" stated; the clamp is defensive.
- **Slayer fly-through round clock** (`addon-import/ports/gamemode_slayer/rules/slayer.rhai`):
  `on_tick` ran `check_points`/`check_time` during the fly-through intro on the
  previous round's stale clock, so a time-ended round could fly→end→reset loop
  with "won this round" messages while nobody plays. The victory checks now run
  only when `running(g.id)` (`09a6c3931`). 51 slayer session tests pass.
- **CTF stuck carrier flag** (`addon-import/ports/gamemode_slayer_ctf/rules/ctf.rhai`):
  a flag carried by a player who disappears (removed bot, or a peer removed
  before the `left` event drains) stayed `carried` forever — its stand had no
  item, no drop existed, and nothing reclaimed it until the round reset.
  `on_tick` now sends a `carried` flag whose carrier is gone home (`1d78a69a5`).
  Regression test `a_carrier_who_disappears_sends_their_flag_home` fails without
  the fix and passes with it; 52 slayer tests pass.

## Disposed, not fixed (with evidence)

- **Package sound retention** (`client-sandbox/addon.rs:192`, design/medium):
  raw sound bytes already share the `MAX_PACKAGE_BYTES` (2 GiB) `remaining`
  budget via `read_budgeted`, and each decoded clip is bounded by
  `MAX_DECODED_CLIP_BYTES` (8 MiB) in the audio bank — bounded but loose, not
  unbounded. A tighter aggregate risks rejecting legitimate music-heavy packs;
  it needs a measured bound against shipped packs' actual sound load. Stays a
  polish item, not a pre-handoff change.
- **Detached UI nodes** (`ui/src/view.rs:536`, perf/medium): `clear_children`/
  `detach` un-parent but never free nodes; the brick selector leaks per
  keystroke. Needs free-list recycling with stale-ID safety analysis in the core
  View — assigned to the resource/perf batch, not rushed here.

## Verification hazard found: embedded ports do not rebuild on nested changes

`addon-import/build.rs` embeds `ports/` via `include!(OUT_DIR/ports.rs)` with
`cargo:rerun-if-changed=ports`. Editing a nested port rule (e.g.
`ports/gamemode_slayer_ctf/rules/ctf.rhai`) did **not** reliably trigger a
rebuild — a stale `ports.rs` made the CTF regression test fail even with the fix
present, until `cargo clean --package bri-addon-import` forced a rebuild. Any
port rule change must be verified after a clean rebuild of `bri-addon-import`,
or the test will exercise the old embedded rules. This is a build-system
footgun for port work, not a runtime bug.

## Commands run

- `cargo test --package bri-ui --lib` / `--test admin_screens` — pass.
- `cargo clippy --package bri-ui --all-targets` — clean.
- `python tools/test_gate.py` — 58 pass.
- `cargo test --package bri-audio` — all suites pass; clippy clean.
- `cargo test --package bri-addon-import --test slayer` / `--test ports` —
  52 + 37 pass (after `cargo clean --package bri-addon-import`).
- `cargo clippy --package bri-addon-import --test slayer --test ports` — clean.

## Next

Continue correctness triage: `LIGHT_SHAPES` capability-based lamp decision
(client-app #13), `vehicles.rs:73` occupancy dual source of truth, net #6
replaced-generation command stall. Then the perf package against the frozen
bridge baseline, and the final integrated validation + isolated startup smoke.