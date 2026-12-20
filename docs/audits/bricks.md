# Brick visuals audit against v20 (2026-09-27)

Ground truth: read-only disassembly and emulation of `blocklandv20.exe`
(image base 0x400000; capstone for reading, unicorn for running the brick
generator), the authored v20 BLBs and surface PNGs, and
`.research/bl-decompiled/v20/client/defaults.cs`. Nothing in the original
install was modified.

## How v20 draws bricks (recovered)

- **Textures** (`fxBrickBatcher` init 0x531f40, loader 0x52cde0). Slot 0 TOP,
  1 BOTTOMLOOP, 2 BOTTOMEDGE, 4 RAMP and prints (5+) use `GL_REPEAT` with
  linear/trilinear filtering. **Slot 3 SIDE uses `GL_CLAMP` with nearest
  magnification** (`GL_NEAREST_MIPMAP_LINEAR` minification).
- **Combine** (batch begin 0x52d120): `GL_COLOR_MATERIAL`, fixed-function
  per-vertex lighting (0x531860, 8 lights, quadratic attenuation 0.1) and
  texture env **`GL_DECAL`**: `final = mix(clamp(paint * light), tex.rgb,
  tex.a)`, alpha is the vertex (paint) alpha. The overlay is not lit.
- **Passes**: opaque buckets per texture (0x531d20), then translucent buckets
  (0x531de0) with `SRC_ALPHA, ONE_MINUS_SRC_ALPHA` in the order prints, RAMP,
  TOP, BOTTOMLOOP, BOTTOMEDGE, SIDE. No depth sort; depth writes stay on.
  Blending happens on display values (no sRGB), which our non-sRGB swapchain
  also does.
- **Generated `BRICK` geometry** (datablock loader 0x53ad25, emulated for
  1x1x1, 1x4x3, 4x4x1, 2x3x5, 16x32x1; output kept in
  `crates/convert/data/v20-generated-bricks.jsonl`): outer extents grow by
  0.0012; TOP tiles once per stud with U toward -X and V toward +Y (Torque
  axes); SIDE UVs are centred, `0.5 ± (245/512)·n/(n-0.084)` for a side of
  `n` studs (height in studs is plates·0.4); four BOTTOMEDGE quads and a
  BOTTOMLOOP quad only when both footprint sides exceed one stud.
- **Temp (ghost) brick** (0x52e370 outside, 0x52e860 inside, prefs in
  `updateTempBrickSettings` 0x52dcc0): every quad pushed 0.02 along its
  normals and drawn twice, reversed-winding inside copy in the inside colour
  (default black) and the forward outside copy in paint ×1.5 (default
  `tempBrickOutsideUsePaintColor 1`). Alpha is a triangle wave
  `0.3 + 0.3·t/400`, t = ms mod 800 folded at 400; paint alpha is ignored.
- **Colour and shape FX** are computed per vertex on the CPU every frame in the
  quad emitter 0x52ed70 (colour switch table 0x531840). Only quads whose
  authored colour alpha is negative (paint) get FX; literal-colour quads keep
  their colour with alpha `min(authored, paint)`. Times are milliseconds.
  - Pearl 1: gradient between `clamp(1.6·paint)` and `0.9·paint`,
    `t = clamp(dot(v - c, normalize(c - eye)) / (0.125·depthStuds) + 0.5)`,
    c = brick centre; near side bright, far side dark.
  - Chrome 2: same axis with scale `0.5·depthStuds`; near half blends paint to
    white, far half blends paint to `0.5·paint`; normals doubled (lighting ×2).
  - Glow 3: normals point at the sun with length `1/min(1, sun rgb)`, so
    `light = ambient + sun/min(sun)`: fully lit whatever the facing.
  - Blink 4: rgb × `0.7 + 0.6·tri`, tri = (ms mod 1000 folded at 500)/500.
    Alpha does not change.
  - Swirl 5: like blink with factor `0.4 + 0.6·tri`, each quad corner k
    phase-shifted by 250·k ms, so light runs around every face.
  - Rainbow 6: `phase = 2π·(ms mod 1000)/1000`, per vertex (Torque x,y,z):
    `r = sin(y+z-x+phase+2π/3)·paint.r`, `g = sin(x-y+z+phase+4π/3)·paint.g`,
    `b = sin(x+y-z+phase+2π)·paint.b` (negative clamps to black).
  - Undulo shape 1: only within 100 units of the camera, amplitude
    `clamp(100 - dist, 0, 10)·0.1·0.08`, `s = 1.2566·(x+y+z) + 2π·(ms mod
    1000)/1000`, offsets `sin(s + 2π/3)`, `sin(s + 4π/3)`, `sin(s + 2π)` on
    x, y, z.
  - Water shape 2: `a = 1.2566·x + 2π·(ms mod 2000)/2000`; vertex z lowered by
    `0.1·(sin(a)+1)`; normal z raised by `0.25·(sin(a + 2π/3)+1)`.
  - A paint quad whose colour offset exceeds 0.9 in any channel is forced to
    glow.

## Ranked findings and status

1. **Overlay lit with the paint (fixed).** We multiplied the bevel overlay by
   lighting; v20 decals it on after lighting. Fixed in `scene.wgsl`.
2. **TOP studs rotated 180° on every generated brick (fixed).** The converter
   ran U toward +X/V toward +Z; v20 runs them the other way, which flips which
   bevel edges are highlighted. The converter now reproduces the exe's
   generator exactly (unit test against the emulated output) and
   `maps-pass-007` carries the 80 regenerated meshes.
3. **Generated SIDE UVs 0..1 instead of v20's centred rim scaling (fixed).**
   Rims were too wide on short faces and too narrow on long ones. Fixed with
   finding 2.
4. **SIDE sampled with repeat and linear filtering (fixed).** v20 clamps and
   magnifies with nearest; authored BLBs rely on it (UVs run to -0.09..1.09 on
   plates). New `Material::clamp_nearest`, set on the SIDE surface.
5. **Ghost brick (fixed).** Was the full textured brick at a flat 45% alpha;
   now v20's two-shell pulsing look (`world_scene::v20_temp_brick`).
5b. **Non-rendering bricks shown while building (fixed).** They used the ghost
   look above; v20 draws something else. Traced in `fxDTSBrick::renderObject`
   (0x533bf0): while the client's show-hidden-bricks flag is on (set by the
   server when an image with `showBricks` is mounted: hammer, wrench, wands,
   print gun and any held brick; not the spray can), a brick whose faded
   alpha is under 0.1 gets a plain box outline: GL line loops around its world
   box, in its palette colour with alpha ignored, one pixel wide, no texture,
   lighting or flashing. Turning rendering off only sets the brick's target
   alpha to 0; its drawn colour eases there on the same per-frame curve as a
   repaint (`brick_fade`), so it fades out over about
   a second, is outlined from alpha 0.1 (about 0.6 s in), and its mesh stops
   drawing below 0.03. Turning rendering back on fades it in the same way.
   Now `bri_render::lines` draws the outlines (one line-list buffer rebuilt
   when the hidden or fading set changes, depth tested) and `brick_fade`
   eases the alpha. Client-only; nothing is sent over the network.
6. **Colour/shape FX were invented approximations (fixed).** Blink changed
   alpha (v20 changes brightness), pearl/chrome used a fake sheen, swirl and
   rainbow used unrelated waves, undulo/water used wrong axes and amplitudes.
   The brick shader now evaluates the equations above per vertex. FX data moved
   out of the lightmap UV into a dedicated `SceneVertex::fx` attribute (brick
   centre plus packed colour, shape, corner and depth). Not ported: the forced
   glow for colour offsets above 0.9, glow's fallback for bricks carrying
   their own light, and FX displacement in the shadow pass.
7. **Pumpkin face colour explained (open).** Its literal RGB (200,150,0) goes
   through the literal-colour path and GL clamps it, so it renders as
   full-bright yellow (1,1,0) under any light brighter than 1/150.
8. **Translucent draw order (noted, not changed).** v20 draws translucent
   bricks unsorted by texture bucket with depth writes on, so overlapping
   translucent bricks hide each other. We sort back to front, which looks
   better; left as an intentional modern improvement.
9. **Extents grow by 0.0012 (fixed with 2).** Tiny, but part of the geometry.
10. **TOP texture turned with the brick (fixed 2026-09-28).** The grid-brick
    emitter turns TOP UVs (texture slot 0 only) by the brick's angle ID:
    `(v,-u)`, `(u,v)`, `(-v,u)`, `(-u,-v)` for angles 0..3 (cases
    0x52f7fc, 0x52f947, 0x52fa8f, 0x52fc0f of jump table 0x531810). Every
    brick's studs therefore share one world-aligned bevel, lit edge toward
    the same side. We drew datablock UVs, so bricks at other angles showed
    other lit edges and packed builds read as pinwheels at stud corners.
    `SceneData::append_validated_brick_with_fx` now applies the table, taking
    the angle from the placement's quarter turn; the reference renderer does
    the same. Evidence: `world_scene` unit test (constant world-space TOP
    gradient at all four angles) and the `tops` audit scene (every angle,
    1x1, 1x2, 2x2; 0.85/255 against the reference). The matrix path used for
    bricks with 0x25d/0x25e set was not traced.

Prints, ramps, corners, wedges, crests and rounds use authored BLB UVs; the
side-by-side below shows them matching (letters read correctly, not mirrored).

11. **Object point lights evaluate per pixel (changed 2026-12-19).** v20 lit
    bricks, players and items per vertex (above), and interpolating a lamp's
    light across a coarse ground mesh bled it past its radius as a diamond
    wash — the "weird halos on the ground, shadows sometimes brighter than
    the sunlight itself" of the December 2026 feedback report. All four
    scene shader variants now evaluate object point lights per fragment
    (`object_point_light`), gated to the materials v20 lit; the per-`colour.w`
    falloff curves, the quadratic-attenuation glint and the metal highlights
    are kept. The report scene's brightness-9 light assets are dimmed to
    1.8 content-side so daylight pools stop clipping above the sunlit sand
    (the on-disk `content/` copies; invisible to git). The same scene needed
    three further fixes, all shipped: a dawn fade in `sun_shadows.wgsl` —
    while the sun's elevation sine sits in [0.085, 0.26] (about 5° to 15°),
    the live shadows on receivers edge-on to the sun soften toward full
    light (`mix(1.0, share, fade)`; the fade removes shadow, never sunlight,
    and a face turned to the sun keeps its shadow) — because a race-start
    sun stripes the sand into bands that read as artifacts;
    `PCSS_MAX_PENUMBRA_WORLD` (1.0 world unit) capping the search ring and
    the filter radius on both cascade PCSS paths, the guard the far pages
    already carried; and a dither on the scene passes' final write in
    `output.wgsl` (interleaved gradient noise, display space, all four
    variants), so the night's 8-bit gradients stop contouring. The
    sky-ambient sweep (`sky_ambient.wgsl`) carries a one-world-unit cover
    slack — a tap counts as cover only when the stored surface sits a world
    unit nearer the projector — and, when cover reads, averages the verdict
    over the cone's footprint disc widened 2.5×, which halves the cover
    map's texel fringes on lit ground at baseline cost. Pinned by
    `point_lights_light_objects_per_pixel_within_their_radius` and
    `a_cubic_light_falls_off_along_the_smooth_curve` in `persistent_scene`;
    the batch's final-state notes are in
    `docs/progress/2026-12-20-bugfix-batch.md`.

## Paint colour changes ease in (2026-09-28)

Maxwell remembered that bricks in v20 faded to a new colour when a paint
was undone with Ctrl+Z, and maybe when painted too. The scripts do nothing
special for either. `paintProjectile::OnCollision` and `serverCmdUndoBrick`'s
`COLOR` branch both call `setColor`. The engine does the easing, and it
applies to every colour change:

- `fxDTSBrick::setColor` (0x534720) stores the colour ID (+0x364) and its
  palette colour (+0x378), calls `onColorChange` on the server and sets mask
  bit 8.
- `fxDTSBrick::unpackUpdate` (0x541540) writes the new palette colour to the
  target (+0x378) only. The first update sets the drawn colour (+0x388) too,
  so a new brick starts in its own colour.
- The per-frame brick render (0x53cc90) moves the drawn colour toward the
  target. It takes `dt` as the seconds since the brick was last drawn,
  clamped to 0.001..0.1, and uses `k = 4 * dt`. If `k >= 1`, the colour
  snaps. Otherwise `drawn = drawn * (1 - k) + target * k` on all four
  channels, and it snaps once every channel is within 0.01. A brick not
  drawn for over 0.3 s also snaps.

So the paint can, undo, wrench colour edits and `setColor` events all fade
the same way. At 60 fps a change from black to white is about two thirds
done after 0.25 s and settles after about 1.1 s. Colour FX, prints and
shape FX switch at once. Planting is different: a new ghosted brick fades
its alpha in (the +0x25d path, `k = 3 * dt` after 500 ms), which is not
modelled here.

Ours: `crates/client/src/brick_fade.rs` follows the same curve. The chunk
mesh bakes paint into its vertices, so a changing brick is left out of its
chunk (`ChunkedWorld::update_leaving_out`) and drawn alone with its current
colour. This is like v20 taking a changed brick out of its static batch.
Once the colour settles, the chunk takes the brick back before the separate
mesh is dropped. At most 512 bricks fade at once, and further changes snap.
A palette change, or a replica too far behind for the change log, settles
every fade. Tests: `cargo test -p bri-client --lib brick_fade` (colour over
time at 60 fps, clamps, repaint mid-fade, hand-back to the chunk) and
`world_chunks` (leaving a brick out and taking it back).

## Side-by-side verification

`cargo test -p bri-client --test brick_audit -- --ignored` renders sixteen
bricks (generated bricks, plates, ramps, corner ramps, crest, rounds, cone,
three print bricks, a translucent brick) offscreen to
`artifacts/brick-audit/<scene>/ours.png`.
`python tools/brick_reference.py <v20> artifacts/brick-audit/<scene>`
renders the same layout with an independent software rasterizer that reads
the original BLBs and PNGs and applies only the exe-derived rules above, then
writes `v20-reference.png` and `side-by-side.png` in `families/` and `fx/`
(every colour FX and both shape FX frozen at 0.37 s). After the fixes the mean
absolute difference is 1.1/255 for the families and 1.3/255 for the FX; what
remains is edge antialiasing and texture-filter noise on the ramp surface.
