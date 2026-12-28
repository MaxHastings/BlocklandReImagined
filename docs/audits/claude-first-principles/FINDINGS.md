# First-principles audit: consolidated findings and disposition

Audit of 22 shipping slices. `ledger.tsv` marks 1,054 files `reviewed` and sums
489,971 shipping lines; 571 additional files are tests/harnesses out of
full-read scope per `BRIEF.md`. This is an inventory/read-status ledger, not a
claim that every physical line was read: some reports cover shipping lines only
and leave test modules unread, `ui-screens` records partial test blocks for
`options.rs` and `wrench.rs`, and stale slice line counts are noted separately.
The reports record actual reads, findings (severity/confidence/file:line),
retained exceptions and per-file coverage. Root then triaged every report,
verified the fix-worthy findings against the code, and implemented the
corrections below.

Deviation: `AGENTS.md` asks for GPT-6.3 Astra subagents; that model is not
available in this deployment, so reviewers ran on the default subagent model.

## Reconciliation on PR #531 (merge `e44d17244`)

This branch's work was merged onto `codex/first-principles-audit` (the actual
PR #531 head), which had independently fixed overlapping classes and carried
39 commits plus a checkpointed continuation of interrupted work. Resolutions:

- **gltf accessors**: the branch's generic decoded-byte-budget + sparse-validating
  implementation subsumes the audit's range check and its test class
  (`bad_ranges_fail_before_allocation`); the branch's version is canonical, the
  audit's duplicate retired.
- **`set_addon_settings` atomicity**: both threads implemented the same
  copy-then-commit fix; the branch's committed version is canonical.
- **rider collider on mount**: the branch's prone-posture-following fix wins —
  a rule's prone rider stays prone while riding; the audit's forced stand-up
  would drop that rule. The audit's resize regression test is kept and passes
  under the merged semantics.
- **voice mutes across map change**: the audit's carry survives (deduplicated
  to one pair); the branch's mute+reconnect test covers the audit's test.
- Everything else in the fixed table below is unchanged by the merge, and the
  whole merged tree passes the workspace check and the cross-thread tests
  listed in the merge commit.

## Fixed in this branch

| Commit | Finding (slice #) | Change |
|---|---|---|
| `bdff3c12b` | — | BRIEF pointed reviewers away from this very branch; now points at it |
| `aad1117c5` | motor-physics-world #2 | `Edit::Properties` applied light/emitter/item_spawn/sound/vehicle at BUILD trust; any world-affecting change now needs FULL (test: `world_affecting_property_changes_need_full_trust`) |
| `b0b6de6fe` | sim-session-1 #1 | `adopt()` never carried `voice_muted`/`voice_muted_principals`; a map change silently lifted every mute. Carry kept after the merge (deduplicated); the branch's `voice_moderation_survives_map_change_and_reconnect` covers it |
| `c8b3325e0` | sim-session-2 #2 | `set_volumes` now forgets remembered `on_volume` membership; indexes belonged to the replaced list (test: `replacing_volumes_forgets_the_remembered_membership`) |
| `974443986` | vehicles-weapons #1 | Seatless Skis definitions paniced the host (`v.seats[0]` every tick); `Pack::validate` refuses them (test: `a_seatless_ski_definition_is_refused_at_load`) |
| `ca29e4186` | sim-core #6 | The Admin command branch rolled the rate window but reset only 2 of 6 counters; one `Peer::roll_window` now serves every path |
| `6c399a7fd` | motor-physics-world #3 | `Player::place` forced `crouched=false` without resizing; a crouch-then-mount rider kept a crouch-height collider. Merged into the branch's prone-following version; the audit's resize test is kept |
| `b60c04199` | fx-audio-env #2 | glTF accessors allocated rows before bounds checks; crafted counts over tiny buffers spiked ~1.5 GB before refusal. Superseded after the merge by the branch's decoded-budget + sparse-validation implementation |
| `9594068bb` | ui-core #1 | `reset_session` never cleared `trust_invites`; a dead server's offers survived into the next session (test: `a_dead_servers_trust_invites_do_not_survive_the_session`) |
| `aa08d919b` | client-core-3 #1 | Unconditional lamp console trace on the render path (~25 lines per headlight ramp); deleted with its `lamp_log` state |
| `2fbba25ef` | net #5 | Add-On state files replaced `:`/`/` with `-`, so `a:b` and `a-b` shared one file; percent-encoded injectively (test: `distinct_save_keys_never_share_a_state_file`) |
| `df7cc5ef6` | importers #1 | `environment_pack` deleted its output dir without checking it was outside the read-only source install; now refuses, like every other importer |
| `de54e3b6c` | importers #2 | The stock name table ran over Add-On images too, contradicting its own documented rule; now vanilla names only (test: `declare_gives_add_on_names_nothing_from_the_table`) |
| `452d71bc8` | client-app #1 | Leaving first person during a screen flash returned before applying the clear; the overlay stayed flashed for the session |
| `27c84d1e5` | client-app #12 | Shipped casing debug `eprintln` block and its `casings_told` state deleted |
| `71bcb0990` | client-app #2 | `host()` decided "is the Tutorial" with `map.contains("map_tutorial")`; now the tested `bri_sim::tutorial::is_map`, so a foreign id containing the substring is no longer forced single-player |
| `470348962` | events-minigames-runtime #5 | `set_addon_settings` could fail `Capacity` mid-loop after applying earlier changes with no effect emitted. Duplicate retired after the merge; the branch's committed atomic version is canonical |
| `9b7081e97` | tooling #1/#2 (partial) | The pipeline-disagreement failure now names the known 2026-12-15 re-wire instead of a bare set mismatch |
| `bc0048ea1` | client-app #11 | `gpu_stopped`'s buffer-clear blocks ran after the buffers were set `None`; dead code deleted |

Scoped checks for every touched crate: `cargo fmt` + warning-free `cargo clippy
--all-targets` + the affected unit/integration targets (bri-world 19, bri-sim
lib 564 + tools/vehicles/showcase/playground/item_lifecycle/server_settings/
hardening_session/volume_hooks, bri-motor 17, bri-vehicles 40, bri-gltf 3,
bri-minigames 42, bri-client, bri-net lib, bri-weapons-import 13,
bri-addon-import slayer 51, bri-ui runtime_input). No full-workspace gate was
run; this is a scoped pass, not a full one.

## Fixed after the merge (same branch)

| Commit | Finding | Change |
|---|---|---|
| `7192a0dde` | fx-audio-env #5/#6/#7 (decision) | The unused UE2 particle simulation (~5,600 lines, no production consumer, no content drives it) removed from `bri-emitters`; the type modules the shipping consumers use are kept. Wire-or-park resolved by Max's rule: no feature scope merely to keep dead code |
| `554ced8a2` | sim-session-1 #2 (decision) | Vehicle power/spin/stereo ops gated by `check_vehicle_control` (spawned, own-kind track build, rider, owner, admin, BUILD trust); hook-driven calls reach nothing else; regression test `vehicle_control_respects_ownership` |
| `18cb1ac5d` | net #2 | Voice refresh skipped while no voice policy runs and every connection holds its state; proximity behaviour while voice runs unchanged |
| `18cb1ac5d` | net lint | JoinReply checkpoint boxed (serde-transparent, wire unchanged) |
| `f8654c05c` | branch lint | sim clippy warnings the branch's own work left, fixed |
| `88c84609e` | re-review #4 (bug) | The voice refresh cut keys on each peer's held metadata (enabled, source epoch, mute set, conversation), not mere presence — a peer still holding voice-on state is never treated as settled; regression test proves a voiceless host announces off to first and late joiners and the cut stops redundant announcements |
| `d7a4b1ecb` | re-review #1/#2/#3/#7 | Prone-rider seat test; tick-hook caller-less refusal test with a hook-alive counter; `may_move`-mirror comment names its divergences; glTF budget-message pin + sparse-only bounds test; seams.md and ci-timings.json stale emitter references retired |
| `401cf0207` | render #1 (high) | A fitting plane evicts exactly the sun layers it writes (its cascades' caster/occluder layers, plus map layers when it draws a map) instead of clearing the whole kept-layers cache; the player's kept layers above them survive. Mirrors and shadow-occluder suites pass |
| `5a4cd0228` | sim-core #1 | `Simulation::edit` refreshes collisions only when the brick's collision changed, as `mutate` does: a collider derives only from pose, definition shape and `colliding` (`brick_shape`); `Edit` changes `colliding` and nothing else a collider reads. Sim lib 578 + hardening/items/playground/duplicator pass |

Resume-on-reconnect (net #1) was examined and **retained as intended**: v20
respawns on reconnect, identity/owner number/kept world changes survive, and
preserving position would let a re-log dodge a death. Evidence in the
progress entry `2026-12-27-audit-integration-decisions.md`.

## Follow-ups, highest value first

These are confirmed or likely findings the root did **not** fix in this pass,
with the exact location and the smallest correct fix. Full detail in each
`review/<slice>.md`.

### High

1. **Content pipeline re-wire (tooling #1/#2).** `tools/regenerate_content.py`
   still targets the removed `map_bundle` pack. Traced concretely (2026-12-27):
   `STEP_INPUTS` lists `map_bundle` but `crates/package/base-packages.json`
   (15 base packs) dropped it, so `regenerate()` fails its step/pack agreement
   check and `--plan` crashes with `KeyError: 'map_bundle'` in `make_plan`.
   `docs/content-regeneration.md` documents the pause; `AGENTS.md`'s one-command
   bootstrap promise is false until the re-wire lands.
   - **Fixed this pass (`eccf37124`):** `regenerate()` validated the step/pack
     agreement *after* moving `content/packages.json` aside, so a failed run
     would disable the content's 173-package Add-On selection before failing.
     The check now runs before any mutation; verified a mismatched run fails with
     the actionable message and leaves `packages.json` intact (no `.disabled`).
   - **v20 proven unchanged:** `reference_view` SHA-256-checks all 1045 reference
     files against `docs/vanilla-reference.md` before any importer reads them; the
     `--plan` trace passed that check, and nothing in this work wrote to the v20
     folder (the pipeline treats it read-only).
   - **Remaining re-wire (needs its own verified v20 run, not a casual edit):**
     the authoritative map path is `bri-import-addon map MAP_ADDON FRESH_OUTPUT
     [--v20 ROOT --mission NAME]` (the tool that produced the current map
     Add-On folders, e.g. `map_forest`'s `import-generation.json`); the pipeline
     must orchestrate it for the reference maps, enrich/bake lighting per folder,
     list the folders in the generated `packages.json` as Add-On rows, drop the
     dead `vehicles` argument (`Pipeline.vehicles()` is unused; the runtime merges
     Add-Ons' `assets/vehicles.json`), and reconcile the other in-place
     restructures (audio clip names, avatar/environment catalogs, geometry slugs,
     the V20-style base tree) the generators still diverge from. Verification
     means real v20 runs (map imports + lighting bakes), which is why this is not
     rushed over the playtest candidate.
2. ~~**Render kept-layers cache cleared every frame (render #1).**~~ **Fixed
   `401cf0207`.** The plane evicts only the layers it writes; see the table
   above. A test that pins the surviving-keeps behaviour needs a fixture whose
   plane fits fewer cascades than the player (or draws no map) — the harness
   cannot force that yet; recorded as the test gap, not a behaviour gap.
3. **Render full vertex re-upload every frame (render #2).** — **Largely already
   addressed in the current branch; the rest is inherent.** Traced every posed
   caller: avatar (`avatar.rs:3234-3242` early-returns on `same_pose` without
   setting `vertices_dirty`), world items (`world_items.rs:1322-1339` sets
   `vertices_dirty` only when `slot.pose != pose`, and `register`/upload skips
   the clean slot at `:1479`), and brick fade (gated on `FadeWork::Vertices`,
   `brick_fade.rs:495`) all skip the re-upload when their pose/work is unchanged.
   The remaining per-frame uploads — vehicles, contrails, body shell/flash — are
   genuinely animated geometry whose vertices change every frame, so a dirty flag
   cannot skip them. The finding's "stationary player, idle item, settled fade"
   cases are already gated; no further caller dirty flags are warranted without a
   profile showing a stationary posed scene still uploading. The finite scan and
   extent recompute run only on an actual upload, which is inherent to the write.
4. **Quota scans at million-brick scale (sim-session-2 #1).** — **Deferred.**
   `crates/sim/src/session/quotas.rs:34-68` full-brick scans per event row /
   wrench send / copied brick; a copy job in a 1M-brick world is ~10^9 visits.
   Fix: maintained per-owner counters. The maintenance surface is ~12 mutation
   sites plus save/load; a missed decrement drifts a quota silently, so it needs
   its own verified run with drift tests, not a pre-handoff refactor.
   — **Stays deferred, with scale evidence**: the scans are event-driven (wrench
   send `tools.rs:1424`, copy jobs `copy_edits/jobs.rs:445`, quota checks
   `events.rs:1531-1533`), not per-frame, so they are not the server-tick
   bottleneck at the baseline (tick p95 4.43 ms, 5 of 2400 over budget — mostly
   physics/motor). At the baseline's 44k bricks each scan is 44k iterations on a
   wrench/copy event, not a per-frame cost. The ~10^9-visit case is the 1M-brick
   copy-job target, which needs the counter refactor with drift tests as its own
   verified run.

### Medium (confirmed unless marked)

- ~~sim-core #1 `simulation.rs:1955`~~ **Fixed `5a4cd0228`**: `edit` refreshes
  collisions only when the brick's collision changed, as `mutate` does. Evidence
  the gate is safe: a collider derives only from pose, definition shape and
  `colliding` (`brick_shape`/`brick_collider`); `Edit` changes `colliding` and
  nothing else a collider reads (`rule_region` shapes bounds/regions, and
  `flush_chunks` rebuilds from `brick_shape`). Sim lib 578 plus
  hardening/items/playground/duplicator pass.
- sim-core #2 `item_spawners.rs:120`: `validate_edit` counts every brick per
  item-setting edit; maintain an incremental item count.
- sim-core #3 `prediction.rs:353`: every changed-brick batch clones all waters
  and bumps `water_generation`, invalidating the client liquid cache every tick;
  bump only when `brick_waters` membership changed.
- sim-core #4 `gait.rs:404` + `content/body.rs:877`: `RoleClips::resolve` runs
  per body per tick; resolve once per (archetype, model) per tick.
- sim-core #5 `weapon_query.rs:551`: `vehicle_frame` linear-scans all colliders
  per stuck projectile/homing missile per tick; maintain a vehicle-id index.
- sim-session-1 #2 `perform.rs:452` *(question)*: `SetVehiclePower`/
  `SetAngularVelocity`/`SetVehicleStereo` have no ownership check while
  `RemoveVehicle`/Push/Hold do; confirm v20 intent, then gate or document.
- sim-session-1 #3 `destruction.rs:413`: `damage_scope` deep-clones the whole
  `MinigamesWorld` per blast/hit; one shared `Arc<Scope>` per tick.
- sim-session-2 #3 `perform/build.rs:479`: `LoadWorldSave` reads up to 1 GiB
  and decodes synchronously on the tick thread; stage off-tick with a budget.
- sim-session-2 #4 `trust.rs:493`: `refresh_trust` parses hex principals
  O(P×(P+departed+owners)) per join/leave/minute; cache parsed principals.
- sim-session-2 #5 `vehicles.rs:73`: vehicle occupancy has two sources of truth
  (`vehicles.mounted` vs bri-vehicles seats); the code documents its own drift.
  — **Deferred with evidence**: a genuine root-cause design issue (the session
  keeps a derived index as if authoritative), but the fix is a larger rewrite of
  the vehicle authority model (derive `mounted` from the world's seats, or index
  by the world and drop the parallel map), per the reviewer's own "Larger rewrite;
  flag now" framing. The drift is already defensively patched (`eject`/
  `clear_vehicle_ride`/`switch_seat`), so it is not a live correctness bug. Stays
  a design item; the next vehicle change must not add a third patch point.
- sim-bots-a #1 `bots/extras.rs:365`: `bot_incoming` re-snapshots the vehicle
  world every tick per dodging bot; iterate the tick's `self.bots.objects`.
- sim-bots-a #2 `reach/handling.rs:75`: `Handling::of` holds the global mutex
  across up to 160 simulated seconds; measure outside the lock like `Reach::of`
  and evict stale fingerprints.
- motor #1 `player.rs:2705` + `torque.rs:201`: the collision soup is rebuilt
  from scratch per player per 32 ms tick; reuse the soup buffers.
  — **Stays deferred, with evidence**: at the baseline the server tick is
  healthy (p95 4.05 ms, 3/2400 over the 8.33 ms budget), so the soup churn is
  not a baseline bottleneck; the reviewer marks it `likely` because "the win
  needs a profile." Reusing the soup buffers is a physics-adjacent change whose
  win can only be measured by profiling on an idle machine, and a wrong reuse
  would corrupt collision. It stays a scale-targeted optimisation for the
  million-brick/many-bots headline, not a pre-handoff change.
- net #1 `server.rs:2263` *(question)*: resume respawns at a spawn point,
  dropping position across a reconnect; verify against `resume_verified`.
- net #2 `server.rs:1625`: `VoiceRouting::refresh` rebuilds the per-peer
  context map every 120 Hz wake even with voice off; early-out before building.
- net #6 `server.rs:2326`: commands from a replaced generation drop with no
  `Reply`, stalling `Client::command`; trace client-side wait semantics, then
  answer or drop explicitly. — **Retained the silent discard; reverted the
  attempted fix** (`c6f86a817` reverted by `54d669bde`). Traced the wait
  semantics: on resume the stale connection is closed (`server.rs:2370`), so the
  old client's `receive()` bails on `Incoming::Closed` (`client.rs:1200`) — the
  waiter ends on closure, not on the full stall budget. Routing the old
  connection's `request.sequence` to the new peer's connection is unsafe: a
  resumed client is a new `Client` whose sequence restarts at 0
  (`client.rs:1076`), so a stale reply can collide with an unrelated new command
  of the same sequence and be mistaken for its answer (`ensure!(reply ==
  sequence)`). The silent discard is correct here because the waiter is already
  terminated by closure; no safe reply target exists without a per-connection
  sequence space. Left as-is.
- vehicles-weapons #2 `weapons/runtime.rs:2391`: `burn_fuse` clones the whole
  `Image` per tick per cooking actor; borrow, clone only `Cook`.
- vehicles-weapons #3 `runtime.rs:3583`: every drop runs 2-5 world queries per
  tick at 120 Hz even when resting; add the vehicles' settle-style sleep path.
- fx #1 `fx-runtime/world.rs:666` + `client/weapon_effects.rs:1247`:
  `attachment_alive`/`carry_attachment` scan all 65,536 particles per timed cue,
  twice per advance; owner-count index.
- fx #3 `audio/decode.rs:179` *(likely)*: decode trusts the container's frame
  count and checks the resident budget after decoding; crafted packs can abort
  the client at join; bound rows before allocating.
  — **Fixed in this branch**: `decode_all` takes a `DecodeBudget`; callers
  enforce decoded-byte and/or duration limits before growing the output, and
  the bank passes its remaining resident-byte allowance. The declared-frame
  allocation hint is capped (and disabled without a byte budget), and the
  scratch vector is gone. Focused WAV and audio-library tests pass.
- fx #4 `weather/simulation.rs:594`: per frame per view, a string-key texture
  lookup per drop, a fresh ~2 MB Vec and a double-distance sort; resolve per
  `System` once.
- fx #5/#6/#7: the UE2 particle emitter module (~4,400 lines) has no production
  consumer; `seams.md:216` records the seam. **Wire it or park it — needs
  Maxwell's decision**; the unbounded recursion/spawn bugs (#6/#7) only matter
  once wired.
- events #1 `events/runtime.rs:999`: `advance()` scans every origin queue per
  executed step; one global min-heap on the existing `(due, order, sequence)`.
- events #2 `runtime.rs:1172`: every executed row builds trace `format!`
  strings the host discards unless `/ruleexplain` is on; gate at the source.
- events #3 `runtime.rs:215`: the ~145-line event checkpoint has no shipping
  caller and its reappear horizon contradicts `disappear`'s unclamped seconds;
  wire with a compile-time bound or delete.
- ui-core #2 `ui/view.rs:536`: `clear_children`/`detach` never free nodes; the
  selector rebuilds per keystroke and leaks; recycle detached ids.
- ui-core #3 `ui/fallback.rs:77`: one uncovered character makes `covering()`
  parse every candidate font (up to 2048) per miss; remember exhaustion.
- ui-screens #1 `ui/screens/minigame_window.rs:458`: the whole `core.minigames`
  model is cloned, serialized and hashed per applied update; a display
  revision or field-scoped fingerprint.
- ui-screens #2 `ui/screens/wrench.rs:3235`: wrench dialogs deep-compare the
  event/datablocks catalogs per update; revision counters.
- ui-screens #3 `splash.rs:127`: u32 underflow on an Add-On splash range with
  max < min panics the main menu; saturating math or validate at load.
- client-app #5 `app/lighting.rs:639`: map light tints recomputed and
  re-uploaded every frame despite the doc claiming "only when a tint changed";
  implement the claimed gate.
- client-app #6 `lighting.rs:188`: `actor_lamps` scans and sorts every map lamp
  per frame with a `find` inside; index spots by light.
- client-app #7 `app/hud.rs:327`: a fresh `MiniGameUiState` plus double clones
  every frame to compare with `revision` zeroed; compare fields directly.
- client-app #8 `app/addons.rs:841`: `feed_lines()` clones up to 64 lines per
  frame whether or not a HUD region claims a feed; gate and borrow.
- client-app #9 `app/view.rs:281`: `view_camera` runs twice per frame with
  identical arguments; compute once.
- client-app #10 `app/net_events.rs:289`: the replicated `View` is deep-cloned
  up to twice per published delta; Arc the hot fields.
- client-app #13 `app/mod.rs:1715`: `LIGHT_SHAPES` decides breakables-that-are-
  lamps by v20 datablock name; an Add-On bulb never switches off. Decide by
  capability/light component, not name. — **Deferred with evidence**: a genuine
  platform-principles violation (name-keyed, not capability-keyed), but the
  correct fix needs a new property on the breakable/static-shape definition read
  from content, the two v20 names moved into the v20 package, and a map-
  conversion change — content-pipeline work that intersects the deferred
  pipeline re-wire, not a quick client edit. `Breakable` carries no light signal
  today (`sim/src/map.rs:354`), so there is no lighter capability source to read.
  Stays a design item for the content-pipeline batch.
- client-core-2 #1 `building.rs:716`: `ghost_blocked()` recomputes per frame
  while dragging (O(copy bricks) + footprint rays + full clone); memoize on
  ghost generation + world revision.
- client-core-2 #2 `content.rs:564`: every Host/Join/Change Map re-reads and
  re-validates the catalog JSONs and stats every mesh; validate once per
  `ClientContent`. Against the 5s/3s load targets this is megabytes per load.
- client-core-2 #3 `item_ui.rs:161`: each arriving icon flips `uploaded=false`
  so every icon re-uploads (O(n²) at startup); upload only newly drawn keys.
  — **Already fixed in the current branch**: `ItemUi` carries a `pending:
  BTreeSet<u64>` (item_ui.rs:25); `take_drawn` inserts only the newly-drawn key
  (item_ui.rs:170) and `register_icons` iterates `std::mem::take(&mut pending)`
  (item_ui.rs:181), uploading only changed keys. The test
  `a_drawn_icon_replaces_its_stand_in` (item_ui.rs:230) pins that one changed key
  re-uploads, not the whole map. No `uploaded` field remains.
- package-runtime #1 `package.rs:1130`: `Catalog::only` deep-clones every
  retained package's asset bytes (up to 2 GiB each) on every host creation /
  map load; `Arc<Package>`. — **Deferred**: the heavy fields are several
  (`assets` bytes, `models`, `textures`, `controllers`), so the fix is a
  sharing refactor across package-runtime/sim/net/client with one mutable
  site (`packages.rs:4471`); it needs its own verified run, not a pre-handoff
  type change. Scale evidence: the shipped content is 0.8 GB total, so the
  per-load clone copies well under that, not the 2 GiB worst case; the win at
  this scale is modest against a cross-crate `Arc<Package>` type change with a
  mutable site, so it stays a design item for the content-pipeline batch.
- package-runtime #2 `package.rs:590`: `skipping` re-inspects the whole set per
  loop iteration; N bad Add-Ons cost N full re-reads at startup.
- package-runtime #3 `script/interop.rs:234`: every cross-Add-On call clones
  the transaction, namespace and entity vars; borrow or Arc.
- importers #4: nine independent TorqueScript readers with divergent
  hostile-input semantics; converge on `bri_convert::tscript`, keep all offline.
- addon-ports #1 `slayer.rhai:2087`: `check_points`/`check_time` run during the
  fly-through intro on the previous round's clock; a time-ended round can
  fly→end→reset loop. Gate on `running(g.id)` or clear `clock`/`told` in
  `start_fly_through`. Rhai change: verify with a sim run and a playtest.
  — **Fixed** (`09a6c3931`): `on_tick` runs the victory checks only when
  `running(g.id)`; the current 53 slayer session tests pass, including the
  expired-clock fly-through regression.
- addon-ports #2 `ctf.rhai:371`: a flag carried by a player who disappears stays
  `carried` forever; reclaim carrier-less flags in `on_tick`.
  — **Fixed in this branch**: pickup retains the carrier's last live transform;
  `on_tick` drops a flag at that transform when the carrier disappears instead
  of leaving it stuck or teleporting it home. Legacy carried entries without a
  saved transform use the bounded home recovery path. The regression is
  `a_carrier_who_disappears_drops_at_last_known_position`.
- tooling #3 `gate.py:994`: the bare `passed/<sha>` receipt is keyed by nothing
  while `PASSED_TREES` is keyed by toolchain+content; a content change lets a
  commit reuse a stale pass. Delete the bare fast path.
  — **Fixed** (`c6105ec7f`): the bare `passed/<sha>` check and write are gone;
  only the keyed `PASSED_TREES` record reuses a pass. The current gate also
  hashes Add-On files for its input fingerprint in deterministic path order;
  all 60 gate tests pass.
- package-runtime #4 `client-sandbox/addon.rs:192`: client sounds are capped
  per file only (~1 GiB retained per Add-On); give them the aggregate budget
  textures have. — **Deferred with evidence**: the raw bytes already share the
  `MAX_PACKAGE_BYTES` (2 GiB) `remaining` budget via `read_budgeted`, and each
  decoded clip is bounded by `MAX_DECODED_CLIP_BYTES` (8 MiB) in the audio
  bank, so retention is bounded but loose, not unbounded. A tighter aggregate
  sound budget risks rejecting legitimate Add-Ons (a music-heavy pack can hold
  many minutes of audio); it needs a measured bound against the shipped packs'
  actual sound load, not a guessed number, so it stays a polish item rather than
  a pre-handoff change.
- tooling #4: the Add-On `side` rule is restated in three packaging scripts and
  falls through to `'shared'` for kinds the engine rejects; share the one rule.

### Low

The remaining confirmed/likely low findings (rate windows, per-frame clones in
client-core-1/3, lobby/rendezvous details, replay header bounds, interior count
bounds, port cleanup, etc.) are recorded in the slice reports with exact
locations. Each earns its place in the next sweep by severity; none blocks the
alpha contract on its own.

## Performance phase status

This pass fixed correctness and small design/perf costs and catalogued the
recurring-cost findings above with frequency and scale. **Matched before/after
measurements for the large perf fixes were not run** — implementing them (dirty
flags, indices, counters, soup reuse) is the next work package, and each should
carry a matched measurement on the representative workloads (million-brick map,
mirror-heavy scene, ball-heavy minigame, 64-player+bot server) per the audit
brief. No perf number in this branch is claimed as measured.

**The matched Golden Gate Bridge check ran on the final candidate; the probe
was re-wired to the authoritative content mechanism first.** `perf_probe` now
loads content the way the game does: weapons are the base pack merged with every
Add-On's (`paths.weapon_content()` — the default mini-game loadout names Add-On
weapons `gunitem`/`rocketlauncheritem` that a base-only load lacks), and the map
resolves through the `MapCatalog` (the world entry's v20 mission id maps to its
catalog id and bundle root — the same resolution the simulation and loaders
use), instead of the removed `map_bundle` role. The measurement protocol
(2560x1440, 180 frames/view) is pinned in the probe so the baseline is one
command.

**`load.total_ms` is not the load-to-playable time.** The probe's `total_ms`
(perf_probe.rs:469, from `started` at :73) also runs a 20-second server
benchmark (`TICKS = 120 * 20` = 2400 timed `session.step()` at :249), three
mesh builds, the collision/building/one-brick and replication benchmarks — so
the 42.1 s figure is load *plus* those benchmark loops, not selection-to-
playable. The load-relevant components are `server_map_and_world_ms` (10.27 s,
the authoritative map+world load) and `upload_map_and_world_ms` (2.49 s GPU);
the 5 s/3 s acceptance target is measured selection-to-playable, which the
probe does not directly report. Do not read 42.1 s as the load time.

**Frozen baseline** (`baseline-bridge-perf.json`, commit `b6852a87a`): Golden
Gate Bridge, 44,465 bricks, RTX 4070 SUPER (Vulkan), 2560x1440, 170 samples/view.

- Server tick step: p50 1.43 / p95 4.43 / p99 6.34 / max 23.36 ms (2400 samples,
  8.33 ms budget, 5 ticks over).
- GPU main-loop frames p95: spawn_eye 1.11 / overview 0.55 / near 0.50 ms.
- Quality variants p95 (msaa4-shadows-best): spawn 33.49 / overview 15.33 /
  near 27.27 ms; shadow casters only p95: 0.50 / 0.43 / 0.41 ms.
- Load: server map+world 10.27 s, whole probe 42.1 s; map+world GPU upload
  2.49 s; one-brick chunk upload 1.54 ms.
- Replication: pose encode p95 0.045 ms/interval, 720 datagrams/s/peer,
  150 KB/s/peer pose bytes.
- Client: world mesh build p95 160 ms; one-brick rebuild 19.09 ms vs full
  146.37 ms; world vertex bytes 65 MB.

The Codex thread's earlier bridge numbers are **not comparable**: the probe and
renderer changed since (per-lighting-mode shader programs, pipeline
specialization), and that run placed 44,481 bricks vs this one's 44,465. This
baseline is the reference for matched before/after work from here; no frame-gain
claim is made. Population note: the report's population (8 bots, 8 players, 2
vehicles) is counted at mini-game creation before the remaining spawn bricks
populate; the run's bot warnings show ids up to 16 active.

**Reproduction on the current branch** (`artifacts/perf/bridge-repro-2026-12-27.json`,
release probe): the world and simulation reproduce the baseline exactly — 44,465
bricks, pixel-identical rendered output (the `pixels_differing` values match to
the digit), identical replication (pose bytes 149,875.9/s/peer, checkpoint
316,464 bytes), one-brick chunk upload 1.5404 ms (baseline 1.5403), server tick
p95 4.05 ms / 3 over budget (baseline 4.43 / 5). So the probe re-wire and this
branch's changes did not alter the measurement semantics. The GPU frame times
(spawn_eye p95 51.18 ms vs 1.11) and load (total 125.5 s vs 42.1 s) are far
slower, but that is machine contention, not a code regression — pixels and server
tick match, and Maxwell was actively using the machine (GPU-heavy desktop work,
MSIAfterburner). Per AGENTS.md, benchmarks while Maxwell is active distort
performance, so this run grounds the code reproduction but **not** a matched
before/after perf claim; a matched GPU/load measurement needs an idle machine.

## Coverage

`ledger.tsv` marks all 1,054 shipping files `reviewed`; per-file read depth
(`full`/`partial`/`none`) is in each `review/<slice>.md` Coverage section.
`ui-screens` records partial test blocks of `options.rs` and `wrench.rs`; other
reports distinguish shipping-line reads from unread test modules and note stale
slice line counts where applicable. Nothing claims `full` without the report
saying so.
