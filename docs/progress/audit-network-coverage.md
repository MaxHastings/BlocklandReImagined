# 2026-12-26 First-principles audit: network, platform/content/runtime tooling coverage

Source inventory for the second pass on **PR #531**. Status **R** = source body read/reviewed for ownership, lifecycle, admission, limits and obvious repeated work; **P** = explicitly listed source portions reviewed, not complete; **I** = file enumerated and mechanically read/flag-counted only, not manually reviewed. This is a live ledger, never an assertion that inspected code has no bugs. Include tool/diagnostic entry points and first-party runtime scripts; exclude vendored code and binary assets from manual line review. Generated local test content is read-only. Line counts here are from this working checkpoint, not a cryptographic claim of semantics.

## Repository and expected experience

Native Rust recreation of v20-style building and social multiplayer: authoritative server/session, player-owned bricks and persistent identity; deterministic motor and physics; client prediction/replication; native Wrench/events/trust/mini-game interactions; configurable Add-Ons, with stock compatibility and a generic platform rather than hardcoded one-off games. A player should be able to host/join/reconnect, load or build dense scenes, interact with tools and Add-On rules without contradictory permission/physical paths, and preserve their construction. Network/resource gates are legitimate when they protect this experience; thresholds are not deleted merely because they exist. Audit approach: source path + owner/meaning, test actual mechanism, correct the smallest shared owner; then profile the frozen corrected baseline and choose only measured equivalent-experience optimization.

## Inventory and review record

| Source path | Lines | Conditional / early exits | Status, source-review result |
| --- | ---: | ---: | --- |
| `crates/addon-import/src/asset_paths.rs` | 122 | 22 | I — inventory only; manual audit pending |
| `crates/addon-import/src/behaviour.rs` | 404 | 39 | I — inventory only; manual audit pending |
| `crates/addon-import/src/coverage.rs` | 291 | 37 | I — inventory only; manual audit pending |
| `crates/addon-import/src/gltf/brick.rs` | 239 | 9 | I — inventory only; manual audit pending |
| `crates/addon-import/src/gltf/export.rs` | 480 | 48 | I — inventory only; manual audit pending |
| `crates/addon-import/src/gltf/lod.rs` | 401 | 31 | I — inventory only; manual audit pending |
| `crates/addon-import/src/gltf/map.rs` | 608 | 40 | I — inventory only; manual audit pending |
| `crates/addon-import/src/gltf/map_backdrop.rs` | 100 | 2 | I — inventory only; manual audit pending |
| `crates/addon-import/src/gltf/map_decals.rs` | 256 | 11 | I — inventory only; manual audit pending |
| `crates/addon-import/src/gltf/map_environment.rs` | 406 | 32 | I — inventory only; manual audit pending |
| `crates/addon-import/src/gltf/map_regions.rs` | 43 | 3 | I — inventory only; manual audit pending |
| `crates/addon-import/src/gltf/map_scatter.rs` | 173 | 2 | I — inventory only; manual audit pending |
| `crates/addon-import/src/gltf/map_terrain.rs` | 360 | 24 | I — inventory only; manual audit pending |
| `crates/addon-import/src/gltf/map_zones.rs` | 227 | 13 | I — inventory only; manual audit pending |
| `crates/addon-import/src/gltf/mod.rs` | 2866 | 261 | I — inventory only; manual audit pending |
| `crates/addon-import/src/gltf/static_lighting.rs` | 637 | 50 | I — inventory only; manual audit pending |
| `crates/addon-import/src/gltf/tests.rs` | 2196 | 6 | I — inventory only; manual audit pending |
| `crates/addon-import/src/gltf/vertex_lights.rs` | 68 | 3 | I — inventory only; manual audit pending |
| `crates/addon-import/src/help.rs` | 136 | 11 | I — inventory only; manual audit pending |
| `crates/addon-import/src/hole_bots.rs` | 185 | 9 | I — inventory only; manual audit pending |
| `crates/addon-import/src/lib.rs` | 4769 | 431 | I — inventory only; manual audit pending |
| `crates/addon-import/src/main.rs` | 320 | 37 | I — inventory only; manual audit pending |
| `crates/addon-import/src/map_audio.rs` | 829 | 25 | I — inventory only; manual audit pending |
| `crates/addon-import/src/player_types.rs` | 465 | 68 | I — inventory only; manual audit pending |
| `crates/addon-import/src/porting.rs` | 740 | 44 | I — inventory only; manual audit pending |
| `crates/addon-import/src/ports.rs` | 1832 | 113 | I — inventory only; manual audit pending |
| `crates/addon-import/src/ports/datablocks.rs` | 1346 | 141 | I — inventory only; manual audit pending |
| `crates/addon-import/src/ports/settings.rs` | 211 | 20 | I — inventory only; manual audit pending |
| `crates/addon-import/src/ports/shots.rs` | 880 | 77 | I — inventory only; manual audit pending |
| `crates/addon-import/src/reference.rs` | 881 | 110 | I — inventory only; manual audit pending |
| `crates/addon-import/src/report.rs` | 477 | 31 | I — inventory only; manual audit pending |
| `crates/addon-import/src/rtb.rs` | 262 | 11 | I — inventory only; manual audit pending |
| `crates/addon-import/src/source.rs` | 206 | 20 | I — inventory only; manual audit pending |
| `crates/addon-import/src/v20_map.rs` | 900 | 71 | I — inventory only; manual audit pending |
| `crates/addon-import/src/vehicle_script.rs` | 427 | 51 | I — inventory only; manual audit pending |
| `crates/addon-import/src/weapon_fx.rs` | 540 | 47 | I — inventory only; manual audit pending |
| `crates/audio-import/src/bin/audio_evidence.rs` | 498 | 14 | I — inventory only; manual audit pending |
| `crates/audio-import/src/convert.rs` | 2588 | 192 | I — inventory only; manual audit pending |
| `crates/audio-import/src/main.rs` | 279 | 16 | I — inventory only; manual audit pending |
| `crates/audio-import/src/model.rs` | 203 | 0 | I — inventory only; manual audit pending |
| `crates/audio-import/src/report.rs` | 244 | 11 | I — inventory only; manual audit pending |
| `crates/audio-import/src/tscript.rs` | 819 | 111 | I — inventory only; manual audit pending |
| `crates/audio-import/src/vfs.rs` | 317 | 31 | I — inventory only; manual audit pending |
| `crates/bls/src/bls.rs` | 750 | 39 | I — inventory only; manual audit pending |
| `crates/bls/src/effect_bindings.rs` | 128 | 8 | I — inventory only; manual audit pending |
| `crates/bls/src/events.rs` | 556 | 34 | I — inventory only; manual audit pending |
| `crates/bls/src/lib.rs` | 6 | 0 | I — inventory only; manual audit pending |
| `crates/chaos/src/bots.rs` | 535 | 63 | I — inventory only; manual audit pending |
| `crates/chaos/src/fixture.rs` | 245 | 5 | I — inventory only; manual audit pending |
| `crates/chaos/src/lib.rs` | 40 | 2 | I — inventory only; manual audit pending |
| `crates/chaos/src/local.rs` | 349 | 15 | I — inventory only; manual audit pending |
| `crates/chaos/src/mutate.rs` | 154 | 12 | I — inventory only; manual audit pending |
| `crates/chaos/src/net.rs` | 417 | 17 | I — inventory only; manual audit pending |
| `crates/chaos/src/scan.rs` | 186 | 27 | I — inventory only; manual audit pending |
| `crates/client-sandbox/src/addon.rs` | 341 | 33 | I — inventory only; manual audit pending |
| `crates/client-sandbox/src/bin/bri-addon-preview.rs` | 49 | 2 | I — inventory only; manual audit pending |
| `crates/client-sandbox/src/bodies.rs` | 498 | 35 | I — inventory only; manual audit pending |
| `crates/client-sandbox/src/capability.rs` | 190 | 5 | I — inventory only; manual audit pending |
| `crates/client-sandbox/src/gpu.rs` | 1550 | 80 | I — inventory only; manual audit pending |
| `crates/client-sandbox/src/host.rs` | 2070 | 182 | I — inventory only; manual audit pending |
| `crates/client-sandbox/src/lib.rs` | 31 | 0 | I — module declarations inventoried; sandbox trust/host code pending. |
| `crates/client-sandbox/src/shader.rs` | 547 | 40 | I — inventory only; manual audit pending |
| `crates/client-sandbox/src/trust.rs` | 314 | 16 | I — inventory only; manual audit pending |
| `crates/client-sandbox/src/wasm_imports.rs` | 67 | 7 | I — inventory only; manual audit pending |
| `crates/client-sandbox/src/world.rs` | 578 | 13 | I — inventory only; manual audit pending |
| `crates/console/src/clamp.rs` | 108 | 5 | I — inventory only; manual audit pending |
| `crates/console/src/fallback.rs` | 241 | 11 | I — inventory only; manual audit pending |
| `crates/console/src/lib.rs` | 26 | 0 | I — inventory only; manual audit pending |
| `crates/console/src/log.rs` | 135 | 4 | I — inventory only; manual audit pending |
| `crates/console/src/names.rs` | 179 | 7 | I — inventory only; manual audit pending |
| `crates/console/src/registry.rs` | 856 | 76 | I — inventory only; manual audit pending |
| `crates/content/src/animation.rs` | 787 | 51 | I — inventory only; manual audit pending |
| `crates/content/src/atmosphere.rs` | 1131 | 30 | I — inventory only; manual audit pending |
| `crates/content/src/avatar.rs` | 747 | 28 | I — inventory only; manual audit pending |
| `crates/content/src/backdrop.rs` | 25 | 0 | I — inventory only; manual audit pending |
| `crates/content/src/blocks.rs` | 38 | 0 | I — inventory only; manual audit pending |
| `crates/content/src/body.rs` | 1212 | 26 | I — inventory only; manual audit pending |
| `crates/content/src/body_pose.rs` | 1495 | 79 | I — inventory only; manual audit pending |
| `crates/content/src/brick.rs` | 1110 | 30 | I — inventory only; manual audit pending |
| `crates/content/src/brick_materials.rs` | 518 | 19 | I — inventory only; manual audit pending |
| `crates/content/src/camera.rs` | 710 | 45 | I — inventory only; manual audit pending |
| `crates/content/src/collision.rs` | 105 | 2 | I — inventory only; manual audit pending |
| `crates/content/src/controls.rs` | 212 | 6 | I — inventory only; manual audit pending |
| `crates/content/src/decals.rs` | 121 | 0 | I — inventory only; manual audit pending |
| `crates/content/src/effects.rs` | 899 | 43 | I — inventory only; manual audit pending |
| `crates/content/src/environment.rs` | 556 | 21 | I — inventory only; manual audit pending |
| `crates/content/src/environment_pack.rs` | 308 | 11 | I — inventory only; manual audit pending |
| `crates/content/src/hit_bones.rs` | 81 | 1 | I — inventory only; manual audit pending |
| `crates/content/src/hold.rs` | 429 | 32 | I — inventory only; manual audit pending |
| `crates/content/src/hud.rs` | 4199 | 239 | I — inventory only; manual audit pending |
| `crates/content/src/interior.rs` | 109 | 0 | I — inventory only; manual audit pending |
| `crates/content/src/lib.rs` | 119 | 0 | I — inventory only; manual audit pending |
| `crates/content/src/light_animation.rs` | 265 | 16 | I — inventory only; manual audit pending |
| `crates/content/src/mover.rs` | 627 | 37 | I — inventory only; manual audit pending |
| `crates/content/src/passage.rs` | 759 | 25 | I — inventory only; manual audit pending |
| `crates/content/src/presentation.rs` | 171 | 2 | I — inventory only; manual audit pending |
| `crates/content/src/regions.rs` | 677 | 36 | I — inventory only; manual audit pending |
| `crates/content/src/scatter.rs` | 301 | 7 | I — inventory only; manual audit pending |
| `crates/content/src/scene.rs` | 1067 | 43 | I — inventory only; manual audit pending |
| `crates/content/src/screen_image.rs` | 440 | 10 | I — inventory only; manual audit pending |
| `crates/content/src/screen_overlay.rs` | 179 | 5 | I — inventory only; manual audit pending |
| `crates/content/src/shape.rs` | 899 | 15 | I — inventory only; manual audit pending |
| `crates/content/src/strict.rs` | 88 | 2 | R — actual deserializer logs unused fields, ends exact JSON input; preserve compatibility. |
| `crates/content/src/surface.rs` | 32 | 0 | I — inventory only; manual audit pending |
| `crates/content/src/terrain_field.rs` | 738 | 59 | I — inventory only; manual audit pending |
| `crates/content/src/terrain_mesh.rs` | 60 | 7 | I — inventory only; manual audit pending |
| `crates/content/src/testing/avatar.rs` | 788 | 9 | I — inventory only; manual audit pending |
| `crates/content/src/testing/bricks.rs` | 186 | 9 | I — inventory only; manual audit pending |
| `crates/content/src/testing/helpers.rs` | 222 | 5 | I — inventory only; manual audit pending |
| `crates/content/src/testing/map_bundle.rs` | 554 | 17 | I — inventory only; manual audit pending |
| `crates/content/src/testing/mod.rs` | 23 | 0 | I — inventory only; manual audit pending |
| `crates/content/src/text.rs` | 26 | 1 | I — inventory only; manual audit pending |
| `crates/content/src/tutorial.rs` | 200 | 1 | I — inventory only; manual audit pending |
| `crates/content/src/uv_affine.rs` | 291 | 4 | I — inventory only; manual audit pending |
| `crates/content/src/vertex_lighting.rs` | 334 | 15 | I — inventory only; manual audit pending |
| `crates/content/src/water.rs` | 301 | 16 | I — inventory only; manual audit pending |
| `crates/content/src/zones.rs` | 363 | 28 | I — inventory only; manual audit pending |
| `crates/convert/src/archive.rs` | 93 | 5 | I — inventory only; manual audit pending |
| `crates/convert/src/avatar.rs` | 107 | 6 | I — inventory only; manual audit pending |
| `crates/convert/src/bin/avatar_bundle.rs` | 139 | 0 | I — inventory only; manual audit pending |
| `crates/convert/src/bin/avatar_material_bundle.rs` | 234 | 7 | I — inventory only; manual audit pending |
| `crates/convert/src/bin/bind_world_events.rs` | 114 | 9 | I — inventory only; manual audit pending |
| `crates/convert/src/bin/brick_material_bundle.rs` | 395 | 8 | I — inventory only; manual audit pending |
| `crates/convert/src/bin/effect_bundle.rs` | 229 | 15 | I — inventory only; manual audit pending |
| `crates/convert/src/bin/environment_pack.rs` | 578 | 33 | I — inventory only; manual audit pending |
| `crates/convert/src/bin/import_saves.rs` | 187 | 14 | I — inventory only; manual audit pending |
| `crates/convert/src/bin/lighting_compare.rs` | 134 | 4 | I — inventory only; manual audit pending |
| `crates/convert/src/bin/map_bundle.rs` | 3 | 0 | I — inventory only; manual audit pending |
| `crates/convert/src/bin/stock_catalog.rs` | 161 | 7 | I — inventory only; manual audit pending |
| `crates/convert/src/bin/tutorial_pack.rs` | 147 | 6 | I — inventory only; manual audit pending |
| `crates/convert/src/brick.rs` | 726 | 24 | I — inventory only; manual audit pending |
| `crates/convert/src/catalog.rs` | 744 | 47 | I — inventory only; manual audit pending |
| `crates/convert/src/collision.rs` | 287 | 22 | I — inventory only; manual audit pending |
| `crates/convert/src/convert_root.rs` | 399 | 39 | I — inventory only; manual audit pending |
| `crates/convert/src/effect_script.rs` | 397 | 39 | I — inventory only; manual audit pending |
| `crates/convert/src/effects.rs` | 515 | 36 | I — inventory only; manual audit pending |
| `crates/convert/src/environment.rs` | 594 | 38 | I — inventory only; manual audit pending |
| `crates/convert/src/interior.rs` | 691 | 25 | I — inventory only; manual audit pending |
| `crates/convert/src/lib.rs` | 95 | 1 | I — inventory only; manual audit pending |
| `crates/convert/src/main.rs` | 3 | 0 | I — inventory only; manual audit pending |
| `crates/convert/src/map_bundle.rs` | 482 | 57 | I — inventory only; manual audit pending |
| `crates/convert/src/mission.rs` | 382 | 23 | I — inventory only; manual audit pending |
| `crates/convert/src/replicator.rs` | 311 | 16 | I — inventory only; manual audit pending |
| `crates/convert/src/scene_lighting.rs` | 1010 | 86 | I — inventory only; manual audit pending |
| `crates/convert/src/shape.rs` | 1234 | 71 | I — inventory only; manual audit pending |
| `crates/convert/src/terrain.rs` | 335 | 13 | I — inventory only; manual audit pending |
| `crates/convert/src/tscript.rs` | 692 | 92 | I — inventory only; manual audit pending |
| `crates/convert/src/tutorial.rs` | 73 | 1 | I — inventory only; manual audit pending |
| `crates/convert/src/water.rs` | 352 | 25 | I — inventory only; manual audit pending |
| `crates/files/src/lib.rs` | 281 | 17 | R - complete production body, shared bounded read/copy/atomic replace verified |
| `crates/foliage-import/src/main.rs` | 129 | 6 | I — inventory only; manual audit pending |
| `crates/fx-import/src/main.rs` | 473 | 32 | I — inventory only; manual audit pending |
| `crates/gltf/src/bin/bri-compile-model.rs` | 12 | 0 | I — inventory only; manual audit pending |
| `crates/gltf/src/lib.rs` | 11 | 0 | I — inventory only; manual audit pending |
| `crates/gltf/src/native.rs` | 342 | 13 | I — inventory only; manual audit pending |
| `crates/gltf/src/read.rs` | 431 | 25 | I — inventory only; manual audit pending |
| `crates/gltf/src/testing.rs` | 565 | 8 | I — inventory only; manual audit pending |
| `crates/gltf/src/write.rs` | 264 | 21 | I — inventory only; manual audit pending |
| `crates/net/src/addon_data.rs` | 339 | 29 | R — Latest-value queue, separate disk admission/retry, in-flight Arc, failure/shutdown semantics; changed and tests pending. |
| `crates/net/src/address_code.rs` | 148 | 10 | R - public address/port admission; invalid address forms rejected |
| `crates/net/src/admin_store.rs` | 186 | 11 | R - durable store body and tests; I/O versus malformed recovery corrected |
| `crates/net/src/allocator.rs` | 55 | 1 | R — Allocator startup, measured frame-time/retained-memory tradeoff; preserve until matched measurement. |
| `crates/net/src/backlog.rs` | 165 | 9 | R - reconnect retention, fallback and byte ownership; charge historical deep copies |
| `crates/net/src/bin/bot_scenario_probe.rs` | 315 | 11 | I — inventory only; manual audit pending |
| `crates/net/src/bin/bri-replay.rs` | 323 | 31 | I — inventory only; manual audit pending |
| `crates/net/src/bin/bri-server.rs` | 242 | 23 | R - validate before mutating state; shared timed/signal shutdown |
| `crates/net/src/bin/build_load_probe.rs` | 152 | 2 | I — inventory only; manual audit pending |
| `crates/net/src/bin/network_probe.rs` | 137 | 1 | I — inventory only; manual audit pending |
| `crates/net/src/client.rs` | 1783 | 100 | P - normal join, raw/restore queue, map transition, commands and loading-screen state; TLS tail still pending |
| `crates/net/src/client/control_tests.rs` | 330 | 6 | I — inventory only; manual audit pending |
| `crates/net/src/codec.rs` | 799 | 22 | R — Wire read/encode, compressed size admission, stop-cancellation ownership, cap and compression fallback; direct QUIC tests. |
| `crates/net/src/codes.rs` | 284 | 12 | R - complete join code provider, race/relay, endpoint and punch ownership; service intentionally IPv4 by current endpoints |
| `crates/net/src/content_identity.rs` | 2401 | 112 | R - shipping body read: asset providers, contained reads, material/catalog identity/merge, runtime bindings, item physics and animation |
| `crates/net/src/dedicated.rs` | 635 | 17 | P - config/startup, server options, recovery/final-save and reporting |
| `crates/net/src/discovery.rs` | 239 | 12 | R — Bounded antireflection query, listing admission/port/max-player/cert validation; corrected malformed/truncated listing handling. |
| `crates/net/src/host_setup.rs` | 468 | 33 | R - host startup/save read authority and persistence limits |
| `crates/net/src/impair.rs` | 425 | 23 | R - test-only simulated link: bounded queues, shared ordering, task teardown; preserve explicit synthetic limitations |
| `crates/net/src/invite.rs` | 292 | 21 | R - address selection and invitation validation; IPv6-only resolution corrected |
| `crates/net/src/lag.rs` | 121 | 2 | R - deliberate simulated transport delay/loss controls |
| `crates/net/src/lib.rs` | 34 | 0 | I — module inventory only. |
| `crates/net/src/map_content.rs` | 431 | 9 | R - canonical map setup and legacy identity compatibility |
| `crates/net/src/natpmp.rs` | 306 | 19 | R — Loopback mapping lifecycle and granted lease; validate nonzero grant, renew at half granted lease, preserve requested lease. |
| `crates/net/src/packages.rs` | 577 | 50 | R - offer/list/cache and streaming; bound cumulative retries and new materialization |
| `crates/net/src/protocol.rs` | 1729 | 35 | R - complete production body, wire projection/identity/transfer/admission; next measured scratch |
| `crates/net/src/reach.rs` | 482 | 40 | R — inspected report/verdict, masking and open/forward selection; corrected public verdict description and grant-specific renewal. |
| `crates/net/src/recovery.rs` | 228 | 16 | R - single-slot keeper and final-save handoff |
| `crates/net/src/replay.rs` | 385 | 16 | R - recording creation/open/host recipe/retention; bounded transactional setup corrected |
| `crates/net/src/replica.rs` | 802 | 59 | R - shipping admission/update/pose interpolation and life-cycle body traced with independent reviewer; cumulative storage and atomic transfer changes verified exact tests |
| `crates/net/src/server.rs` | 2963 | 271 | P — inspected connection/handshake/bulk read, ticket, router renewal, package view, join/resume/disconnect, and relevant tests; remaining server paths pending. |
| `crates/net/src/stream.rs` | 1349 | 68 | R - shipping interval+weapon stream; join corrections and intentional rate gates traced |
| `crates/net/src/stun.rs` | 174 | 8 | R — Transaction, magic cookie and declared attribute/padding boundaries; corrected parser, no real STUN calls. |
| `crates/net/src/testing/items.rs` | 475 | 24 | I — inventory only; manual audit pending |
| `crates/net/src/testing/mod.rs` | 319 | 4 | I — inventory only; manual audit pending |
| `crates/net/src/testing/vehicles.rs` | 301 | 13 | I — inventory only; manual audit pending |
| `crates/net/src/tick_clock.rs` | 44 | 0 | R - bounded catchup and dropped accounting |
| `crates/net/src/timer_resolution.rs` | 35 | 0 | R — Windows scoped 1ms request paired by RAII, preserve. |
| `crates/net/src/traffic.rs` | 99 | 1 | R - monotonic per-link counters and sampling |
| `crates/net/src/upnp.rs` | 177 | 6 | R — Mapping lease and RAII removal; reject nonroutable addresses, permanent lease no polling. |
| `crates/net/src/voice.rs` | 656 | 31 | R - shipping body read: codec, scoped routing, control reader lifecycle, send and inbox expiry |
| `crates/net/src/wire.rs` | 202 | 9 | R - packed world/update/upload bounds, dictionary expansion and combined halves |
| `crates/package-runtime/src/bin/bri-addon-check.rs` | 113 | 16 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/bot_objectives.rs` | 639 | 69 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/check.rs` | 1020 | 136 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/content.rs` | 3458 | 57 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/lib.rs` | 55 | 0 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/manifest.rs` | 334 | 36 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/noise.rs` | 54 | 2 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/bots.rs` | 233 | 2 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/brick_events.rs` | 61 | 0 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/build.rs` | 411 | 3 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/chat.rs` | 354 | 1 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/damage.rs` | 166 | 0 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/effects.rs` | 471 | 2 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/entity.rs` | 70 | 0 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/environment.rs` | 24 | 0 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/lighting.rs` | 29 | 0 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/list.rs` | 236 | 0 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/log.rs` | 46 | 0 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/minigame.rs` | 291 | 2 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/mod.rs` | 718 | 16 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/movers.rs` | 57 | 0 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/physics.rs` | 386 | 3 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/player.rs` | 1238 | 7 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/storage.rs` | 21 | 0 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/ops/world_edit.rs` | 350 | 2 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/package.rs` | 1359 | 156 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/panel.rs` | 928 | 59 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/report.rs` | 264 | 5 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/script.rs` | 5810 | 371 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/script/bots.rs` | 287 | 33 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/script/games.rs` | 1099 | 101 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/script/interop.rs` | 348 | 32 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/script/lint.rs` | 235 | 17 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/script/math.rs` | 200 | 6 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/script/movers.rs` | 58 | 0 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/script/physics.rs` | 392 | 38 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/script/view.rs` | 196 | 25 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/script/volumes.rs` | 44 | 0 | I — inventory only; manual audit pending |
| `crates/package-runtime/src/state.rs` | 218 | 11 | R - runtime/persistence value and identity limits; canonical key + bounded atomic save |
| `crates/package-runtime/src/timing.rs` | 561 | 46 | I — inventory only; manual audit pending |
| `crates/package/src/addon.rs` | 168 | 4 | R - complete production body, co-located stage and manifest verified |
| `crates/package/src/capability.rs` | 109 | 4 | R - complete capability vocabulary and explicit rename diagnostic, preserve intended permissions |
| `crates/package/src/classic.rs` | 987 | 52 | R - complete production body, native ZIP/stamp/owned conversion verified |
| `crates/package/src/core_addons.rs` | 190 | 0 | I — inventory only; manual audit pending |
| `crates/package/src/defaults.rs` | 1301 | 79 | R - complete production body, default discovery, compare/replace and preference lists; backup-loss and streaming scratch pending |
| `crates/package/src/diag.rs` | 127 | 5 | R - complete diagnostics body, stable code/severity/text boundaries retained |
| `crates/package/src/environment.rs` | 825 | 31 | R - complete production body, identity/hash cache ownership; scratch pending |
| `crates/package/src/health.rs` | 710 | 29 | R - complete import report/health body; scratch bounded read and borrowed report iteration/atomic publication |
| `crates/package/src/id.rs` | 412 | 38 | R - complete identity/version/requirement source; scratch bounded parser aligns existing max grammar |
| `crates/package/src/json_edit.rs` | 318 | 23 | R - complete parser/edit body, final semantic value equality ensures safe refusal; retain precise formatting |
| `crates/package/src/lib.rs` | 32 | 0 | I — inventory only; manual audit pending |
| `crates/package/src/library.rs` | 2185 | 174 | P - library discovery, companion graph, plan, staging/move/uninstall, read_info and list publication; replacement transaction follow-up |
| `crates/package/src/music_folder.rs` | 493 | 39 | I — inventory only; manual audit pending |
| `crates/package/src/packages.rs` | 410 | 26 | R - complete shipping list validation/default/companion path, shared confined animation scan |
| `crates/package/src/path.rs` | 124 | 15 | I — inventory only; manual audit pending |
| `crates/package/src/setting.rs` | 730 | 76 | I — inventory only; manual audit pending |
| `crates/package/src/sync.rs` | 1054 | 67 | R - complete production body, listing/stream/seal/cache lifecycle; scratch pending |
| `crates/package/src/testing.rs` | 159 | 7 | I — inventory only; manual audit pending |
| `crates/rendezvous/src/bin/bri-rendezvous.rs` | 80 | 4 | I — inventory only; manual audit pending |
| `crates/rendezvous/src/lib.rs` | 8 | 0 | I — inventory only; manual audit pending |
| `crates/rendezvous/src/natsim.rs` | 338 | 18 | I — inventory only; manual audit pending |
| `crates/rendezvous/src/proto.rs` | 268 | 17 | I — inventory only; manual audit pending |
| `crates/rendezvous/src/relay.rs` | 222 | 21 | I — inventory only; manual audit pending |
| `crates/rendezvous/src/service.rs` | 389 | 28 | I — inventory only; manual audit pending |
| `crates/stresslab/src/bin/stresslab-soak.rs` | 238 | 11 | I — inventory only; manual audit pending |
| `crates/stresslab/src/bin/stresslab.rs` | 206 | 7 | I — inventory only; manual audit pending |
| `crates/stresslab/src/lib.rs` | 230 | 4 | I — inventory only; manual audit pending |
| `crates/ue2-import/src/lib.rs` | 5 | 0 | I — inventory only; manual audit pending |
| `crates/ue2-import/src/projector_bake.rs` | 131 | 13 | I — inventory only; manual audit pending |
| `crates/ue2-import/src/projector_props.rs` | 101 | 3 | I — inventory only; manual audit pending |
| `crates/ue2-rules/src/ground.rs` | 154 | 10 | I — inventory only; manual audit pending |
| `crates/ue2-rules/src/lib.rs` | 4 | 0 | I — inventory only; manual audit pending |
| `crates/ue2-rules/src/velocity.rs` | 392 | 24 | I — inventory only; manual audit pending |
| `crates/ui-import/src/data.rs` | 788 | 136 | I — inventory only; manual audit pending |
| `crates/ui-import/src/gft.rs` | 189 | 4 | I — inventory only; manual audit pending |
| `crates/ui-import/src/layout.rs` | 335 | 31 | I — inventory only; manual audit pending |
| `crates/ui-import/src/lib.rs` | 674 | 55 | I — inventory only; manual audit pending |
| `crates/ui-import/src/main.rs` | 62 | 1 | I — inventory only; manual audit pending |
| `crates/ui-import/src/torque.rs` | 363 | 74 | I — inventory only; manual audit pending |
| `crates/ui-import/src/vfs.rs` | 214 | 18 | I — inventory only; manual audit pending |
| `crates/vehicles-import/src/lib.rs` | 940 | 87 | I — inventory only; manual audit pending |
| `crates/vehicles-import/src/main.rs` | 200 | 17 | I — inventory only; manual audit pending |
| `crates/weapons-import/src/foley.rs` | 188 | 0 | I — inventory only; manual audit pending |
| `crates/weapons-import/src/lib.rs` | 1295 | 77 | I — inventory only; manual audit pending |
| `crates/weapons-import/src/main.rs` | 34 | 2 | I — inventory only; manual audit pending |
| `crates/weapons-import/src/stock.rs` | 349 | 32 | I — inventory only; manual audit pending |
| `crates/weather-import/src/main.rs` | 560 | 14 | I — inventory only; manual audit pending |
| `packages/brick_treasure_chest/treasure.rhai` | 234 | 49 | R - standing chest and found/removed lifecycle; intentional |
| `packages/playground/playground-fizzer/server/fizzer.rhai` | 14 | 5 | R - bot ability delegates host rules; intentional |
| `packages/playground/playground-stomper/server/stomper.rhai` | 19 | 9 | R - contact gameplay material/speed constraints intentional |
| `packages/rule-workshop-toys/main.rhai` | 16 | 8 | R - event output package state; intentional |
| `packages/samples/sample-co-located/server/main.rhai` | 1 | 0 | R - join notification; intentional |
| `packages/samples/sample-commando-look/client/main.wat` | 190 | 11 | I — inventory only; manual audit pending |
| `packages/samples/sample-commando-look/client/sights.wgsl` | 58 | 9 | I — inventory only; manual audit pending |
| `packages/samples/sample-commando/commando.rhai` | 115 | 17 | I — inventory only; manual audit pending |
| `packages/samples/sample-dive/controller/dive.wat` | 56 | 3 | I — inventory only; manual audit pending |
| `packages/samples/sample-dive/dive.rhai` | 7 | 0 | R - shared body command; intentional |
| `packages/samples/sample-overhead-camera/client/main.wat` | 50 | 4 | I — inventory only; manual audit pending |
| `packages/samples/sample-radio/radio.rhai` | 22 | 7 | R - channel and host voice filters; intentional |
| `packages/samples/sample-rp-bank/bank.rhai` | 64 | 6 | R - balances and transactional host Add-On API; intentional |
| `packages/samples/sample-rp-inventory/inventory.rhai` | 141 | 43 | R - stale-row guard and host economy rollback; trace host validation for proof |
| `packages/samples/sample-survival-points/points.rhai` | 55 | 6 | R - host points rules and cooldown/admin boundary; intentional |
| `packages/samples/sample-trooper/controller/air_steer.wat` | 69 | 9 | I — inventory only; manual audit pending |
| `packages/samples/sample-trooper/trooper.rhai` | 8 | 0 | R - shared body command; intentional |
| `packages/samples/sample-wall-kick/controller/wall_kick.wat` | 88 | 15 | I — inventory only; manual audit pending |
| `packages/samples/sample-wall-kick/wall-kick.rhai` | 7 | 0 | R - shared body command; intentional |
| `packages/samples/sample-wire-lite/wire.rhai` | 254 | 69 | I — inventory only; manual audit pending |
| `packages/samples/spinning-cube/client/cube.wgsl` | 46 | 3 | I — inventory only; manual audit pending |
| `packages/samples/spinning-cube/client/main.wat` | 110 | 2 | I — inventory only; manual audit pending |
| `packages/showcase/gravity-gun/content/assets/skins/alien.wgsl` | 67 | 3 | I — inventory only; manual audit pending |
| `packages/showcase/gravity-gun/content/client/beam.wgsl` | 85 | 5 | I — inventory only; manual audit pending |
| `packages/showcase/gravity-gun/content/client/field.wgsl` | 55 | 2 | I — inventory only; manual audit pending |
| `packages/showcase/gravity-gun/content/client/main.wat` | 822 | 47 | I — inventory only; manual audit pending |
| `packages/showcase/gravity-gun/content/client/spark.wgsl` | 89 | 10 | I — inventory only; manual audit pending |
| `packages/showcase/gravity-gun/server/gravity.rhai` | 176 | 35 | I — inventory only; manual audit pending |
| `packages/showcase/ragdoll/content/client/main.wat` | 681 | 45 | I — inventory only; manual audit pending |
| `packages/showcase/ragdoll/server/rules.rhai` | 1 | 0 | R - no hooks by design |
| `packages/showcase/steel-ball/content/client/main.wat` | 121 | 17 | I — inventory only; manual audit pending |
| `packages/showcase/steel-ball/server/steel.rhai` | 20 | 1 | R - owner-specific clear operation; intentional |
| `packages/stresslab/stresslab-creeper/creeper.rhai` | 90 | 24 | R - bounded spawn and fuse rules; intentional |
| `packages/stresslab/stresslab-economy/economy.rhai` | 74 | 13 | R - aim/host removal and ore accounting; intentional |
| `packages/stresslab/stresslab-world/strata.rhai` | 40 | 12 | R - deterministic chunk material order; intentional |
| `packages/vehicle-light-watcher/main.rhai` | 5 | 0 | R - sample diagnostics; bounded by host state quota |
| `packages/voice_chat/voice.rhai` | 20 | 16 | R - authoritative recipient filters; intentional |
| `tools/Launch-Playtest.cmd` | 4 | 0 | I — inventory only; manual audit pending |
| `tools/Launch-Playtest.ps1` | 28 | 4 | I — inventory only; manual audit pending |
| `tools/addon_bundle.py` | 938 | 243 | I — inventory only; manual audit pending |
| `tools/addon_closure.py` | 355 | 93 | I — inventory only; manual audit pending |
| `tools/analyze_bot_audio.py` | 69 | 12 | I — inventory only; manual audit pending |
| `tools/analyze_bot_match.py` | 280 | 58 | I — inventory only; manual audit pending |
| `tools/audit_v20_fields.py` | 161 | 33 | I — inventory only; manual audit pending |
| `tools/audit_v20_poses.py` | 243 | 79 | I — inventory only; manual audit pending |
| `tools/audit_v20_prefs.py` | 72 | 15 | I — inventory only; manual audit pending |
| `tools/bootstrap.py` | 229 | 55 | I — inventory only; manual audit pending |
| `tools/brick_reference.py` | 374 | 61 | I — inventory only; manual audit pending |
| `tools/build_map_ambience.py` | 367 | 99 | I — inventory only; manual audit pending |
| `tools/build_npc_reactions.py` | 188 | 34 | I — inventory only; manual audit pending |
| `tools/build_rallypack.py` | 361 | 83 | I — inventory only; manual audit pending |
| `tools/build_rallypack_p90.py` | 188 | 24 | I — inventory only; manual audit pending |
| `tools/check.py` | 270 | 57 | I — inventory only; manual audit pending |
| `tools/check_docs.py` | 155 | 45 | I — inventory only; manual audit pending |
| `tools/check_format.py` | 30 | 6 | I — inventory only; manual audit pending |
| `tools/check_windows_imports.py` | 81 | 11 | I — inventory only; manual audit pending |
| `tools/ci_content.py` | 271 | 53 | I — inventory only; manual audit pending |
| `tools/clean_targets.py` | 116 | 36 | I — inventory only; manual audit pending |
| `tools/compare_v20_references.py` | 127 | 27 | I — inventory only; manual audit pending |
| `tools/compile_model.py` | 21 | 4 | I — inventory only; manual audit pending |
| `tools/content_packs.py` | 68 | 16 | I — inventory only; manual audit pending |
| `tools/drive_route.py` | 143 | 39 | I — inventory only; manual audit pending |
| `tools/export_map_ambience_review.py` | 204 | 27 | I — inventory only; manual audit pending |
| `tools/fetch_dxc.py` | 81 | 10 | I — inventory only; manual audit pending |
| `tools/fetch_shader_compiler.ps1` | 13 | 0 | I — inventory only; manual audit pending |
| `tools/fixture_copies.py` | 166 | 40 | I — inventory only; manual audit pending |
| `tools/gate.py` | 1913 | 479 | I — inventory only; manual audit pending |
| `tools/generated_addons.py` | 96 | 19 | I — inventory only; manual audit pending |
| `tools/imported_addons.py` | 119 | 28 | I — inventory only; manual audit pending |
| `tools/inspect_interior_lights.py` | 65 | 13 | I — inventory only; manual audit pending |
| `tools/inventory_vanilla.py` | 82 | 13 | I — inventory only; manual audit pending |
| `tools/launch_playtest.sh` | 60 | 7 | I — inventory only; manual audit pending |
| `tools/make_commando_sounds.py` | 107 | 11 | I — inventory only; manual audit pending |
| `tools/make_playground_assets.py` | 833 | 87 | I — inventory only; manual audit pending |
| `tools/make_showcase_icons.py` | 198 | 34 | I — inventory only; manual audit pending |
| `tools/make_showcase_sounds.py` | 141 | 10 | I — inventory only; manual audit pending |
| `tools/make_steel_ball_assets.py` | 286 | 20 | I — inventory only; manual audit pending |
| `tools/map_ambience/approvals.py` | 65 | 26 | I — inventory only; manual audit pending |
| `tools/map_ambience/original_policy.py` | 82 | 29 | I — inventory only; manual audit pending |
| `tools/map_ambience/processing.py` | 66 | 10 | I — inventory only; manual audit pending |
| `tools/map_ambience/sources.py` | 66 | 11 | I — inventory only; manual audit pending |
| `tools/package_guides.py` | 92 | 21 | I — inventory only; manual audit pending |
| `tools/package_mac.sh` | 317 | 35 | I — inventory only; manual audit pending |
| `tools/package_playtest.ps1` | 453 | 90 | I — inventory only; manual audit pending |
| `tools/package_playtest.sh` | 342 | 56 | I — inventory only; manual audit pending |
| `tools/port_addon.py` | 589 | 126 | I — inventory only; manual audit pending |
| `tools/prepare_brick_audio.py` | 117 | 19 | I — inventory only; manual audit pending |
| `tools/prepare_map_ambience_audition.py` | 207 | 30 | I — inventory only; manual audit pending |
| `tools/prepare_map_ambience_details.py` | 107 | 10 | I — inventory only; manual audit pending |
| `tools/prepare_map_ambience_followup.py` | 100 | 12 | I — inventory only; manual audit pending |
| `tools/prepare_map_ambience_playtest.py` | 143 | 26 | I — inventory only; manual audit pending |
| `tools/prepare_tool_swishes.py` | 243 | 37 | I — inventory only; manual audit pending |
| `tools/publish_release.py` | 236 | 48 | I — inventory only; manual audit pending |
| `tools/rallypack_bot_use.py` | 56 | 15 | I — inventory only; manual audit pending |
| `tools/regenerate_content.py` | 913 | 172 | I — inventory only; manual audit pending |
| `tools/release.py` | 166 | 21 | I — inventory only; manual audit pending |
| `tools/release_build.py` | 138 | 16 | I — inventory only; manual audit pending |
| `tools/release_credits.py` | 143 | 27 | I — inventory only; manual audit pending |
| `tools/render_bot_match.py` | 94 | 28 | I — inventory only; manual audit pending |
| `tools/rule_workshop_content.py` | 52 | 6 | I — inventory only; manual audit pending |
| `tools/setup_ci_gpu.ps1` | 25 | 1 | I — inventory only; manual audit pending |
| `tools/shader_compiler.ps1` | 50 | 11 | I — inventory only; manual audit pending |
| `tools/sky_shading_verify.py` | 114 | 10 | I — inventory only; manual audit pending |
| `tools/sync_release_record.py` | 112 | 22 | I — inventory only; manual audit pending |
| `tools/tests/Test-PlaytestLauncher.ps1` | 43 | 5 | I — inventory only; manual audit pending |
| `tools/tests/Test-PlaytestPackaging.ps1` | 183 | 20 | I — inventory only; manual audit pending |
| `tools/verify_brick_conversion.py` | 108 | 15 | I — inventory only; manual audit pending |
| `tools/verify_brick_materials.py` | 107 | 17 | I — inventory only; manual audit pending |
| `tools/verify_effect_bindings.py` | 57 | 11 | I — inventory only; manual audit pending |
| `tools/verify_ui_pack.py` | 159 | 18 | I — inventory only; manual audit pending |
| `tools/verify_world_conversion.py` | 85 | 14 | I — inventory only; manual audit pending |

Total inventoried paths: 398. Mechanical screening counts possible branch tokens in full text; counts include comments/tests and imply no semantic determination.
## Additional manual trace during the combined build

- `net/src/admin_store.rs`: complete implementation/tests read. Durable commits use a shared private atomic writer and recognize post-rename uncertainty; this is deliberate. The reader currently groups actual filesystem access/read failures with malformed serialized bytes and moves either aside, forgetting durable moderation state. Preserve malformed recovery but propagate I/O errors; add a deterministic inaccessible-file test where feasible.
- `net/src/replay.rs`: complete host recipe, redaction, recording creation, decoder, replay setup and retention path read; host/client/server call sites traced. Header encoder must enforce its reader's bound before creating a file, the decoder must bound zstd window, and retention should not remove an old valid recording before creating a new one successfully. The ten-recording retention rule itself is intentional.
- `net/src/stream.rs` first 200 lines: distance/rank pacing, keepalive and settling tolerances genuinely serve bandwidth and interpolation; no reason to remove just because they are thresholds. Remaining stream code not fully reviewed.
- `net/src/stream.rs`: full shipping implementation traced through real server welcome/update calls; settled updates and rank-distance rules protect upload, pose owner cadence intentional. A joiner gets current checkpoint while regular clients extrapolate; the next delta compares current projectiles only against regular clients' copy. A joiner's divergent projectile can survive indefinitely if regular clients already match. Fix by explicitly admitting active projectile corrections on a join (bounded by existing active projectile cap) and verify subsequent cadence/visibility. Retention of per-peer maps and ranked distance calculation are plausible hotspots to profile, not automatic defects.
- `sim/src/replay.rs::Recorder::start` + `net/src/server.rs` failure path: Tape is installed before fallible initial frame write/flush. The server falls back to an off recorder on error while the Session retains a recording tape; make installation transactional. Simulation audit owner has prepared this correction.
### Second checkpoint -- corrections implemented (verification ongoing)

Replay retention now waits for successful initial frame write; a failed recording removes only its just-created partial file and keeps older recordings. Header writer/reader share their bound, decoder window is bounded, and numbering exhaustion returns an error. Admin store separates actual I/O errors from definite malformed bytes before adopting the existing recovery policy. Newly joined clients now receive bounded projectile resynchronization even when the existing stream needs no correction. These changes are source review findings, not inferred from failing tests alone.

Combined initial corrected checkpoint compiled on Windows and passed 907 client units (88 opt-ins skipped), 564 simulation units, all 111 network units, 24 replication integration cases, 43 session hardening, 16 body switching, 97 tools (including stock v20), 21 world, 5 world safety, 54 package runtime, 34 sandbox, 12 controller host, 38 vehicle, 17 motor, 9 physics, 18 weapon unit, 32 weapon runtime, 29 audio runtime, 51 audio unit, 10 crash and both stock and synthetic actor-mount regressions. Follow-on audio generation/wakeup code additionally passed 54 units plus all 3 real OGG stream integrations. Further tests run after all follow-on changes freeze; do not sum checkpoints as independent unique coverage.
### Additional package script source read (complete bodies)

- `packages/brick_treasure_chest/treasure.rhai`: distinct stable ID count, closed/open lifecycle and native event callback, remove/replant same-ID intentional. Found history pruning is connected-player-only as explicitly designed; no blind deletion of original compatibility semantics.
- `packages/playground/playground-fizzer/server/fizzer.rhai`, `playground-stomper/server/stomper.rhai`: contact/ability rules deliberately query shared physical host; type and direction/velocity differences define the game, not undesirable universal damage gates.
- `packages/rule-workshop-toys/main.rhai`, `samples/sample-co-located/server/main.rhai`, `sample-dive/dive.rhai`, `sample-trooper/trooper.rhai`, `sample-wall-kick/wall-kick.rhai`: scope-specific sample rules delegate movement/event ownership and retain package state as designed.
- `packages/vehicle-light-watcher/main.rhai`: diagnostic log is deliberately retained until package storage limit; not a replacement for authoritative vehicle state. `showcase/steel-ball/server/steel.rhai` removes owned showcase balls only; `showcase/ragdoll/server/rules.rhai` empty hooks by design.
- `packages/voice_chat/voice.rhai`, `samples/sample-radio/radio.rhai`: speaker/target loading, team and game rules define intentional voice eligibility; no removal. Actual map-change mute retention fixed in simulation lane.
- `packages/samples/sample-rp-bank/bank.rhai`, `sample-rp-inventory/inventory.rhai`, `sample-survival-points/points.rhai`: server state owns balances/purchases and rejects unaffordable transactions; selected item identity and stale row guard rely on validated host panel event, cross-addon rollback contract. Non-trivial branch semantics deliberately maintained.
- `packages/stresslab/stresslab-creeper/creeper.rhai`, `stresslab-economy/economy.rhai`, `stresslab-world/strata.rhai`: demo rules match bounded spawn selection, deterministic material ordering, server aim/mining/economy responsibility. Real host admission/rollback remains authority, avoid bespoke validation per demo. These source reads are not end-to-end execution evidence.
### Phase 2: measured performance, not speculative tuning

- Matched authored-pack image rotation benchmark (optimized cargo playtest profile, 60 images / 494 definitions, seven alternating old/new rounds): ActorEffects median 2.4831 ms -> 0.1129 ms; item presentation rotation and eyeRotation 5.4900 ms -> 0.0914 ms. All corrected image-map serialized bytes and per-field degree bits match. Cloning identical inputs is excluded from timed sections. One borrowed index per pass replaces one complete name map per image/field. These are startup-stage costs, not FPS gains.
- Actual normal App offscreen host, DX12 RTX 4070 SUPER, 2560x1440, Golden Gate Bridge native save + sixteen bot spawn bricks: 44,481/44,481 bricks placed, 16/16 bots joined; 90 frames each of spawn, overview, inside. Test passed. Dev build and concurrent CPU compile mean not a release frame-rate baseline. p95 whole frames 37.04 / 44.40 / 39.76 ms; GPU p95 8.75 / 16.08 / 14.07 ms. World pass GPU mean 6.04 / 14.02 / 12.23 ms, avatars CPU mean 5.78 / 5.85 / 5.22 ms (mesh subset 2.33 / 2.67 / 2.42), network mean 0.91 / 0.97 / 0.85. These measurements steer attention toward avatar and shader costs rather than unmeasured network micro-optimizations. Three screenshots and JSON recorded locally. Stock generated content warned about known/unadapted Add-Ons, one Tank item checksum mismatch and partial/stalled bot wander paths; this is integrated load/render evidence, not bot gameplay quality or compatibility certification. No user state or actual content modified; no native interactive playtest opened.
### Reconnected desktop: optimized workload

Quiet Windows optimized Cargo playtest profile, RTX 4070 SUPER (Dx12), 2560x1440, same native Golden Gate Bridge save plus 16 spawners, 44,481/44,481 bricks placed, 16/16 bots joined. 180 frames each spawn/overview/inside, no window opened, user voluntarily stopped Qwen and GPU allocations returned to normal. Whole offscreen frame p95 4.00/4.74/7.20 ms; GPU p95 1.31/2.05/4.68 ms. Avatar meshes mean 0.21/0.29/0.34 ms; network mean 0.07–0.08 ms; GPU world pass mean 0.62/1.35/2.83 ms. This is optimized actual integrated evidence; the prior debug-profile dev performance was not representative. Report/screenshot files in local Temp, not a live player input replay (camera/bot fixture only). Baseline executable preserved locally for direct matched repeat. No model process stopped by the audit itself.

Additional source review: `net/src/client.rs` join/fetch/arrival/open, partial-world/replica/map transition and command entry sections (P); `net/src/backlog.rs`, `lag.rs`, `tick_clock.rs`, `traffic.rs`, `wire.rs`, `packages.rs` complete shipping bodies read; `package/src/sync.rs` listing validation and cache install/missing/prune (P). Intentional retry, clock catching-up, reliable/pose distinction, cache verification and full-world fallback preserved. Found two data-dependent resource escapes: count-only reconnect backlog retained unbounded-by-size old event-heavy brick versions (now charged shared stored_bound, evict before clone under an existing decoded-frame budget), and object-download budget did not count cumulative repair retry or duplicate materialized destinations (now bound both actual download total and package copies; validate conflicting hash sizes). Test-focused fixtures pending compile. Compact spectator vehicle view intentionally omits tire solver state; regular full pose and checkpoint wheel columns now validated consistently before publishing.

### Continuing shared-boundary review and fresh second opinion

- Dedicated shutdown previously removed its most recent periodic snapshot before the entry point attempted the final named save. Retain that slot until the final save actually commits; on restart a complete or previous viable snapshot is still available. Final-save naming collisions retry without overwriting. Host save read now distinguishes missing from permission/oversize/corruption errors rather than silently treating all as a clean start, and package state uses the same writer/reader size limit. Dedicated config is bounded and create-new avoids concurrent overwrite.
- Independent reviewer traced intake -> compressed admission -> dictionary expansion -> authority. A small guest upload used to expand before admin rejection; now it receives the usual denied reply before expansion (does not disconnect). All packed dictionaries validate identifiers and charge the existing shared world byte budget per reference before cloning; loaded/unloaded halves reserve their combined count and byte bound before either expands. This protects file loading and server uploads, not just the reported network symptom.
- Re-review corrected the installation budget to count validated *new* installs, not already installed cached offers. Warm cache remains playable.
- Read complete shipping body of `net/src/content_identity.rs` (through item presentation binding), including actual native manifest/identity hash and body/asset provider paths: shared byte reader replaces duplicate local implementation; remaining total applies before reading each catalog or geometry asset; assets and archetype paths cannot redirect outside their package. Deliberate authored image/provider selection, imported aliases, missing animation diagnostics and compatibility fallback maintained. `net/src/voice.rs` read complete shipping body, verified fixed-size payload, route revision, close lifecycle and expiry; no changes on this pass absent reproduced concern.
- Current additional changes are not yet a certified combined candidate; local tests to follow.

### Overnight cross-boundary re-review

- `net/src/client.rs` actual reliable reader, forwarder, receive/map transition and loading lobby path: count-only reliable queue could keep many decoded giant graphs. Reserve announced/raw decompression before allocation, retain bounded raw pool, parallel decompress then ordered serial restoration; queued decoded messages carry the existing frame-byte budget charged by max(raw bytes, expanded brick storage). A single over-budget world message occupies the whole queue instead of arbitrary rejection. This is not a 128 MiB hard process RSS cap: decoder windows, one graph awaiting space and one oversized message may coexist. Initial near chunks are still count-bounded pending matched load test. Independent re-review found no cyclic semaphore dependency; final integration still required. Lobby roster and typing are coalesced watch snapshots, transient history drops oldest so stalled loading does not permanently retain stale roster.
- `net/src/protocol.rs` WorldAssembly/WorldRest and `net/src/replica.rs`: independent review found cumulative world storage not enforced despite each chunk/update individually checked. Shared incremental transaction admission, count/ID/palette validation before any mutation; separate actual integration tests in progress.
- `package/src/packages.rs` complete shipping read, `package/src/library.rs` companion graph/scan/plan/staging/move/uninstall/read_info/write_lists sections: cycle A->B->A could reorder forever; reject only impossible companion graph edges and preserve ordinary ordering. Package list bytes bounded before direct parse/read; animation metadata reads use shared confined bounded reader. All 92 package and 22 world units passed before next larger candidate. Further confirmed linked staging/uninstall/rename boundary now preflights owned paths and paired rules identity before mutation; fixture uses actual Windows junction and outside sentinel. Same-ID swap backup is currently deleted before relist; changed-ID replacement removes old conversion before new move; stronger transactional replacement semantics remain an open concrete task, not claimed fixed.
- Fresh re-review of source and prior commits is ongoing. Whole network GUI/manual playtest remains a final user gate.

### Native add-on stage and ZIP ownership (manual full bodies; verified exact tests)
- `crates/package/src/classic.rs`: full shipping body read. Folder stamp rejects reparse/link or incomplete scans, explicit file/directory budgets; malformed/unreadable stamps currently skip plan rather than reporting a distinct user-visible diagnostic (remaining UX gap). Native ZIP preflight checks case-folded member/prefix identities and file/directory collision, then exclusively creates fresh staging roots and streams actual bounded bytes. Existing imported ID is retained as replacement only if exact recorded directory is still library-owned and not shipped. Archive output writes streamed content/hash into exclusively reserved partial, validates readback and renames; no in-place overwrite. Existing archive metadata/ZIP central directory cost before member limit still dependent on ZIP library; not claimed hard RSS bound.
- `crates/package/src/addon.rs`: complete body read. Layout component manifest reads bounded and confined; unique folder identity and relationship checks remain deliberate. Co-located copy shares existing actual streamed-byte admission, refuses alias/reparse and existing stage; two components share count/bytes.
- `crates/files/src/lib.rs`: bounded stream copy preserves existing read contract, stops before writing over-limit bytes. Actual exact local checks: 6 files units, 94 package units (including same bytes pack twice, unsafe/aliased extraction, changed native ZIP replacement), 7 folder safety integration, all passed.

### Distribution ownership and resource pass (read-only while source frozen)
- `crates/package/src/environment.rs` complete production body read; `crates/package/src/sync.rs` complete production body read. Hash identity, listing, streamed selection, sealed installed cache and cache prune independently walked the same physical tree, with only Unix-style symlink checks or none. Windows junctions could therefore traverse outside packages despite shared path rules; streamed scans accumulated all paths then hashed before size checks. Hash-cache seen paths persisted across complete environment selections, so stale entries were never pruned; per-package listings must not evict the full environment's warm hashes. Retain explicit stream-only directory exclusion from identity/listing and OS litter exclusion; cache seal observes all installed files, not only network identity. Kept length/time hash is deliberate common-case approximation; actual download verification reads bytes. Existing trust model does not promise resistance to a malicious local actor forging metadata.
- Prepared next-window scratch only (not shipping): shared regular-file/reparse-aware directory selection with explicit scopes and bounded count, deterministic sort, pre-read and actual byte allowance for listing/streamed files, bounded atomic hash-cache persistence and complete-vs-partial observation lifecycle. Cache writer and materialization staging become exclusive, bounded actual copies, seal reads bounded and linked roots rejected. Three direct fixtures (real junction/outside sentinel, whole-environment prune vs partial listing, oversized exact-prefix cached object refusal). No tests yet for scratch; exact package and loopback sync runs needed.

- Default authoring/installation: full `crates/package/src/defaults.rs` production body read. Committed source-list source/enable/order rules deliberate. Former recursive tree comparison allocated both complete file byte arrays; same existing link discipline missed Windows reparse. Most severe: failed publish calls rollback rename then unconditionally removes old backup even if rollback fails. Scratch reuses complete-file walker and streamed parity compare; exclusive transaction dir, old preserved and named on rollback failure, shared list snapshot/restore path (reported failure recovery, not power-loss atomic). Also traced `package_dir` canonical authority: intentional content root junction still resolved but nested linked components must use existing path admission. Actual default fixture and full stock package loading not yet run against scratch.
- Content grammar/readability: complete `id.rs`, `capability.rs`, `diag.rs`, `json_edit.rs`, `health.rs` bodies reviewed. Keep typed content names, intended reserved namespaces, explicit capability rename and exact JSON writeback equivalence. Scratch version parser avoids arbitrary split vectors, native content ID uses already documented reference limit, health report uses bounded actual reads and existing atomic writer, borrows JSON arrays and groups only displayed examples. Diagnostics retain source-compatible warnings and old report summary; verify all fixtures before acceptance.

Distribution/default installer scratch above is now implemented and **99 package units +7 folder safety integration cases passed**. Two failed initial fixture executions were the Windows mklink argument slash (pack/link interpreted as an invalid switch), not production behavior; use native PathBuf components, actual junction fixture now passes all three selection scopes and outside sentinel unchanged. Actual stock path and local network package-sync combined scene still pending.

### Replication source reread (next scratch, not shipped)
- `crates/net/src/protocol.rs` complete production body read: versioned wire schemas, identity context, movement redundancy, quantized pose, authoritative world projection/transfer, incremental storage, deltas and validation call ownership. Keep documented compact pose/heartbeat, chunk order and privacy separation. Corrected world storage and actual loopback/package sync verified. EntityDelta pose-only predicate omits scale; host's current kind scale is normally fixed but wire projection should never silently drop a valid changed public field. Scratch test exact scale-only delta + actual final apply. Merge local movement batch arithmetic need not overflow at max sequence (preserve ordinary redundancy).
- Actual stock converted Golden Gate Bridge artifact (read-only): 44,465 bricks, **44,465 with private source records, 44,467 records**. `public_size` currently claims allocation-free but clones these records only to clear, then `public_brick` repeats per encoded chunk. Scratch `Brick::public_stored_bound` computes exact separate bound and explicit public clone omits private records at allocation boundary; nearest-first WorldTransfer avoids duplicate initial full order vector, same sort/chunk semantics. Actual matched authored projection cost probe prepared, not accepted until exact parity/measured. Store-side private records and public editor event data remain preserved as designed.
- Entity and weapon delta apply already validate on cloned Replica trial before final commit; no duplicate validation layer needed. PackageStateView receiving caps mismatch actual producer declarations (MAX_PACKAGES and MAX_STATE_KEYS); gameplay reviewer preparing actual 257-key fixture, preserve declared keys and legitimate previous state.
