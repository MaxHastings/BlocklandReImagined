# 2026-12-27 Audit artifact reclaim and the stale-generation reply revert

Two housekeeping items between work packages on `codex/first-principles-audit`.

## Disk reclaim (Max asked for the ~118 GiB audit footprint)

Measured at the checkpoint: C: free was ~963 GB with two audit-owned target
folders — `claude-audit` (49.8 GB) and this worktree `first-principles-audit`
(118 GB: debug 89.7 GB of which incremental 58.3 GB + deps 27.7 GB, playtest
28.3 GB). No cargo/rustc build was running (only the shared sccache server).

- **Reclaimed now:** the `claude-audit` worktree's `target/` (49.8 GB). Its
  commit `c6c738155` is an ancestor of this branch's HEAD (work preserved in git
  history and the PR branch) and the worktree was clean, so its build output is
  obsolete. Deleting it freed 42.8 GB (free 963.5 → 1006.3 GB). It is not this
  worktree's build cache, so it does not force any rebuild here.
- **Retained for current work:** this worktree's `target/` (debug + playtest).
  The perf package and final validation still build here; purging the warm cache
  "merely to force a full rebuild" is exactly what Max warned against. The
  incremental (58.3 GB) and deps folders speed the next debug builds.
- **At final handoff:** reclaim the rest of the audit-owned compilation
  artifacts (incremental + stale deps) once the final package is built, retaining
  the playable package, evidence, source/content/saves and the sccache cache
  still useful for current work. Report actual disk reclaimed then.

## Stale-generation command reply: reverted as unsafe

Max flagged that routing a replaced-generation command's `request.sequence`
reply to the new peer's connection could correlate with an unrelated new command
(sequence reuse). Verified and agreed:

- A resumed client is a **new** `Client` whose sequence restarts at 0
  (`net/src/client.rs:1076`, `request_with_aim` does `checked_add(1)` per client).
- The old command carried the old client's sequence `N`. Replying `Reply {
  sequence: N }` on the new connection can collide with a later new command of
  the same sequence and satisfy `ensure!(reply == sequence)` — mistaking it for
  that command's answer.
- Traced the waiter: on resume the stale connection is closed
  (`server.rs:2370`), so the old client's `receive()` bails on
  `Incoming::Closed` (`client.rs:1200`). The waiter ends on closure, not on the
  full stall budget — the "stall" is narrow, and the silent discard is correct
  because the waiter is already terminated. No safe reply target exists without a
  per-connection sequence space.

Reverted `c6f86a817` (`54d669bde`); FINDINGS disposition recorded (`789d2ab88`).
`cargo check --package bri-net` clean.

## Next

The measured high-impact performance package: render vertex upload dirty flags,
quota scaling, Catalog cloning — matched representative workloads against the
frozen bridge baseline — then remaining integration and the current final package.