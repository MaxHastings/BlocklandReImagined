# 2026-12-28 Matched Golden Gate perf probe — three reproducible runs (source vs environment)

Dot assignment (performance/scale evidence). Candidate head `ecd0e29d7`
(`codex/first-principles-audit`). Follow-up to `2026-12-28-perf-scale-contention-and-scale-target.md`:
Dot's independent delta check (top processes 0.48/0.38/0.30/0.14 s over 4 s; Strata
not in the top 12; Qwen loaded but not generating) corrected the earlier
lifetime-CPU reading — the machine was idle enough. This note records the actual
matched runs.

## What was run

`target/playtest/perf_probe.exe content <report> "Golden Gate"` — the pinned
protocol (2560x1440 offscreen, 180 frames/view with 10 warm, TICKS = 2400 server
ticks, Golden Gate Bridge `v20/add-ons/map_slate/slate.mis`, 44,465 bricks,
8 bots / 2 vehicles / 8 players). Three runs, reports under `artifacts/perf/`
(`bridge-matched-2026-12-28-run{1,2,3}.json` + logs). The frozen baseline
(`docs/audits/claude-first-principles/baseline-bridge-perf.json`) and the prior
contended repro (`bridge-repro-2026-12-27.json`) were NOT modified.

## Results (baseline / repro-1227 / run1 / run2 / run3)

| metric | baseline | repro-1227 | run1 | run2 | run3 |
|---|---|---|---|---|---|
| bricks | 44465 | 44465 | 44465 | 44465 | 44465 |
| tick p95 ms | 4.434 | 4.051 | 4.098 | 4.082 | 4.030 |
| tick over budget | 5 | 3 | 3 | 4 | 2 |
| spawn_eye p95 ms | 1.110 | 51.183 | 3.227 | 3.168 | 3.158 |
| overview p95 ms | 0.546 | 73.173 | 4.049 | 4.055 | 4.106 |
| near p95 ms | 0.495 | 45.288 | 2.329 | 2.423 | 2.389 |
| upload ms | 2487.3 | 2031.1 | 65.6 | 74.0 | 70.5 |
| 1-brick upload ms | 1.5403 | 1.5404 | 2.2153 | 1.9853 | 1.7613 |
| mesh build p95 ms | 160.0 | 145.4 | 160.0 | 155.2 | 160.5 |
| vertex bytes | 65240640 | 65240640 | 65240640 | 65240640 | 65240640 |
| triangles | 453076 | 453076 | 453076 | 453076 | 453076 |
| load total ms | 42147 | 125527 | 37287 | 24877 | 25192 |
| load server ms | 10268.6 | 15737.7 | 12920.7 | 1285.1 | 1543.5 |

Run-to-run spread (run1..run3): tick p95 **1.7%**, spawn_eye p95 **2.2%**,
overview p95 **1.4%**, near p95 **4.0%**, mesh build p95 **3.4%**, upload
**12.8%**. Bricks / vertex bytes / triangles are **exact** (0% spread).

## Source behavior vs environment effect

- **Source (matches the frozen baseline):** bricks, vertex bytes and triangles
  are byte-exact; mesh build p95 ~160 ms (baseline 160.0); server tick p95
  ~4.03–4.10 ms (baseline 4.434, repro 4.051). The branch's code did not change
  these, and they reproduce.
- **Environment (consistent across the three runs, differs from baseline):**
  GPU frame p95 spawn ~3.2 / overview ~4.0 / near ~2.4 ms vs baseline
  1.11 / 0.55 / 0.50, and upload ~66–74 ms vs baseline 2487 ms. The baseline was
  the cold first run on this GPU (shader compilation inside the upload); these
  runs benefit from the warm on-disk shader cache, and MSIAfterburner plus other
  desktop GPU activity keep the frame times above the baseline's best case. The
  three runs agree with each other far better than they agree with the cold
  baseline, so this is a stable environment effect, not random contention.
- **Not the contention failure mode:** the 2026-12-27 repro (spawn 51 ms,
  overview 73 ms, near 45 ms) is 10–20× worse than these runs. Today's runs are
  reproducible and close to the baseline's CPU-side numbers.
- **Load-time variance is cache state, not source:** run1 (cold disk/shader
  cache) load server 12,920 ms vs run2/run3 (warm) 1,285 / 1,543 ms; load total
  37.3 s / 24.9 s / 25.2 s. Warm-cache runs are the comparable pair.

## Scale test (bounded synthetic workload) — blocked, build canceled by Dot

`crates/client/tests/large_build_perf.rs` is the existing bounded large-build
benchmark: it hosts a map in single player, loads v20 `.bls` **or the game's own
`….world.json` builds**, renders offscreen with the game's own instruments, and
supports **stacked saves** (`BRI_PERF_SAVE="a.world.json;b.world.json;…"` loads
several builds onto one map) — a bounded synthetic scale workload with no v20
import pipeline. The content ships **36 `.world.json` saves**
(`content/base/worlds/saves/`, ~83 KB–22.9 MB each, **276,612 bricks total**;
Golden Gate Bridge 44,465 is the largest single save, The Bedroom 33,739 next).

**Blocker (recorded, not retried):** the test binary is not built
(`target/release/deps/large_build_perf*` absent). A release build
(`cargo test -p bri-client --release --test large_build_perf --no-run`) was
started and is **canceled by Dot** because it starved the parallel corrective
work. Per instruction it is **not retried**. To size a stack, each
`.world.json`'s brick count must be read (done: counts recorded above); running
the stacked-save measurement remains pending a release build that another
agent/workstream owns. No scale measurement is claimed; the three matched runs
above are the preserved performance evidence.

## Next

- A future workstream with a release build can run `large_build_perf` with a
  stacked-save `BRI_PERF_SAVE` to measure an actual larger workload; read each
  `.world.json`'s brick count first to choose a stack that reaches a stated
  target.
- Maxwell's interactive playtest remains the acceptance gate. No merge, no
  release, no install.
