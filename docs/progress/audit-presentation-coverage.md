# Presentation source audit ledger

Scope: shipping source of client, UI, rendering, audio, effects-render, emitters, fx-runtime, foliage, weather and shaders. The user-facing objective is a coherent, responsive and scalable game, not an arbitrary reduction of features.

Coverage notation: **I** means the actual file was enumerated and source-read by a mechanical inventory (line count, documentation/declarations and explicit failure-site scan), **T** means a named execution path was manually traced in the source, **F** means all relevant shipping lines in that file were manually reviewed. Mechanical scanning is not a semantic review of every line; this ledger distinguishes reviewed ranges and outstanding gaps. Test/fixture code in source files is included in line totals, but flags may represent test assertions. No claim that unreviewed code is correct.

## Verified findings and decisions (manual trace)
- **Audio runtime and client audio** (runtime.rs 88–450; command.rs 1–161; client/audio.rs 590–2570 selected ownership paths; fixture/test continuations): verified session teardown lost when ordinary command queue full; reserve exactly one additional ordered stop barrier slot and preserve ordinary queue capacity, coalesce duplicate saturated StopAll. Cache of music-enabled state publishes only after command accepted. Existing terminal event cleanup now also owns projectile handles, with no ID entry on failed enqueue; world-owned image/engine/positional/projectile stops keep ownership until queued successfully. Failed position/room/window/time-scale updates no longer mark unsent state applied where applicable. Engine RPM map follows live vehicle IDs and clears across sessions; last break tick and unjudged audio cleared on disconnect. One-shot rule and attached-loop virtualization policy preserved; terminal events invalidate, virtualization does not. Bounded real/virtual/queue limits are deliberate, not removed. Persistent rejected starts can still retry on sync; measure high-pressure retry behavior before inventing a delay. Tests: actual offline full queue and teardown ordering, failed loop starts/stops, unchanged desired loop re-admission (pending integration run).
- **Weather** (weather/simulation.rs 1–645, content.rs 1–307, weather.wgsl, client/weather.rs 1–350 and tests, client/app/scenery.rs water-update path, weather/gpu.rs prepare/write): cached ray cutoffs depended on solid-building query revision but environment water changes never invalidated them. Compare still-water top/footprint/repetition, invalidate geometry changes only. Rejected sky assets previously committed sky name before admission, suppressing retry; build map/density/wind in candidate world before publishing pack/name/GPU revision. Reuse one CPU staging vector across camera views rather than allocate one every frame. Preserve bounded query/step/catch-up behavior, water physics vs visual waves, camera-follow placement and texture-array budget. Tests added for invalid sky retry and geometry vs color.
- **Foliage** (client/foliage.rs 1–374, foliage/placement.rs entire shipping portion incl deterministic generator and culling, foliage/gpu.rs constructor/view/cull/write, foliage.wgsl, content.rs Definition declaration): own-map manifest previously read and parsed twice; load once and use the validated pack for planting and textures. Clear prior map's own images on disconnect. Prepared fields and GPU renderer shared identical immutable plant/cell data by deep copy; clone now shares Arc storage. Secondary view index buffers previously reserved total world plant count even for unused/mostly empty views; start small like weather/effects and grow only on actual visible count. Reuse CPU index scratch across views. Preserve authored retries, allowed-surface/slope rules, distance/fade/cull policy, fixed/sync animation parity and phase rebase. Added ownership tests; GPU equivalence remains to verify in local suite.
- **Effects-render** (lib.rs and projector_runtime.rs reviewed entire shipping source, render/decals.rs 500–550): same-ID live projector replacement waiting for new picture previously lost renderer-key ownership without removing old decal. Retire old decal only if replacement cannot publish Add immediately. Preserve explicit fixed-receiver Move contract tested by original projector suite (matrix/forward only; do not silently change to costly full receiver reconstruction). Generic adapter is currently test/library-used rather than game host call; test added for it.
- **UI/GPU/panels/icons** (ui/gpu.rs 1–680 relevant blend/shader/texture/scale paths; client/panel_textures.rs entire shipping source, client/item_ui.rs shipping portion and deferred-icon test; client/app/net_events.rs panel view and notice, app/render.rs resource upload, app/session.rs disconnect, package runtime texture validation read for interface contract): panel images/keys were retained across sessions despite session-specific cap and catalog; clear CPU ownership and retire GPU keys before reuse, use existing admitted PNG metadata and avoid decoding beyond cap. Delayed external registration clears stale missing diagnostic. HUD deferred item icon completion now dirties only completed key rather than re-upload all icons. Preserve immutable static pack and UI gamma/scale/scissor/additive behavior. Tests added for key retirement and individual icon dirty state.
- **Input/settings** (ui/input.rs key mapping, binds.rs remap/repeat, ui/ui.rs release_all and focus-loss, prefs.rs typed values, app/frame.rs time-scale/settings): physical pressed-key ownership and overlap handling, modal priority, release-all on focus loss, platform compatibility distinctions and bounded repeat pref minimum are justified. Weapon settings map borrow from first PR unchanged. No speculative changes to remapping, UI recipes or control feel.
- **GPU/render review** (render/scene.rs sharing/pool paths, render/pool.rs range ownership, client/world_chunks.rs staged dirty geometry/covers, render/decals.rs apply path): preserve shared wgpu handles, immutable static buffers, geometry regeneration on appearance changes only, partial budget admission and cover-stale recovery. Distinguish high-water reusable storage from actual duplicate data. Weather and foliage shaders were compared against the host vertex layouts and cull/fade paths; no appearance modifications. General renderer and remaining shader branches are inventory-only unless marked T/F.

- **FX runtime and emitter boundaries** (fx-runtime/world.rs 1–210, 555–970, 1113–1236, 1374–1392, selected 1420–1558 and 1626–1632; pack.rs 1–140; gpu.rs per-view growth and staging; client/effects.rs 375–470; weapon_effects.rs 940–980; emitters/lib.rs, draw.rs 1–105, emitter.rs 1–120): current gameplay uses fx-runtime, not the alternate emitter simulation directly. Cargo dependencies and source references show emitters used in effects-render for blend/vertex/projector types and in the UE2 importer, with no direct client or render source references. Preserve compatibility research and typed material/blend semantics rather than delete apparently redundant code based on a filename. FX local-view ownership is immutable; composite admission preflights source/light/emission limits; particle expiry advances for full elapsed time while overdue cosmetic emission is bounded; collision contact history records eligibility before report caps, and support against acceleration prevents fragments hanging on walls. Brick effects retain finite authored sources to prevent unwanted replay; map emitters intentionally restart. Potential public API paint/recolor update precedence for already emitted particles merits focused fixture with an actual host transition before adjusting semantics; no concrete shipping transition demonstrated, so not changed.

## Frozen-candidate read-only continuation
- **Streamed music concurrency** (audio/live.rs 91–241, 307–409, 420–715, 722–978; engine.rs 817–853; client/audio.rs replay call): EOF nonloop waits after separate predicate checks, allowing a stop/rewind notification to be lost in the gap before `wait_wake`. Ring producer also checks stop/rewind before a wait, while explicit wake does not synchronize with ring mutex. Stop and last-owner Drop can strand/join indefinitely; rewind can time out. Independently, acknowledged rewind generation is incremented for mixer-only and synchronous requests alike, but `rewind_requests` only counts synchronous requests, so comparing ring seq against target can falsely acknowledge an old reset, or time out on coalesced resets. Automatic EOF loop also clears rewind flag between loops. Implemented (after the first candidate compile) a single locked BytePipe monotonic requested generation, exact ring ack after decoder successfully opens and old samples cleared; predicate-aware EOF wait, wake synchronized with producer mutex without holding pipe mutex, retry new request interrupting factory open; loop restart sets decoder absent and lets the common admission handle pending external generation. Mixer must never block for decode/join. Regression plan: pre-issued abort/rewind before wait (deterministic), finished track replay, simultaneous/coalesced mixer and sync requests, full ring stop/rewind, race during decoder opening, real OGG path and disconnect. An adjacent single-consumer concern: `client/audio.rs::play_music` 1453–1514 keeps an old fade-out voice when replaying the same streamed track, yet both voices drain one shared PumpRing (`engine.rs::live_frame` 1270–1310). Rewind generation crosses both voices, while their reads consume disjoint data. Establish one physical consumer per pump or equivalent shared sample history; different streams may crossfade, same-stream restart needs explicit ownership. The same live-frame path allocates a 4096-sample temporary each starvation check and takes a generation mutex per output frame; verify real OGG starvation workload and buffered/drained sample equivalence before optimizing. Stream race/ack correction implemented in live.rs and engine.rs after first compile; same-track crossfade remains deliberately unchanged. Added three focused unit tests, pending integrated local validation.
- **UI node ownership** (ui/view.rs 430–583, selector.rs 100–224, minigame_addons.rs 340–420, UI session reset/stack 620–705, 1998–2090, client/app/session.rs 135–315): existing `View::clear_children` deliberately detaches while retaining every node and its state. `insert` always appends; search queries rebuild five controls per matching tile plus headings each edit, settings screens similarly rebuild. Screen close drops the View; within one dialog, memory grows by historical search results, including strings/items. Stable raw `NodeId`s and pressed/popup rebuild aliases, drag and external caller-held IDs forbid blindly reusing slots. Minimum safe improvement release payload on detached nodes after capturing names/interaction aliases; best bounded design is subtree replacement with explicit generation-safe handles or narrowly scoped recycled search tile pool. Test many repeated broad/narrow searches, verify bounded retained node count/payload, focus/press/drag/popup selection and unchanged layout. Existing UI gate for stale session IDs and reset preserving preferences is intentional. No shipping edits made after freeze.
- **Scenery/render lifecycle** (app/scenery.rs 85–282 and app/render.rs 2246–2360; render/scene.rs 4890–5020, 5176–5269): outer scenery state publishes `drawn=wanted` before weather/rain/scene application; failed asset admission logs warning but same selection is suppressed, even after corrected inner transactional weather state. Deliberate asynchronous admission and previous renderer reuse for material/scene pipelines reduce loading hitches; no broad changes. If revisiting scenery, separate rejected resource/input revision from applied state and retry only on changed asset admissions to avoid per-frame retries/log flood. Render pipeline compile omission/fallback is deliberately transitional; installed scene reuse versus graphics option recompile (except AA sample count) preserves performance.
- **Matched workload**: `client/src/bin/perf_probe.rs` 1–114 and 435–504 drives real saved-map content with 16 bots/8 humans/4 vehicles, deterministic movement, reports p50/p95/p99 GPU/server/client/replication metrics. It does not exercise full foliage/weather/audio/UI host lifecycle. Isolate pure foliage placement Arc + GPU buffer/scratch improvements and compare same real Bedroom foliage fixture/camera, draw/cull counts, upload bytes and rendered readback; weather staging compare same seed/time/views and rendered bytes; item upload compare dirty key/completed-icon output. Never attribute unrelated aggregate benchmark changes to these isolated optimizations.

- **Measured avatar candidate and reload ownership** (app/frame.rs 1291–1700, app/render.rs 1053–1200, app/avatars.rs 1–145, avatar.rs 1138–1190, 1280–1364, 2087–2163, 3080–3432, 6208–6285, avatar_mesh.rs full shipping, items.rs 270–306, vehicles.rs 193–243): avatars own independent layouts per owner and actual rendering uses model-space geometry, so rigid parts with unchanged exact node/transform can reuse their already computed positions/normals; skin path and final corner/batch writes unchanged. Candidate implementation uses bitwise matrix keys, commits transform only after successful write. Added synthetic exact-parity test and authored 16-owner/180-pose, five alternating write timing benchmark with precomputed inputs, weighted cached vertices and reference recomputation. Candidate remains conditional on measured benefit; optimized App baseline avatar-mesh scope already small. Separate correctness fixes: catalog replacement `app/addons.rs` explicitly invalidates HUD data even if package version identical (`hud_regions.rs` fingerprint otherwise id/version); retire previous GPU external keys and clear per-layout blend/clock/report state. Avatar asset replacement clears prior model/texture/mount ownership, since renderer `TextureCache` keys label/size/sRGB/cutoff, not content signature (`scene.rs` 1530–1558, 4380–4400). Same-name/dimensions can otherwise preserve previous pixels. Regression asserts cache retirement on catalog replacement and body cache removal on actual package reload. Pending validation.

- **Input, draw/view and resource ownership continuation** (ui/view.rs 1754–1770, 2407–2480, 2560–2730, 2920–3035; ui/ui.rs 1086–1168, 2732–2968, 2971–3060, 3185–3240; render/reflection.rs 939–1190, 1302–1408; shadow.rs 1413–1450, 1548–1568, 1627–1695; environment_probe.rs 376–490; scene.rs 4155–4193, 4970–5004; water_scene.rs 409–528; timing.rs 84–188; client/app/render.rs 978–1090, 2428–2470 and app/gpu.rs resource declarations): UI releases gameplay command only after the last equivalent physical button/key lifts, includes distinct overlapping jet inputs, preserves desired crouch toggles while held, and resets focus/modal drags deliberately. Hit traversal respects visibility, clipping and reverse child order; popup presses consume the hit underneath. Possible pointer/popup ownership asymmetry when main content loses focus vs dialogs is not proven on a shipping content popup path, so no change. Reflection targets release on changed settings/size, otherwise high-water view resources are bounded and reused. Shadow fit flags clear per frame, probes recapture all faces after large movement and otherwise budget periodic face redraw. Repeated water evicts outgoing copies across all groups before new admission; exact hash mask keys and per-immutable-scene texture ownership make its cache valid, with checked aggregate peak costs. GPU timer is bounded asynchronous four-slot readback; multiple ready slots overwrite `latest` in slot order, not necessarily newest submission, so report measured readings as sampled/diagnostic distributions rather than a complete frame sequence. No additional source edits during compile.
- **Terrain and sky visibility** (terrain_scene.rs 136–230, 283–350; sky_visibility.rs 653–749, 802–870; scene.rs 1719–1850): terrain enumerates horizontal tile copies from all relevant eyes and deduplicates the union; nonrepeat/holed tile policy preserves map collision/visual semantics. Dynamic instance buffers grow to actual union and `GpuInstances` suppresses unchanged upload; repeated CPU selection/scans are a candidate only if real profiling identifies them. Sky visibility fits lattice origins and a sorted geometry key, completes pending rebuild even during building edits to avoid starvation, abandons only when eye jumps out of reach, publishes partial first fill but thereafter completed replacement, and keeps bounded scheduled directions. This is intentional visual approximation, not a stale-rule loophole.

## Additional R/P loop: audio physical device and capture ownership
- R/P audio device.rs 1–end (source before hot-swap correction): dedicated output worker opens CPAL, retains engine and queue across device reopen, retries every two seconds without output, closes old stream before new, callback uses preallocated mix buffer and try-lock, and joins only on host drop. **Verified defect**: engine mono/stereo count taken from first device, but reopening preserves it and maps only same-index channels; stereo→mono silently loses right channel and mono→stereo plays left ear only. Approved fix routes stereo to mono with average, duplicates mono to two front channels, leaves higher surround channels silent, preserving exact existing matching-layout output. Added seven pure exact-copy routing regression cases. Actual OS hardware swap remains untested; no device settings touched.
- R audio/spatial.rs 1–212: preserve native Y-up coordinates, authored Torque linear/inverse falloff, bounded gain table/interpolated outputs, equal-power pan and validated listener pose; no changes to material/physical presentation. Extreme non-normalized malformed vectors can overflow intermediates, not demonstrated game path; do not add arbitrary clamps to ordinary authored distances.
- R/P audio/voice_device.rs 1–195, 335–390, 431–521; audio/voice.rs 140–203, 354–458, 474–570, 613–741, selected tests 825–980; client/voice.rs 339–438, 577–711, 834–861: separate capture/output stream ownership means no gameplay mixer lock; fixed five-frame outgoing ring/100 ms age, capture scope tied to actual timestamp and partial-sample reset, source epoch carried in each encoded frame, current transmit and route revision checked before sending/hearing, local mute immediately purges existing buffered mixer state, session change drops transport/chat and activity. PTT focus gate and voice-activity background mode are deliberate settings, mute and cooldown distinct from activity meter. Voice stream recreation takes channel count from each device so the gameplay output re-open mismatch is not inherited here. Speaker capacity, spatial attenuation/limiter and individual fading tail are justified; no changes to capture/voice policies.

## Remaining limits
This is a breadth-first source inventory and prioritized semantic audit, not a certification that all 254k lines have been manually interpreted. Remaining areas include deeper render shader/lighting/pass paths, UI screen workflows, audio mixer voice/streaming details, fx-runtime and compatibility emitter internals outside the ranges above, and remaining client feature paths. Most library compatibility emitter implementations have no direct current client call path. Measurements and actual matched visual/player regression verification belong to integrated local validation; this worker did not run builds. Inventory line counts represent discovery baseline, before this pass's edits.

## Source inventory (mechanical)

### audio: 18 files, 8,028 physical lines

| Path (relative to crate) | Lines | Source purpose/declarations | Explicit failure sites | Coverage |
|---|---:|---|---:|---|
| src/acoustics.rs | 124 | Per-voice cosmetic acoustics, independent of placement, loop phase and fades. | 0 | I |
| src/bank.rs | 643 | Loading a native audio pack into playable, shareable assets. | 0 | I |
| src/command.rs | 159 | Game-facing typed values exchanged with the mixer. | 0 | T |
| src/decode.rs | 491 | Clip decoding (WAV PCM and Ogg Vorbis) through Symphonia. Decoding happens on the loading thread for preloaded clips. Streaming clips keep their original c | 0 | I |
| src/device.rs | 256 | Real output through cpal (feature `cpal-output`). A dedicated thread owns the cpal stream so the runtime handle stays `Send` on every platform. The mixer e | 0 | F |
| src/engine.rs | 1380 | The mixer. Runs wherever the output adapter calls `render` (device callback thread, or inline for null/offline output). It performs no file I/O, no lookups | 0 | T |
| src/error.rs | 80 | Declarations: AudioError, fmt | 0 | I |
| src/lib.rs | 40 | Blockland ReImagined native audio runtime. * [`schema`] – versioned native audio pack (`content/base/audio-pack-NNN/manifest.json`). * [`SoundBank`] – load | 0 | I |
| src/live.rs | 1015 | Continuous playback of music the host streams while it plays. A `stream_only` track never sits in a client's cache: the join listing skips it, and when a r | 15 | T |
| src/reverb.rs | 249 | Room reverb for sound effects: a small bank of feedback delays and allpasses (a Schroeder reverb) that the engine feeds with the effects mix and adds back, | 0 | I |
| src/runtime.rs | 552 | Game-facing runtime handle and output adapters. Threading: [`AudioRuntime`] lives on the game/client thread and is `Send`. Commands travel to the mixer thr | 1 | T |
| src/schema.rs | 418 | Versioned native audio pack schema (`manifest.json`). The pack is produced offline by `bri-audio-import`; the runtime only reads this schema and the origin | 0 | I |
| src/spatial.rs | 404 | Coordinate conventions, distance attenuation, gain curve and panning. Coordinates are native world coordinates: right-handed, **Y up**, in original Torque  | 0 | T |
| src/voice/effects.rs | 258 | Bounded mono voice processing. Packages select parameters off the audio path; this owns only native signal processing, never radio/channel policy. | 0 | I |
| src/voice/jitter.rs | 146 | Bounded 20 ms packet playout. Reorder before decoding: Opus state follows playout order, including FEC from the following packet and bounded PLC. | 0 | I |
| src/voice.rs | 1227 | Proximity voice chat: everything between the microphone, the wire and the speakers that needs no hardware. * [`Codec`]: Opus wideband mono, 20 ms frames at | 5 | T |
| src/voice_device.rs | 542 | The microphone and speaker streams of the voice chat (feature `cpal-output`). Like the game's own output ([`crate::device`]) the cpal streams live on a ded | 0 | T |
| src/wav.rs | 44 | Minimal WAV writer for offline evidence renders (never plays audio). | 1 | I |

### client: 155 files, 135,918 physical lines

| Path (relative to crate) | Lines | Source purpose/declarations | Explicit failure sites | Coverage |
|---|---:|---|---:|---|
| src/actor_effects.rs | 1826 | Cosmetic player and vehicle effects: emote, pain and burn images on the head (their original image state emitters), jet exhaust, vehicle burning, water spl | 1 | I |
| src/add_on_choices.rs | 485 | Per-user Add-On choices across release folders. Only stable package IDs and explicit intent are stored; each installation supplies its own entries. | 11 | I |
| src/add_on_edits.rs | 196 | Edits to Add-On files while a hosted game runs. A game keeps the copy of each Add-On it started with, so a modder who edits a file and switches back to the | 6 | I |
| src/add_on_health.rs | 379 | The game's side of Add-On health (`bri_package::health`): what an enabled Add-On names that this computer could not find or use, gathered while the content | 0 | I |
| src/add_ons.rs | 1764 | The Add-Ons screen's host side: reads the package library under the content root, turns it into display rows, and applies the player's changes. Players onl | 129 | I |
| src/addon_physics.rs | 3134 | Add-On bodies (`physics.local`): rigid bodies and joints an Add-On's client code asks for, simulated on this player's PC only. Each running Add-On gets its | 114 | I |
| src/admin_ui.rs | 1079 | Typed administration boundary. Connection identity and permissions remain host-owned. | 15 | I |
| src/app/actions.rs | 1385 | Dispatching UI actions after each input event. | 0 | I |
| src/app/addons.rs | 1700 | Add-On packages: enabling, applying and their HUD. | 10 | T |
| src/app/avatars.rs | 146 | Avatar animation inputs. | 0 | T |
| src/app/building.rs | 186 | Building tools and their dialogs. | 4 | I |
| src/app/frame.rs | 2812 | The per-frame update, in its fixed order (see docs/architecture/client-app-split.md). | 18 | T |
| src/app/fx.rs | 736 | Weapon, actor and world effects fed by the session's cues. | 1 | I |
| src/app/gpu.rs | 97 | Everything uploaded to the graphics card, and the renderers that draw it. | 0 | T |
| src/app/hud.rs | 352 | Combat presentation: hugs, hidden bodies, hit feedback. | 0 | I |
| src/app/lighting.rs | 1216 | Isolated modern source lighting and compatibility light-volume preparation. | 10 | I |
| src/app/load.rs | 483 | Building the App: content, audio and every system's start state. | 0 | I |
| src/app/lobby.rs | 13 | Finding games: LAN hosts and queries, the update check and the firewall fix. | 0 | I |
| src/app/mod.rs | 2488 | UI → native application → asynchronous authoritative server integration. | 2 | I |
| src/app/mounts.rs | 470 | Seats and riders: driven-vehicle prediction and mount poses. | 1 | T |
| src/app/net_events.rs | 1879 | Draining the network worker's events each frame. | 2 | T |
| src/app/perf.rs | 166 | Lag and frame performance sampling. | 0 | I |
| src/app/probes.rs | 403 | Read-only views of the game for tests, tools and the console. | 0 | I |
| src/app/render.rs | 3185 | Rendering the scene each frame. | 16 | T |
| src/app/saves.rs | 336 | Saves, save pictures, old saves and colour sets. | 0 | I |
| src/app/scene.rs | 79 | The world as the CPU sees it: map scene, brick chunks, the world log and the query mirror. | 0 | I |
| src/app/scenery.rs | 376 | The Environment window's Sky, Ground and Water over the map's own: what the pickers offer (Steam's environment pack and the map bundle's skies, read once o | 0 | T |
| src/app/session.rs | 1889 | Hosting, joining, commands and their replies. | 0 | T |
| src/app/tests.rs | 3114 | Declarations: accepted_loading_chat_routes_ui_typing_and_survives_transport_close, dispatch_rereads_settings_only_when_prefs_move, body_threads_hold_until_ | 45 | I |
| src/app/tune.rs | 260 | `/tune`: the host's Tune window over a body ([`crate::tune`]). | 0 | I |
| src/app/view.rs | 779 | The camera: whose eyes, which mode, where it looks. | 0 | I |
| src/audio.rs | 4951 | Client audio adapter. Tests construct Null; only the explicit executable --run path selects Device. Sound failures remain diagnostic, never gameplay failur | 45 | T |
| src/avatar.rs | 8117 | Native avatar resources, outfit binding and live player pose rendering. | 45 | T |
| src/avatar_mesh.rs | 346 | Rebuilding a posed avatar's vertices each frame without rebuilding its mesh. `SceneData::append_shape` resolves visibility, materials, colours and triangle | 3 | F |
| src/beams.rs | 260 | Package beams (`beam` in rules: tracers, lasers, bolts): a thin unlit box stretched between two points, in the beam's colour, fading out over its life. One | 2 | I |
| src/bin/brick_load_bench.rs | 814 | Headless brick-load benchmark: how fast a save reaches a server and its players. No window, no input. For each workload it measures 1. the host's Load Bric | 2 | I |
| src/bin/debris_probe.rs | 697 | Headless knocked-out-brick debris probe. Loads a real map and saved build, then replays the client's per-frame debris work (query mirror sync, hidden-brick | 0 | I |
| src/bin/entity_probe/main.rs | 1203 | Headless entity stress probe: what emitters, vehicles, weapons, projectiles, explosions and debris cost the host and a client. Every scene is built on a re | 0 | I |
| src/bin/entity_probe/profiler.rs | 252 | A small sampling profiler for one thread of this process, so the probe can say where the time goes without an external tool or administrator rights. A seco | 0 | I |
| src/bin/lamp_probe.rs | 168 | Offscreen check of vehicle lamp binding, light emission and lens glow, as the client runs it: loads the base pack plus every Add-On's `vehicles.json` exact | 1 | I |
| src/bin/lens_debug.rs | 376 | Offscreen discrimination of where a vehicle's lamp lens ramp fails, run exactly as the client runs it (base pack plus every Add-On's vehicles.json): Phase  | 2 | I |
| src/bin/lens_pixel.rs | 280 | Offscreen check of what a vehicle's lamp lens materials actually render as, through the same instancing path the game uses: loads the base pack plus every  | 1 | I |
| src/bin/lighting_probe.rs | 1772 | Offscreen comparison of the lighting modes (`$pref::Video::Lighting`): loads a map and a saved build (or a synthetic one of any size), bakes the map's ligh | 5 | I |
| src/bin/map_load_probe.rs | 162 | Explicit offscreen selection-to-first-live-frame timing. No window/input; BRI_LOAD_CONTENT, BRI_LOAD_MAP and BRI_LOAD_OUT name external inputs/output. | 0 | I |
| src/bin/perf_probe.rs | 923 | Headless engine performance probe. Loads a real map and saved build, adds simulated players, Blockhead bots in a running minigame and parked vehicles, then | 1 | T |
| src/bin/pkg_resolve.rs | 69 | Resolves the packages a game would load from a content root, with a user state dir's saved Add-On choices (`add-on-choices.json`) on top - exactly as the c | 0 | I |
| src/bin/saves_host_probe.rs | 128 | Headless check of a whole saves folder, as the game hosts each save: the game's own background converter turns every `.bls` into a native save, Load Bricks | 0 | I |
| src/bin/scene_snapshot.rs | 322 | Offscreen snapshot of a native map from its spawn, rendered with the game's scene renderer into a PNG. No window, input or original-file access. Usage: sce | 0 | I |
| src/bin/soccer_probe.rs | 534 | Headless look at bots playing a saved ball game, as a host who loads the save and applies one of their Add-On favourites with Save & Reset: the save is loa | 0 | I |
| src/body_flash.rs | 212 | Rules' `body_flash`: a see-through colour drawn over a body, just outside it, fading out (a shield taking a hit, a power-up's glow). The body's own posed m | 2 | I |
| src/body_shell.rs | 293 | Rules' `body_shell`: one of the weapons pack's shells (`effects.shells`) over a body, just outside it, at a strength that fades away (a shield taking a hit | 3 | I |
| src/brick_cover.rs | 446 | Brick faces hidden by their neighbours, as v20 culls them from the BLB COVERAGE records: a face is left out of its chunk when the neighbours touching it, w | 1 | I |
| src/brick_debris/sections/interaction_tests.rs | 374 | Declarations: pressure_section, actor, centers, run | 5 | I |
| src/brick_debris/sections/motion.rs | 349 | Translation-only fallback uses the same prepared collision window as resident bodies. Each bounded motion step finishes against one current-frame rubble sn | 0 | I |
| src/brick_debris/sections/partition.rs | 117 | Bounded connected region growth, using original brick bounds. No type names. | 1 | I |
| src/brick_debris/sections/proxy.rs | 62 | Merge actual member boxes only across completely shared rectangular faces. The union preserves holes; a sparse assembly never becomes a solid cube. | 0 | I |
| src/brick_debris/sections/release.rs | 283 | Mass and radial release impulse over actual member boxes, accumulated during bounded admission. Empty space in a section's bounds contributes nothing. | 0 | I |
| src/brick_debris/sections/scheduling_tests.rs | 107 | Declarations: collision_budget_reaches_the_tail_of_a_large_bodyless_collapse, confirmed_flight_advances_even_when_the_next_probe_must_wait | 2 | I |
| src/brick_debris/sections/shots.rs | 165 | Hit queries outlive allocation of dynamic bodies. Budgeted source-box queries preserve gaps even when an assembly has no usable compound physics proxy. | 0 | I |
| src/brick_debris/sections.rs | 2333 | Visible members, shared falling motion, and bounded local chunk physics. A chunk is a transform plus a cheap collision proxy, never replacement art. | 31 | I |
| src/brick_debris.rs | 3261 | Brick debris: how v20's client draws a dying brick. A blasted brick (`fakeKillBrick`, weapon blasts: v20's "brick explosion") becomes a short-lived Rapier  | 123 | I |
| src/brick_fade.rs | 968 | v20 eases a brick into a new paint colour instead of snapping to it. `blocklandv20.exe` keeps two colours per brick. `fxDTSBrick::unpackUpdate` (0x541540)  | 32 | I |
| src/brick_shards.rs | 580 | A plastic brick cracked by a hard blow: the shards its debris becomes. Plastic lets go at its joints; only a blow that lands on the brick itself cracks it, | 2 | I |
| src/building.rs | 3901 | Local equipment and ghost intentions; only replicated state is planted state. Stock scripts select a brick before Fire deploys/moves its ghost. Numpad shif | 258 | I |
| src/client_code/claims.rs | 532 | Exclusive presentation claims. Conflicts leave the affected stock controls or camera active; package load order never chooses an owner. | 5 | I |
| src/client_code.rs | 1511 | Add-On client code in a game session: the sandboxed WebAssembly and shaders enabled Add-Ons carry (`docs/architecture/client-sandbox.md`). Code runs only w | 28 | I |
| src/clip_sounds.rs | 73 | Sounds an archetype ties to one of its clips (`sounds.clips`): when a body starts the clip, the sound plays where the body is once the clip has run `second | 0 | I |
| src/colorsets.rs | 492 | Local host colorset files. The resulting palette belongs to the new world; joining clients receive that world palette through ordinary replication. | 31 | I |
| src/console.rs | 223 | Console commands the client app runs (`UiAction::Console`): diagnostics that need the renderer, network or content state rather than the UI. | 2 | I |
| src/content.rs | 2280 | Native-only content index and lazy session loading. No Torque reader or original installation is needed by this module. | 53 | I |
| src/contrails.rs | 414 | Projectile contrails (`bri_weapons::ProjectileDef::contrail`): a ribbon of textured, camera-facing quads through the points a projectile has passed, thinni | 4 | I |
| src/controls.rs | 3987 | Client intentions and view angles; authoritative simulation owns positions. | 41 | I |
| src/copies.rs | 312 | Where a host keeps the copies duplicators save by name: `Duplications` in its saves folder, one file per copy. Loading also reads v20 duplication files a p | 19 | I |
| src/cosmetic.rs | 86 | Faults in cosmetic presentation: gun casings, brick and explosion debris, particles, weather, held-item and avatar posing. A bad frame there loses one effe | 0 | I |
| src/crew_link_tests.rs | 530 | Three players in the Playground buggy (its driver, its passenger and its gunner) over a bad Internet connection: 150 ms each way with jitter on top, and on | 7 | I |
| src/culling.rs | 108 | What the camera can see, for skipping work on entities it cannot: an avatar's mesh, a vehicle's instances. Conservative: a sphere or box that may touch the | 0 | I |
| src/decals.rs | 606 | Marks projectiles leave on bricks (`ProjectileDef::decal`): a soft disc flat on the face that was hit, darkest in the middle, fading over its last second.  | 8 | I |
| src/effects.rs | 1256 | Cosmetic attachments derive exclusively from the server's replicated world. No gameplay or particle state is accepted from a remote client. | 7 | T |
| src/explosion_debris.rs | 606 | Explosion debris: the `DebrisData` pieces an explosion throws, such as a wrecked Jeep's tires and body, the tank's turret and hull, the pirate cannon's bar | 1 | I |
| src/explosion_shapes.rs | 508 | `explosionShape` models (the rocket's expanding sphere) drawn at their explosions for the shape's ambient sequence: node scale keys and object visibility b | 1 | I |
| src/fallbacks.rs | 96 | The counted fallbacks of a load (`bri_console::fallback`) as a machine-readable report, `fallbacks.json`, next to the Add-On health report in the game's `l | 7 | I |
| src/firewall.rs | 344 | Windows Firewall for hosts. The first time a program listens on the network, Windows asks whether to allow it; "Cancel", or allowing only private networks  | 1 | I |
| src/foley.rs | 564 | Small recorded responses to real local events. No simulation or wire state. Shared by brick debris (what cracked off a wall) and Add-On bodies (a ragdoll's | 4 | I |
| src/foliage.rs | 383 | Authored static foliage is placed during background map loading, never per frame. | 4 | T |
| src/footsteps.rs | 730 | Footfalls and landings for bodies that bring their own (`sounds.footsteps`, `sounds.land` on an archetype). Each client plays them for every body it draws, | 13 | I |
| src/frame_trace.rs | 440 | Where each frame's time went on the main thread, so a slow frame in a player's session log names the work that took it instead of only its length. The fram | 2 | I |
| src/gamepad.rs | 183 | Gamepad play (not in v20, which was keyboard and mouse only). A pad drives the same bound commands the keyboard does, so every rule that applies to a key p | 2 | I |
| src/ghosts.rs | 884 | Smooth presentation of replicated moving bodies between host updates. The host replicates projectiles (thrown and kicked balls included), dropped items and | 5 | I |
| src/gpu_build.rs | 96 | GPU objects whose pipelines take seconds to compile, built on a worker thread so the window shows the menu and keeps responding meanwhile. Shader compilati | 2 | I |
| src/graphics.rs | 263 | Player graphics options. Each reads v20's own option pref where v20 had one, so the authored Graphics options drive the modern renderer. Brick shadows are  | 3 | I |
| src/hidden_outlines.rs | 242 | The box outlines v20 draws round non-rendering bricks while a building tool is out (`showBricks`, `fxDTSBrick::renderObject`), in their paint colour, and r | 2 | I |
| src/hud_regions.rs | 771 | HUD regions Add-Ons claim (`bri_content::hud`): which claim wins each region for this viewer this frame, its elements resolved from the game's values and t | 8 | T |
| src/item_icon_render.rs | 1562 | Item icons drawn from the item's own model, on each player's machine. An Add-On item may ask for its icon to be rendered rather than shipped: `<icon>.rende | 16 | I |
| src/item_skins.rs | 802 | Item skins (`looks.json`, [`ItemSkin`]): an Add-On's shader drawn over every copy of one of its items, so the item looks the same in a hand, dropped, on a  | 5 | I |
| src/item_ui.rs | 524 | Immutable native item names/icons for the HUD. No gameplay authority. | 6 | T |
| src/items.rs | 4127 | Native item presentation only. Gameplay identity/state stays in the host. The offline assembler owns legacy fields; this module reads typed native data. | 67 | T |
| src/lib.rs | 104 | Native application boundary. No Torque readers or desktop automation. | 0 | I |
| src/local_physics.rs | 865 | What every client-only physics world shares: the solid world round its moving bodies, and the players, vehicles and shots this client draws pushing them on | 4 | I |
| src/main.rs | 375 | Declarations: default_state_directory, default_content_directory, main, game | 0 | I |
| src/map_movers.rs | 338 | The map's keyed movers (doors) drawn where the host's states put them: each model is its own small scene about its origin, placed by an instance transform  | 0 | I |
| src/map_scatter.rs | 243 | The map's scatter layers ([`bri_content::scatter`]) drawn as instanced models: one uploaded model per layer and, each time the viewer has moved, the placem | 0 | I |
| src/match_hud.rs | 205 | What a match HUD reads besides plain values: the latest kills for kill feeds and the other players as a motion tracker sees them, built each frame from the | 1 | I |
| src/materials.rs | 554 | Native brick overlays/print resources. Image alpha is pigment coverage. | 32 | I |
| src/menu_backgrounds.rs | 405 | Main-menu photographs: stock art and the player's own screenshots. File discovery and decoding run off the frame thread; only the current and next photogra | 13 | I |
| src/minigame_ui.rs | 846 | Replicated minigame state → the original Mini-Games dialogs, and dialog actions → authoritative minigame requests. | 7 | I |
| src/mirrors.rs | 642 | Mirror bricks: where the world's reflective bricks put their mirrors. A brick definition's `reflection` (an Add-On's) names its mirrored sides; this keeps  | 9 | I |
| src/mods.rs | 211 | Add-On packages this client downloaded from a server. Joining a server whose shared packages this client lacks downloads them into the package cache (`bri_ | 5 | I |
| src/motion/crossing_tests.rs | 721 | Walking and falling through linked bricks' openings: the picture the view camera sees, traced frame by frame through the openings as the renderer draws the | 27 | I |
| src/motion/health.rs | 83 | Bounded local evidence for movement delay that disappears with a new body. No control changes or per-frame formatting/I/O; one line per ten seconds and at  | 0 | I |
| src/motion.rs | 3378 | Player motion presentation. The local player is predicted: every 120 Hz tick samples the controls, runs the same motor as the server against a mirrored col | 99 | I |
| src/network.rs | 740 | Bounded asynchronous transport bridge. The main thread never waits on QUIC. | 2 | I |
| src/old_saves.rs | 786 | v20 `.bls` saves players bring over. Any `.bls` dropped in the saves folder, loose or in v20's own `saves/<Map>/` layout, converts once in the background a | 20 | I |
| src/packages.rs | 951 | Client presentation of the server's mod packages: HUD panels filled from replicated package state, their keys, and entity box models. All of it is data fro | 17 | I |
| src/panel_textures.rs | 126 | The pictures an Add-On's panels draw (`show_panel` backgrounds, images and buttons): each is an asset of the Add-On that showed the panel, decoded when a p | 0 | T |
| src/perf.rs | 323 | Measurements behind the net graph (Ctrl+N) and the performance overlay (F3): connection samples, the frame's GPU time, process memory and the capture file. | 4 | I |
| src/platform.rs | 3051 | Native window and GPU ownership. Nothing creates a window until `run` is explicitly called by the executable. Mapping tests never start an event loop. | 14 | I |
| src/playback.rs | 217 | Recorded input. A recording is what the platform layer delivered, frame by frame: the real elapsed time of each tick and every input event that arrived bef | 8 | I |
| src/portal_view.rs | 692 | The view camera and the openings of linked bricks ([`bri_content::passage`]): a camera drawn from one side of an opening sees exactly what the far side sho | 6 | I |
| src/quality.rs | 540 | Running well on the player's PC without asking: the first run picks a graphics quality from the GPU, and every session logs its frame times so a player on  | 4 | I |
| src/ragdoll.rs | 831 | Bodies that go limp when they die (`Look::ragdoll`), drawn on this screen only: one rigid body per bone of the dead body's skeleton, jointed as its archety | 21 | I |
| src/recovery.rs | 274 | The crash-recovery snapshot of the game this player hosts (`bri_net::recovery`): one file in the client's state folder, never in the saves Load Bricks list | 4 | I |
| src/rule_regions.rs | 273 | Creator outlines derived from replicated brick state, never gameplay truth. | 14 | I |
| src/save_host.rs | 188 | Host a saved build headlessly, as the game does: Load Bricks reads it, a fresh host session on its map loads it to the end, and the joined player's client  | 0 | I |
| src/save_picture.rs | 297 | A save's picture for Load Bricks' preview. v20 wrote a HUD-less screenshot beside each save (`saves/<Map>/<name>.jpg` next to `<name>.bls`, `saveBricks`),  | 0 | T |
| src/saves.rs | 913 | Local user saves. Original converted saves are read-only templates; a user save of the same name shadows the template without modifying native content. | 4 | I |
| src/servers.rs | 237 | Servers a player joined or starred, shown in the Join Server list next to LAN games (`servers.json` in the client state folder). | 12 | I |
| src/settings.rs | 401 | Versioned client preferences, atomically replaced after a successful write. | 30 | I |
| src/shot_origins.rs | 234 | Where a shot is drawn from. The host flies a fired projectile from the shooter's eye along their aim, so it lands where the crosshair is. v20 started it at | 0 | I |
| src/skid_marks.rs | 307 | Dark tyre marks: what sliding tyres streak onto the ground beneath them ([`bri_vehicles::Definition::skid`]'s `streaks`). A sliding wheel stamps a disc und | 5 | I |
| src/sound_carry.rs | 701 | How the map's sounds reach the listener: a wall in the way, rooms between (`bri_content::regions::SoundCarry`), and the room the listener rings in. | 37 | I |
| src/splash.rs | 201 | Add-Ons' splashes over the main menu (`splash.json`, Slayer's Happy Holidays): on a day between `from` and `to`, once a year, the first enabled Add-On's sp | 1 | I |
| src/sun_flare.rs | 251 | What the sun's lens flare needs from the client each frame: whether the sun is in view and whether the map's drawn geometry stands in front of it. The map' | 1 | I |
| src/system_libraries.rs | 205 | The Linux desktop libraries the window and GPU load at run time. The window system loads some of them with a panic when one is absent, and a missing Vulkan | 0 | I |
| src/testing/content_root.rs | 466 | A whole made-up content root, as `App::load` and `ClientContent::load` read it: `bri_net::testing`'s server packages, and on top of them the client's own ( | 1 | I |
| src/testing.rs | 706 | Made-up content for tests that have no generated v20 content: packs written in code with invented values and read back through the same loaders (and checks | 0 | I |
| src/tool_ui.rs | 2361 | UI adapters for implemented native tools. Unsupported event/source records remain read-only; these adapters never invent gameplay or execute scripts. | 96 | I |
| src/trust_list.rs | 132 | The player's saved trust list (v20 `config/client/prefs-trustList.txt`): who they trust and how much, uploaded to every server they join. | 6 | I |
| src/tune.rs | 300 | The host's Tune window (`/tune`): a body's numbers, from the replicated archetype table, and saving them into the body's Add-On file. The host applies each | 17 | I |
| src/tutorial_targets.rs | 258 | The Tutorial's target practice targets (`launchTarget`): v20's target models from the tutorial pack, drawn where the server's launches put them. A target's | 1 | I |
| src/updates.rs | 186 | Which build this is, and whether a newer release exists. The game never downloads or installs anything. A release build asks the repository's public GitHub | 0 | I |
| src/vehicle_camera.rs | 960 | v20's third-person camera for a vehicle's riders. In third person a mounted player asks its mount for the camera (`Player::getCameraTransform` 0x5ab7d0 han | 30 | I |
| src/vehicles/body/tests.rs | 514 | Declarations: frame, clip, composed_body_parts_and_grips_follow_the_same_pose_and_shared_models_keep_their_parts, damage_parts_split_their_objects_into_par | 21 | I |
| src/vehicles/body.rs | 471 | One composed pose for authored body channels, geometry and grip nodes. | 0 | I |
| src/vehicles.rs | 4271 | Vehicle presentation: native vehicle models drawn as GPU instances at interpolated authoritative transforms, with wheels, steering, suspension and turrets, | 51 | T |
| src/views.rs | 172 | Every view of the world drawn this frame besides the player's own: the mirrors' and portals' planes and the environment probe's faces. They all see the sam | 0 | I |
| src/voice.rs | 1345 | Proximity voice chat in the client: opens the microphone and speakers while a game session lasts, sends the player's voice to the host and plays the voices | 3 | T |
| src/voice_icons.rs | 132 | The voice indicator's two pictures (`bri_ui::api::VoiceIndicator`): a white microphone and a red no-entry sign, both with transparent backgrounds. They shi | 1 | I |
| src/weapon_debris.rs | 1533 | Bounded, deterministic native weapon-shell presentation. The host provides the original animated image's shell-eject transform and a collision sweep. This  | 19 | I |
| src/weapon_effects.rs | 1725 | Cosmetic weapon projection. Native definitions and authoritative views only. Call reset on session replacement (with the checkpoint cue cursor), then sync, | 1 | T |
| src/weather.rs | 477 | Map-authored precipitation using the same native solid/water geometry as gameplay. | 12 | T |
| src/wheel_contacts.rs | 297 | What a vehicle's sliding tyres throw up, by the surface each stands on ([`bri_vehicles::schema::WheelContacts`]). Each client works it out for every vehicl | 2 | I |
| src/winit_log.rs | 189 | winit says why its event loop gave up (a Wayland protocol error, a lost X connection) only through `tracing`, then returns a bare exit code; the lower Wayl | 4 | I |
| src/world_chunks.rs | 1050 | Chunked replicated-brick geometry. A brick change rebuilds only the chunks whose membership or appearance changed, instead of the whole world mesh. Every c | 22 | T |
| src/world_items.rs | 2027 | Shared native item geometry projected from authoritative item/weapon state. No source script fields, physics authority, window or gameplay input. | 2 | I |
| src/world_scene.rs | 864 | Derive render geometry from a replicated public world, never physics handles or UI guesses. Native brick overlays and prints retain authored UVs and paint. | 16 | I |

### effects-render: 2 files, 651 physical lines

| Path (relative to crate) | Lines | Source purpose/declarations | Explicit failure sites | Coverage |
|---|---:|---|---:|---|
| src/lib.rs | 297 | The thin adapter from the UE2 emitter crate's output to the renderer's general dynamic-sprite batches. The renderer knows nothing of UE2; this crate carrie | 0 | F |
| src/projector_runtime.rs | 354 | Projectors at run time: a game's attach, detach and move of a projector become edits of the renderer's decal layer ([`bri_render::decals::DecalEdit`]). A p | 0 | F |

### emitters: 22 files, 6,336 physical lines

| Path (relative to crate) | Lines | Source purpose/declarations | Explicit failure sites | Coverage |
|---|---:|---|---:|---|
| src/beam.rs | 615 | `UBeamEmitter` (Engine.dll 0xf90f0..0xfb870, see `specs/beam-trail-emitters.md`): a polyline of low-frequency points, resampled into high-frequency points  | 0 | I |
| src/corona.rs | 455 | Light coronas (Engine.dll corona manager at VA 0x10933618: `Render` 0x1c8f70, `UpdateActor` 0x1c68e0, `IsOccluded` 0x1c5310; see `specs/coronas-lens-flare- | 0 | I |
| src/draw.rs | 128 | How a particle draw style sets up drawing, read from the original renderer's particle material handler (D3DDrv.dll 0x4020, jump table 0x4a9c). Factors are  | 0 | T |
| src/emitter.rs | 1291 | The base particle simulation: the pool, `SpawnParticles`, `SpawnParticle` and `UpdateParticles` of the original's `UParticleEmitter`, as read in `native-re | 0 | T |
| src/fog.rs | 276 | Distance fog and zone fog (Engine.dll `FLevelSceneNode::Render` 0x1ca970, `SetDistanceFog` in D3DDrv.dll 0x17cf0; see `specs/fog.md`, port rules 1 to 12).  | 0 | I |
| src/laser.rs | 184 | `ALaserProjector::TickSpecial` (AGP.dll 0x1b7f0; see `specs/coronas-lens-flare-laser.md`, Part 3): the laser's dot is a projector re-attached every tick at | 0 | I |
| src/lens_flare.rs | 203 | The sun's glow, lens flares and white-out (`AAGP_Sun::ApplyGlowEffects`, Engine.dll 0x5ce0; see `specs/coronas-lens-flare-laser.md`, Part 2). Everything is | 0 | I |
| src/lib.rs | 26 | Particle, spark, mesh, beam, trail and rope emitters, coronas, sun lens flare, laser and particle projectors and fog, running on their own authored propert | 0 | F |
| src/mesh.rs | 153 | `UMeshEmitter` (Engine.dll 0x174890..0x176000, see `specs/spark-mesh-rope-emitters.md`): one static mesh drawn per live particle under that particle's tran | 0 | I |
| src/particle.rs | 44 | One particle record, as the original keeps it (0xd0 bytes in the original; here the same fields in the same roles). | 0 | I |
| src/particle_projector.rs | 79 | Projectors on particles (`AEmitter::CheckForProjectors`, Engine.dll 0x195100, and the particle material's `ParticleProjectorInfo`, 0x4c bytes; see `specs/p | 0 | I |
| src/projector.rs | 245 | `AProjector::CalcMatrix` (Engine.dll 0x1be270) and the projector rules around it (see `specs/projectors.md`): the world-to-picture mapping, the six frustum | 0 | I |
| src/projector_geometry.rs | 266 | The receiving geometry of a projector, built as the original builds it (see `specs/projectors.md` sections 3.4 to 3.6): BSP polygon records, terrain sector | 0 | I |
| src/props.rs | 531 | The authored properties of a particle emitter. The runtime that owns the emitter fills this; this crate neither reads packages nor knows where the values c | 0 | I |
| src/random.rs | 121 | The random numbers the original draws from. * `rand()`: the Microsoft C runtime's 15-bit linear congruential generator. Every range draw turns it into `r = | 0 | I |
| src/ribbon.rs | 44 | The indexed output of the beam and trail emitters: a vertex list, 16-bit-style triangle indices and the same draw state the sprite emitters report. | 0 | I |
| src/rope.rs | 383 | `URopeBeamEmitter` (AGP.dll 0x1c010..0x1f0a0, see `specs/spark-mesh-rope-emitters.md`): a beam whose points are a Verlet chain with line-checked moves, seg | 0 | I |
| src/rotation.rs | 181 | The original's integer rotators and coordinate frames, as the emitter code uses them (Core.dll: `FCoords::operator*(FRotator)`, `TransformVectorBy`, `FVect | 0 | I |
| src/shader_plan.rs | 194 | What a `Shader` material asks of the renderer, as D3DDrv's shader handler (0x6510) and the texture-modifier collector (0xc1d0, 0xa9e0) build it; see `specs | 0 | I |
| src/spark.rs | 160 | `USparkEmitter` (Engine.dll 0x2287e0..0x229000, see `specs/spark-mesh-rope-emitters.md`): each particle is drawn as a polyline traced analytically back alo | 0 | I |
| src/sprite.rs | 325 | The sprite emitter's vertex fill (`USpriteEmitter::FillVertexBuffer`, Engine.dll 0x2296f0) and the render setup around it (`RenderParticles`, 0x22b010), as | 0 | I |
| src/trail.rs | 432 | `UTrailEmitter` (Engine.dll 0x25b6c0..0x25d1e0, see `specs/beam-trail-emitters.md`): a ring of points per particle, a ribbon drawn through them. | 0 | I |

### foliage: 6 files, 1,624 physical lines

| Path (relative to crate) | Lines | Source purpose/declarations | Explicit failure sites | Coverage |
|---|---:|---|---:|---|
| src/content.rs | 400 | Declarations: Texture, Evidence, Definition, validate | 0 | T |
| src/foliage.wgsl | 19 | Declarations: Camera, Plant, Output, phase | 0 | T |
| src/gpu.rs | 564 | Declarations: GpuPlant, Uniform, RenderStats, Run | 0 | T |
| src/lib.rs | 9 | Declarations: content, gpu, placement, testing | 0 | I |
| src/placement.rs | 435 | Declarations: SurfaceKind, SurfaceHit, PlacementRay, PlacementStats | 0 | T |
| src/testing.rs | 197 | A made-up foliage pack for tests that have no converted content: two definitions (a dense swaying grass and a sparse fixed-aspect shrub) and two cut-out te | 2 | I |

### fx-runtime: 7 files, 3,538 physical lines

| Path (relative to crate) | Lines | Source purpose/declarations | Explicit failure sites | Coverage |
|---|---:|---|---:|---|
| src/gpu.rs | 557 | Instanced billboard adapter for a host-owned wgpu device and render pass. | 0 | T |
| src/lib.rs | 7 | Native cosmetic effects. No Torque readers, window, clock or gameplay authority. | 0 | I |
| src/pack.rs | 284 | Declarations: TextureRecord, Binding, Composite, Manifest | 0 | T |
| src/particles.wgsl | 77 | Declarations: PointLight, Camera, Out | 0 | I |
| src/testing.rs | 255 | Made-up effects packs for tests that have no converted content. Every value here is invented; none is read from an original installation. | 1 | I |
| src/world.rs | 2334 | Declarations: EffectHandle, ContactHit, valid, ContactImpact | 14 | T |
| examples/scene_lights.wgsl | 24 | Declarations: FxLight, native_effect_lighting | 0 | I |

### render: 71 files, 35,619 physical lines

| Path (relative to crate) | Lines | Source purpose/declarations | Explicit failure sites | Coverage |
|---|---:|---|---:|---|
| src/ambient_occlusion.rs | 296 | Screen-space ambient occlusion: a full-screen pass over the finished world that darkens creases, wall feet and ledge undersides from the depth buffer alone | 2 | I |
| src/ambient_occlusion.wgsl | 107 | Declarations: Occlusion, TAPS, SAMPLE, VertexOut | 0 | I |
| src/bin/brick_preview.rs | 140 | Bounded geometry verification: native JSON only, no Torque reader or window. | 0 | I |
| src/bin/interior_preview.rs | 200 | Native-only, textured offscreen map inspection. No original game access. | 3 | I |
| src/bin/model_preview.rs | 216 | Offscreen native-model pose evidence, with no source-format dependency. | 1 | I |
| src/bin/prepare_lighting.rs | 125 | Offline native map light recovery. No GPU or original installation access. | 0 | I |
| src/bloom.rs | 363 | Bloom: the brightest parts of the world (glowing lamps, a muzzle flash, the sun off chrome) bleed a soft halo onto what is around them. The world draws int | 3 | I |
| src/brick_preview.wgsl | 14 | Declarations: Output | 0 | I |
| src/buffer_init.rs | 97 | Buffers created with their contents, like wgpu's `create_buffer_init`, except on a lost device. Once the GPU drops out (a driver reset, an integrated GPU r | 0 | I |
| src/color.rs | 67 | The one colour convention every pass that writes the frame shares. Textures are sampled as sRGB (decoded to linear), converted back to display encoding wit | 0 | I |
| src/color.wgsl | 10 | Declarations: display_color, linear_color | 0 | I |
| src/decals.rs | 638 | Decals ([`bri_content::decals`]): the triangles a decal's volume touches are found when it is added, and drawn again every frame with the picture projected | 0 | T |
| src/device_probe.rs | 256 | A small, bounded pixel test of upload, shaders, depth, drawing and readback. This is a device smoke check, not proof that a game's world renders correctly. | 0 | I |
| src/dynamic_sprites.rs | 716 | Dynamic textured triangle batches: the caller builds the vertices every frame (a camera-facing or axis-locked quad per particle, a strip for a beam) and st | 0 | I |
| src/dynamic_sprites.wgsl | 77 | Declarations: Globals, Batch, VertexOut, vs_main | 0 | I |
| src/environment_choices.rs | 881 | The skies the Environment window offers over a map's own (`bri_content::atmosphere::Settings::sky`): Steam's Sky Add-Ons from the environment pack (each wi | 36 | I |
| src/environment_planes.rs | 321 | The ground and water the Environment window lays over a flat map's plate (v21's `groundPlane` and `WaterPlane`): flat quads over the whole plate, textured  | 1 | I |
| src/environment_probe.rs | 565 | A reflection probe: the world drawn into a small cube around one point, as engines light shiny objects since the 2000s, so bare metal (`MaterialKind::Metal | 0 | T |
| src/environment_scene.rs | 427 | Camera-relative sky geometry. Orientation follows the classic sky face order; authored Sky object translation/rotation does not rotate the backdrop. | 1 | I |
| src/far_tiles.rs | 1167 | The virtualized far sun shadow: a world-anchored grid of cells, each resident cell holding one page - a tile of the shadow map's far layer packed by [`crat | 0 | I |
| src/fog.wgsl | 56 | Declarations: fog_height, fog_max, fog_density, fog_rising | 0 | I |
| src/kept_shadows.rs | 713 | Kept brick layers for the sun's cascades. Bricks hardly ever move, yet with bricks casting, every brick chunk in reach of a cascade was drawn into it again | 1 | I |
| src/lens_flare.rs | 251 | The sun's lens flare over the world: a map's flare pictures strung along the line from the sun's place on the screen through the screen's centre, each adde | 0 | I |
| src/lens_flare.wgsl | 28 | Declarations: Element, VertexOut, vs_main, fs_main | 0 | I |
| src/lib.rs | 216 | Declarations: ambient_occlusion, bloom, buffer_init, color | 0 | I |
| src/light_grid.rs | 358 | Point lights binned into a world-space grid, so a pixel adds up only the lights whose reach covers its cell instead of every light in the frame. The grid s | 8 | I |
| src/light_volume.rs | 792 | Baked light for vertex-lit objects (players, items, vehicles, bricks) inside lightmapped interiors. Interior lights such as the Bedroom lamp exist only in  | 2 | I |
| src/lighting_parameters.rs | 288 | Versioned source light descriptors prepared alongside a native map bundle. Recovery may inspect original illumination; runtime reads only this file and a f | 5 | I |
| src/lighting_report.rs | 133 | Which lighting each draw of a loaded scene takes, set against the original engine's path for that kind of surface (`native-research/specs/render-path-per-k | 0 | I |
| src/lines.rs | 212 | Opaque one-pixel world lines, unlit and unfogged: v20's outlines of non-rendering bricks (`fxDTSBrick::renderObject` draws GL line loops in the brick's pai | 1 | I |
| src/lines.wgsl | 16 | Declarations: VertexOut, vs_main, fs_main | 0 | I |
| src/map_lighting.rs | 2907 | One lighting model for maps and everything placed on them. A map's interior lightmaps hold three kinds of light at once: the lights the map's author placed | 12 | I |
| src/mipmap.rs | 191 | CPU mip chains for uploaded RGBA8 images. sRGB images are averaged in linear light; colour is weighted by alpha so transparent texels do not darken edges a | 0 | I |
| src/mirror.wgsl | 96 | Declarations: Frame, Slot, VertexOut, fog_amount | 0 | I |
| src/offscreen.rs | 52 | The wgpu instance that offscreen tools and tests open. On DirectX 12 wgpu looks for `dxcompiler.dll` beside the running program and otherwise compiles with | 0 | I |
| src/output.wgsl | 67 | Declarations: daltonize, display_ramp, output_color, display_dither | 0 | I |
| src/pool.rs | 271 | Shared geometry for static world chunks. Chunks live in a few large vertex and index buffers ("blocks") instead of a buffer pair each, so the world pass bi | 7 | T |
| src/projected_textures.rs | 581 | Projected textures: a picture projected onto whatever geometry the depth buffer already holds, inside a volume, the way a flashlight, a decal or a blob sha | 0 | I |
| src/projected_textures.wgsl | 99 | Declarations: Globals, Projection, vs_main, world_at | 0 | I |
| src/reflection.rs | 1923 | Planar mirrors: each frame the world is drawn again from the view a mirror reflects, into a texture its surface then shows, as engines have drawn flat mirr | 1 | T |
| src/scene.rs | 7579 | Persistent world-space rendering on the caller's device. The caller owns the swapchain/offscreen attachment, encoder and submission, so UI passes can follo | 9 | T |
| src/scene_loader.rs | 1987 | Loader for already converted native bundles. This module cannot read Torque assets and never searches the original installation for missing resources. | 8 | I |
| src/shadow.rs | 2619 | Cascaded sun shadow maps. v20 drew per-shape projected shadows from players, vehicles and items (quality from `setShadowResolution`), never from bricks, an | 2 | T |
| src/shadow.wgsl | 59 | Declarations: Caster, VertexOut, beyond_caster | 0 | I |
| src/shape_material.rs | 153 | The one place an imported shape material's blend, cutout and sidedness become a render material. Every loader of shapes (map static models, held items, ava | 3 | I |
| src/shape_scene.rs | 214 | Posed native models share the map renderer without depending on legacy readers. | 1 | I |
| src/sky_links.wgsl | 75 | Declarations: Axis, DIMS, VertexOut, record | 0 | I |
| src/sky_visibility.rs | 905 | How much of the sky each place around the eye can see: a world-space voxel field built from the geometry, independent of the sun, Shadow Quality and the vi | 2 | T |
| src/sky_visibility.wgsl | 85 | Declarations: Gather, Resolve, DIMS, voxel | 0 | I |
| src/sun_shadows.wgsl | 693 | Declarations: CascadeCoord, cascade_coord, inside_map, ShadowCoord | 0 | I |
| src/surface_projections.rs | 700 | Projected surfaces: a picture projected onto given triangles by redrawing them. The caller supplies the receiving geometry (the same triangles the scene dr | 0 | I |
| src/surface_projections.wgsl | 103 | Declarations: Globals, Batch, VertexOut, vs_main | 0 | I |
| src/terrain_scene.rs | 607 | Camera-following native terrain. Each terrain block is cut into square tiles. Every distinct tile mesh is built once from the shared `TerrainField` and upl | 9 | T |
| src/testing.rs | 36 | A made-up native map bundle for tests that have no converted maps: `bri_content::testing::map_bundle`'s lit rooms, their lamps baked into the lightmaps wit | 0 | I |
| src/textured.rs | 289 | Declarations: TextureVertex, TextureImage, Draw | 0 | I |
| src/textured.wgsl | 17 | Declarations: VertexOut | 0 | I |
| src/timing.rs | 179 | GPU time per stretch of a frame's command encoder, from timestamps written by empty compute passes (which need only `TIMESTAMP_QUERY`, not timestamps insid | 0 | T |
| src/upscale.rs | 200 | Render Scale: the world drawn at fewer pixels than the window, then stretched over it with bilinear filtering before the interface draws at the window's ow | 1 | I |
| src/vignette.rs | 149 | A full-screen vignette over the world (v21's Environment "Vignette"): the colour weighs in toward the screen's edges, blended over the frame or multiplied  | 0 | I |
| src/vignette.wgsl | 33 | Declarations: Vignette, VertexOut, vs_main, vignette_weight | 0 | I |
| src/water_scene.rs | 669 | Native water meshes and depth masks; wave/texture motion stays on the GPU. | 9 | T |
| src/world/classic.wgsl | 37 | Declarations: terrain_light, decomposed_lightmap, shaded_bake, painted_light | 0 | I |
| src/world/common.wgsl | 1491 | Declarations: Camera, PointLight, PointLights, light_cell | 0 | I |
| src/world/dynamic.wgsl | 101 | Declarations: glint_falloff, baked_texel, water_light_on, terrain_surface_light | 0 | I |
| src/world/lightmapped.wgsl | 159 | Declarations: glint_falloff, baked_texel, water_light_on, terrain_surface_light | 0 | I |
| src/world/no_sky.wgsl | 3 | Declarations: sky_ambient, covered_sky_along | 0 | I |
| src/world/shaded.wgsl | 19 | Declarations: map_glint, direct_highlights | 0 | I |
| src/world/sky.wgsl | 171 | Declarations: HEMISPHERE_DOWN, SkyVisibility, SKY_DIMS, SKY_CLEARANCE | 0 | I |
| src/world/unified.wgsl | 73 | Declarations: terrain_light, decomposed_lightmap, shaded_bake, painted_light | 0 | I |
| src/world_shapes.rs | 252 | Translucent boxes Add-Ons draw in the world (`show_shapes`), unlit and unfogged: each face in one colour seen from outside and another seen from inside, as | 0 | I |
| src/world_shapes.wgsl | 29 | Declarations: Camera, VertexOut, vs_main, fs_main | 0 | I |

### ui: 62 files, 61,114 physical lines

| Path (relative to crate) | Lines | Source purpose/declarations | Explicit failure sites | Coverage |
|---|---:|---|---:|---|
| src/api.rs | 2377 | The integration boundary between the UI and the game client. - The host feeds authoritative state in as [`UiUpdate`] view models. - The UI emits requests a | 0 | I |
| src/bin/controls_probe.rs | 206 | Offscreen renders of Options → Controls with a game's control profile: a window-less look at the game selector, status line, list and buttons. Does not cre | 0 | I |
| src/bin/ml_text_probe.rs | 157 | Offscreen captures of server-supplied ML text on the real UI pack: center and bottom prints, chat, a message box, a Tutorial prompt and hostile markup. Doe | 0 | I |
| src/bin/ui_gallery.rs | 159 | Offscreen renders of authored v20 layouts through the native UI stack (pack → View layout/skins/fonts → DrawList → wgpu). Writes PNGs to `artifacts/native- | 0 | I |
| src/bin/ui_runtime_probe.rs | 863 | Actual-pack headless screen flow and offscreen renderer evidence. Does not create a window or send any operating-system input. | 1 | I |
| src/binds.rs | 457 | Key bindings: stock defaults, lookup, remapping and brick key repeat. Commands keep their original script names (`moveforward`, `plantBrick`, `escapeMenu.t | 0 | T |
| src/draw.rs | 202 | Renderer-independent draw list. The UI produces quads in logical pixels. The GPU backend (or a test) consumes them. Order is painter's order. | 0 | I |
| src/fallback.rs | 314 | Glyphs the v20 font caches lack. The caches hold Windows-1252 (codes 32..255). Torque's `GFont` filled a missing glyph by rasterising it from the system's  | 1 | I |
| src/geom.rs | 57 | Integer UI geometry in logical pixels (the authored 640x480 space scaled by Torque's resize rules; physical pixels = logical × UI scale). | 0 | I |
| src/gpu.rs | 1124 | wgpu renderer for a [`DrawList`]. - Positions are logical pixels × `scale` (UI scaling). - [`Filter::Nearest`] art (bitmap glyphs, 1:1 pixel art) is sample | 9 | T |
| src/input.rs | 438 | Platform-neutral input events and Torque key naming. The host (winit or a test) translates its events into [`InputEvent`]s. Key names follow Torque's Actio | 9 | T |
| src/lib.rs | 41 | Blockland ReImagined native UI. Layers (bottom to top): - [`schema`] / [`pack`]: the converted UI pack (no Torque readers here). - [`geom`], [`draw`], [`te | 0 | I |
| src/ml.rs | 1315 | Torque `GuiMLTextCtrl` markup: one parser, layout and renderer for every place that shows server- or event-supplied rich text (center and bottom prints, ch | 7 | I |
| src/models/admin.rs | 866 | Administration DTOs and UI state. None of these values confer server authority. | 0 | I |
| src/models/chat.rs | 301 | Chat HUD history and paging (`NewChatSO`, c:14724–15190) and the chat input rules (`newMessageHud`, `NMH_Type::send`, c:14531–14705). | 2 | I |
| src/models/disconnect.rs | 166 | Plain words for why a connection failed or ended. Transport, join and host errors reach the client as technical text (the QUIC close frame, `Join rejected: | 0 | I |
| src/models/environment.rs | 1292 | The Admin Menu's Environment window (v21's `EnvironmentGui`, built natively): what the host set over the map's own sun, sky and fog, and the admin's draft  | 15 | I |
| src/models/events.rs | 718 | Wrench Events editing (`wrenchEventsDlg`, c:17787–18700). Menus list only the host-supported inputs/outputs of the catalog, sorted by name like v20's `%men | 2 | I |
| src/models/hud.rs | 1439 | HUD inventory state machine: the bricks / paint / tools scroll modes and the sliding boxes (v20 client script, c:3664–4990, c:6027–6905). Server state (bri | 2 | I |
| src/models/minigames.rs | 213 | Session-fed vanilla minigame list, rules and membership presentation. The host supplies authority capabilities and stable session selectors. | 0 | I |
| src/models/mod.rs | 11 | Pure interaction state machines (no content, no rendering). | 0 | I |
| src/models/perf.rs | 402 | The net graph (v20's `NetGraphGui`, Ctrl+N) and the performance overlay (not in v20, F3). This holds their history and modes only: the host samples and pus | 1 | I |
| src/models/selector.rs | 403 | Brick selector cart and favorites (`BSD_ClickInv`, `BSD_ClickIcon`, `BSD_*Favorites`, c:10181–10500). Bricks are referenced by catalog index; favorites are | 1 | I |
| src/models/wrench.rs | 471 | Wrench dialogs state (`clientCmdSetWrenchData`, `wrenchDlg::send`, c:15530–15900). Dialog values persist between openings and "Copy" locks keep a field's v | 3 | I |
| src/pack.rs | 348 | Loading a converted UI pack and decoding its images lazily. | 5 | I |
| src/prefs.rs | 162 | `$pref::` values with TorqueScript's case-insensitive names. Stock defaults come from the UI pack; user overrides live in `Settings::prefs`. | 0 | T |
| src/profiles.rs | 765 | Control profiles: bindings and mouse settings that follow the player type. Blockland's own bindings are the default profile and stay in `Core::binds`, save | 8 | I |
| src/schema.rs | 456 | Native UI pack schema (`ui-pack.json`), produced offline by `bri-ui-import`. The pack is the only way original v20 UI content reaches the runtime. No Torqu | 0 | I |
| src/screens/addons.rs | 1623 | Add-Ons: the installed packages, turned on and off in one list, and the join screen that fetches a server's packages. v20 had a flat checklist of `Add-Ons/ | 37 | I |
| src/screens/admin.rs | 1565 | Original administration layouts with native typed dispatch, never script eval. | 0 | I |
| src/screens/avatar.rs | 1655 | Player appearance and avatar palette editor, native bindings for v20's AvatarGui/ColorSetGui. Preview requests never commit player preferences. | 18 | I |
| src/screens/colorwarn.rs | 76 | v20's `LoadBricksColorGui`: a save whose colours differ from the world's asks how to load them (`LoadBricks_ColorCheck`). Nearest Match paints each brick t | 0 | I |
| src/screens/console.rs | 844 | `ConsoleDlg`, v20's `~` console, without TorqueScript. The authored window, GuiConsole log and entry line come from the UI pack; input runs through a [`bri | 0 | I |
| src/screens/environment.rs | 1113 | The Admin Menu's Environment window and its colour picker, laid out after v21's `EnvironmentGui` and `ColorPickerGui` and built natively (none of v21's GUI | 0 | I |
| src/screens/help.rs | 141 | v20's HelpDlg: the help pages (`base/help/*.hfl`), then the server's running Add-Ons' (`help.json`), listed on the left and the chosen one on the right; a  | 0 | I |
| src/screens/host_colorsets.rs | 594 | Local host palette selection; browsing does not change the saved choice. | 23 | I |
| src/screens/menus.rs | 1792 | Initial native menu/connection screens. Remaining gameplay dialogs are explicit development notices until their models are wired to controls. | 25 | I |
| src/screens/minigame_addons.rs | 906 | The running Add-Ons' server-wide settings (RTB's `$Pref::Server::*` preferences), opened from the Admin menu. Only the host changes them; they are part of  | 0 | T |
| src/screens/minigame_window.rs | 2728 | The Mini-Game window: v20's Create Mini-Game window (`CreateMiniGameGui`) with the running Add-Ons' settings and teams beside its rules, on five pages a ho | 2 | I |
| src/screens/minigames.rs | 475 | Stock v20 mini-game list and invitation dialog (the rules are the Mini-Game window's, [`super::minigame_window`]). Views use the original pack layouts; con | 0 | I |
| src/screens/mod.rs | 400 | Screens: authored v20 layouts driven by models. Each screen maps the original control `command` strings (kept for provenance, never executed) to typed beha | 0 | I |
| src/screens/modes.rs | 212 | Game Mode: Start Game's choice of what a hosted game runs. Custom is the base game on any map (and a package world with the Add-Ons that fit it); every oth | 0 | I |
| src/screens/music.rs | 132 | v20's Music Files (Start Game): which music loops a hosted game offers its music bricks. Each track is `$Music__<Name>` in the prefs, 1 on and -1 off, as ` | 0 | I |
| src/screens/name.rs | 216 | First-open name prompt, built on v20's `regNameGui` window. v20 never asked; players who missed the Avatar screen's Name box all joined as "Blockhead". Sho | 2 | I |
| src/screens/options.rs | 5821 | Native options and input capture. Script strings identify authored widgets; they are never evaluated. Settings that only configured Torque's renderer, audi | 115 | I |
| src/screens/panel.rs | 711 | An Add-On's panel (`show_panel`): a window its rules describe, laid out top to bottom from the game's own widgets in the Report window's style: plain text, | 1 | I |
| src/screens/perf.rs | 521 | Canvas overlays drawn above every screen, as `NetGraphGui` was added to v20's Canvas: the net graph and the performance overlay. Nothing is drawn (or measu | 0 | I |
| src/screens/play.rs | 1589 | Native runtime-built inventory HUD. Geometry/art follow createInvHud, createPaintHud and createToolHud in the recovered v20 client scripts. | 3 | I |
| src/screens/players.rs | 944 | Live player list; identity/trust are host-provided data, never authority. | 19 | I |
| src/screens/report.rs | 239 | The Report window: a score table the host shows (Slayer's End of Round Report, `Slayer_CtrDisplay`): an optional VICTORY or DEFEAT banner, a header of colu | 0 | I |
| src/screens/saveload.rs | 1167 | Native save/load dialogs. Files live on the client's PC; the host authorizes loading. | 18 | I |
| src/screens/selector.rs | 1535 | Native counterparts of BSD_* and PSD_* (v20 client scripts 9472–10500). Authored windows retain their original art; catalogs build the dynamic grids. | 27 | T |
| src/screens/splash.rs | 245 | An Add-On's splash over the main menu (`splash.json`): pictures fading in over a 640x480 screen scaled to the window, pictures falling from the top, a line | 0 | I |
| src/screens/trust.rs | 98 | `TrustInviteGui`: accept, reject or ignore a trust invitation. | 0 | I |
| src/screens/tune.rs | 565 | Tune Body: `/tune` opens it for the host, over the body they play (or the one named). Each number of the body, by part (Movement, Hands, Camera, Seats, Ani | 0 | I |
| src/screens/workshop.rs | 1018 | Branch-only example picker. Buttons invoke the existing rulelab commands. | 11 | I |
| src/screens/wrench.rs | 6361 | Authored wrench windows and host-capability-driven event rows. Commands are identified as data; no recovered script is executed. | 176 | I |
| src/testing/screens.rs | 1642 | Made-up layouts for the menu, host, admin, wrench and chat screens, so the screens can be driven end to end without a converted UI pack. Every layout carri | 1 | I |
| src/testing.rs | 556 | Made-up UI assets for tests that have no converted UI pack: a bitmap font drawn in code, a profile for every profile name the screens use, pixels for every | 0 | I |
| src/text.rs | 363 | Text with the original Torque font caches (bitmap fonts at fixed pixel sizes, Windows-1252 code page). ML markup is in [`crate::ml`]. Colour codes (`\c0`.. | 3 | I |
| src/ui.rs | 3921 | The UI runtime: a Torque-style canvas (one content screen plus a dialog stack), input routing, key binds, view-model updates and pending requests. See `api | 5 | T |
| src/view.rs | 3623 | Retained control tree built from an authored layout (`schema::Control`), laid out with Torque's resize rules, drawn with the original skins, and driven by  | 0 | T |

### weather: 6 files, 1,432 physical lines

| Path (relative to crate) | Lines | Source purpose/declarations | Explicit failure sites | Coverage |
|---|---:|---|---:|---|
| src/content.rs | 308 | Declarations: Definition, Placement, TextureRecord, SourceRecord | 0 | T |
| src/gpu.rs | 328 | Declarations: Instance, WeatherRenderStats, View, WeatherRenderer | 0 | T |
| src/lib.rs | 8 | Native rain and snow. Host-owned collision, environment, camera and GPU device. | 0 | I |
| src/simulation.rs | 633 | Declarations: CameraState, default, validate, WeatherEnvironment | 1 | T |
| src/testing.rs | 146 | Made-up weather packs for tests that have no converted weather pack. Every value here is invented; nothing is read from an original mission. | 2 | I |
| src/weather.wgsl | 9 | Declarations: Out | 0 | T |
