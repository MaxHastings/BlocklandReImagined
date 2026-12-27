# Review: addon-ports (~13,100 shipping lines — ported Add-Ons)

## 1. Intent

These are the game's Add-Ons as host-side Rhai rules: Slayer (teams, rounds,
lives, capture points, spectating, chat, fly-through camera), Slayer CTF
(flags), New Duplicator / Duplorcator / Fill Can (brick selection and copying,
delegated to the engine's copy ops), Tier+Tactical ammo/headshot/crit rules,
hole-bot appearance/weapon/gesture ports, Shark policy, TrenchDigging,
PlayerThrowing, Hookshot/Grapple, and the shipped packages (samples, showcase,
stresslab, playground). The design is right for the platform: the scripts own
policy (who joins which team, what a hit is worth, what a wrench row does) and
push every world-changing fact through engine ops with trust/budget checks.
Fidelity notes cite the original Add-On function each port names. Engine
semantics I verified while tracing: `set_archetype(p, "")` forgets the kept
choice but leaves the current body (`perform/player.rs:82-84`,
`bodies.rs:165-169`); Rhai 1.26 `&&`/`||` short-circuit and `trim`/`replace`
mutate in place; `end_round` sets `round_over` and a reset clears it
(`minigames/src/lib.rs:925-947`); `on_tick` runs at the package's
`tick_interval` (Slayer 12 ticks = 10 Hz, CTF 30, Shark/Hookshot 1 = 120 Hz,
Throwing 12).

## 2. Findings

### [bug] [medium] [confirmed] — Slayer runs points/time victory checks during the fly-through intro, on the previous round's clock
`crates/addon-import/ports/gamemode_slayer/rules/slayer.rhai:2087-2089` (with
`check_time` 1174-1196, `time_left` 1170-1173, `start_fly_through` 4075-4087,
`running` 75-78).
`on_tick` skips reset/countdown/round-over states but reaches `check_points`
and `check_time` whenever `r.flying` is set (fly-through intro): `running()`
exists precisely to exclude flying, and `check_lives` honours it, but the
other two victory checks never consult it. During the intro `r.clock` is the
previous round's start (only `begin_round` refreshes it, 1278-1286), `extra`
was zeroed (1205) and `r.told` is stale. Concrete scenario: a timed game with
`fly_play_on_reset` on and a knots camera. A round that ended on time left
`clock + time*7200 - now <= 0`; the reset fires, the fly starts, the next
`on_tick` (10 Hz) computes a negative `left` and calls `end_round` before the
round ever began. `round_ended` sets `reset_at`, the reset fires, the fly plays
again, and it ends again — a fly→end→reset loop with "won this round" messages
while nobody plays. A round that ended early still misbehaves: the stale clock
can end the round mid-fly, and `seconds < r.told && announces(seconds)` (1185)
re-fires the previous round's time announcements during the fly. Root cause:
victory checks gated on the wrong state predicate. Smallest correct fix: in
`on_tick`, run `check_points`/`check_time` only when `running(g.id)` (the
existing helper), or clear `r.clock`/`r.told` in `start_fly_through`. What it
deletes: the loop, the mid-fly announcements, and the asymmetric use of
`running()`.

### [bug] [medium] [likely] — A flag carried by a player who disappears stays "carried" forever
`crates/addon-import/ports/gamemode_slayer_ctf/rules/ctf.rhai:371-375` (with
`on_tick` 234-288, `on_minigame` 314-317).
`drop_flag` returns early when `player(p) == ()` ("Gone before this was
heard"), but leaves the flag entry `state: "carried"` and the carrier's
`carrying` set. `on_tick` only reclaims `home`/`dropped`/`waiting` (261-275);
a `carried` flag whose carrier is gone is never touched: its stand has no item
(removed at pickup, 506), no drop exists, and nothing else reclaims it, so the
flag is lost until the round resets. Paths: a bot carrying a flag removed by
`fill_bots`/`remove_bot` (the bot is definitively gone when the `left` event
is heard — the code's own comment concedes this), and a player who disconnects
(the `left` event is queued on membership change and drained later by
`deliver_minigame_events`, `game_hooks.rs:244-306`; if the peer is removed
before the drain, same early return — likely, not confirmed, because the
drain order on disconnect I did not trace to the end). v20's
`onClientLeaveGame` dropped the flag at the carrier's spot. Smallest correct
fix: in `on_tick`, for a `carried` flag whose carrier player is gone (or no
longer in the game), `send_home` it; alternatively handle the gone carrier in
`drop_flag` by sending the flag home. What it deletes: the stuck-flag state
and the lost-flag surprise after disconnects.

### [bug] [low] [confirmed] — CTF reads `.epoch` off a flag entry that can be missing
`crates/addon-import/ports/gamemode_slayer_ctf/rules/ctf.rhai:413` and `:727`
(triggered via `on_tick` 245-252).
`drop_flag` (413) and `capture` (727) read `flag_of(flags, b.id).epoch`
assuming the entry exists. `on_tick` removes the entry when the brick's game
is no longer CTF or has no teams (245-251) — e.g. all teams removed (the
`teams` event; CTF's `on_minigame` does not handle it) — without clearing any
player's `carrying`. A carrier who then dies or captures raises a Rhai type
error mid-handler (the call is noted to admins by `run_package`), leaving the
transition half-done. Narrow trigger, but the read is unconditional where the
entry is optional everywhere else (`flag_of` returns `()`). Smallest correct
fix: default the epoch when the entry is missing (`if f != () { f.epoch }
else { 0 }`), or clear `carrying` in the 245-251 branch. What it deletes: the
type-error path.

### [design] [low] [confirmed] — CTF duplicates its pickup/return policy in the bot predicates
`crates/addon-import/ports/gamemode_slayer_ctf/rules/ctf.rhai:779-843`
(`pickup_described`, `return_described`, `recovery_described`, `return_way`)
mirror `on_pickup` 549-620 and `on_zone` 642-702 nearly line for line.
Two places decide the same eligibility fact: edit one (say the lock or
`requireenemyplayers` rules) and the other silently disagrees — bots plan
against predicates the handlers no longer honour, and the brief's "second
source of truth" applies. The split is deliberate (bots read described
state, never issue controls — AGENTS.md), and the comments say so; the risk is
the duplication itself. Smallest correct fix: express each rule once as a
predicate both the handler and the description call (the handlers already
structure their checks as guards; extracting them costs nothing). What it
deletes: ~60 lines of mirrored conditions.

### [design] [low] [confirmed] — Slayer leaks per-game state when a game ends
`crates/addon-import/ports/gamemode_slayer/rules/slayer.rhai:2964-2989`.
The `ended` cleanup removes `games`, `kits`, `flycams` and capture points, but
`wins` (1666-1671), `balance` (507-515), `shuffles` (684-688), `paused`
(2816-2820), `team_lives` (2287-2292), `known_teams` (2407-2415) and
`bot_short` (958-965) keep entries keyed by the game id forever. Every
created-and-ended mini-game leaves up to seven stale entries; on a server that
cycles games for hours this grows without bound (and a stale id in `paused`
would silently disable Reset-When-Empty handling if ids were ever reused).
Smallest correct fix: in the `ended` branch, drop each map's `${game}` /
`${game}:` keys alongside `kits`. What it deletes: the unbounded growth.

### [perf] [low] [confirmed] — Shark re-serialises its state every tick at 120 Hz
`crates/addon-import/ports/bot_shark/rules/shark.rhai:206-224` (`tick_interval`
1 in its behaviour.json).
`on_tick` runs every tick (120/s): it rebuilds `known` from `bots()` and
`set("known", live)` unconditionally (217), and `set("finishing", finishing)`
unconditionally (224), plus `get`/`set` churn on `restarts`/`grabs`, even when
nothing changed. Each `set` is a JSON-value conversion of the whole map
(`script.rs:1792-1797`). With a shark map's handful of bots this is small but
it is pure "work when nothing changed" at the highest tick rate in the slice.
Smallest correct fix: only `set` when the rebuilt map differs (compare lengths
or keep a dirty flag). What it deletes: two unconditional serialisations per
tick.

### [perf] [low] [confirmed] — Hookshot scans every player's pull state at 120 Hz
`crates/addon-import/ports/weapon_loz_hookshot/rules/hookshot.rhai:111-125`
(`tick_interval` 1).
Every tick, every player costs a `get_player(p, "pull")` (a map lookup plus
JSON→Dynamic conversion) although pulls are rare and short. At 100 players
that is 12,000 lookups/s for state that is almost always the default `[]`.
Grapple (30 Hz) and Gravity Gun (20 Hz) use the same pattern and are fine at
their rates. Smallest correct fix: track pulling ids in package state (the
start site is `on_projectile_hit`, 41-63) and iterate only those. What it
deletes: the per-player scan.

### [bug] [low] [question] — TrenchDigging's dirt reprint fires ~4x too early
`crates/addon-import/ports/gamemode_trenchdigging/rules/trench.rhai:434-435`.
The port's own comment quotes the original's `%client.schedule(2000,
updateDirt)` — 2000 ms is 240 ticks — but sets `tick() + 63` (~0.5 s). Either
the constant is a typo or an unexplained retune; nothing else in the file
explains 63. Smallest correct fix: `tick() + 240` (or document the retune).
What it deletes: the mismatch.

### [bug] [low] [question] — Panel drag/buy indices are not bounds-checked
`packages/samples/sample-rp-inventory/inventory.rhai:91,100` and
`packages/samples/sample-wire-lite/wire.rhai:220-224`.
Panel events come from the client. Inventory: `shop()[row]` with a `row` past
the four items, and `into.insert(drop.at, item)` with `drop.at` beyond the
target list (the same-list branch clamps at 82; the cross-list branch does
not). Wire: `e.drop.row` is checked but `e.drop.at` is not (220-224). A
malformed event raises a Rhai error and the handler aborts (note: the engine
may clamp list indices before delivery — I did not verify, hence `question`).
Smallest correct fix: clamp/reject out-of-range indices in the script (cheap,
and correct either way). What it deletes: the hostile-input hole.

### [design] [low] [confirmed] — vehicle-light-watcher's log never ends
`packages/vehicle-light-watcher/main.rhai:1-5`.
Every vehicle-light event appends a line to the global `log` and re-serialises
the whole map; nothing trims it and the engine caps state size, so once the cap
is hit the hook fails forever (a failing hook pauses, `packages.rs:3523-3524`).
It is a debug sample, so the fix is cheap: keep the last N lines or drop the
package's log entirely if nothing reads it.

## 3. Retained exceptions

- `slayer.rhai:1341-1343, 1359-1360` — `freeze`/`thaw` call `set_archetype`
  twice (body, then `""`): verified intentional — the second call forgets the
  kept choice so the body lasts "for now", not across respawns
  (`perform/player.rs:82-84`, `bodies.rs:163-169`).
- `slayer.rhai:219-230` — `counts()` counts only connections for sorting,
  balancing and greetings, matching Slayer's `numMembers["GameConnection"]`
  (comment at 135-138); bots are counted separately where Slayer counted them.
- `slayer.rhai:160-166, 2110-2121` — the bot-kill point correction ("ours, not
  Slayer's") is a documented deliberate deviation, with the engine's Kill Player
  credit adjusted back.
- `slayer.rhai:2523-2537` — Auto Start restores only when the server has no
  mini-games; matches "the last saved game, once, as the server's own".
- `slayer.rhai:2861-2864` — `mg_teams` returns early when `unique_names`
  changed a name, because the rename fires a second `teams` event that does the
  real work; not a skip, a two-pass.
- `duplorcator.rhai:17-62` — hardcoded settings (admin_only false, client
  loading off, the misspelt load-timeout bug kept): the port bakes in the
  original Add-On's Return-to-Blockland defaults and deliberately reproduces
  its quirks; each has a comment.
- `trench.rhai:471-475` — no admin check in the script for `/speeddig`,
  `/speedplace`, `/infinitedigging`: `behaviour.json` declares `"admin": true`
  and the engine refuses the command.
- `tier.rhai:43-49` — `kept_on_death`/`grenade_types` hardcode Frog's pack
  type names: cross-pack policy with a comment; the shared rules cannot see the
  other pack's table.
- `newduplicator.rhai:1560-1577` — `/DupClients` shows the server's version for
  every player: everyone's copy is the server's (comment at 1560-1561).
- `shield.rhai`, `ragdoll/server/rules.rhai`, `sample-co-located/server/main.rhai`
  — comment-only or one-line greeting; they exist to declare settings/hooks, and
  say so.
- `ctf.rhai:777-778` — the bot predicates being read-only descriptions is the
  right split (bots affordances, not controls); only their duplication with the
  handlers is flagged above.
- `wire.rhai:70-83` — `settle` bounding passes at `gates.len() + 1` for
  non-settling loops: matches the comment and keeps a cyclic circuit from
  spinning forever.
- `shark.rhai:156-159` — the 24-tick (200 ms) grace and the 25% escape roll
  mirror the source's documented values; `413/727` epoch reads are flagged
  separately, not the grace.

## 4. Coverage

crates/addon-import/ports/_shared/tier-tactical/rules/tier.rhai	full
crates/addon-import/ports/bot_hole/rules/setappearance.rhai	full
crates/addon-import/ports/bot_shark/rules/shark.rhai	full
crates/addon-import/ports/event_addammott/rules/addammo.rhai	full
crates/addon-import/ports/gamemode_slayer/rules/slayer.rhai	full
crates/addon-import/ports/gamemode_slayer_ctf/rules/ctf.rhai	full
crates/addon-import/ports/gamemode_trenchdigging/rules/trench.rhai	full
crates/addon-import/ports/script_playerthrowing/rules/throwing.rhai	full
crates/addon-import/ports/tool_duplicator/rules/duplorcator.rhai	full
crates/addon-import/ports/tool_fill_can/rules/fill.rhai	full
crates/addon-import/ports/tool_grapplerope/rules/grapple.rhai	full
crates/addon-import/ports/tool_newduplicator/rules/newduplicator.rhai	full
crates/addon-import/ports/weapon_loz_hookshot/rules/hookshot.rhai	full
crates/addon-import/ports/weapon_melee_extended_ii/rules/shield.rhai	full
crates/addon-import/ports/weapon_modernwarbattles/rules/adventure.rhai	full
crates/addon-import/ports/weapon_package_medic1/rules/medic.rhai	full
packages/brick_treasure_chest/treasure.rhai	full
packages/playground/playground-fizzer/server/fizzer.rhai	full
packages/playground/playground-stomper/server/stomper.rhai	full
packages/rule-workshop-toys/main.rhai	full
packages/samples/sample-co-located/server/main.rhai	full
packages/samples/sample-commando-look/client/sights.wgsl	full
packages/samples/sample-commando/commando.rhai	full
packages/samples/sample-dive/dive.rhai	full
packages/samples/sample-radio/radio.rhai	full
packages/samples/sample-rp-bank/bank.rhai	full
packages/samples/sample-rp-inventory/inventory.rhai	full
packages/samples/sample-survival-points/points.rhai	full
packages/samples/sample-trooper/trooper.rhai	full
packages/samples/sample-wall-kick/wall-kick.rhai	full
packages/samples/sample-wire-lite/wire.rhai	full
packages/samples/spinning-cube/client/cube.wgsl	full
packages/showcase/gravity-gun/content/assets/skins/alien.wgsl	full
packages/showcase/gravity-gun/content/client/beam.wgsl	full
packages/showcase/gravity-gun/content/client/field.wgsl	full
packages/showcase/gravity-gun/content/client/spark.wgsl	full
packages/showcase/gravity-gun/server/gravity.rhai	full
packages/showcase/ragdoll/server/rules.rhai	full
packages/showcase/steel-ball/server/steel.rhai	full
packages/stresslab/stresslab-creeper/creeper.rhai	full
packages/stresslab/stresslab-economy/economy.rhai	full
packages/stresslab/stresslab-world/strata.rhai	full
packages/vehicle-light-watcher/main.rhai	full
packages/voice_chat/voice.rhai	full

Also read for verification (not slice files): `crates/package-runtime/src/script.rs`
(get/set, set_archetype), `crates/package-runtime/src/ops/player.rs`,
`crates/sim/src/session/packages/perform/player.rs`,
`crates/sim/src/session/bodies.rs`, `crates/sim/src/session/packages.rs`
(tick budgets, hook failure pause), `crates/sim/src/session/packages/game_hooks.rs`
(event delivery), `crates/minigames/src/lib.rs` (end_round/round_over),
Rhai 1.26 source in the cargo registry (short-circuit, in-place trim/replace),
and the ports' `behaviour.json`/`entry.json` manifests (state defaults,
tick_interval, admin gates).