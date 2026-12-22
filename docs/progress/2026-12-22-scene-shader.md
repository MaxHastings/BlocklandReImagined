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

Not measured: compile time on DirectX (DXC) and frame time on Intel graphics. The
removed pipeline constants were there for Intel frame time, so Intel is the machine
where a split could regress.
