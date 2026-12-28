# 2026-12-26 simulation, authority and lifecycle audit

Isolated main-derived audit worktree. Scope: native shipping Rust sources listed below. File inventory is not a claim every function is correct; reading notes distinguish actual source seams from unverified code. No builds run by this reviewer; parent handles integration evidence.

## Findings and actual reading log

### World / session / events
- **world/src/authority.rs**, **world/src/model.rs**, **world/src/build.rs**: admission/validation, edit/remove/restore, storage bounds, load plan, owner mapping, metadata and read paths (parent). Missing-content bricks must count against native hard capacity and storage just like placed bricks; no-op unloaded append leaves revision alone, actual append advances revision so automatic recovery sees it. Shared capacity helper, atomic validation/storage before mutation. Configured per-server gameplay limit remains live count. Legacy JSON and trusted engine paths deliberately preserved. Regression for count boundaries, append/restore and rejection state.
- **sim/src/simulation.rs**, **sim/src/session/packages.rs**, **sim/src/session/destruction.rs**, **sim/src/session/copy_edits/box_jobs.rs**, **sim/src/session/build_load.rs**: hard count preflight, async mapping/missing content, slice publication, placement and restore. Preserve separate authored placement/support and permission gates.
- **events/src/runtime.rs**: install/remove, name/listener indexes, cancellation, queue/index lifecycle, trigger/expansion limits. Deterministic budgets and cancel modes legitimate.
- **sim/src/session/events.rs**, **sim/src/session/dirty.rs**: palette propagation, program installation, event phase, dirty reconciliation, permission/dispatch seams. Identical program reuse after appearance dirtiness, repeated inputs and phase; force palette revalidation and remove stale installed IDs. Runtime toggles flagged for objective index refresh. Actual compilation-count telemetry plus session regression; preserve body generations and delayed-job ownership. Independent dirty readers retained.
- **sim/src/session/quotas.rs**: parent fixed atomic wrench net environment occupancy; maintain per-owner and LAN-specific caps. Pending event quota scans all queued/held jobs; follow-up profile before adding owner index.
- **sim/src/session.rs**, **sim/src/session/connections.rs**, **sim/src/session/combat.rs**, **sim/src/session/packages/game_hooks.rs**, **sim/src/session/bots/lifecycle.rs**: admission/settle, disconnect/resume, timeout, input sequencing, membership retention, bot drop. Added Session::forget_resume for net ticket eviction; retire anonymous departed snapshots and anonymous retained membership only after last ticket. Durable principal ownership, abandoned_at/public-domain and durable membership remain. Parent owns transport calls.
- **sim/src/session/vehicles.rs**: steering preference ownership and vehicle input seam inspected.
- **sim/src/session/packages.rs**: player state teardown and generated-world hard cap sections inspected.

### Identity, progress, crash
- **identity/src/lib.rs**: key read/create, proof sign, platform DPAPI. Private path caps, atomic create, identity pseudonym are deliberate. Symlink metadata-before-open check would require OS threat-model review for local concurrent swap; don't change handshake.
- **progress/src/lib.rs**: stages, snapshots, revisions, trail, late reports and tests. Explicit test requires no-op advance increments revision; preserve possible watchdog heartbeat.
- **crash/src/lib.rs**: startup install, report files, log tail, rotation, timestamp. Fixed entire-log read under memory-pressure crash; 256 KiB suffix, 200 final lines, explicit omitted marker and large-log regression. Publish capture only after setup succeeds, serialize installation.
- **crash/src/windows.rs**: tee/drain, dump startup/dispatch and handler entry; own pipe write handle on failure, roll back partial tee, preserve bounded drain/dump waits. Native failure injection remains unrun.
- **crash/src/dialog.rs**: desktop/headless gate, platform open and argument-safe dialog construction. Preserve headless fallback.

### Physics / motor / vehicles
- **physics/src/lib.rs**: fixed-step world, contact refresh restores pending kinematic targets/dynamic pose/velocity. Intentional Rapier island workaround with documented failure, do not blindly remove.
- **physics/src/blocks.rs**: query mask combinations and tests. Authored move/ray/sweep/shot distinction and legacy query compatibility deliberate.
- **physics/src/portal.rs**: pair/plane filter, temporary stand-ins/fills, source/impulse and unfill. Preserve intentional linked geometry and per-step ownership.
- **physics/src/content.rs**: native recipe colliders, authored static/interior meshes, material mapping, convex-plane ray targeting. Preserve real holes/no-collision decorative models.
- **physics/src/terrain.rs**: config, tiles_for, periodic shape cache, update/eviction, foci and exact ray. Fixed large focus dropping all collision including tiny finite fields; intersect finite extent first, repeat focus cap nearest 64x64 candidates. Keep 4096 cap, cache, hysteresis. Multi-focus cap prioritization needs separate representative stress. Added finite/repeat candidate test.
- **motor/src/lib.rs**: module ownership, shared motor for player/player-type mount.
- **motor/src/controller.rs**: state, pure controller/probe and module serialization limits. Fix u8 sweep count increment-before-check; debug panic/release wrap under repeated refusals. Reject before increment, cap remains 8.
- **controller/src/lib.rs**: engine config, ABI, compile/import binding, fresh Store/instance, fuel, exchange record, output validation, transactional trial. Wrong-export ABI now rejected upon load rather than every tick. Keep fresh instances and deterministic fuel for prediction parity. Host tests.
- **motor/src/momentum.rs**: braking substeps, floor direction steering, air control. Preserve authored policy.
- **motor/src/climb.rs**: authored climb volume/pose basis; partial reading.
- **motor/src/crouch.rs**: reverse transition and thread fade; keep prior correction to legacy pose snap.
- **motor/src/torque.rs**: constants, part/face cache and polygon collision seam. Original v20 law; no unrelated solver replacement.
- **motor/src/archetype.rs**: shared archetype definition, body, health/mount, look and controller source. Preserve authored distinctions.
- **motor/src/player_types.rs**: legacy type enumeration and authored basketball body excluded from menu. Preserve.
- **motor/src/player.rs**: collision groups, bounds checks, actor adoption, restore/controller handoff. Shared actor mount validation helper, no valid movement changes.
- **motor/src/bones.rs**: hit geometry and nearest region; flat cap distance now matches finite cylinder cast (not capsule). Regression. Follow-up weapon_query.rs:400 discards actual rewound bone, combat.rs:1613 selects nearest current bone: needs end-to-end hit attribution, not local modifier tweak.
- **vehicles/src/accel.rs**: presentation-only seat acceleration filter/reset after frame stall; intentional.
- **vehicles/src/aim.rs**: authored constrained follow and 120-to-30Hz cadence; preserve zero-limit conventions and interpolation.
- **vehicles/src/contact_push.rs**: finite-mass inelastic transfer with actual removed momentum; point force and target axes. Good physical contract.
- **vehicles/src/merge.rs**, **vehicles/src/lib.rs**, **vehicles/src/muzzle.rs**: Add-On precedence, assets, authored pose phase and read/hash sections. Preserve provider ownership.
- **vehicles/src/schema.rs**: asset/vehicle families, authored rider aim ranges. Skis/tumble player states, not spawn-brick vehicles. Draw-only wheel damage is intentional currently; no unasked handling change.
- **vehicles/src/world/tires.rs**: wheel state, wire presentation damage encoding, authoritative tire dynamics distinct.
- **vehicles/src/world.rs**: spawn/adopt, removal/dismount, point impulse, actor tuning, prepare_spawn. Fixed orphaned actor physics bodies when native transform passes 1e7 vehicle bounds but fails motor 1e6 actor bounds. Preflight adoption before insert.
- **vehicles/src/world/checkpoint.rs**: saved state, idle/drained requirement, preconstruct/replace, validation. Shared PlayerState::check_bounds before replacing any body, malformed pass-group/tether previously could panic after publication. Validate actor spawn and pending respawn transforms. Synthetic and real-content native fixture rejects far actor spawn/invalid actor checkpoint atomically.

## Inventory (paths and line counts)

Every listed source file is tracked. An inventory entry alone means it has not yet been substantively reviewed unless covered by a reading-log entry. Test-only files and probe binaries are noted.

### sim

- `crates/sim/src/archetype.rs` - 11 lines; shipping
- `crates/sim/src/bin/bri-addon-run.rs` - 257 lines; probe/test fixture
- `crates/sim/src/bin/building_probe.rs` - 192 lines; probe/test fixture
- `crates/sim/src/bin/player_probe.rs` - 146 lines; probe/test fixture
- `crates/sim/src/blueprint.rs` - 1173 lines; shipping
- `crates/sim/src/bot_kind/surprise.rs` - 68 lines; shipping
- `crates/sim/src/bot_kind/team.rs` - 95 lines; shipping
- `crates/sim/src/bot_kind/tuning.rs` - 295 lines; shipping
- `crates/sim/src/bot_kind.rs` - 943 lines; shipping
- `crates/sim/src/chunks.rs` - 315 lines; shipping
- `crates/sim/src/cpu_time.rs` - 53 lines; shipping
- `crates/sim/src/crouch.rs` - 2 lines; shipping
- `crates/sim/src/definitions.rs` - 758 lines; shipping
- `crates/sim/src/drop_later.rs` - 22 lines; shipping
- `crates/sim/src/gait.rs` - 799 lines; shipping
- `crates/sim/src/ghost.rs` - 66 lines; shipping
- `crates/sim/src/grid.rs` - 891 lines; shipping
- `crates/sim/src/id_map.rs` - 127 lines; shipping
- `crates/sim/src/item_spawners.rs` - 354 lines; shipping
- `crates/sim/src/lib.rs` - 41 lines; shipping
- `crates/sim/src/links.rs` - 282 lines; shipping
- `crates/sim/src/map.rs` - 1281 lines; shipping
- `crates/sim/src/map_catalog.rs` - 384 lines; shipping
- `crates/sim/src/mirror.rs` - 484 lines; shipping
- `crates/sim/src/nav.rs` - 4964 lines; shipping
- `crates/sim/src/parking.rs` - 86 lines; shipping
- `crates/sim/src/player.rs` - 66 lines; shipping
- `crates/sim/src/player_types.rs` - 2 lines; shipping
- `crates/sim/src/prediction.rs` - 1588 lines; shipping
- `crates/sim/src/presentation.rs` - 1010 lines; shipping
- `crates/sim/src/reach/handling.rs` - 726 lines; shipping
- `crates/sim/src/reach.rs` - 1017 lines; shipping
- `crates/sim/src/replay.rs` - 1654 lines; shipping
- `crates/sim/src/rewind.rs` - 147 lines; shipping
- `crates/sim/src/route.rs` - 1132 lines; shipping
- `crates/sim/src/session/admin.rs` - 909 lines; shipping
- `crates/sim/src/session/admin_players.rs` - 270 lines; shipping
- `crates/sim/src/session/admin_world.rs` - 159 lines; shipping
- `crates/sim/src/session/animation.rs` - 1513 lines; shipping
- `crates/sim/src/session/blueprints/extras.rs` - 114 lines; shipping
- `crates/sim/src/session/blueprints/plant.rs` - 509 lines; shipping
- `crates/sim/src/session/blueprints/select.rs` - 356 lines; shipping
- `crates/sim/src/session/blueprints.rs` - 1025 lines; shipping
- `crates/sim/src/session/bodies.rs` - 360 lines; shipping
- `crates/sim/src/session/body_pose.rs` - 197 lines; shipping
- `crates/sim/src/session/bots/ability.rs` - 237 lines; shipping
- `crates/sim/src/session/bots/act.rs` - 801 lines; shipping
- `crates/sim/src/session/bots/arming.rs` - 292 lines; shipping
- `crates/sim/src/session/bots/behaviour.rs` - 868 lines; shipping
- `crates/sim/src/session/bots/brain.rs` - 723 lines; shipping
- `crates/sim/src/session/bots/breach.rs` - 488 lines; shipping
- `crates/sim/src/session/bots/cadence.rs` - 237 lines; shipping
- `crates/sim/src/session/bots/charged_control.rs` - 144 lines; shipping
- `crates/sim/src/session/bots/claims.rs` - 600 lines; shipping
- `crates/sim/src/session/bots/combat.rs` - 3000 lines; shipping
- `crates/sim/src/session/bots/combat_objectives.rs` - 391 lines; shipping
- `crates/sim/src/session/bots/contest.rs` - 509 lines; shipping
- `crates/sim/src/session/bots/controls.rs` - 211 lines; shipping
- `crates/sim/src/session/bots/cooldown.rs` - 77 lines; shipping
- `crates/sim/src/session/bots/explore.rs` - 351 lines; shipping
- `crates/sim/src/session/bots/extras.rs` - 1064 lines; shipping
- `crates/sim/src/session/bots/fire.rs` - 688 lines; shipping
- `crates/sim/src/session/bots/footwork_tests.rs` - 30 lines; probe/test fixture
- `crates/sim/src/session/bots/harm.rs` - 972 lines; shipping
- `crates/sim/src/session/bots/hearing.rs` - 250 lines; shipping
- `crates/sim/src/session/bots/hop_tests.rs` - 119 lines; probe/test fixture
- `crates/sim/src/session/bots/intents.rs` - 231 lines; shipping
- `crates/sim/src/session/bots/interactions/ramp.rs` - 380 lines; shipping
- `crates/sim/src/session/bots/interactions/recovery.rs` - 95 lines; shipping
- `crates/sim/src/session/bots/interactions/road.rs` - 118 lines; shipping
- `crates/sim/src/session/bots/interactions/traffic.rs` - 580 lines; shipping
- `crates/sim/src/session/bots/interactions.rs` - 3192 lines; shipping
- `crates/sim/src/session/bots/lifecycle.rs` - 1462 lines; shipping
- `crates/sim/src/session/bots/looks.rs` - 152 lines; shipping
- `crates/sim/src/session/bots/navigation.rs` - 234 lines; shipping
- `crates/sim/src/session/bots/navigation_body_tests.rs` - 636 lines; probe/test fixture
- `crates/sim/src/session/bots/objectives/discover.rs` - 545 lines; shipping
- `crates/sim/src/session/bots/objectives/project.rs` - 800 lines; shipping
- `crates/sim/src/session/bots/objectives/turn.rs` - 462 lines; shipping
- `crates/sim/src/session/bots/objectives.rs` - 1570 lines; shipping
- `crates/sim/src/session/bots/package_objectives.rs` - 587 lines; shipping
- `crates/sim/src/session/bots/path.rs` - 436 lines; shipping
- `crates/sim/src/session/bots/perception.rs` - 1290 lines; shipping
- `crates/sim/src/session/bots/physical_objectives.rs` - 1203 lines; shipping
- `crates/sim/src/session/bots/planning.rs` - 1506 lines; shipping
- `crates/sim/src/session/bots/reports.rs` - 243 lines; shipping
- `crates/sim/src/session/bots/search_memory.rs` - 348 lines; shipping
- `crates/sim/src/session/bots/shove.rs` - 306 lines; shipping
- `crates/sim/src/session/bots/sight.rs` - 444 lines; shipping
- `crates/sim/src/session/bots/sightlines.rs` - 571 lines; shipping
- `crates/sim/src/session/bots/spots.rs` - 783 lines; shipping
- `crates/sim/src/session/bots/step/aim.rs` - 267 lines; shipping
- `crates/sim/src/session/bots/step/appraise.rs` - 444 lines; shipping
- `crates/sim/src/session/bots/step/choose.rs` - 519 lines; shipping
- `crates/sim/src/session/bots/step/finish.rs` - 345 lines; shipping
- `crates/sim/src/session/bots/step/gaze.rs` - 310 lines; shipping
- `crates/sim/src/session/bots/step/mod.rs` - 79 lines; shipping
- `crates/sim/src/session/bots/step/motion.rs` - 358 lines; shipping
- `crates/sim/src/session/bots/step/perform.rs` - 340 lines; shipping
- `crates/sim/src/session/bots/step/play.rs` - 264 lines; shipping
- `crates/sim/src/session/bots/step/route.rs` - 220 lines; shipping
- `crates/sim/src/session/bots/step/sense.rs` - 170 lines; shipping
- `crates/sim/src/session/bots/strafe_tests.rs` - 46 lines; probe/test fixture
- `crates/sim/src/session/bots/surprise.rs` - 1824 lines; shipping
- `crates/sim/src/session/bots/tactics.rs` - 1860 lines; shipping
- `crates/sim/src/session/bots/team.rs` - 1007 lines; shipping
- `crates/sim/src/session/bots/trap_progress_tests.rs` - 31 lines; probe/test fixture
- `crates/sim/src/session/bots/tuning.rs` - 378 lines; shipping
- `crates/sim/src/session/bots/weapon.rs` - 93 lines; shipping
- `crates/sim/src/session/bots/why.rs` - 398 lines; shipping
- `crates/sim/src/session/bots/work_objectives.rs` - 677 lines; shipping
- `crates/sim/src/session/bots/work_tests.rs` - 72 lines; probe/test fixture
- `crates/sim/src/session/bots.rs` - 1356 lines; shipping
- `crates/sim/src/session/breakables.rs` - 171 lines; shipping
- `crates/sim/src/session/build_load.rs` - 450 lines; shipping
- `crates/sim/src/session/camera_path.rs` - 409 lines; shipping
- `crates/sim/src/session/combat.rs` - 4713 lines; shipping
- `crates/sim/src/session/connections.rs` - 260 lines; shipping
- `crates/sim/src/session/control.rs` - 480 lines; shipping
- `crates/sim/src/session/copy_edits/box_jobs.rs` - 398 lines; shipping
- `crates/sim/src/session/copy_edits/jobs.rs` - 495 lines; shipping
- `crates/sim/src/session/copy_edits.rs` - 712 lines; shipping
- `crates/sim/src/session/copy_jobs.rs` - 299 lines; shipping
- `crates/sim/src/session/copy_store.rs` - 755 lines; shipping
- `crates/sim/src/session/crossings.rs` - 113 lines; shipping
- `crates/sim/src/session/death_results.rs` - 182 lines; shipping
- `crates/sim/src/session/debris.rs` - 238 lines; shipping
- `crates/sim/src/session/destruction/tests.rs` - 1391 lines; probe/test fixture
- `crates/sim/src/session/destruction.rs` - 1263 lines; shipping
- `crates/sim/src/session/dirty.rs` - 117 lines; shipping
- `crates/sim/src/session/environment.rs` - 59 lines; shipping
- `crates/sim/src/session/events.rs` - 2275 lines; shipping
- `crates/sim/src/session/fracture.rs` - 458 lines; shipping
- `crates/sim/src/session/grips.rs` - 376 lines; shipping
- `crates/sim/src/session/highlight.rs` - 276 lines; shipping
- `crates/sim/src/session/inventory.rs` - 240 lines; shipping
- `crates/sim/src/session/items.rs` - 377 lines; shipping
- `crates/sim/src/session/map_change.rs` - 221 lines; shipping
- `crates/sim/src/session/map_lights.rs` - 64 lines; shipping
- `crates/sim/src/session/map_movers.rs` - 595 lines; shipping
- `crates/sim/src/session/movables/perform.rs` - 469 lines; shipping
- `crates/sim/src/session/movables.rs` - 1665 lines; shipping
- `crates/sim/src/session/packages/addon_events.rs` - 95 lines; shipping
- `crates/sim/src/session/packages/bot_objectives.rs` - 395 lines; shipping
- `crates/sim/src/session/packages/brick_events.rs` - 670 lines; shipping
- `crates/sim/src/session/packages/brick_fields.rs` - 137 lines; shipping
- `crates/sim/src/session/packages/brick_hooks.rs` - 214 lines; shipping
- `crates/sim/src/session/packages/chat_hooks.rs` - 224 lines; shipping
- `crates/sim/src/session/packages/contacts.rs` - 317 lines; shipping
- `crates/sim/src/session/packages/copy_hooks.rs` - 339 lines; shipping
- `crates/sim/src/session/packages/game_hooks.rs` - 1032 lines; shipping
- `crates/sim/src/session/packages/host_data.rs` - 123 lines; shipping
- `crates/sim/src/session/packages/item_hooks.rs` - 598 lines; shipping
- `crates/sim/src/session/packages/object_hooks.rs` - 186 lines; shipping
- `crates/sim/src/session/packages/panels.rs` - 161 lines; shipping
- `crates/sim/src/session/packages/perform/bots.rs` - 99 lines; shipping
- `crates/sim/src/session/packages/perform/brick_events.rs` - 34 lines; shipping
- `crates/sim/src/session/packages/perform/build.rs` - 504 lines; shipping
- `crates/sim/src/session/packages/perform/chat.rs` - 348 lines; shipping
- `crates/sim/src/session/packages/perform/damage.rs` - 155 lines; shipping
- `crates/sim/src/session/packages/perform/effects.rs` - 366 lines; shipping
- `crates/sim/src/session/packages/perform/entity.rs` - 73 lines; shipping
- `crates/sim/src/session/packages/perform/environment.rs` - 27 lines; shipping
- `crates/sim/src/session/packages/perform/lighting.rs` - 18 lines; shipping
- `crates/sim/src/session/packages/perform/log.rs` - 32 lines; shipping
- `crates/sim/src/session/packages/perform/minigame.rs` - 363 lines; shipping
- `crates/sim/src/session/packages/perform/mod.rs` - 119 lines; shipping
- `crates/sim/src/session/packages/perform/movers.rs` - 24 lines; shipping
- `crates/sim/src/session/packages/perform/physics.rs` - 46 lines; shipping
- `crates/sim/src/session/packages/perform/player.rs` - 942 lines; shipping
- `crates/sim/src/session/packages/perform/storage.rs` - 11 lines; shipping
- `crates/sim/src/session/packages/perform/world_edit.rs` - 371 lines; shipping
- `crates/sim/src/session/packages/reports.rs` - 78 lines; shipping
- `crates/sim/src/session/packages/saved_games.rs` - 454 lines; shipping
- `crates/sim/src/session/packages/settings.rs` - 765 lines; shipping
- `crates/sim/src/session/packages/state_defaults.rs` - 345 lines; shipping
- `crates/sim/src/session/packages/vehicle_hooks.rs` - 41 lines; shipping
- `crates/sim/src/session/packages/voice.rs` - 210 lines; shipping
- `crates/sim/src/session/packages/volume_hooks.rs` - 110 lines; shipping
- `crates/sim/src/session/packages.rs` - 4895 lines; shipping
- `crates/sim/src/session/paint_fill.rs` - 192 lines; shipping
- `crates/sim/src/session/quick_use.rs` - 125 lines; shipping
- `crates/sim/src/session/quotas.rs` - 141 lines; shipping
- `crates/sim/src/session/riding.rs` - 595 lines; shipping
- `crates/sim/src/session/round_results.rs` - 111 lines; shipping
- `crates/sim/src/session/rules.rs` - 3720 lines; shipping
- `crates/sim/src/session/script_world.rs` - 339 lines; shipping
- `crates/sim/src/session/special.rs` - 473 lines; shipping
- `crates/sim/src/session/spray.rs` - 351 lines; shipping
- `crates/sim/src/session/teleporters.rs` - 179 lines; shipping
- `crates/sim/src/session/tools.rs` - 1655 lines; shipping
- `crates/sim/src/session/trust.rs` - 602 lines; shipping
- `crates/sim/src/session/tuning.rs` - 179 lines; shipping
- `crates/sim/src/session/tutorial.rs` - 1550 lines; shipping
- `crates/sim/src/session/undo/jobs.rs` - 535 lines; shipping
- `crates/sim/src/session/undo.rs` - 564 lines; shipping
- `crates/sim/src/session/use_object.rs` - 156 lines; shipping
- `crates/sim/src/session/vehicles.rs` - 3350 lines; shipping
- `crates/sim/src/session/voice.rs` - 207 lines; shipping
- `crates/sim/src/session/volumes.rs` - 34 lines; shipping
- `crates/sim/src/session/weapon_settings.rs` - 107 lines; shipping
- `crates/sim/src/session/weapons.rs` - 1396 lines; shipping
- `crates/sim/src/session/world_shapes.rs` - 91 lines; shipping
- `crates/sim/src/session.rs` - 4021 lines; shipping
- `crates/sim/src/simulation/damage.rs` - 267 lines; shipping
- `crates/sim/src/simulation/scan.rs` - 439 lines; shipping
- `crates/sim/src/simulation/sections.rs` - 182 lines; shipping
- `crates/sim/src/simulation/support_probe.rs` - 168 lines; shipping
- `crates/sim/src/simulation.rs` - 3143 lines; shipping
- `crates/sim/src/spawn.rs` - 129 lines; shipping
- `crates/sim/src/testing.rs` - 303 lines; probe/test fixture
- `crates/sim/src/tool_catalog.rs` - 456 lines; shipping
- `crates/sim/src/tuning.rs` - 430 lines; shipping
- `crates/sim/src/tutorial.rs` - 429 lines; shipping
- `crates/sim/src/water.rs` - 247 lines; shipping
- `crates/sim/src/weapon_query.rs` - 567 lines; shipping

### world

- `crates/world/src/authority.rs` - 828 lines; shipping
- `crates/world/src/build.rs` - 690 lines; shipping
- `crates/world/src/lib.rs` - 8 lines; shipping
- `crates/world/src/model.rs` - 740 lines; shipping
- `crates/world/src/packed.rs` - 399 lines; shipping
- `crates/world/src/persistence.rs` - 156 lines; shipping
- `crates/world/src/regions.rs` - 58 lines; shipping

### events

- `crates/events/src/bots.rs` - 193 lines; shipping
- `crates/events/src/catalog.rs` - 787 lines; shipping
- `crates/events/src/convert.rs` - 107 lines; shipping
- `crates/events/src/lib.rs` - 11 lines; shipping
- `crates/events/src/model.rs` - 401 lines; shipping
- `crates/events/src/rules.rs` - 479 lines; shipping
- `crates/events/src/runtime.rs` - 1719 lines; shipping
- `crates/events/src/semantics.rs` - 156 lines; shipping
- `crates/events/src/testing.rs` - 246 lines; probe/test fixture

### physics

- `crates/physics/src/bin/content_probe.rs` - 204 lines; probe/test fixture
- `crates/physics/src/bin/map_collision_probe.rs` - 108 lines; probe/test fixture
- `crates/physics/src/blocks.rs` - 88 lines; shipping
- `crates/physics/src/content.rs` - 324 lines; shipping
- `crates/physics/src/lib.rs` - 72 lines; shipping
- `crates/physics/src/portal.rs` - 433 lines; shipping
- `crates/physics/src/terrain.rs` - 605 lines; shipping

### motor

- `crates/motor/src/archetype.rs` - 1046 lines; shipping
- `crates/motor/src/bones.rs` - 232 lines; shipping
- `crates/motor/src/climb.rs` - 255 lines; shipping
- `crates/motor/src/controller.rs` - 290 lines; shipping
- `crates/motor/src/crouch.rs` - 173 lines; shipping
- `crates/motor/src/lib.rs` - 11 lines; shipping
- `crates/motor/src/momentum.rs` - 109 lines; shipping
- `crates/motor/src/player.rs` - 3371 lines; shipping
- `crates/motor/src/player_types.rs` - 237 lines; shipping
- `crates/motor/src/torque.rs` - 1405 lines; shipping

### controller

- `crates/controller/src/lib.rs` - 397 lines; shipping

### vehicles

- `crates/vehicles/src/accel.rs` - 218 lines; shipping
- `crates/vehicles/src/aim.rs` - 436 lines; shipping
- `crates/vehicles/src/bin/vehicle_probe.rs` - 110 lines; probe/test fixture
- `crates/vehicles/src/contact_push.rs` - 211 lines; shipping
- `crates/vehicles/src/lib.rs` - 13 lines; shipping
- `crates/vehicles/src/merge.rs` - 107 lines; shipping
- `crates/vehicles/src/muzzle.rs` - 352 lines; shipping
- `crates/vehicles/src/schema.rs` - 2834 lines; shipping
- `crates/vehicles/src/testing.rs` - 748 lines; probe/test fixture
- `crates/vehicles/src/world/checkpoint.rs` - 604 lines; shipping
- `crates/vehicles/src/world/tires.rs` - 1035 lines; shipping
- `crates/vehicles/src/world.rs` - 3872 lines; shipping

### weapons

- `crates/weapons/src/brick_audio.rs` - 71 lines; shipping
- `crates/weapons/src/debris.rs` - 283 lines; shipping
- `crates/weapons/src/lib.rs` - 5282 lines; shipping
- `crates/weapons/src/merge.rs` - 668 lines; shipping
- `crates/weapons/src/muzzle.rs` - 149 lines; shipping
- `crates/weapons/src/references.rs` - 299 lines; shipping
- `crates/weapons/src/rotation.rs` - 174 lines; shipping
- `crates/weapons/src/runtime/persistence.rs` - 202 lines; shipping
- `crates/weapons/src/runtime/sports.rs` - 428 lines; shipping
- `crates/weapons/src/runtime.rs` - 6229 lines; shipping
- `crates/weapons/src/settings.rs` - 228 lines; shipping
- `crates/weapons/src/testing.rs` - 1385 lines; probe/test fixture

### minigames

- `crates/minigames/src/lib.rs` - 1043 lines; shipping
- `crates/minigames/src/model.rs` - 877 lines; shipping
- `crates/minigames/src/persistence.rs` - 188 lines; shipping
- `crates/minigames/src/policy.rs` - 475 lines; shipping
- `crates/minigames/src/rules.rs` - 143 lines; shipping
- `crates/minigames/src/teams.rs` - 219 lines; shipping

### admin

- `crates/admin/src/lib.rs` - 1147 lines; shipping

### progress

- `crates/progress/src/lib.rs` - 456 lines; shipping

### crash

- `crates/crash/src/dialog.rs` - 288 lines; shipping
- `crates/crash/src/lib.rs` - 589 lines; shipping
- `crates/crash/src/windows.rs` - 445 lines; shipping

### identity

- `crates/identity/src/lib.rs` - 285 lines; shipping


### Additional source checkpoints (read-only freeze after fixes)

- Weapons `runtime.rs`: projectile creation/terminal removal, queued explosions and per-tick removal/reinsertion, fuse save lifecycle; `runtime/sports.rs`: ball catch and fuse metadata. Fixed terminal removal to retire flight-only fuses immediately; the prior tick-end global retain left stale checkpoint entries. Keep queued explosion attribution until consumption; temporary removal for simulation is not a terminal transition. Regression covers explicit delete and owner disconnect prior to next tick.
- Sim `session/tuning.rs` entire file, `session/combat.rs` 3726–3805, `session/riding.rs` 128–171: live table replacement formerly lost the old maximum before the body transition. Snapshot existing health and prior maximum, keep share under tune and exact health under rollback; reapply old mounts when rolling back. Test raises a full player's maximum, injures, lowers/raises and confirms same share. Controller reuse, host-only tuning authority and network revision behavior retained. Host vehicle infos and poses both use same vehicle snapshot enumeration.
- Sim `session/packages.rs` 196–246: PackageSave reads 256MiB hard container cap, schema and world edit budgets; delegates durable Store contents to canonical package-runtime validation. Preserve old over-budget state under growth-only rules instead of silently refusing previous user progress. Container encode asymmetry is a potential follow-up; not changed in absence of a normal runtime exceeding the container bound.
- Minigames complete reads: `rules.rs` (143), `teams.rs` (219), `persistence.rs` (188), `policy.rs` (475), `lib.rs` (1043). Keep LegacyLan behavior when deliberately preserving v20 minigame rules, explicit source session/round tokens, owner vs resource affiliation, independent environment damage rules, legal cooldowns and held spawn. No blanket removal of authority checks.
- Minigames deferred confirmed defects during compile freeze: `teams.rs` 172–207 mutates live Add-On settings before checking capacity of later changes, breaking transaction/effect publication. `lib.rs` 289 and 411 with `persistence.rs` 165: early held-join ready_at intentionally equals tick but respawn delay subtraction can underflow, snapshot validator rejects state legitimate runtime can produce. `rules.rs` host_create_shared checks exclusive server game only while existing host_create and restore prohibit any second server game. Needs coherent next edit + regression pass.
- Minigame restore additional questions (not proven runtime bug): duplicate paint colors and team point IDs while authoritative edit path enforces uniqueness or known teams. Consider compatibility with old saves. `Command::Manage` relies on host permission decision (sim adapter review pending); intentional raw host-facing authority needs clear ownership, not automatic deletion or duplicate enforcement.

- Minigames model.rs complete read (877 lines). Confirmed catalog supports respawn times up to 999000ms, but restore enforces an old v20 upper bound of 3601 ticks (30s) and rejects valid longer waits; use resolved game's actual deadline bound after membership validation. Keep deliberate distinct manual_respawn_ticks (strict > semantics) vs inclusive timers. Team IDs slots and host-validated Manage command are intentional; sim's minigame_request and permission-granted conversion in session/combat.rs 2220–2250, 2370–2425 checked, no direct untrusted Manage mechanism.
- Admin lib.rs all 1147 lines reviewed: input schema, typed trusted Origin/ConnectionId, roles, quotas, bounded snapshot and verified principal, password redaction, login, bans and command effects. Preserve host/local/SA protections, explicit durable principals for password attempts/bans, map catalog IDs, separate admin and minigame permissions. Deferred confirmed duplicated login strike state: session copies durable strike count at connect and stale count is reused on each request, unlike intended time-valid per-principal counter. Success clears durable entry but not local count; parallel same principal sessions can use separate budgets. Remove duplicated counter in favor of shared time-aware count; preserve locked connection until disconnect. Existing reconnect strike test and same-session expiry/success/parallel regressions needed.
- World regions.rs complete: disabled supported observer rows intentionally still provide occupancy query; unsupported preserved rows do not create region; default box footprint rotates with brick while explicit world-axis region does not. Retain.

#### Prepared next checkpoint (waiting for source freeze release)
1. Admin login authority: in admin/src/lib.rs remove Session.failed_logins and connect-time derivation; each password action consults login_strikes.get(principal) filtered by now.saturating_sub(last) < LOGIN_STRIKE_SECONDS. Successful verification removes map entry (existing), failure uses authoritative count.saturating_add(1), preserves per-connection locked and disconnect effect, shared identity budget and bounded eviction. Add tests in admin/tests/authority.rs using setup()/connection(): 3 failures then clock expiry on same connection + correct password; 2 failures then valid then wrong must report 1; same principal concurrent connection shares count and 4th wrong locks, right password in a different session is refused until expiry. Existing reconnect test with attempts 5 retained.
2. Minigames respawn deadline: configure computes old deadline subtraction with checked_sub; if early held-ready deadline cannot represent a previous death, preserve it rather than underflow or invent a delayed death. For ordinary dead life, recompute from prior deadline/respawn duration, checked/saturating add as existing. Snapshot restore should validate upper bound against actual game's manual_respawn_ticks after membership validation; remove lower bound on ready_at because held join sets ready_at=tick and may have released hold before click. Use max supported respawn ticks to bound clock headroom, not fixed legacy 36001. No serialization changes. Regression creates held-join game at tick 0, save roundtrip both held and released, changes delay safely, release once ready, verifies life/score preserved; wider catalog with 999000ms respawn supports actual death-save-restore and future deadline.
3. Minigames single server ownership: change rules.rs host_create_shared check to same any(MiniGame::is_server) guard as host_create; test shared+shared and shared+exclusive rejected unchanged; save of one shared server still roundtrips.
4. Minigames Add-On atomic edits: stage only touched settings maps (BTreeMap keyed by Option<TeamId>, clone lazily from validated immutable game), run current per-change cap and effect collection against staged maps, publish all only after success. Preserve ordered edits (including remove then insert), key effects and existing spec validation. Test set full team map, change game setting followed by team overflow -> Capacity, compare full game pre/post, then remove+insert same batch succeeds.
5. Persistence duplicate paint colors/team scores unknown team IDs: live admission enforces each; potential strict-load compatibility with old data. Do not reject existing saves without evidence. Consider separate tests and remediation if warranted.
- World persistence.rs read shipping 1–70: retain bounded file read, validation before crash-safe create_new publishing, fallback running checkpoint/build without event queue. Newest path scan could select a directory named like save; no confirmed production failure. packed.rs complete read: preserve column encoding/delta order including descending IDs, bounded shapes/indices/runs, plain record/section/attachment validation. Row world validation remains downstream. Potential allocations in pack/unpack require real large-save/load measurements; no speculative format change.

6. Replay startup transaction: sim/src/replay.rs 773–864,982–1080 and session.rs 1427–1441 read. Digester consumes deterministic state views and does not read Tape; defer setting session tape until FrameWriter.write(initial digest) and flush both succeed. Add unit test in session.rs with private tape inspection and test writer that fails either write or flush; after either refusal ordinary session tape is still None. Success installs tape. Existing stop() stops tape after later write errors.
- Events rules.rs, semantics.rs, catalog.rs shipping functions read in sections. Retain explicit typed/validated rule operands, shared workshop catalog, source-compatible event timings, target identity and intentionally unsupported immediate projectile conditions (execution order), preserved unsupported rows, separate host permission adapter, Add-On-specific definitions. No case-specific modifications to reproduce game scenarios. Potential rule text comparison allocations and repeated case conversions are small, unprofiled; defer.

7. Additional session lifecycle candidates (lower priority): map_change.rs examined entire adoption flow; voice.rs mute ownership (connection and durable identity) is explicitly carried across reconnect but both sets are omitted on new-map adoption. Transfer these alongside admin state and prune owner set after refused placements; test admin mute persisted across adopt and reconnect. MapTeleporters.inside records owner occupancy from every living peer, but no disconnect cleanup; owner departure while standing inside entrance leaves a stale unique key. On resume this can suppress a legitimate new entrance, and repeated departures grow map state. Add forget(owner) and invoke at session disconnect; test disconnect/rejoin and normal repeated entrance.
- Other read-only simulation seams: death_results.rs and round_results.rs (bounded canonical observations; never use diagnostic/planner projections as rules), control.rs 1–170 (intentional camera modes and seat input generation), grips.rs 1–150 (authored and fitted generation; use same rig transforms), map_change.rs and teleporters.rs shipping (intentional world vs connection lifecycle, entrance hysteresis and motion preservation). Preserve drop/arrival boundaries; no speculative control redesign.

#### Second implementation checkpoint
- Applied prepared fixes 1, 2, 3, 4, 6 and 7 above, including tests in admin/tests/authority.rs, minigames/tests/teams.rs, sim/src/session.rs and session/teleporters.rs, sim/tests/hardening_session.rs. Restore uses actual configured upper respawn deadline and supports early held/released ready deadlines. Kept existing save wire schema. No new build executed by this reviewer; source frozen, parent performing joint compile. First checkpoint parent reports sim 564, hardening 43, body 16, physics 9, motor 17, controller host 12 and both vehicles atomic fixtures passed. No claim of exhaustive codebase proof; remaining areas not listed in reading log remain unverified.
- Additional read-only camera_path.rs lines 1–170, crossings.rs: fixed-size authored path cap; intentional jumps/knots/spline geometry and persistent portal coordinate frame separate from bounded recent crossings. Exact per-frame path leg recomputation is a possible benchmark candidate, but no representative workload measurement; do not optimize speculatively.

#### Test-driven correction of a provisional assumption
Standalone minigames regression shared_server_games_use_authored_world_claims_instead_of_first_creator_match proves multiple shared server games are deliberate, including default participation independent from a different game's world claims. The runtime shared guard was correct. The contradiction is restore prohibiting any second server game, not runtime admitting two shared. Revise restore to reject coexistence only if either server game is exclusive; leave shared-create behavior intact. Replace my provisional unique-shared regression with roundtrip of two shared games and authored claims, retaining denial of exclusive plus shared. Existing malformed deadline test's zero case protected old subtraction; update to a deadline beyond actual max, retaining malformed membership rejection. Early legitimate deadline test now specifically protects non-panicking configure. This adjustment is pending combined compile freeze release for shipping files.

- Events model.rs, convert.rs, bots.rs, lib.rs fully read: shared typed action vocabulary and trusted Host dispatch, original X/Y/Z conversion at one editor boundary, bot builder catalog setup is idempotent; preserve intentional behavior. Additional performance candidates if measured: runtime.rs:441–448 validates/compiles row then compiles same action a second time; can share validated compiled result without changing public validation contract. weapons/rotation.rs (complete) builds full definition index once per image during client ActorEffects load; single inherited lookup index per corrected pack eliminates redundant work; no measured startup gain yet. These are follow-up candidates, not claims of optimized behavior.

#### Corrected shared game admission and separate performance checkpoint
- Preserved original shared-server runtime rule after its existing scenario proved multiple shared games are supported. Restore now rejects server coexistence only when one is exclusive; added actual save roundtrip of two shared games with authored claims/default and exclusive both-orders corruption rejection. Updated the obsolete zero-deadline-only protection test to genuinely impossible future deadline and retained malformed membership case. Correctness source frozen.
- Separate performance paths: weapons/src/rotation.rs and client/src/items.rs only. Introduce a borrowed RotationLookup indexing the definition table once per asset pass; both actor-effect correction and item presentation consume it, retaining inheritance, exact case-insensitive matching and definition precedence. No gameplay or physics tuning. Synthetic test exercises inherited mixed-case value and explicit literal override. Ignored real merged-pack benchmark alternates 7 baseline/candidate runs, excludes clone, compares full serialized image maps and exact f32 bits, tests presentation rotation + eyeRotation independently, and prints all samples/medians. No timing claim until parent runs it.

#### Additional manual source review on resumed Windows checkout (read-only checkpoint)
- session.rs 1510–2065,2240–2410,3515–3914: admission, verified owner reuse, rollback of embodiment, loading chat and roster, pending body, disconnect/resume, fixed-step interaction sequence and per-system failure containment. Confirmed MAX_PARTICIPANTS=128 while unique_name_except searches only suffixes 2..=65 then returns original occupied name. Plan use MAX_PARTICIPANTS + one candidate (test both peers and arrivals), maintain name size/case rules. Actual public-domain timeout uses peers but not arrivals: verified owner may be granted loading identity before bricks regain protection; further player expectation/trace needed before changing. Bot departure removes departed snapshot and last membership using drop_bot; abandoned_at remains necessary for brick/public domain state, not a generic deletion target.
- connections.rs shipping functions: separate accepted conversation and physical body readiness, explicit retained/default/exclusive membership. Preserve grant checks and voice routing.
- bodies.rs 1–220: overlay stack, chosen body policy, required/forced fit and seated distinction. Preserve custom bodies/stance mechanisms; not assume overlay is an erroneous special case.
- sim/session/vehicles.rs 2080–2255: shared collision, temporary portal contact twins removed, vehicle impacts then seat follow. vehicles/world.rs 1210–1448: authoritative mount validation, dismount search and motion restore. Confirmed invalid wheel state currently validated AFTER rigid pose, velocities and steering changed. Full host authoritative arrays originate together from v.wheels at 3160–3198; Session VehiclePose.motion copies all fields (219–297); net/stream.rs 320–357 sends full pose to crew and compact to watchers; protocol.rs 463–540 intentionally leaves compact tire state absent; client/app/mounts.rs 110–205 refuses compact views for own prediction. Sim prediction 1276–1319,1389–1440 and tests/vehicle_prediction.rs 235–280: tests intentionally pass all wheel arrays empty as bootstrap, including wheeled CAR. Safe correction contract: preserve all-empty bootstrap, otherwise require exact complete wheel-size arrays & finite values before mutating any pose/motion. Add test using native tire fixture and changed transform/velocity plus NaN tire or mismatched length; pre/post snapshot exact. Net generic validator should also bound wheel_contact without treating valid remote compact view as bad. No edit yet.
- Bot diagnostic/authority review: bots/why.rs 1–270, planning.rs 1–430, interactions.rs 1830–1930, lifecycle.rs 1–150 & 380–470, objectives/turn.rs 90–220. Preserve actual grounded evidence, occupied-seat control, normal control path for mount, planner goals/identities and bounded model/search work, and diagnostic-only local unmetered Nav. No reason to change live driving behavior or objective budgets absent real gameplay trace. This audit does not modify PR #515.
- Rotation optimization measured by parent on real merged content: ActorEffects correction median 2.483ms to 0.113ms; item presentation 5.490ms to 0.091ms (both exact parity). Scoped asset-preparation improvement, not claim of frame-rate gain.

- Additional item lifecycle source: session/items.rs 1–285, item_spawners.rs 171–266, session/packages/item_hooks.rs 1–230; existing tests/item_hook_removal.rs 130–248. Confirmed post-hook reconciliation handles entire brick deletion but not a hook clearing/replacing the static item while retaining brick. Shipping Rhai set_brick_item accepts () (package-runtime/script/games.rs 772–784; perform/world_edit.rs 322–345); successful old pickup then tests only brick presence and calls picked_up on absent/new item. Missing item yields error after old item was already granted, aborts collection result and remaining contacts; replacement incorrectly goes on cooldown. Fix should mark pickup timer only for still-present matching original item/availability, preserve successful collection result, test both clear and replacement; no changes pending freeze. Preserve world-edit capability and ordinary item quota/spawn clock/canonical result hooks. Undo.rs 1–180 reviewed typed edit history and bounded reference-following; no changes.

- More source read: copy_store.rs 1–635 and 420–end (bounded pending requests, async read answers, disconnect forget, palette remap all u8 indices, authored load slicing); paint_fill.rs shipping (minigame build permission and trust, staged fill/undo, vehicle spawn paint relationship); map_lights.rs and environment.rs shipping (bounded distinct authored zones, map scope, water physics vs presentation, day cycle anchor and ambient changes). Preserve these authored differences.
- quick_use.rs complete (tracked pull/release state and timeout, old item return), use_object.rs 1–150 (authoritative loose object ray and held release), spray.rs 1–110 (separate authored transient look scopes), highlight.rs 1–145 (bounded slice budget, compare-before-restore), inventory.rs 1–170 (tool ownership, spawn loadout, authoritative switching). A narrower refusal question remains: equip_tool drops held ball for Some(slot) before weapons.equip validates nonempty slot. Invalid self-issued tool selection can mutate ball despite rejection; investigate/preflight shared admission rather than adding a duplicate rule. No evidence of broader gameplay issue, defer behind current fixes.

#### Final scoped source fixes after exact baseline preservation
- Participant identity: derive unique-name suffix search from MAX_PARTICIPANTS instead of obsolete 65. Regression creates active participant plus loading arrivals to full shared cap with mixed casing and maximum-length base name; all roster names unique and remain bounded. Public-domain loading behavior remains unchanged pending actual expectation/trace.
- Vehicle motion correction: move validation before rigid transforms/velocity/steering, reject mismatched partial wheel columns, preserve intentional pose-only all-empty startup. Regression tests both malformed tire NaN and column mismatch against serialized native vehicle snapshot, plus successful all-empty pose correction retaining wheel state. Actor motor corrections continue existing preflight path; compact spectator views remain unmodified.
- Static-item result ownership: receipt starts respawn clock only if the original item is still present and available on its brick. A hook clearing/replacing an item while retaining brick no longer reports a missing spawner after item grant or hides new item through old pickup's timer. Actual script regression tests clear/replace in timer and reset modes, confirmed old item inventory and collection once, new spawner remains immediately available.
- Rustfmt and diff check passed for these paths. No builds/tests executed by this reviewer; combined parent validation pending. Source freeze observed.

#### Shared damage and bot execution source review (final compile freeze)
- `sim/src/session/combat.rs` 1481–2071 and 3441–3733: direct/radius classification, spawn and passenger immunity, body-region scaling, Add-On damage hook ownership, health/death/score publication, corpse state and rider/weapon cleanup, environmental falling/lava and common push/health mutation. Preserve the explicit sandbox/no-PvP and minigame permissions, configured invulnerability (ends on firing), explicit admin wand falling immunity and event/suicide exceptions; these are player-facing rules, not old hidden damage gates. Death notices/credit are separate from physical instigator and pose, and deferred hooks are intentional. `events/src/semantics.rs` 1–30 ensures dead players cannot heal through events and zero-health uses damage/death instead of raw set. `packages.rs` 3580–3635, 3824–4021: bounded deferred death hooks, recursion gate for synchronous damage hooks, finite clamped script responses; retain. `rules.rs` 688–735: deferred facts while event engine advancing; retain recursion/budget boundary. The previously recorded rewound-body attribution question remains deferred, not a new fix.
- `sim/src/session/weapons.rs` 1–350 and `weapon_settings.rs` entire: actor/network projections, owner bounds, queued press/release, explicit teleport interaction lock, re-press distinction (lost release recovery), click-local aim and speed settings binding. Preserve legitimate bounded queue release fallback, authored settings and delayed trigger ownership. Potential duplicate catalog derivation is not a profiled hot path. Projectile lifecycle terminal ownership separately fixed in earlier checkpoint.
- `sim/src/session/bots/step/mod.rs`, `motion.rs`, `finish.rs`, `perform.rs` entire: explicit sense/appraise/choose/aim/route/play/gaze/motion/act sequence; behavior proposes input rather than applying physical movement. Shared safety resolves walk/button proposals, goal/physics feedback controls replanning, stall windows measure net progress rather than instant velocity; different locomotion capabilities and vehicle mode follow actual controls. Final action calls `movement(bot, sequence, input)` and uses common seat input/boarding, trigger and equip paths with stale intent checks. Retain bounded route failure, objective deadline/team behavior and explicit seeded cadence. No changes to SpeedKart or AI policy.
- `sim/src/session/bots/controls.rs` entire plus `session.rs` 3376–3430 (Use command): authored brick bot controls and respawn anti-loop boundary intentional. Source-level interaction discrepancy: Use already computes a stopping world hit and passes its distance into vehicle/object selection, but `activate_hole_bots` accepts only reach, scans a wide cone at feet and queues events without that occlusion limit (controls.rs 24–60). This permits a bot behind a brick to hear onBotActivated and several bots to hear a single click. Bot Hole port explicitly preserves its authored direction handling; before changing, reproduce wall-blocked and multiple legitimate cases and verify legacy V21 selection/portal expectations. No speculative behavior changes in final freeze.
- Inventory baseline scope is 269 shipping Rust files, 172,409 lines across 13 assigned crates (sim 205 files /126,779 lines, motor 10 /7,129, vehicles 10 /9,682, weapons 11 /14,013, remainder 33 /14,806). This is a broad targeted review, not an exhaustive line-by-line proof. Entire world/identity/progress/minigames/admin paths and multiple lifecycle seams reviewed; large remaining partial/inventory-only bodies include navigation (sim/nav.rs 4,964), full authoring/reach/blueprint/movable paths, numerous bot tactics/perception/combat/objectives submodules, remaining weapons runtime/data schema, and portions of motor/player/vehicle physics. No performance claims for unmeasured areas and no claim all exceptions removed. Source freeze remains in force; only this ledger changed.

#### Repeated whole-codebase loop: environmental transitions and map-owned lifecycles
- R `sim/src/session/breakables.rs` all 171 lines and `sim/tests/breakables.rs` all 185 lines; P `simulation.rs` 820–890 + 930–1000 + 1080–1190. Preserve v20 glass's authored impact-only rule, explicit shot-breakable prop extension, separate indestructible setting and first impact suppressing fall damage. **Confirmed contradiction:** `explode_shape` marks replicated `broken` immediately and sets `hiding.insert(index, tick+12)` on every hit prior to hidden. The documented first 100ms hide can be postponed indefinitely by repeat hits, leaving already-hidden props collidable (clients immediately apply BrokenShapes, host still collides). Keep original pending deadline (`entry.or_insert`) and repeated sound as documented. Regression repeatedly shoots the real shot-breakable pane for more than 12 ticks, check host collider unavailable at the first deadline and no second explosion. No edits until parent coordination.
- R `sim/src/session/fracture.rs` all including native fixture: catalog-constrained recursive partition of brick material, preserves volume and exact grid, bounded count, uses neighboring support edges and transparent material rule. Preserve deliberate finite piece budget and return-to-original lifecycle. No unmeasured solver changes. R `session/debris.rs` all 238 lines: clients' cosmetic debris deliberately not gameplay, capped sampling while all authoritative removals occur, staged batch and event respawn ownership, separate permanent delete vs temporary destruction. Not a physical-world inconsistency in Blockland's intended brick system.
- R `sim/src/session/map_movers.rs` all including native synthetic tests: authored encroach modes, accepted pose vs commanded state, hidden motion and item pins. Preserve passable-for-bot navigation metadata (actual physical obstacle still sweeps bodies), retry limits, rule refusal and explicit ignore/return. **Confirmed retention issue:** `MapMovers.asked` inserts per-bot/per-door retry timestamp without any removal anywhere in source; dead bot IDs accumulate on long-lived map. Prune at teardown or elapsed retry expiry, preserve current retry cadence. No current measured cost, not an optimization claim. Mover near checks use tuning dimensions (already scaled/prone transformed by motor), no unnecessary extra scale multiplication. Hidden mover direct geometric proximity may be deliberate for opening/closing rules; keep absent usage evidence.
- P `session/packages/perform/player.rs` 300–365 plus map_movers.rs 346–369: PlaceItem validation checks only item/drop budget, then creates world drop and calls pin_drop which refuses unknown mover. A failed PlaceItem can leave live item/quota consumed; should share mover validation before creation. Reported to parent because required-op reviewer owns package paths; no edit. `pin_drop` private only called for fresh drop (and unit tests), so lack of clearing former attachment on no mover is not a proven runtime bug.
- Parent authorized narrow fixes: first hide deadline now retained and repeated cue behavior unchanged; new regression in `sim/tests/breakables.rs` exercises live map queries and original deadline. `MapMovers::asked` expires once per retry interval (no per-tick full scan), unit test preserves current retry while pruning elapsed key. Shared `Session::check_pin_mover` added and reused in `pin_drop`; package operation reviewer owns preflight caller. Rustfmt/diff-check pass, parent to build/test.
- R `sim/src/chunks.rs` (315), `parking.rs` (86), `id_map.rs` (127), `drop_later.rs` (22), `rewind.rs` (147); P `session/weapons.rs` 570–660. Chunk stable serial and per-part IDs used for contact identity, shape leases retain pointer-key cache, dirty-batch rebuild and paired before/after AABB invalidation intentional. Existing broadphase parking has measured large-world justification (commented 25ms at million bricks); keep bounded parked count and sensor/no-ID status, do not remove solely for appearing unusual. Paged ID map retires empty pages, retaining no stale IDs. Background freeing uses unbounded receiver queue, possible transient memory under sustained production but not proven bottleneck; bounded queue or backpressure could worsen frame-time, defer until measured. Rewind retains only living bodies each step, clamps history to half second, ignores future tick, excludes shooter and unchanged bodies. A same-tick body renewal can theoretically bridge lifetimes without an intervening absent history record; historical bone attribution remains known separate review question. No source edits to these modules.
- R `sim/src/links.rs` (282) and `map_catalog.rs` (384): shared host/client pure ring pairing via owner + case-insensitive linked-brick name, exact equal-mouth rigid transform, sorted wrap order, incremental dirty membership with complete side rebuild. Preserve authored cross-definition portals and closed incompatible mouth. `damage_hidden` not checked in link key; verify destructible linked-brick definitions and expected temporary-hidden portal behavior before changing; no evidence of actual live defect yet. Map catalog supports legacy-v20 alias fallback and canonical lookup precedence, explicit one provided map per bundle; package namespace and file bound checks. Base bundle is considered local/trusted by current API, whereas Add-On indexes have 1MiB bound; no speculative change to format or aliases.

#### Overnight loop: advisory bot state vs authoritative action ownership
- R `sim/session/bots/claims.rs` all 600 lines, `cooldown.rs` 77 lines, `search_memory.rs` 348 lines, `navigation.rs` 234 lines. P `bots/interactions.rs` 270–405,720–792,962–1004; `step/appraise.rs` 100–150; `lifecycle.rs` 210–249,415–450,650–686; actual callers searched for release_owner/release_interaction/release_resource/fail/hold_place. Preserve separate advisory reservation from physics/seat admission; opposing sides may contest loose bodies, allies and seat claims exclusive, meaningful causal progress renews leases, bounded failures deterministic; search uses dated observations, route commitment may pause without refreshing information shared to allies, and real geometry edits invalidate positive and negative route evidence. Preserve Body-dependent route/topology reset and real travel targets, no changes to SpeedKart/AI tuning.
- Confirmed ownership mismatch candidate: `claims.rs` fail (336) and release_resource (383–385) call release_owner, removing independent objective place. `release_interaction` exists specifically to keep unrelated work/guard spot. `bot_interaction` can claim a temporary vehicle for travel to an objective (`step/appraise.rs` 100–109 and interactions.rs 735+); obsolete seat must not clear still-held post. `release_resource` removes only first matching claimant, although opposing sides may legally share a Body claim (existing unit test). `observe_bot_objects` calls once per destroyed body per tick. Suggested fix all matching interactions and preserve independently held places; true owner teardown continues clearing both. Regression checks seat invalidation/failure preserves objective place, and removal releases both opposing body reservations immediately. No edit; parent approval required.
- Parent approved claims correction; source frozen/formatted: `fail` uses `release_interaction`; `release_resource` removes every matching claimant, preserves unrelated work post and return-first-owner behavior. New unit regression exercises opposed body claims, independent posts, temporary seat failure cooldown, true owner teardown. Await coordinated build/staging.
- R `sim/session/body_pose.rs` 197 and `sim/ghost.rs` 66: immutable native rig/provider receipts keyed by full actual archetype, explicit reference asset, no stock stand-in guessing; body-facing building shifts and parity-aware rotation use actual facing rather than free camera. Preserve. `session/crossings.rs` 113: persistent player/vehicle frames separately owned from bounded recent transport record, explicitly forgotten by entity teardown; existing test confirms frame survives recent trip expiry. No changes.
- R `sim/session/blueprints/extras.rs` 114, `select.rs` 356, `plant.rs` 509; P `blueprints.rs` 125–310, `copy_jobs.rs` 75–130, `trust.rs` 510–590. Preserve independent allowed wrench properties when copying and event validation, budgeted select/capture/centering, explicit partial vs atomic planting and support epoch rollback. **Confirmed read-side authorization gap:** `SelectWork::new` caches `Actor`; scan uses stale actor on later ticks; capture loop reads current brick by ID and does not re-check admits, unlike `PlantWork::step`'s live_copy_actor per slice. Revoked trust or ownership change during large copy can disclose new unauthorized data. Suggest same live actor authority each slice and abort if relevant grant changes (leave old held copy), revalidate actual owner/stack admission at capture according to partial semantics. A test should force multi-tick selection with actual trust revocation before capture and verify no newly captured blueprint. No edits or behavior assumptions pending authorization.
- Claims target verified by `cargo test -p bri-sim --lib invalidated_or_failed_vehicle_claims_keep_independent_work_posts`: 1 passed, 573 filtered. Parent approved read-selection correction: live shared `live_copy_actor(owner,None)` validates current actor each slice; refusal on relevant owner/trust/admin change leaves previous copy untouched; no-trust permitted read ignores trust changes; `admits` rechecks current brick and stack at capture. Regression starts actual sliced 64-brick selection after verified invite/accept, revokes trust using real command while in progress, asserts previous Arc and source list unchanged, then explicit no-trust policy still copies entire target. Source frozen, targeted test queued behind shared cargo lock.
- R `sim/session/trust.rs` all 604 lines: verified principal identity, mutual grants/demotions, invite lifecycle, LAN deliberate all-trust, unauthenticated owner restrictions, public domain and offline builder ownership, per-view publication and disconnect cleanup. Existing `hardening_session.rs` 913–980 and session.rs 1700+ explicitly say mutual trust is at uploader's level if other saved list grants at least that amount. Preserve this authored/recovered order-dependent behavior absent request to change it. Candidate: rejection window reset sets `(0,0)` on first rejection after long silence, so fourth rather than third new refusal triggers; actual behavior minor and may mirror v20, need source original expectation before touching. No trust subsystem changes.
- R `sim/map.rs` production 1–925, P `content/scene.rs` 428–482 and `content/mover.rs` 282–304, `physics/content.rs` 1–150, `prediction.rs` 76–158/201–275. Preserve shared terrain-stream exact ray fallback, authored breakable/material rules, triangle-index identity, separate interior vs prop placement, explicit unsupported scene diagnostics and static collision details. Measurable candidates only after profile: wheel surface lookup linear scan of `map_handles` per wheel contact and repeated static model decode by asset (actual workload unknown). **Confirmed native mover scale mismatch:** loader formerly used identity local transform then rigid pose discarding scale, while `Offset.apply`/renderer preserves placement scale. Parent approved bake signed nonuniform scale one time into local geometry using same static adapter; native fixture writes compiled two-sided asymmetric model and actual bundle/scene, loads host + mirror independently, tests positive and mirrored negative scales through real keyed move and surface queries. No new runtime rebuild, no extra transform limits. Source formatted and frozen; targeted test pending shared compile.
- R `sim/water.rs` all production/tests, `motor/climb.rs` shipping/test, P `motor/player.rs` 1199–1247,1685–1700; `motor/archetype.rs` 808–829; grep cross-crate body_height callers and read `packages/contacts.rs` 42–90,155–190. Preserve v20 splash/exit thresholds, separate camera tint vs physical submersion, fixed arming and ladder authored facing/collider sensor/tag; motor already uses effective scaled and posed dimensions. **Confirmed scale-squared class:** host `water::body_height(state, player.tuning()) * state.scale` occurs combat.rs 3559 lava, bots/ability 232, fire 495, interactions 297, packages/contacts 66+172 and volume_hooks 37. Effective `Player::tuning()` already scaled from `Archetypes::tuning(id,scale)` and current posture, so extra scale corrupts small/giant contact/volume/lava/runover expectations. `packages/contacts` width also double scales. Fix shared effective body source (`world_bounds` for box, effective tuning height for scalar) across host paths and separately trace client calls to distinguish base vs effective tuning. Reported to parent, no edits during freeze; package-owning reviewer coordination necessary.
- Scale class approved and applied as one joint window. `nav::Body::of` explicitly raw tuning + scale wrapper; `of_effective` uses already-scaled/posed geometry and reach while applying body_scale only to the authored fall threshold. All five shipping bot consumers updated; test-only scale-one fixtures retain compatibility. Host bot overlap, bite, vehicle reach, swim/escape, landing evidence, physical-object jump bounds, on_contact, game zones, map volume and lava now use effective tuning or `Player::world_bounds`; the motor's step height remains unscaled by design. `water::body_height` explicitly accepts scaled tuning and recognizes prone crouch dimensions even when the client supplies scaled archetype tuning before pose. Traced all four client usages (app/frame.rs 1622/1651/2486, fx.rs 459) already pass `view.archetypes.tuning(archetype,scale)` once; no client rescaling or modifications needed. Added synthetic nav exact raw/effective parity and scale-specific fall threshold; actual Session lava layer intersection small/giant; Rhai on_contact with separated then moving scaled actors; Rhai on_volume at measured true centre, both 0.5 and 2x. Formatting and diff check passed. Earlier claims, copy trust and authored mover scale target tests each passed. New scale tests await final parent batch; no additional cargo started.

#### Continued overnight read-only loop: player mount and movable ownership
- R `sim/session/riding.rs` all shipping lines 1–591: separate script mount permissions and natural rideability/trust/minigame gates, actual body contact bounds, authored seat positions/scales, explicit dismount search and v20 fallback, seat-follow transform and death/disconnect force cleanup. **Verified momentum defect:** `follow_player_mounts` copies mount velocity through `Player::place` (motor/player.rs 2044–2058), `unmount_player` 508–528 then calls additive `Player::push(velocity)` (motor/player.rs 2088), doubling motion despite intended inherit-once contract. Approved scratch only, changes current->mount velocity difference and tests moving actual scripted rider via normal mount/seat-follow/unmount APIs. Natural boarding currently gathers candidate pairs then applies without revalidating shared structural invariants; script mount refuses already-seated mount, rider carrying riders and releases holds, natural branch checks less. Confirm intended V21 behavior on stacked/mounted bodies and pass groups before changing natural rules.
- R `sim/session/movables/perform.rs` all 469 lines; P `movables.rs` 1–447,447–598,595–807,812–972,1015–1150,1197–1475,1572–1603. Preserve finite forces and speed/acceleration clamps, v20 package move permissions, one-holder authority, portal carry transform, recheck cadence, mass-invariant native vehicle scaling (vehicles/world.rs 3752 and native geometry/mass tests). Confirmed additional geometry discrepancy: `object_radius` 1371–1384 uses raw definition width while `vehicle_views` 234+ and actual collider apply live scale. Player/entity midpoint/radius fallback fixed constants likewise ignore authored body dimensions but API position semantics need review. `step_holds` retumble occurs before holder-alive/seat/periodic rule check, including dying holders; should move invalidation before side effects, and cleared corpse eligibility/canonical physical identity should be audited. No code edit without regression.
- Confirmed authority discrepancy `movables/perform.rs::check_remove_vehicle`: documented package-owned transient OR package/dependency kind + caller-owned/admin, special no-caller map track reset; actual branch accepts any `vehicle_spawn_brick.is_some`, including ordinary foreign player spawners (vehicles.rs 1132 just returns map lookup, no owner filtering). `docs/modding/rules.md` 1098 and 1459 and steel-ball script's own-owner filtering support ownership intent. Need preserve explicitly authored track reset even if loaded tracks use non-public owners; trace layout provenance and existing gameplay before narrowing. Reported, no unapproved edit.
- R `sim/route.rs` production 1–789: route-cost projection from shared tuning/measured reach, grounded takeoff/jet/leap state machines, stall vs net progress, explicit fuel/air controls, vehicle gear hysteresis and measured turning pace. Preserve authored tactical weights and bounded failure/replanning, no speculative SpeedKart/NPC driving changes (PR #515 unaffected). Fallback numeric assumptions (e.g. stock viscosity for estimated swim route cost, fixed turn pace choices) are planner approximations, not authority override; real gameplay trace required before changing. Performance candidate repeated brake_fall numerical integration only if actual hot-path timings justify; no claim.

### Additional motor posture/transition review (read-only, exact combined candidate frozen)
- R `crates/motor/src/crouch.rs` and `crates/motor/src/momentum.rs`: complete production bodies, including v20 crouch snap improvements and intentional movement/velocity policy. Preserve rather than flatten deliberate movement distinctions.
- P `crates/motor/src/player.rs` 1615–1655, 1725–1756, 1800–1920, 1940–2100, 2130–2216, 2420–2563, 3190–3205; `crates/sim/src/prediction.rs` 1550–1585; `crates/sim/src/session/vehicles.rs` 380–412. Confirmed shape ownership gap: seat `place` clears crouched without changing its Rapier collider, and ordinary motor only swaps shape on future crouch transitions. Dismount toggles sensor only. Existing actual collider can remain shorter than authoritative standing body. Separately, `teleport` feeds posed tuning back into `restore`, overwriting its base; a prone teleport can permanently shrink normal crouch geometry and speeds. Same posed-to-raw corruption at predictor sub-mm authoritative correction. Prone rules explicitly require held crouch geometry; `place` and `teleport` currently leave prone true but clear crouched. Preserve ordinary standing seat behavior, keep deliberate prone rules coherent, pass raw-scaled base tuning to restore, only swap collider on a real transition. Regression plan compares collider extents with world bounds after crouched seat place, before/after actual prone teleport and rise, and sub-mm prediction correction. No shipping change or test claim yet; parent notified for next shared freeze cycle.
- R `crates/physics/src/{blocks,lib,portal,content}.rs` full production bodies (through test-module boundaries), P `sim/session/vehicles.rs` 2125–2173, `vehicles/world.rs` 2698–2740, `content/passage.rs` 31–48,298–302. Retain explicit authored query-kind masking, map triangles distinct from visuals (incl intentionally hidden colliders), portal fill/twin temporary solver contact ownership and opposite-side transferred impulse. Verified `straddled` delegates front-of-plane admission to `Passages::near`, so no missing test or duplicated rule. Collision refresh uses deliberately tiny full Rapier step due island bookkeeping bug, saves/restores dynamic pose/motion and pending kinematic targets; not safe to replace with advertised collision-only pipeline just because it looks redundant. Portal fill shapes and ray plane allocation are unmeasured candidates only. No newly confirmed contradiction in this batch; preserve.
- R `crates/vehicles/src/{contact_push,accel,merge}.rs` production: finite closing-velocity/momentum transfer, authored seat acceleration overlay with deliberate source tick-rate filter and teleport/stall reset, package merge first-declaration policy with visible duplicate diagnostic. Preserve: these are coherent mode/content contracts, not legacy overrides. No measured performance claim from startup linear catalog merge or bounded seat replay. R `crates/motor/src/climb.rs` production: authored ladder volume tag/shape, finite admission, midpoint containment and deliberate original movement gates. No new confirmed contradiction in these paths.
#### Coordinated seat ownership / posture transition source batch
- Applied approved motor `place` collider/state synchronization and `teleport` canonical base tuning, preserve rule-driven prone across relocation; predictor near-noise restore now obtains original effective-scale archetype. Actual tests compare Rapier collider extents with standing/prone bounds after transitions and exercise initial prone state plus near-noise authoritative correction and get-up without base corruption.
- Applied approved unmount inherits current mount motion exactly once rather than adding to the already-copied seat velocity. Shared natural/rule flat ownership admission (living distinct participants, neither already seated, no riders carried by prospective rider), revalidate natural candidates immediately before seating because earlier contacts may already change ownership. Hold-release is now a common seat transition. Preserve natural can_ride/rideable, bot/minigame/trust gates and scripted permission rules; tests use actual three-player contact candidate batching and moving mount. Four files formatted; diff check passed. Parent coordinates builds; no pass claim yet.
#### Additional full module bodies (post-seat source freeze)
- R `sim/src/{chunks,id_map,ghost,parking,drop_later,spawn,item_spawners,rewind}.rs` production. Preserve chunk collision batching and part->brick ownership, page-local id growth/reclamation, explicit resting body wake, measured broad-phase parking workaround (sensor/tag reset), body-facing ghost shifts and current documented parity approximation pending evidence from the source game, background frees (unbounded queue already flagged; no measured retained-memory evidence), stable collision-checked authored spawn alternatives, and capped lag compensation policy (not a projectile path). Rewind records finite feet histories; comment on respawn assumes caller removes/restarts incarnation; still need actual lifecycle trace before changing history or hit attribution.
- `item_spawners.rs` confirmed capacity discrepancy: validate_edit counts all resolved refs, validate_append counts only available item bounds but includes bot-hole carry items; reconcile excludes unavailable and bot-hole items. Existing comments require absent Add-On content kept without spawning. Deferred canonical admission across definitions/load mapping/edit: build_load.rs 137 includes incoming unloaded rows, tutorial.rs 659 uses mapped bricks, tools/copy/blueprint edit callers likewise preflight. Need distinguish world unavailable brick vs known disabled item and durable paused records, then canonical predicate with actual capacity tests. Parent informed; no source change under freeze.
- R `sim/session/packages/brick_fields.rs` production and test: confirmed `entry.or_default` before global cap check creates empty maps on failed insert; scratch preflights map/count before creating entry and test fills all MAX_FIELDS, rejection across many new IDs leaves map and count unchanged, replacement and freed capacity still work. Scratch only; no source edit or test claim.
- R `sim/session/{volumes,map_lights,environment,world_shapes,crossings,round_results,death_results}.rs` full production bodies. Retain authored volume priority supplied by map, bounded last-rule-wins light spheres, environment cycle anchor and distinct ambience track/volume updates, shape revision only for meaningful replacement/removal, owner teardown and bounded diagnostic result history separate from actual score/life authority. Crossing history expiration occurs on new crossings; consumers remain safe: bot sense checks actual crossing age <=2 and observation time, holds read monotonic cursor each tick. Retain persistent controlled-body frame independently of recent crossing records; no new confirmed issue in these modules.
- R `sim/session/{body_pose,grips,paint_fill}.rs` full production. Preserve actual archetype definition identity for diagnostic native body-fit receipts, explicit missing provider/eye fallback, authored fitted vs preserve-hand-pose contract, flood paint ownership/trust and distinct per-brick vs transient vehicle color/undo. Confirmed authoring identity mismatch across host/client: `grips.rs` gameplay muzzle lookup only keyed `(model,preserve)`; `net/content_identity.rs` 489–550 merges distinct archetypes' socket/animation frame outputs under that key, overriding duplicate node transforms in filesystem iteration order. Client evaluates actual archetype role (`client/avatar.rs` 4964+). Same mesh and preserve flag need not imply same role/hand transforms. Separate actual-archetype key (or full relevant policy) with deliberate stock fallback and real two-archetype shared model different role regression; parent notified, broad net/sim integration deferred until coordinated. No source edit under freeze.
#### Verified and next scratch work (parent checkpoints)
- Seat ownership/momentum and base-vs-posed collider fixes are parent-verified at commit `3d81b51b7`: 603 combined motor/sim/posture/voxel tests including five new regressions passed.
- Item-spawner canonical capacity scratch prepared (all six shipping call sites, two test files including client Add-On fallback). Predicate uses known brick definition, excludes bot-hole and missing item bounds; retains disabled refs but no live slot; incoming unloaded rows count only when now placeable. `reconcile` continues surfacing missing definition for actual live available-item brick. Tests cover full metadata-only world and full actual static capacity, edit and append, disabled/bot/missing definitions. Async build publication can still race capacity if another edit uses pending load slots; distinct pre-existing problem requiring actual reservation semantics, not silently expanded scope. No source/test execution yet.
- Muzzle grip design and regression scratch prepared. Existing native BodyPoseInputs already loads validated rigs with actual archetypes; precompute per-archetype grip map there (reuse only exact relevant policy, not on unrelated tuning), preserve explicit old stock tooling when canonical rig unavailable, avoid legacy shared model/preserve map when bound actual node missing. Fixture real shared model rig and different AimRight clips, verifies actual host frames against authored policy. Net setup currently loads redundant package_body_grips then canonical assets after package install; coordinate ownership and metadata budget before removing old loader. Scratch only.
- R `minigames/src/{rules,teams,policy,persistence}.rs` and `identity/src/lib.rs` full production bodies. Preserve distinct server-exclusive vs multiple shared games (`server_game` filters exclusive), ready-only default joining, full preflight team assignment/settings, staged addon-setting commit, durable account/resource affiliation distinct from actor/life identity, intentional LAN vs native damage/use/radius differences, explicit environmental/fall rules, bounded stable spawn selection; persistence validates player/session/life membership, current timer bounds and multiple shared-game invariants corrected earlier. No new verified defect in these seams. Identity uses OS secure Ed25519 generation, bounded read, private Unix mode or Windows DPAPI, atomic create with collision retry, redacted debug and local pseudonym (not externally verified identity). Local concurrent symlink swap remains threat-model-dependent prior finding, no broad crypto rewrite.
- R `minigames/src/{lib,model}.rs` complete production bodies, including owner/account vs life/session, cleanup, effects, join/leave, shared vs exclusive server, event authorization, rule-granted Manage intentionally host-authorized (verified caller sim/combat.rs 2358–2488 and model.rs contract), hold/respawn, round/score rules, catalog/settings/timer/team data. Confirmed live game configure incorrectly overwrote team-authored body after spawn (host kept_body only chosen-body, not team). Scratch `bri-minigame-team` shares effective body selection between Spawn and ApplyEquipment and compares effective old/new winner; actual game/team fixture. Additional late held initial eligibility reproducible (initial ready_at=tick; retune checked_sub fails to distinguish late joins from death), separate regression scratch; explicit phase marker vs compatibility requires decision, no shipping fix yet. No claimed independent tests under freeze.
#### Initial-spawn phase scratch and full service source review
- Prepared explicit `PlayerState.initial_spawn_pending` phase (serde default false, omitted when false) alongside approved team-body priority scratch. Set on rule-held join, cleared on actual spawn or real death; independent hold can lift without losing initial eligibility. Restore validates pending means dead+in-game+eligible, old v2 snapshots lacking phase remain loadable without guessing temporal identity. Regression late held join at tick 600, retune/restore/release immediately, actual held death retains changed timer and blocks early respawn, old missing-field restore. Scratch only, parent will validate.
- R `progress/src/lib.rs` complete production: stage restart/current counters, bounded trail, explicit unknown totals, peer-vs-local work, mutex poison recovery and stage-scoped late-report filtering. Preserve revision increments on any accepted report (heartbeat). Same-stage recurring late worker could theoretically affect another generation; no actual producer overlap established, avoid API churn.
- R `crash/src/{lib,windows,dialog}.rs` production (platform-specific branches read, not executed here). Preserve earlier bounded log suffix, prepublication transaction, handle RAII, native snapshot-based dump and bounded waits, explicit desktop/headless fallback and argument-safe dialogs. Additional verified diagnostic identity/lifecycle issue: native filter chooses unique by `.dmp` only and writes corresponding `.txt` with truncation, so same timestamp prior Rust-panic `.txt` without `.dmp` can be overwritten. Rotation counts files not incident stems, can orphan members and retain half intended reports. Proposed common incident stem reservation and paired rotation; parent notified; no shipping changes pending approval. Native timeout/pointer/locking concerns require actual platform fault reproduction before altering.
- R `admin/src/lib.rs` complete production: explicit actor/origin authority, validation and bounded request/durable readers, protected role/target rules, per-principal reconnect strike budget and terminal transport disconnect. `sim/session/admin.rs` 455–535 proves durable cap write is authoritative precommit (candidate clone then persist then replace), so despite raw handle API allowing large staged records, actual host does not accept unsavable ban state. Preserve deliberate owner/local and host-only policy and prior lockout fixes. No new verified bug in this review.
#### Coordinated source batch applied (item admission, team/held life and crash identity)
- Applied shared static-source admission across edit/load/reconcile and all six shipping caller sites, two test sites including actual placed-brick client fallback fixture. Explicit missing references are retained but reserve no static source slot. Existing async load concurrent reservation issue remains outside this narrow fix. Applied atomic brick-fields full-cap rejection; no empty maps on rejected value.
- Applied canonical minigame/team authored body selection and explicit initial_spawn_pending life phase with old snapshot default, tests for live config parity and late held first spawn vs real held death. Existing host-chosen body policy unchanged.
- Applied crash report shared atomic stem reservation (before native dump), mixed text/dump incident retention grouped by parsed timestamp and numeric suffix, no unrelated file rotation. Native and Rust preserve previous same-second report/dump identity; test exercises already occupied text, orphaned dump, paired native and new report and whole-incident rotation. Prior bounded crash wait unchanged.
- All exact paths formatted and diff-check passed; parent owns combined compilation and tests. No independent cargo. Grip migration design remains scratch for separate net/sim ownership window.
- R `sim/session/{admin_world,voice}.rs` production: preserve owner-only clear and explicit cooldowns/LAN cancellation distinctions, authorized package voice policy, durable principal mute propagation to active+arriving peers and bounded playback effects. World clear commands currently remove loaded visible bricks only; unloaded records deliberately survive missing-content loads, whether explicit user Clear All should remove durable unavailable records needs product expectation (world hard capacity now includes them; no deletion semantics change without confirming intent). Cooldown key retention should be revisited with actual disconnected-owner churn measurement; no change in this batch.
#### Coordinated actual-archetype grip source batch and progress heartbeat proof
- Applied canonical native BodyPoseAssetInfo hand frames from existing validated rig, actual definition's sockets/role clips/fitted flag. Gameplay resolves exact cached archetype ID, no per-shot animation sampling; refresh once on archetype table publication and tune/rollback. Missing native hand never borrows another model-sharing definition; metadata-free explicit stock/test fallback preserved. Local/dedicated host both already install native body assets after packages, so removed duplicate package_body_grips loader, field and old call sites. Actual shared rig/different AimRight fixture, imported glTF client/dedicated actual host hand-frame comparison and existing native provider equality now cover actual cached receipts. External animation library-only tracks remain metadata-only in host rig (pre-existing limitation), not proven full authored library parity. Rustfmt/diff-check; parent test validation pending.
- Progress heartbeat overlap resolved by actual callers: `advance(0)` only in explicit progress test, not shipping reports. `net/packages.rs` 403–434 sends nonzero requested/written bytes before `set_in`; near/far/map world reports only after WorldAssembly/WorldRest accepts nonempty chunk (`net/client.rs` 947–951,1166,1187; `net/protocol.rs::check_chunk_count` count>0/exact remaining). `app/net_events.rs::show_entry_wait` only begins local phase when changed; local task labels aren't repeated peer heartbeat. `client/network.rs::stalled` revision-based watchdog remains untouched; no actual same-value repeated reports found masking peer stall.
