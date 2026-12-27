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
