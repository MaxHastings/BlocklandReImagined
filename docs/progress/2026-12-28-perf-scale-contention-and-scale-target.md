# 2026-12-28 Performance/scale evidence: contention blocks matched benchmark; scale target determined

Dot assignment (performance/scale evidence only, distinct from the independent
code/package reviewer). Candidate head at the time of writing: `e2461b8d0`
(`codex/first-principles-audit`, all pushed). No merge, no release, no install;
packaging scripts and the audit review were not touched; no build deleted.

## Contention check (before any benchmark) — machine is NOT idle

Sampled on the worktree PC (GPU is the same as the frozen baseline:
NVIDIA GeForce RTX 4070 SUPER, driver 616.92):

- **CPU load fluctuates 7–65% over 6 s samples (avg 32.2%, max 65%)** —
  significant contention for CPU-bound measurement.
- **MSIAfterburner is running** (GPU monitoring overlay; hooks the GPU driver
  and can distort GPU frame-time measurement).
- Heavy background processes hold CPU: `strata.exe` (pid 25588, from another
  worktree, 32,555 s accumulated CPU), multiple `chrome` instances,
  `ChatGPT.exe`, `WindowsTerminal`, `Discord`, `claude`, `LlamaApp`.
- GPU memory 10,379 / 12,282 MiB used (84%); GPU compute utilization 1–11%
  (mostly desktop compositing; no GPU compute app actively generating).
- No cargo/rustc/sccache build is running (so no build contention).

This is the same failure mode as the prior contended reproduction run
(`artifacts/perf/bridge-repro-2026-12-27.json`): a matched GPU/load benchmark
run now would not be comparable to the frozen baseline. **No benchmark was
run**, because a contended result presented as evidence would be misleading.

## Scale target workload — determined honestly from the frozen baseline

Source: `docs/audits/claude-first-principles/baseline-bridge-perf.json`
(Golden Gate Bridge, `v20/add-ons/map_slate/slate.mis`, 44,465 bricks,
162 chunks, 329 batches, RTX 4070 SUPER, 2560x1440).

Per-brick / per-chunk costs (from the frozen baseline):

| Metric | Per brick | Per chunk (162) |
|---|---|---|
| world mesh build (p95 160.0 ms) | 0.0036 ms (3.6 µs) | 0.988 ms |
| upload_map_and_world (2487.3 ms) | 0.0559 ms (55.9 µs) | 15.354 ms |
| vertex bytes (65.2 MB) | 1.43 KB | — |
| triangles (453,076) | 10.19 | — |

Linear estimate to a 1,000,000-brick workload (22.5×): ~3,643 chunks,
~1.47 GB vertex data, ~10.2 M triangles, mesh build p95 ~3.60 s, upload ~55.9 s.
(Linear only — memory-bandwidth/cache effects at that scale are unmeasured.)

**Honest determination:**

- The frozen 44,465-brick baseline **is the smallest discriminating measured
  workload** for improvements at the shipped scale: mesh build p95 160 ms,
  upload 2487 ms, and server tick p95 4.43 ms (budget 8.33 ms) are all well
  above measurement noise and reproducible with the pinned protocol.
- A **million-brick SCALE claim** (load/memory at that size) needs a larger
  workload, which needs new map content. That is blocked by the content
  pipeline (`docs/content-regeneration.md`: the map-bundle regeneration path
  is paused; the addon-bundle path cannot re-import without a complete
  decompiled core — see `2026-12-27-slayer-ctf-packaged-fix.md`). So no
  million-brick measurement is claimed or possible now.
- Per-frame GPU cost at the shipped scale is already low (frames p95
  spawn 1.11 / overview 0.55 / near 0.50 ms) and the server tick is within
  budget (p95 4.43 ms of 8.33 ms); the baseline shows no per-frame bottleneck
  that a safe, evidence-backed change would obviously fix. The scale concern
  is load time and memory at large brick counts, not per-frame cost.

## Bounded reproducible test design (for an idle machine)

When the PC is idle (no MSIAfterburner, no heavy background processes, CPU
load < ~10% sustained), run the existing probe with the pinned protocol and
collect repeated comparable results — do not overwrite the frozen baseline:

```
# playtest-profile binary (matches the candidate's executables):
target/playtest/perf_probe.exe content <new-report.json> "Golden Gate"
```

Protocol (pinned in `crates/client/src/bin/perf_probe.rs`): 2560x1440
offscreen, 180 frames/view (first 10 warm), TICKS = 2400 server ticks,
Golden Gate world (44,465 bricks). Run it **3 times** and compare the
**median of each metric** against `baseline-bridge-perf.json`; record all
three reports under `artifacts/perf/` with distinct names. Compare only
same-hardware, same-protocol runs; the GPU must be the RTX 4070 SUPER.

## Why no improvement was made

No evidence-backed substantive improvement was identified that preserves
gameplay/visual behavior and is testable now: the per-frame costs are already
low and within budget at the shipped scale, the scale (load/memory) concern
needs a larger workload that the blocked content pipeline cannot produce, and
a fair before/after measurement is blocked by the contention above. Making a
change without a measurable, reproducible before/after would be a speculative
refactor, which this assignment forbids. The bounded test above is the
prerequisite for any future performance change.

## Next

- When the machine is idle, run the bounded test (3 repetitions, median
  compared to the frozen baseline) and record the reports under
  `artifacts/perf/`.
- If a larger workload is needed for a scale claim, unblock the content
  pipeline first (complete decompiled core + grouped-layout re-wire).
- Maxwell's interactive playtest remains the acceptance gate; no merge,
  no release.
