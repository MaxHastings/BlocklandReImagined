# Review: events-minigames-runtime

## Intent

Three crates, one job: turn authored wrench-event rows into deterministic,
budgeted server-side actions (`crates/events`), decide who may act on whom and
what membership/score/round state a player or object has (`crates/minigames`),
and get those packages onto every peer's disk safely (`crates/package`). The
from-scratch design I would build is close to what exists: a typed catalog +
compiled actions with counted budgets (not wall clock), a pure state machine
returning effects to the host, and content-addressed, hash-verified package
distribution. The machinery mostly earns its existence; the findings below are
where recurring cost, dead duplication or transition edges diverge from it.

## Findings

### 1. [perf] [medium] [confirmed] — scheduler picks the next row by scanning every origin, per step
`crates/events/src/runtime.rs:999-1018` (`EventWorld::advance`)

Each step of the work loop iterates **all** origin queues, reads each queue's
head, does a `scope_of` BTreeMap lookup per origin, and takes the global min.
Cost per executed row is O(origins), origins bounded at 1024, steps per phase
at 32768, and `advance` runs every tick (`crates/sim/src/session/events.rs:898`,
120 Hz). Worst case ~33M comparisons per tick just to schedule; even a
modest 200 origins with a busy phase is 6.5M per tick. The phase-end reporting
adds two more full walks of every queued job (`runtime.rs:1124-1145`), so a
tick with a full queue (pending cap 131072) walks it twice more for nothing
changed. Root cause: per-origin budget/deferral boundaries are recomputed by
scanning instead of stored. Smallest correct fix: one global `BinaryHeap` keyed
`(due, order, sequence)` (the key already carries the exact v20 order), with
blocked/spent origins skipped lazily on pop; report counters accumulated during
the loop instead of re-walked. Deletes: the per-step scan, `spent` filtering at
selection time, both end-of-phase walks.

### 2. [perf] [medium] [confirmed] — every executed row builds trace strings nobody reads
`crates/events/src/runtime.rs:1172-1227` and `1387-1402`

For each condition of each executed row, the runtime formats a multi-field
`format!` (subject/property/compare label scans plus two
`condition_value_label` calls) and passes it to `host.trace` — then formats one
more for the row run and one for the applied result. The host drops all of it
unless that brick is explicitly traced (`crates/sim/src/session/rules.rs:308-311`
early-returns; tracing is an opt-in `/ruleexplain` debug feature). The strings
are built eagerly at the call site, so the common case pays up to ~10 String
allocations plus array scans per row, 120 times a second under event load —
pure waste, and it scales with rows run, not with anyone watching. Smallest
correct fix: give `Host` a `tracing(&self, source: Id) -> bool` (or make `trace`
take a closure) and gate the three call sites. Deletes: nothing else; the
formatting stays but only runs when traced.

### 3. [dead] [medium] [confirmed] — the whole event checkpoint format has no shipping caller, and encodes a stricter rule than the runtime
`crates/events/src/runtime.rs:215-230` (`CHECKPOINT_SCHEMA`, `Snapshot`),
`1475-1618` (`save`/`restore`)

`EventWorld::save`/`restore` and the ~120-line restore validator are referenced
only by `crates/events/tests/runtime.rs` and `crates/events/examples/events_probe.rs`.
The shipping host never snapshots the world: it rebuilds programs from brick
saves (`crates/sim/src/session/events.rs:402,488,522`) and queued jobs die with
the session — which is fine, v20 does not persist queued events either. Worse,
the dead validator hard-codes assumptions the live runtime does not enforce:
restore refuses a Reappear job due more than 300 s out (`runtime.rs:1567-1575`),
while `disappear` compiles `i(0) as i32` with no clamp (`catalog.rs:661-663`,
contrast `fakeKillBrick`'s cited `clamp(0, 300)` at `catalog.rs:664-668`) and the
live runtime schedules the reappear with no bound. If anyone ever wires the
checkpoint up, a catalog allowing disappear > 300 s makes every save with such
a row unloadable. From-scratch design: either persist the job queue (then bound
`Disappear.seconds` at compile time, like fakeKill, and derive the horizon from
that bound) or delete `save`/`restore`/`Snapshot` and let the tests construct
worlds directly. A second, stricter schema that nothing ships is a trap.

### 4. [perf] [low] [confirmed] — per-activation and per-removal full scans of the pending queue
`crates/events/src/runtime.rs:340-351` (`pending_for_scope`), `554-561`+`584-620`
(`remove_brick` → `cancel_source(All)` → `retain_jobs`)

`schedules_exceeded` (`crates/sim/src/session/quotas.rs:113-121`) calls
`pending_for_scope` on every activation that would schedule ≥1 row; it walks
every queued and held job and does a brick lookup each. Every `remove_brick`
runs `retain_jobs`, a full queue walk, even when the brick has no jobs at all.
Mass destruction of event bricks (an explosion taking hundreds) is therefore
O(pending × bricks removed); a heavy-traffic tick with a deep queue pays O(pending)
per trigger. Smallest correct fix: keep a per-source job count in the existing
`delayed`-style index (extend it to non-cancelable jobs, or add a source→count
map) so cancel and scope queries are O(1) admission checks, walking only on a
real hit; skip `retain_jobs` entirely when that count is zero.

### 5. [bug] [low] [confirmed] — `set_addon_settings` applies changes non-atomically
`crates/minigames/src/teams.rs:172-199`

The loop mutates `g.addon_settings` / team maps change by change; a `Capacity`
error at line 189-190 (new key, map at 512) returns `Err` **after** earlier
changes were applied, with no `Effect::AddOnSettings` emitted — host state
changed, rules and clients never told, and the caller sees a failure.
`set_teams` in the same file validates everything before mutating; do the same:
count distinct new keys per map up front against `MAX_ADDON_SETTINGS`, then
apply. Deletes: the mid-loop error path.

### 6. [design] [low] [likely] — a second shared server game is accepted, and world bricks then belong to no game
`crates/minigames/src/rules.rs:49-66` (`host_create_shared`) vs
`crates/minigames/src/lib.rs:754-757` (`host_create`)

`host_create` refuses when **any** server game exists (`any(MiniGame::is_server)`);
`host_create_shared` refuses only when an **exclusive** one exists
(`server_game()`). Two rules packages each calling `host_create_shared` leave two
server-owned games; `server_game()` returns `None` (neither is exclusive), so
`resource_game` for the SERVER account (`crates/minigames/src/policy.rs:135-139`)
finds no game and the world's own bricks (owner 0) are claimed by nobody, and
`MiniGame::is_exclusive`'s "the server's only mini-game" invariant is broken.
One-line fix: check `self.games.values().any(MiniGame::is_server)` like
`host_create` does. (Likely rather than confirmed because I did not trace
every rules caller; the crate's own docs say "At most one runs".)

### 7. [design] [low] [confirmed] — join refusals travel as prose and are parsed back
`crates/package/src/environment.rs:216-287` (`refusal`/`describe`/`parse_refusal`),
consumer `crates/client/src/add_ons.rs:103`

The server renders mismatches into human sentences, and the client recovers
structured `RefusedPackage`s by string-parsing its own error text
(`strip_prefix("server has ")`, `split_once(", you have ")`, `PackageRef`'s
Display format). Two sources of truth for one fact: any edit to the Display impl
or sentence templates silently disables the client's download flow
(`parse_refusal` → `None` → no package list to fetch). Smallest correct fix:
carry `Vec<Mismatch>` (or the blocking subset) as structured data on the
join-refusal channel; keep `describe` for the log line only. Deletes:
`parse_refusal` and its string grammar.

### 8. [bug] [medium] [question] — "junctions are refused" rests on std reporting junctions as symlinks
`crates/package/src/path.rs:50-68` (`inside`), used by `environment.rs:341`
(`hash_dir`), `sync.rs:122,280` (`Listing::of`, `stream_files`), `addon.rs:145`
(`stage`), `music_folder.rs:110` (scan)

Every containment check is `file_type().is_symlink()` / `symlink_metadata` per
segment, documented as covering "a symlink, or a junction on Windows". On
Windows, directory junctions carry `IO_REPARSE_TAG_MOUNT_POINT`, and std has
historically reported them as plain directories, not symlinks; if that still
holds, a crafted Add-On containing a junction pointing outside the content root
is walked, hashed, staged and copied through it — the exact escape the module
docs promise to refuse. I could not verify std's current behaviour from this
worktree (no builds allowed), so this is a question, not a confirmed bug. If it
holds, the fix is one explicit reparse-point check (`std::os::windows::fs`
metadata flags or `symlink_metadata` + `file_type().is_symlink() || is reparse`)
in `path::problem`/`inside` and the directory walkers, which then fixes all five
callers at once.

### 9. [perf] [low] [confirmed] — every library scan reads every package's import report whole
`crates/package/src/library.rs:1384-1394` (`entry` → `health::import_problems`),
`crates/package/src/health.rs:311-322`

Each `Library::scan` reads and JSON-parses every installed package's
`import-report.json` (up to 16 MiB each, `health.rs:257`) just to lift a few
arrays, and `scan` reruns after every list change (`write_lists`,
`install_staged`, `uninstall`) — the Add-Ons screen re-reads the whole tree per
toggle. Bounded, disk-speed, UI-frequency; worth a cache keyed on
(size, modified) like `environment::FileHashes` if it shows up in startup
budgets, otherwise leave it.

## Retained exceptions

- **Global `(due, order, sequence)` ordering with per-origin budgets**
  (`runtime.rs:992-1015`): the scan is the cost I flagged (#1), but the single
  interleaved order itself is right — v20 runs one scheduled queue and the test
  at `crates/events/tests/runtime.rs:838` pins the two-clicks-one-tick relay
  interleaving a heap would also preserve.
- **Counted budgets, no wall clock** (`Limits`, `row_cost`, `cost_per_scope`):
  the settled "Budgets, not pacing" decision; `Instant::now()` appears only as
  the watchdog in `sim/src/session/events.rs:895-917`.
- **`disappear` seconds uncapped at compile** (`catalog.rs:661`): the shipped
  UI catalog caps it at 300 (`crates/ui/src/models/events.rs:594-597`), matching
  the restore horizon; I keep the compile unclamped only because finding #3
  asks for the bound to move to one place, not for a second clamp.
- **`may_recover_vehicle` never evicts a human or nested passenger**
  (`semantics.rs:84-88`): fidelity rule, cheap, tested shape.
- **`sound_allowed(!looping && spatial)`** (`semantics.rs:89-91`): v20's sound
  event only plays one-shot spatial sounds; odd-looking but sourced.
- **`set_palette_len` not revalidating installed rows** (`runtime.rs:309-320`):
  documented; the host reinstalls programs, and revalidating 65536 programs on
  a palette grow would be the expensive wrong choice.
- **`CODE_EXTENSIONS` blocklist for downloads** (`sync.rs:55-59`): best-effort
  data-only policy on top of the sandbox decision; extension lists are the
  honest mechanism for "servers send data, never code".
- **`FileHashes` 5-second SETTLED guard** (`environment.rs:401-403`): a file
  changed inside its timestamp resolution must not be cached; cheap insurance
  against a stale environment hash refusing every join.
- **`keep_add_on_rules` overwriting UI-submitted settings** (`minigames/lib.rs:382-392`):
  the Mini-Game dialog genuinely has no fields for Add-On-set bodies/match
  rules; keeping them is the only non-destructive choice.

## Coverage

crates/events/src/bots.rs	full
crates/events/src/catalog.rs	full
crates/events/src/convert.rs	full
crates/events/src/lib.rs	full
crates/events/src/model.rs	full
crates/events/src/rules.rs	full
crates/events/src/runtime.rs	full
crates/events/src/semantics.rs	full
crates/events/src/testing.rs	full
crates/minigames/src/lib.rs	full
crates/minigames/src/model.rs	full
crates/minigames/src/persistence.rs	full
crates/minigames/src/policy.rs	full
crates/minigames/src/rules.rs	full
crates/minigames/src/teams.rs	full
crates/package/src/addon.rs	full
crates/package/src/capability.rs	full
crates/package/src/classic.rs	full
crates/package/src/core_addons.rs	full
crates/package/src/defaults.rs	full
crates/package/src/diag.rs	full
crates/package/src/environment.rs	full
crates/package/src/health.rs	full
crates/package/src/id.rs	full
crates/package/src/json_edit.rs	full
crates/package/src/lib.rs	full
crates/package/src/library.rs	full
crates/package/src/music_folder.rs	full
crates/package/src/packages.rs	full
crates/package/src/path.rs	full
crates/package/src/setting.rs	full
crates/package/src/sync.rs	full
crates/package/src/testing.rs	full

(Note: files read in full include their `#[cfg(test)]` modules; the slice's
"shipping lines" counts differ from on-disk totals for several files, e.g.
runtime.rs 1719 on disk vs 1620 listed, library.rs 2185 vs 1612. Everything on
disk was read.)
