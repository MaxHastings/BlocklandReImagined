# Intel-GPU frame-rate audit — 2026-12-19

The feedback report carries one line for this item — "Low frame-rate for Intel
GPUs" — with no build, scene or screenshot attached (the report's `image1.png`
belongs to the shadow item). The dev machine has no Intel GPU, so no Intel
frame rate was measured or reproduced here. What follows is the static audit of
the per-frame cost structure, the measurements this machine can make, the
mitigations that already ship, and the gaps that need Intel hardware — or a
product decision — to close.

## What already ships (verified in code, with tests)

**First-run quality ladder.** `quality::pick` (`crates/client/src/quality.rs`)
maps the adapter and screen to a quality: `Cpu` → Low, `IntegratedGpu` →
Medium at or below 1080p and Low above it ("where it fills more than twice the
pixels"), everything else → High. `pick_quality`
(`crates/client/src/app/probes.rs`) runs from `gpu_ready` while
`perf.auto_quality` is set by `player_session` (`crates/client/src/main.rs`),
and the GPU opens during content load — before the window is interactive — so
a fresh install always gets the ladder before any options screen can write
graphics keys. The pick is saved as the player's options plus
`$pref::Video::AutoQuality`; their own later choices win, and the
`a_quality_is_picked_once_and_never_over_the_players_choice` test pins that.

**What each tier gates** (`ShadowSettings` tiers in `crates/render/src/shadow.rs`,
pref mapping in `crates/client/src/graphics.rs`):

| | Shadows off | Best (default) | High | Medium | Low |
|---|---|---|---|---|---|
| Sun cascades × res | — | 4 × 2048 | 3 × 2048 | 3 × 1024 | 2 × 1024 |
| Shadow distance | — | 320 | 240 | 160 | 100 |
| Lamp shadow maps | — | 4 × 1024 | 2 × 512 | 1 × 512 | 0 |
| Soft (PCSS) sun | — | yes | no | no | no |
| Soft shading | — | no | no | no | no |
| Lighting mode (ladder) | Classic | Unified | Unified | Unified | Classic |
| MSAA / anisotropy / reflections / rain | player-controlled, ladder writes all six (`Quality::prefs`) |

PCSS costs only at Best (`shadow_quality <= 0`), and soft shading is
permanently disabled in `graphics.rs` — a literal, not a pref, so no tier
and no saved key pays its cost — leaving an iGPU that lands on Medium/Low
without tap cost either way.

**Telemetry for weak PCs.** Every session logs frame times
(`quality::FrameLog`): a 60-second summary (`fps average, median, 1% slowest,
worst, frames under 30 fps`) plus a line per long frame (≥ 50 ms) naming the
work that took it, with unfocused frames counted apart. The expanded
performance overlay and `time_gpu_passes`
(`crates/client/src/app/probes.rs`) give GPU milliseconds per world pass, and
`lighting_probe` takes `BRI_TIME=1` for the same breakdown headless. A reporter
on an Intel machine can therefore send numbers without any new tooling.

## Measurements on this machine

RTX 5090 Laptop (Vulkan), SpeedKart Sand Castle sign view: 6299 bricks, 343
chunks, 11 brick lamps plus the player light. Frame GPU p50, no timing
overhead:

| | Classic | Unified |
|---|---|---|
| Before this batch's per-fragment brick lights | 0.1628 ms | 0.1726 ms |
| After | 0.1685 ms | 0.1909 ms |

The per-fragment change (the shadow-item fix) costs +0.006 ms Classic /
+0.018 ms Unified here, and its work is bounded: `light_cell`
(`crates/render/src/scene.wgsl`) returns immediately with no lights in the
grid, otherwise one storage load plus a radius rejection per fragment.

With `BRI_TIME=1` (the timestamp queries themselves add ≈ 0.02 ms):

| Pass | Classic | Unified |
|---|---|---|
| Sun shadows | 0.0055–0.0075 ms | 0.0054 ms |
| World | 0.1711–0.1713 ms | 0.1842 ms |
| End | 0.0003 ms | 0.0003 ms |

The same scene at `BRI_MSAA=1` renders the world pass in 0.1529–0.1556 ms
against 0.1711–0.1842 ms at 4×: MSAA is worth ≈ 0.02–0.03 ms here, i.e. this
scene on this GPU is not fill-bound. On a fill-rate-bound iGPU the ratios
shift, but the structure (one dominant world pass, a few-percent shadow pass,
no per-frame surprises) is hardware-agnostic.

No per-frame buffer or texture recreation exists: every `create_buffer` /
`create_texture` site in `scene.rs`, `shadow.rs`, `environment_probe.rs`,
`sky_exposure.rs` and `dynamic_sprites.rs` runs at init or on change (grid
resize, probe view, sprite capacity), and settings rebuilds reuse the device's
pipeline cache.

## Gaps found

1. **Bloom and ambient occlusion are outside the ladder.** `QUALITY_PREFS`
   carries the six v20 preset keys; bloom and `$pref::Video::AmbientOcclusion`
   default on and no tier turns them off, so an iGPU on Medium still pays two
   full-screen passes (AO in Unified and Dynamic only). Gating them in the
   ladder would deviate from "the values match Options' Graphics Quality
   presets" and change the look on every Low/Medium machine — a product
   decision, and one that wants Intel hardware to verify it helps.
2. **Medium keeps 4× MSAA at ≤ 1080p.** A documented choice in `pick()` (Low
   above 1080p), but MSAA is the biggest fill-rate multiplier the ladder does
   not lower at 1080p. Same category: decision, not defect.
3. **Options' Done always writes the six graphics keys** (`PRESET_PREFS`,
   `crates/ui/src/screens/options.rs`: "Done always stores them, even when they
   equal a stock default"). `first_run` disables the ladder once any of them
   exists. On current builds this cannot precede the ladder (above), and
   `save_settings` writes only overrides, so a default install never poisons
   itself. The residual risk is a settings file from a pre-ladder build whose
   Options was opened: the ladder would stay skipped forever. There is no safe
   fix — stored default values are indistinguishable from a player choosing
   them, and the repo's tests forbid ever overriding the player's choice — so
   this is flagged, not changed.
4. **`DeviceType::Other` → High.** Conservative for unknown discrete GPUs.
   The Vulkan backend forwards the driver-reported device type, and Intel iGPUs
   report as `IntegratedGpu` on typical drivers, so the ladder should fire for
   the reported hardware; an unusual driver reporting `Other` would get Best
   defaults instead.

## Verdict

No code changes ship for this item in this batch. The ladder, its gates and
the frame telemetry are the mitigation, and they are verified wired and
tested; the per-fragment brick-light change from the shadow item is measured
and bounded (+0.006 ms Classic on this scene). The gaps above need Intel
hardware or a product decision. If the item recurs, the session log line
(`fps average, median, 1% slowest, frames under 30 fps` plus the long-frame
breakdown) or the performance overlay's per-pass GPU ms is the number to ask
for — it localises the cost without the reporter needing a profiler.
