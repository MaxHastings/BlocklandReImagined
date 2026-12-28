# 2026-12-27 Perf probe reproduction and the contention finding

Re-ran the re-wired `perf_probe` (release) on Golden Gate Bridge to ground the
performance package against the frozen baseline (`baseline-bridge-perf.json`,
commit `b6852a87a`). Output: `artifacts/perf/bridge-repro-2026-12-27.json`
(the frozen baseline is untouched).

## Code-level reproduction: confirmed

The run reproduces the baseline's world and simulation exactly, so the probe
re-wire and this branch's changes did not alter the measurement semantics:

| Metric | Baseline | Repro | Match |
|---|---|---|---|
| Bricks | 44,465 | 44,465 | exact |
| Adapter | RTX 4070 SUPER (Vulkan) | same | exact |
| Resolution | 2560x1440 | same | exact |
| World triangles | 453,076 | 453,076 | exact |
| World vertex bytes | 65,240,640 | 65,240,640 | exact |
| Rendered pixels differing | 8.95e-6 / 8.14e-7 / 3.23e-5 | identical | exact |
| Pose bytes/s/peer | 149,875.9 | 149,875.9 | exact |
| Checkpoint compressed bytes | 316,464 | 316,464 | exact |
| One-brick chunk upload | 1.5403 ms | 1.5404 ms | exact |
| Server tick p95 | 4.43 ms | 4.05 ms | within noise |
| Ticks over budget | 5 / 2400 | 3 / 2400 | within noise |

The rendered output is pixel-identical and the server tick / replication match,
so the engine behaviour is unchanged.

## Environment is NOT matched: no reliable perf measurement now

The GPU frame times and load are far slower than the baseline, and this is
contention, not a code regression (pixels and server tick match):

- GPU frames spawn_eye p95: **51.18 ms** vs baseline **1.11 ms** (46x); near
  45.29 vs 0.50; overview 73.17 vs 0.55.
- Quality variants ~9x slower (msaa4 spawn_eye p95 322.8 vs 34.25).
- `load.total_ms` 125.5 s vs 42.1 s; `server_map_and_world_ms` 15.74 s vs
  10.27 s.

The machine is under active load: Maxwell is at the monitor (ChatGPT, several
chrome windows, WindowsTerminal), `strata` holds ~40 GB, and MSIAfterburner is
running. Per AGENTS.md, local GPU suites and benchmarks while Maxwell is active
distort performance. So this run confirms the code reproduces but cannot ground a
matched before/after perf claim. A matched GPU/load measurement needs an idle
machine (no active playtest or heavy desktop use).

## Consequence for the perf package

The three named high-impact items were assessed against the code (see FINDINGS):
render vertex re-upload is already dirty-gated for stationary scenes, quota
scans are event-driven (not the tick bottleneck at baseline), and `Catalog::only`
cloning is a cross-crate refactor with a modest win at the 0.8 GB shipped-content
scale. None yields a safe, measurable baseline-scale win, and the "performance is
the headline" target (STATUS.md: a million bricks at 60 fps) is a workload the
44k-brick baseline does not exercise. So the honest position is: no baseline-scale
perf change is warranted among the named items; the scale-targeted optimisations
need the million-brick workload and an idle machine to measure.

## Commands

- `cargo build --release --package bri-client --bin perf_probe` (17m, sccache).
- `BRI_CONTENT=<content> ./target/release/perf_probe.exe content
  artifacts/perf/bridge-repro-2026-12-27.json "Golden Gate"` — exit 0.

## Next

Record the contention finding; proceed to the remaining integrated validation
(scoped checks, workspace coherence) and the final package against the exact
final SHA, with the matched perf measurement deferred to an idle machine.