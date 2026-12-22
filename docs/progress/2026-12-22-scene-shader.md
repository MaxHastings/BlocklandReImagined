# One world shader program per lighting mode

The world used to be drawn by four near-copies of one large WGSL file, each carrying
every lighting mode and choosing between them at run time or with pipeline constants.
A fix in one copy had to be repeated in the others, and each pipeline compiled code
it could never run.

`crates/render/src/world/` now holds the parts once:

- `common.wgsl`: what every mode does.
- `lightmapped.wgsl`: what Classic and Unified share (the baked map lightmaps).
- `classic.wgsl`, `unified.wgsl`, `dynamic.wgsl`: one mode each.
- `shaded.wgsl`: what Unified and Dynamic share.
- `sky.wgsl` or `no_sky.wgsl`: sky ambient occlusion on or off.

`scene_shader_source(lighting, sky)` joins them into the six programs. Only the
program in use is compiled. While it compiles, the sky-off sibling (or Classic)
draws in its place. The looks are meant to be unchanged.

The removed pipeline constants made the world pass faster on NVIDIA (11.1 to
7.9 ms, `2026-12-08-nvidia-lighting-specialization.md`) and made Intel graphics
far slower, so other vendors drew one program with every mode in it. A program per
mode drops the other modes' code in the source instead.

Compile time on an RTX 4070 SUPER with DXC, warm, old to new: Classic about 6.1 to
2.1 s, the newer lighting about 13.7 to 7.3 s. Intel graphics is not measured.

One change in the picture: Classic physical materials now apply the lightmap
scale, as the other modes already did.
