# Review: fx-audio-env

## 1. Intent

Five crates cover the slice's player-facing cosmetic and sound layer.
`bri-audio` is a native sound runtime: a versioned pack schema, hash-verified
bank loading, a lock-free command queue into a voice mixer with vanilla
(TGE) voice limits and gain tables, streamed/live music, a Schroeder reverb,
and proximity voice chat (Opus, jitter buffer, spatial playout). `bri-fx-runtime`
is the local cosmetic effects world: validated packs, bounded sources/particles,
contacts, portals, sleep/cull, and an instanced wgpu sprite renderer.
`bri-emitters` is a from-scratch port of the UE2 particle/emitter/projector/
corona/laser/fog simulation as pure vertex building. `bri-foliage` and
`bri_weather` are placed-field and rain/snow systems with GPU adapters.
`bri-gltf` is the compiled-model pipeline (read/write/encode). The from-scratch
design I would want is the same split — one authority (none of this is
authoritative; all of it is local cosmetics per the settled "cosmetics stay
local" decision), validated data at load, bounded steady-state work — and the
audio and fx-runtime crates largely are that. The findings below are holes
inside an otherwise coherent design, plus one large unreachable subsystem.

## 2. Findings

### [perf] [medium] [confirmed] `crates/fx-runtime/src/world.rs:666-695` — attachment liveness is a full particle scan per timed cue per frame

`attachment_alive` is `is_active` (a BTreeMap hit) plus a scan of every particle
(`self.particles.iter().any(|p| p.owner == handle && p.follow_source)`), and
`carry_attachment` scans every particle again per handle. The shipping caller
`crates/client/src/weapon_effects.rs:1247,1262` runs `timed.retain(|t|
self.world.attachment_alive(t.handle))` twice per advance — once per timed
attached cue — and `carry_attachment` per timed cue at :1251. With the default
65,536-particle cap and, say, 50 live attached tails (projectile/jet/trail
cues in a fight), that is ~3 × 50 × 65,536 ≈ 9.8M particle visits per frame,
~590M/s at 60 fps, spent finding a count that is almost always zero or one.
Smallest correct fix: keep an owner index in `EffectsWorld` (e.g.
`BTreeMap<EffectHandle, usize>` of follow-source particle counts, updated in
`emit`, the `retain` in `advance`, and `stop`), making `attachment_alive` O(1);
give `carry_attachment` the same index or one pass over particles grouped by
owner. Deletes the per-frame scans.

### [bug] [medium] [confirmed] `crates/gltf/src/read.rs:232` — accessor rows are allocated before their bounds are checked

`Document::read` allocates `vec![vec![0.0; width]; count]` with `count` up to
2^24 (the only check, :219) and `width` up to 16 (MAT4, :225) before any row
is validated against the buffer view; the per-row `bytes.get` (:240-242) fails
only on the first row past the buffer. A crafted glTF from a hostile server
(small buffer, `count: 16777216`) makes the client allocate ~1.2-1.5 GB and
churn 16.7M small Vecs before erroring — a load-thread OOM/abort, and models
are server-supplied data on join. `packed_rows` (:130-170) already shows the
correct shape: check the whole `count × width × size` range against the view
before handing out rows. Fix: add that `ensure!` before allocating (both
`floats` and `uints` route through `read`). Deletes the spike; the check is
three lines.

### [bug] [medium] [likely] `crates/audio/src/decode.rs:179`, `crates/audio/src/bank.rs:461-483` — decoding trusts the container and budgets afterwards

`decode_all` pre-allocates `Vec::with_capacity(frames.unwrap_or(0))` from the
container's declared frame count and then decodes without any cap; the bank's
`max_resident_bytes` check (bank.rs:478) runs only after the whole clip is in
memory. A crafted WAV/OGG with a huge declared frame count aborts the process
on the capacity overflow (`with_capacity` cannot fail softly); a merely large
one decodes gigabytes from a small file before the budget rejects it. Packs
are host-supplied data (no trust prompt for data per platform-principles), so
this is a join-time crash vector. Smallest correct fix: clamp the
`with_capacity` hint to a sane per-clip bound (e.g. the 8 MiB decoded-clip
budget already used for Add-On sounds, bank.rs:74) and stop decoding once the
resident budget would be exceeded mid-clip. Deletes nothing.

### [perf] [medium] [confirmed] `crates/weather/src/simulation.rs:594,625-630` — every drop re-resolves its texture by string every frame

`snapshot_from` runs per frame per view (`crates/client/src/views.rs:129`,
`crates/client/src/app/render.rs:1697`) and, for each of up to 16,384 drops,
does `self.pack.texture_index[&def.drop_texture]` — a BTreeMap lookup with a
string comparison — plus builds a fresh `Vec<WeatherInstance>` (up to ~24k
entries, ~2 MB) and sorts it with a comparator computing `distance_squared`
twice per comparison. The texture index is a constant of the placement's
definition; nothing in the frame changes it. Smallest correct fix: resolve the
texture index once per `System` at `set_map` (store it in `System`), retain the
instance `Vec` across frames, and precompute each instance's distance once
before the sort. Deletes up to 16k string lookups and the allocation churn per
frame per view.

### [dead] [medium] [confirmed] `crates/emitters/src/emitter.rs` and siblings — ~4,400 lines of UE2 particle simulation have no production consumer

No shipping code constructs `ParticleEmitterProps` or steps an `Emitter`: the
only constructions are the crate's own tests (`crates/emitters/tests/*`).
Production consumers use only the projection/draw side — `crates/effects-render`
(draw, projector, projector_geometry, particle_projector, sprite types) and
`crates/ue2-import/src/projector_props.rs` (projector, rotation). The
simulation modules (emitter 1291, beam 615, corona 455, trail 432, rope 383,
fog 276, shader_plan 194, laser 184, lens_flare 203, spark 160, mesh 153,
random 82, ribbon 44, particle 44, plus `sprite::fill`) are exercised only by
their own tests; the client's lens flare is `bri_render::lens_flare`, a
separate implementation. `docs/architecture/seams.md:216` records this as an
intentional seam ("A game mode steps an emitter with its own transform"), so I
am not calling for deletion without Max's say — but the seam currently has no
consumer, which is why findings 6 and 7 below are unreachable today, and why
none of this code is validated against any real gameplay path. The honest
options are: wire a game-mode consumer, or park the modules out of the shipping
dependency graph.

### [bug] [medium] [likely] `crates/emitters/src/emitter.rs:558-568` — expired-spawn retry recurses without bound when initial time exceeds lifetime

Step 26 retries an already-expired spawn by calling `spawn_particle` again with
`age = time % life`; the retry draws a fresh `t0 = rand.range(initial_time_range)`
(:459) and is expired again whenever `t0 + age > max_lifetime`. If
`initial_time_range.min > lifetime_range.max` (nothing in the crate validates
the two against each other), every level re-expires and the recursion never
terminates: stack overflow on the thread that steps the emitter. The same
shape is reachable from the respawn path (:756-758). Currently unreachable in
production only because of the dead-consumer finding above. Smallest correct
fix: make the retry iterative (loop with a bounded attempt count) and validate
`initial_time_range.max <= lifetime_range.max` where props are filled in.
Deletes the recursion.

### [bug] [medium] [likely] `crates/emitters/src/emitter.rs:1031`, `crates/emitters/src/beam.rs:303-304` — spawn counts from content are unbounded loops

`for _ in 0..e.spawn_amount` runs the full spawn (random draws, event pushes)
`spawn_amount` times with no clamp anywhere in the workspace (grep: the field
is only defined and defaulted in props.rs). A content value of `i32::MAX` hangs
the stepping thread for minutes — a frame stall/DoS from an Add-On's emitter
props. `beam.rs:303` has the same shape for `branch_spawn_amount_range` (a
range whose max is likewise unvalidated). Smallest correct fix: clamp both
counts to the target pool's `max_active_particles` (spawning more than the pool
can hold is waste by construction) or a small authored bound. Deletes the
hang path.

### [bug] [low] [confirmed] `crates/emitters/src/corona.rs:164-170` — the ring counter wraps and breaks dedupe after 64 distinct actors

`add` checks `ring[..count.min(SLOTS)]` for duplicates but stores
`count = (count + 1) % SLOTS`. After 64 distinct actors have ever been added,
`count` wraps to 0 and the duplicate check sees only a shrinking prefix of the
ring: an actor already sitting in `ring[1..63]` is "added" again into another
slot, so the ring can hold the same id twice (`update_actor` runs twice per
frame for it: double fade rate, double occlusion trace) and an actor whose slot
got overwritten stops being updated (its entry fades out while the actor is
still visible). Maps with more than 64 corona-carrying lights over a session
hit this. Smallest correct fix: keep `count` unbounded (saturating add) and
index with `count % SLOTS`, which is what the `min(SLOTS)` clamp already
assumes. Deletes the wrap.

### [perf] [low] [confirmed] `crates/audio/src/reverb.rs:101-108` — the reverb computes a `powf` per comb per sample on the audio thread

`Side::process` is called per sample from `Reverb::add_to` and computes
`10f32.powf(...)` for each of its 4 combs — 8 `powf` calls per output sample,
~384k/s whenever a room is set, a few percent of a core on the device callback
thread (glitch risk). The decay only glides per frame, so the feedback is
constant within a call. Smallest correct fix: compute each comb's feedback once
per `process` call (identical values). Related, same thread: `engine.rs:1276`
and `live.rs:340-371` take the ring's mutex twice per sample for a live music
voice (`seq()` every frame of `mix_voice`) — ~48k lock/unlock pairs per second
per live voice; batch the drain or read `seq` once per block. Deletes the
transcendental and most of the locking.

### [bug] [low] [question] `crates/emitters/src/rope.rs:291-294` — coincident chain points make the constraint NaN

`corr = (l - seg) / l` with `l == 0` gives `-inf`, and `h = d * corr * 0.5`
is `0 * -inf = NaN`; the NaN flows into `new_pi`/`new_pj` and the particle
positions, then into `move_particle`'s line check and the drawn vertices. Two
consecutive particles can coincide (an anchor and its neighbour pinned to the
same actor, or a fully collapsed chain). Whether this matters depends on the
future consumer sanitizing vertices (effects-render is not wired to this code,
see the dead-consumer finding), so I mark it `question`: verify before any
consumer lands, and guard `l` (skip the constraint when `l` is below an epsilon)
if not.

### [bug] [low] [question] `crates/audio/src/engine.rs:847-853`, `:1285-1289` — re-enabling music after the live pump died strands a voice in silence forever

`set_music_enabled(true)` sets `live.adopting = true` and asks the pump to
rewind; `live_frame` then holds silence until the pump's ring generation bumps.
If the pump thread already ended (host left, pipe aborted — `live.rs:717-719`
stops the ring), the generation never bumps and the voice never finishes or
errors: it occupies a real-voice slot silently until stopped or the runtime is
dropped. The window is narrow (music off across a pump death, then on), so
`question`; the fix is small — treat `RingStatus::Stopped`/`Failed` while
`adopting` as a stream error (cull the voice) in `live_frame`.

### [perf] [low] [confirmed] render-path per-frame allocations in foliage, weather, fx and mesh emitters

Several shipping render adapters allocate fresh vectors every frame instead of
retaining them: `crates/foliage/src/gpu.rs:487-490` (`indices`, `visible`,
`runs`, `culling` per `write`, plus `prepare_elapsed` cloning the whole
`RenderStats` including its `culling` Vec at :450), `crates/weather/src/gpu.rs:268`
(fresh `data` Vec, ~2 MB at full drops), `crates/fx-runtime/src/world.rs:1894-1896`
(`far_first` allocates three n-sized Vecs per snapshot per view), and
`crates/emitters/src/mesh.rs:115-134` (a `Vec<Mat4>` chain allocated per live
particle per frame). Each is small individually; together they are steady
churn on the frame thread that the fx-runtime renderer already avoids (`gpu.rs:440`
retains its `data`). Fix: retain the scratch buffers on the structs (the same
pattern `EffectsRenderer` uses); nothing behavioral is deleted.

## 3. Retained exceptions

- `crates/audio/src/engine.rs:18-65` — vanilla's hard 16-voice cap as the
  default, with the soft demotion budget opt-in: fidelity default plus a
  documented dense-scene escape hatch; earns its place.
- `crates/audio/src/engine.rs:485-520,597-617` — music ranks above world
  sounds for demotion and is a last-resort eviction victim: an intentional,
  playtest-dated inversion fix (2026-12-08), not an accident.
- `crates/audio/src/voice_device.rs:426-456` (`CaptureBoundary`) — device
  timestamp boundary that stops delayed buffers from being relabeled into a new
  capture scope: a real privacy hole (speech crossing an authorization change),
  tested, earns its complexity.
- `crates/audio/src/voice/jitter.rs:83-88` — concealment stops after two
  missing frames and idle speakers are dropped: prevents synthesized speech
  keeping muted/left actors alive; correct bound.
- `crates/audio/src/decode.rs:112-159` (`pcm_wave_header`) — looks like a magic
  thunk, but it accepts only the exact legacy 16-byte-`fmt` deficit and rejects
  everything else; narrow and evidence-backed.
- `crates/weather/src/simulation.rs:394-405` — overdue ticks are skipped and
  drops re-initialized rather than catching up: cosmetic-only, diagnosed
  (`skipped_cosmetic_seconds`), deterministic; the alternative (unbounded
  catch-up) would be worse.
- `crates/fx-runtime/src/world.rs:970-1018` (`cull_sources` sleep/refill) —
  sleeping unseen emitters and refilling their clouds on wake keeps every
  visible output identical; portals, moving, paused and sized sources never
  sleep, and refills are budget-bounded. Earns its care.
- `crates/fx-runtime/src/world.rs:1889-1916` (`far_first`) — a four-pass radix
  sort instead of `sort_by`: linear in sprite count, tie-stable, and tested
  against a stable descending sort at world.rs:2311-2333. Justified at the
  million-sprite target.
- `crates/fx-runtime/src/pack.rs:69-91` (`bounded`) — name checks plus
  canonicalize plus size caps on every pack file: the standard hostile-pack
  containment this repo's data tier requires; not over-engineered.
- `crates/audio/src/spatial.rs:102-141,220-285` (`Hearing`, `Window`) — one
  mechanism covering muffled-by-walls and heard-through-portals, chosen over
  two special cases; earns its place.
- `crates/audio/src/bank.rs:383-390` — a missing Add-On-stored clip makes its
  sounds unavailable instead of failing the bank: matches the settled
  "missing art or sounds fall back to stock instead of blocking" decision.

## 4. Coverage

crates/audio/src/acoustics.rs	full
crates/audio/src/bank.rs	full
crates/audio/src/command.rs	full
crates/audio/src/decode.rs	full
crates/audio/src/device.rs	full
crates/audio/src/engine.rs	full
crates/audio/src/error.rs	full
crates/audio/src/lib.rs	full
crates/audio/src/live.rs	full
crates/audio/src/reverb.rs	full
crates/audio/src/runtime.rs	full
crates/audio/src/schema.rs	full
crates/audio/src/spatial.rs	full
crates/audio/src/voice.rs	full
crates/audio/src/voice/effects.rs	full
crates/audio/src/voice/jitter.rs	full
crates/audio/src/voice_device.rs	full
crates/audio/src/wav.rs	full
crates/emitters/src/beam.rs	full
crates/emitters/src/corona.rs	full
crates/emitters/src/draw.rs	full
crates/emitters/src/emitter.rs	full
crates/emitters/src/fog.rs	full
crates/emitters/src/laser.rs	full
crates/emitters/src/lens_flare.rs	full
crates/emitters/src/lib.rs	full
crates/emitters/src/mesh.rs	full
crates/emitters/src/particle.rs	full
crates/emitters/src/particle_projector.rs	full
crates/emitters/src/projector.rs	full
crates/emitters/src/projector_geometry.rs	full
crates/emitters/src/props.rs	full
crates/emitters/src/random.rs	full
crates/emitters/src/ribbon.rs	full
crates/emitters/src/rope.rs	full
crates/emitters/src/rotation.rs	full
crates/emitters/src/shader_plan.rs	full
crates/emitters/src/spark.rs	full
crates/emitters/src/sprite.rs	full
crates/emitters/src/trail.rs	full
crates/foliage/src/content.rs	full
crates/foliage/src/foliage.wgsl	full
crates/foliage/src/gpu.rs	full
crates/foliage/src/lib.rs	full
crates/foliage/src/placement.rs	full
crates/foliage/src/testing.rs	full
crates/fx-runtime/src/gpu.rs	full
crates/fx-runtime/src/lib.rs	full
crates/fx-runtime/src/pack.rs	full
crates/fx-runtime/src/particles.wgsl	full
crates/fx-runtime/src/testing.rs	full
crates/fx-runtime/src/world.rs	full
crates/gltf/src/bin/bri-compile-model.rs	full
crates/gltf/src/lib.rs	full
crates/gltf/src/native.rs	full
crates/gltf/src/read.rs	full
crates/gltf/src/testing.rs	full
crates/gltf/src/write.rs	full
crates/weather/src/content.rs	full
crates/weather/src/gpu.rs	full
crates/weather/src/lib.rs	full
crates/weather/src/simulation.rs	full
crates/weather/src/testing.rs	full
crates/weather/src/weather.wgsl	full
