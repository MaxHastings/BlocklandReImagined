# Review: content-addon-import-2

## 1. Intent

This slice is the data half of the content pipeline: the Add-On reader
(`addon-import/src/source.rs`, `v20_map.rs`, `vehicle_script.rs`,
`weapon_fx.rs`) that turns a v20 map/weapon/vehicle Add-On into native
packages, and the `bri_content` crate — every versioned native schema the
runtime and renderer read (bricks, shapes/animation, avatars/bodies,
effects, scene, terrain, HUD, water, zones, mover, decals, camera). The
from-scratch design is mostly right here: bounded schemas with explicit
validate(), provenance hashes, pure deterministic sampling, per-fact
validation with named errors. The weak spots are (a) the Add-On reader's
memory budgets are checked *after* the hostile bytes are already in RAM,
(b) one duplicated validator (`MapEffects::validate`) that is weaker than
the gate that actually matters, and (c) a few unbounded-count validates
that trust their file-size caps elsewhere.

## 2. Findings

### [bug] [medium] [confirmed] — `crates/addon-import/src/source.rs:107`

The zip branch reads the whole archive with `std::fs::read(path)` before any
size check. `MAX_TOTAL_BYTES` (256 MiB) and `MAX_MEMBER_BYTES` (32 MiB) are
only enforced after extraction (lines 118-136). A hostile "Add-On.zip" of
several gigabytes is fully allocated into RAM before it is refused, and a
zip whose *declared* per-member sizes are small but whose aggregate is huge
passes member checks until the aggregate `ensure!` at line 136 — by which
point every member is already in memory (bounded by 4096 members × 32 MiB
= 128 GiB of allocations in the worst case before the check fires; the
per-member `take(MAX_MEMBER_BYTES + 1)` does bound each read, so the real
cap is 4096 × 32 MiB). Root cause: budgets checked after accumulation
instead of before. Smallest correct fix: `ensure!(std::fs::metadata(path)?.len() <= MAX_TOTAL_BYTES)` before the read, and check `total` inside the
member loop so accumulation stops at the budget. Deletes: the post-loop
`ensure!(total <= MAX_TOTAL_BYTES)` becomes redundant for the zip path
(keep it for folder/RAR).

### [bug] [medium] [confirmed] — `crates/addon-import/src/source.rs:100-104` with `crates/convert/src/archive.rs:45-92`

The RAR branch has the same shape, worse: `rar_assets` has **no member-count
cap at all** — it extracts every `.ter/.blb/.dts/.dsq/.dif/.mis` member
(each ≤ 16 MiB via the pipe cap) into one `Vec` and returns it; `source.rs`
checks `members.len() <= MAX_MEMBERS` only after `rar_assets` has returned
(line 104) and the aggregate budget only at line 136. A RAR with thousands
of assets exhausts memory (16 MiB × N, unbounded N) before any check fires.
Root cause: the bounded-extraction helper bounds per-member size but not
count, and the caller checks count after the fact. Smallest correct fix:
pass the member budget into `rar_assets` (or `ensure!` the count inside its
loop) and bail there. Deletes: nothing.

### [design] [medium] [likely] — `crates/content/src/effects.rs:787-822` (`MapEffects::validate`)

Two validators decide the same fact with different strength. `MapEffects::validate` checks schema, counts (≤256/≤1024), emitter→particle and
source→emitter references, and placement finiteness — but **not** any
particle/emitter field: no keys check (2..=4, first at 0), no `lifetime > 0`,
no `period > 0`, no animation-frame bounds. The sampler that runs on these
particles assumes those invariants: `Particle::sample` panics on empty keys
(`effects.rs:524` `.expect("validated particle keys")`), and
`ParticleAnimation::texture_at` divides by `frames.len()` (`effects.rs:393-395`, panics on zero frames). The runtime is protected only because
`crates/client/src/effects.rs:102` routes the merged library through
`EffectsPack::from_parts` (`crates/fx-runtime/src/pack.rs:159`), which runs
the full `Library::validate`. So the actual failure mode for a hostile or
buggy `map_effects.json` is **all-or-nothing**: one bad particle field fails
the whole map's effects load, while the importer that writes the same file
(`crates/addon-import/src/v20_map.rs:624-662`) diagnoses and leaves out a
single bad emitter and keeps the rest. Related: `with_map_effects`
(`crates/client/src/effects.rs:79-81`) substitutes only the particle's base
`texture`, not its animation frames' textures, so a missing frame texture
also fails the whole load. Root cause: a second, weaker source of truth for
"what makes a valid particle". Smallest correct fix: factor the per-particle
and per-emitter checks out of `Library::validate` into a shared function,
call it from `MapEffects::validate`, and have the client drop invalid
emitters-with-their-particles per emitter (as the importer does) instead of
failing the load. Deletes: the duplicated weaker reference-only checks.

### [bug] [low] [likely] — `crates/content/src/vertex_lighting.rs:75-83` (`Set::validate`)

`Set::validate` checks light position/color/radius/glow but never the
`Effect::Spot` cone: a NaN or negative `cone` passes (`cone <= 0.0` is false
for NaN at line 125), and `spread = (along - floor) / cone` (line 135) then
produces NaN strength → NaN summed light → NaN vertex colors reaching the
renderer. Vertex-light sets are baked at map load from map data, so this is
a malformed-content hole rather than a network one, but it is exactly the
kind of value this crate validates everywhere else. Smallest correct fix:
add `l.effect.is_none_or`-style checks — for Spot, `cone.is_finite() &&
(0.0..=1.0).contains(&cone)` and a finite non-zero direction. Deletes:
nothing.

### [design] [low] [confirmed] — `crates/content/src/environment_pack.rs:149` and `crates/content/src/atmosphere.rs:220`

`MAX_WATER_HEIGHT: f32 = 100.0` is declared twice, once per crate module,
and both validate against it (`environment_pack.rs:251`,
`atmosphere.rs:318`). Same fact, two homes; one can drift. Smallest correct
fix: keep one (the atmosphere one is the setting's own bound) and have
environment_pack use it. Deletes: the duplicate constant.

### [perf] [low] [confirmed] — `crates/content/src/brick_materials.rs:270-317` (`with_print_packs`)

For every enabled `Print_*` Add-On the whole `Bundle` is deep-cloned
(up to 4096 prints, each with two `Image`s of several Strings) and every
pack print is resolved with a linear scan (`resolve`, plus alias scans), so
the cost is O(packs × prints × aliases) with a full clone per pack. At
startup with many print Add-Ons this is tens of millions of string compares
and clones for work that is really "append non-duplicate prints once".
Smallest correct fix: keep one mutable bundle, extend it, and dedup against
a `BTreeSet` of ids/aliases maintained once. Deletes: the per-pack clone
and the `known` rebuild per pack.

### [question] [low] [likely] — `crates/content/src/mover.rs:389-420` (`MoverState::go_to`)

`rate = 1.0 / (seconds.max(MIN_SECONDS) * TICKS_PER_SECOND)`: NaN seconds is
absorbed (Rust `max` returns the other operand), but **infinite** seconds
gives `rate = 0.0`, so `alpha_at` never reaches 1 while `moving` stays true,
`settle()` never fires and `resting_key` stays `None` — a mover stuck
mid-motion forever, with no recovery path in this type. Whether `seconds`
can be infinite depends on the caller (`bri_package_runtime` op
`mover_goto`, outside this slice); if it bounds seconds, this is dead.
Smallest correct fix if not bounded: `ensure!`/clamp seconds to a finite
range in `go_to`. Deletes: nothing.

### [perf] [low] [question] — `crates/content/src/zones.rs:149-189` (`Search::enter`)

Per frame, every entered zone scans the **entire** portal list (line 154);
`SEARCH_BUDGET` (16384) counts follows, not scan iterations, so the worst
case at the schema's limits (4096 zones, 65536 portals) is ~10⁹ comparisons
per camera per frame, and `enter` recurses to zone-count depth (4096 frames
on the stack). Real maps are orders of magnitude smaller, and the fail-open
on budget exhaustion (everything visible) is the right conservatism — but
the scan is O(portals) per entered zone with no adjacency index. Smallest
correct fix if it ever matters: precompute zone→portals once at load.
Deletes: nothing yet.

### [question] [low] [question] — `crates/content/src/interior.rs:53-108` and `crates/content/src/collision.rs:68-104`

These two validates check finiteness and index ranges but put **no bounds on
counts** — surfaces, vertices, triangles, lightmap PNG bytes, convex parts —
unlike every other catalog in the crate (bricks ≤ 100k quads, effects ≤
4096, decals ≤ 4096, scatter ≤ 2²⁰). A hostile interior/collision file that
passes the loader's file-size cap still allocates without bound in the
physics/render caches. I did not trace the loader's file cap, so this is a
question: if the bundle loader bounds these files tightly (as it does for
`map_effects.json` at 4 MiB), the gap is closed upstream and nothing is
needed.

## 3. Retained exceptions

- `atmosphere.rs:629-643` — static sun below the horizon fades direct light
  and flare to zero while keeping direction: deliberate, tested, and the
  comment explains the cave-ceiling case. Kept.
- `regions.rs:484-488` — `FogBlend` entering region 0 snaps instantly
  (`seconds = 1_000_000`) while other regions blend: region 0 is "no
  region", so there is nothing to blend from. Kept.
- `zones.rs:118-135` — fail-open (all zones visible) on unknown eye zone or
  budget exhaustion: culling may over-draw, never under-draw. Kept.
- `vehicle_script.rs:126-128` — a speed-switched slot replaces what `onAdd`
  started immediately, diverging from v20's first-check timing: documented,
  deliberate simplification. Kept.
- `weapon_fx.rs:52-61` — `NeverLoaded` error type so an emitter v20 itself
  refused is "consumed" (faithful) rather than "unsupported": earns its
  place in the report taxonomy. Kept.
- `avatar.rs:360-450` — `repaired` drops unknown parts/colors instead of
  refusing the avatar: matches the settled "joining never fails over
  Add-Ons" decision. Kept.
- `brick.rs:655-725` — nine-slice `stretched` with `STRETCH_KEEP` and
  per-surface retexture: the only way frames/sills keep their size; heavy
  but justified. Kept.
- `strict.rs` — reporting ignored keys as counted fallbacks: cheap
  modder-facing strictness without `deny_unknown_fields` churn. Kept.
- `scatter.rs:160-205` — exact-length binary placement files with per-instance
  validation: hostile-file safe. Kept.
- `hud.rs:1334-1345` — `Source::State` parsing with bounded ids: fine.
- `effects.rs:571-572` — authored alpha above 1 allowed for additive
  particles: documented original-content fidelity. Kept.
- `body.rs:803-838` — `Deaths::pick` with host-sent `roll` and posture-gated
  clip lists: deterministic across peers, no client-chosen randomness. Kept.

## 4. Coverage

```
crates/addon-import/src/source.rs	full
crates/addon-import/src/v20_map.rs	full
crates/addon-import/src/vehicle_script.rs	full
crates/addon-import/src/weapon_fx.rs	full
crates/content/src/animation.rs	full
crates/content/src/atmosphere.rs	full
crates/content/src/avatar.rs	full
crates/content/src/backdrop.rs	full
crates/content/src/blocks.rs	full
crates/content/src/body.rs	full
crates/content/src/body_pose.rs	full
crates/content/src/brick.rs	full
crates/content/src/brick_materials.rs	full
crates/content/src/camera.rs	full
crates/content/src/collision.rs	full
crates/content/src/controls.rs	full
crates/content/src/decals.rs	full
crates/content/src/effects.rs	full
crates/content/src/environment.rs	full
crates/content/src/environment_pack.rs	full
crates/content/src/hit_bones.rs	full
crates/content/src/hold.rs	full
crates/content/src/hud.rs	full
crates/content/src/interior.rs	full
crates/content/src/lib.rs	full
crates/content/src/light_animation.rs	full
crates/content/src/mover.rs	full
crates/content/src/passage.rs	full
crates/content/src/presentation.rs	full
crates/content/src/regions.rs	full
crates/content/src/scatter.rs	full
crates/content/src/scene.rs	full
crates/content/src/screen_image.rs	full
crates/content/src/screen_overlay.rs	full
crates/content/src/shape.rs	full
crates/content/src/strict.rs	full
crates/content/src/surface.rs	full
crates/content/src/terrain_field.rs	full
crates/content/src/terrain_mesh.rs	full
crates/content/src/testing/avatar.rs	full
crates/content/src/testing/bricks.rs	full
crates/content/src/testing/helpers.rs	full
crates/content/src/testing/map_bundle.rs	full
crates/content/src/testing/mod.rs	full
crates/content/src/text.rs	full
crates/content/src/tutorial.rs	full
crates/content/src/uv_affine.rs	full
crates/content/src/vertex_lighting.rs	full
crates/content/src/water.rs	full
crates/content/src/zones.rs	full
```
