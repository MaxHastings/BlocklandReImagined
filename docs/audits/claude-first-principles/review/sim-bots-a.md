# sim-bots-a — first-principles review

## Intent

The slice is the whole bot brain: kinds/tuning, the tick pipeline
(`step/`), behaviour scoring with surprise and team terms, combat and the
shot chooser, sight under a shared ray budget, navigation on the walk grid,
package/objective grounding into a bounded planner, and the physical
measurement caches (`reach`, `reach::handling`). From scratch I would design
the same decomposition: sense → appraise → choose → route → act, with one
authority per fact (world state for physics, claims for advisory leases,
package counters for rules), engine data never content names, and bounded
budgets everywhere. That is essentially what the code does, and it holds up:
the authority split is clean (claims are advisory, never grant tool/seat use;
objective planning never mutates state; reports inform hooks, never decide),
budgets gate every scan, and cadence/beat staggering spreads the work. The
slice is dense and mostly earns its complexity; the findings below are the
places where the recurring-cost discipline slips.

## Findings

### 1. `[perf] [medium] [confirmed]` — `crates/sim/src/session/bots/extras.rs:365`

`bot_incoming` re-snapshots the entire vehicle world every tick for every
grounded dodging bot, although the same snapshot is already taken once per
tick.

- Scenario/cost: `step_bots` (`crates/sim/src/session/bots.rs:791`) calls
  `observe_bot_objects` (`interactions.rs:314-319`), which snapshots all
  vehicles once and stores them in `self.bots.objects` — the exact Vec that
  `interactions/traffic.rs:63` and `work_objectives.rs:453` then reuse.
  `bot_incoming` instead calls `world.snapshot(&self.simulation.physics)`
  (`extras.rs:365`), which allocates a fresh Vec of every vehicle's snapshot
  (`crates/vehicles/src/world.rs:3123`). The lane runs per tick for every
  bot with `tactics.dodge` while grounded, not carrying, and not on dodge
  cooldown (`extras.rs:493-500`); `next_dodge` is only set after a dodge
  actually fires, so in ordinary fighting this passes every tick. Cost is
  O(bots × vehicles) snapshot allocations per tick, on top of the projectiles
  scan (`extras.rs:400`) and up to `LOOKAHEAD` quadratic iterations per
  candidate (`predicted_hit`, `extras.rs:187`).
- Root cause: a second source of the same per-tick vehicle view on the
  hottest bot lane; the reuse pattern exists right next door.
- Smallest correct fix: iterate `&self.bots.objects` instead of re-snapshotting
  (the loop still needs `world.definition` and `world.seat_occupant`, which
  it already has; `bots.objects` is refreshed at the top of the same tick, so
  freshness is identical).
- Deletes: the duplicate snapshot allocation on the dodge lane.

### 2. `[perf] [medium] [likely]` — `crates/sim/src/reach/handling.rs:75-92`

`Handling::of` holds the global `MEASURED` mutex across the measurement, and
its cache never evicts.

- Scenario/cost: on the first ask for a definition+scale, the lock is taken at
  line 77 and `Self::measure` runs at line 84 still holding it — up to
  `BUDGET_SECONDS = 160` simulated seconds of real vehicle physics on the
  caller's thread (lines 30-36; the stock car takes under half). The sibling
  measurement cache in the same module family does the opposite deliberately:
  `Reach::of` measures *outside* the lock ("another tuning's measurement need
  not wait on this one", `crates/sim/src/reach.rs:205-206`) and caps at
  `MEASURED_KEPT` (reach.rs:212-214). The divergence is the codebase's own
  evidence that this is a hazard, not a style choice. `Handling::of` is called
  per tick per driving bot from `bot_seated_input`
  (`crates/sim/src/session/bots/interactions.rs:1961`), so any concurrent
  asker (tests, the traffic lane at `interactions/traffic.rs:431`, another
  session in-process) blocks on a first-measure for its whole budget.
  Secondarily: the static cache is keyed by the pack's fingerprint *string*
  (line 67) and entries are only ever pushed — every vehicles-pack reload
  leaves the old fingerprint's entries (and their `Arc<Handling>`) behind
  forever, unbounded across reloads.
- Marked `likely` on impact: within the single-threaded tick the lock hold is
  harmless; it matters when a second thread asks concurrently, which the API
  (`pub fn of`) and the mutex itself admit is possible.
- Root cause: cache-and-measure written opposite to the pattern its sibling
  established in the same subsystem.
- Smallest correct fix: copy the hit out under the lock, measure outside it,
  re-acquire and insert if still absent (exactly `Reach::of`); evict entries
  whose fingerprint no longer equals the current `catalog_fingerprint()`, or
  cap the list like `MEASURED_KEPT`.
- Deletes: the lock-across-measure window and the unbounded static growth.

Nothing else in the slice rose above the noise floor. Things I challenged and
dropped as non-findings, with reasons, are listed below; the settled-decision
docs (STATUS.md, npc-guard-rails, objective-driven-integration) were respected
throughout — the planner-never-mutates rule, advisory-only claims, budgeted
planning, and engine-data-only scoring are settled design, not flagged.

## Retained exceptions

- `spots.rs:339` weighs other standing places only when `here`'s shot could be
  beaten (or an anchor is in force): earns its place because the shot chooser
  is the slice's most expensive per-bot work and this caps it at 7 runs per
  planning turn.
- `extras.rs:493-509` re-judges incoming threats every tick while grounded:
  earned — a shot's path changes every tick; the `judged` filter and
  `next_dodge` cooldown keep the *reaction* one-shot, not the scan.
- `perception.rs:683` polls watchers/fast motion only on a 12-tick cadence and
  only for eligible bots: earned — `bot_sees_player` per nearby peer is rays,
  and rays are the tick's scarcest shared budget.
- `sight.rs:193` skips the full reassessment while a retained target holds and
  the review beat has not come: earned — retention must not re-scan the whole
  peer list every tick, and the budget/refusal path (`sightlines.rs:283-328`)
  keeps the answer honest otherwise.
- `combat.rs:96-101` `Budget::share` clones the owners Vec per planning turn:
  left alone — at most `MAX_BOTS` entries, once per throttled planning turn,
  not a hot-path cost.
- `turn.rs:141` `step.validate(self, bot, tick % 30 == bot % 30)`: earned —
  staggers the expensive per-step validation across ticks per bot.
- `tactics.rs:430-441` `plain_scripts` rejecting anything but the ordinary
  throw's arm/launch/use scripts: earned — an unmodeled scripted attack must
  be explicitly unsupported, never silently approximated (project contract).
- `handling.rs:99-128` bounding measurement at 160 simulated seconds and
  keeping partial results: earned — one odd chassis cannot cost unbounded
  tick time, deterministically.

## Coverage

Slice line counts are stale (several files grew since); coverage below is what
I actually read, in full, in this audit. `full` means every line including
tests.

```
crates/sim/src/bot_kind.rs	full
crates/sim/src/bot_kind/surprise.rs	full
crates/sim/src/bot_kind/team.rs	full
crates/sim/src/bot_kind/tuning.rs	full
crates/sim/src/reach.rs	full
crates/sim/src/reach/handling.rs	full
crates/sim/src/session/bots/ability.rs	full
crates/sim/src/session/bots/act.rs	full
crates/sim/src/session/bots/arming.rs	full
crates/sim/src/session/bots/behaviour.rs	full
crates/sim/src/session/bots/brain.rs	full
crates/sim/src/session/bots/breach.rs	full
crates/sim/src/session/bots/cadence.rs	full
crates/sim/src/session/bots/charged_control.rs	full
crates/sim/src/session/bots/claims.rs	full
crates/sim/src/session/bots/combat.rs	full
crates/sim/src/session/bots/combat_objectives.rs	full
crates/sim/src/session/bots/contest.rs	full
crates/sim/src/session/bots/controls.rs	full
crates/sim/src/session/bots/cooldown.rs	full
crates/sim/src/session/bots/explore.rs	full
crates/sim/src/session/bots/extras.rs	full
crates/sim/src/session/bots/fire.rs	full
crates/sim/src/session/bots/harm.rs	full
crates/sim/src/session/bots/hearing.rs	full
crates/sim/src/session/bots/intents.rs	full
crates/sim/src/session/bots/interactions.rs	full
crates/sim/src/session/bots/interactions/ramp.rs	full
crates/sim/src/session/bots/interactions/recovery.rs	full
crates/sim/src/session/bots/interactions/road.rs	full
crates/sim/src/session/bots/interactions/traffic.rs	full
crates/sim/src/session/bots/lifecycle.rs	full
crates/sim/src/session/bots/looks.rs	full
crates/sim/src/session/bots/navigation.rs	full
crates/sim/src/session/bots/objectives.rs	full
crates/sim/src/session/bots/objectives/discover.rs	full
crates/sim/src/session/bots/objectives/project.rs	full
crates/sim/src/session/bots/objectives/turn.rs	full
crates/sim/src/session/bots/package_objectives.rs	full
crates/sim/src/session/bots/path.rs	full
crates/sim/src/session/bots/perception.rs	full
crates/sim/src/session/bots/physical_objectives.rs	full
crates/sim/src/session/bots/planning.rs	full
crates/sim/src/session/bots/reports.rs	full
crates/sim/src/session/bots/search_memory.rs	full
crates/sim/src/session/bots/shove.rs	full
crates/sim/src/session/bots/sight.rs	full
crates/sim/src/session/bots/sightlines.rs	full
crates/sim/src/session/bots/spots.rs	full
crates/sim/src/session/bots/step/aim.rs	full
crates/sim/src/session/bots/step/appraise.rs	full
crates/sim/src/session/bots/step/choose.rs	full
crates/sim/src/session/bots/step/finish.rs	full
crates/sim/src/session/bots/step/gaze.rs	full
crates/sim/src/session/bots/step/mod.rs	full
crates/sim/src/session/bots/step/motion.rs	full
crates/sim/src/session/bots/step/perform.rs	full
crates/sim/src/session/bots/step/play.rs	full
crates/sim/src/session/bots/step/route.rs	full
crates/sim/src/session/bots/step/sense.rs	full
crates/sim/src/session/bots/surprise.rs	full
crates/sim/src/session/bots/tactics.rs	full
crates/sim/src/session/bots/team.rs	full
crates/sim/src/session/bots/tuning.rs	full
crates/sim/src/session/bots/weapon.rs	full
crates/sim/src/session/bots/why.rs	full
crates/sim/src/session/bots/work_objectives.rs	full
```

Verification reads outside the slice (callers, not findings): `session/bots.rs`
(`step_bots`, observe-once-per-tick), `vehicles/src/world.rs` (`snapshot`
allocation, `catalog_fingerprint` returns a cached `&str` — no per-call cost).