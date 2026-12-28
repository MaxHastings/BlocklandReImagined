# Reviewer brief: first-principles audit

Blockland ReImagined rebuilds Blockland v20 in Rust (server-authoritative
multiplayer building game: bricks, events, mini-games, weapons, vehicles, bots,
Add-Ons). The v20 experience is the fidelity reference. Product and platform
decisions: `docs/STATUS.md` ("Decisions already made" are not reopened),
`docs/architecture/platform-principles.md`, `AGENTS.md`.

## Your job

Review the shipping code listed in your slice file
(`docs/audits/claude-first-principles/slices/<slice>.txt`: path, shipping
lines). **Read every listed file in full** with the Read tool, in chunks. Grep,
doc comments, names and tests are not evidence of behaviour. You may read any
other file (callers, tests) to verify a claim.

For each mechanism ask: what is the player or modder meant to get, how would we
design it from scratch, and does today's design earn its existence? Challenge
every special case, gate, immunity, override, magic threshold, duplicate
mechanism, second source of truth, stale state, half-finished migration,
obsolete abstraction and workaround. Look hard for:

- correctness bugs, especially across transitions (join/leave, death/respawn,
  mount/dismount, map change, save/load, undo, mini-game start/end, Add-On
  enable/disable, reconnect, host shutdown) and combinations of features;
- hostile-input and failure-recovery holes (network data, save files, Add-Ons);
- duplicated authority (two places deciding the same gameplay/physics fact);
- recurring cost: per-tick / per-frame / per-player allocations, clones, full
  scans, repeated hashing or serialization, O(n*m) work, redundant copies of
  data, wasted bandwidth, work done when nothing changed. Name the frequency
  and the scale that makes it matter (the target is a million bricks at 60 fps,
  and many players and bots);
- dead code and tests that pin behaviour nobody wants.

## Rules

- **Read-only.** Edit nothing except your report file. No cargo builds or
  tests, no git writes, no launching the game, no subagents.
- Never touch the v20 or Blockland install folders, any other worktree,
  branch or open PR other than this one (`audit/claude-first-principles`).
- Verify each finding by tracing the code. Mark it `confirmed` (you traced the
  whole path), `likely`, or `question`. A wrong finding costs more than a
  missing one. Do not pad with style nits.

## Report

Write `docs/audits/claude-first-principles/review/<slice>.md`:

1. **Intent**: a few lines on what this code is for and the from-scratch design.
2. **Findings**, most valuable first. Each: `[bug|design|perf|dead]`
   `[high|medium|low]` `[confirmed|likely|question]`, `file:line`, what goes
   wrong (concrete scenario or cost), root cause, the smallest *correct* fix
   (rewrite if the design is the cause), and what it deletes.
3. **Retained exceptions**: odd-looking rules you challenged and keep, with the
   one-line reason each earns its place.
4. **Coverage**: one line per file of your slice: `path<TAB>read` where read is
   `full`, `partial a-b,c-d` or `none`. Be exact; honest partial coverage is
   fine, false `full` is not.

Your final message to the caller: at most 25 lines, the top findings only.
