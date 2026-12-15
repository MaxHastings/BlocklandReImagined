# 2026-12-15 Keep the selected lighting when Soft Shading is off

The Bedroom report came from an RTX 4070 SUPER on DirectX 12 with Dynamic
lighting. With sky tint disabled or too dark to use, the NVIDIA shader
selected Classic even though the map still supplied live lighting data.
The old offscreen tool always used the uniform path, which hid the fault.
The renderer and capture tool now share the adapter decision.

Choose the pipeline once per view. Warm both live modes when the map or
preference needs them, including while a Unified bake is pending. Only the
uniform shader can stand in for another mode during compilation. As with
other asynchronous material loads, a new draw may wait for its pipeline.
Skip exposure work when tint is off and keep mirrors from sampling stale
coverage. Keep the existing specialized Classic path too. A trial shared
fallback took 67 seconds for one cold pipeline in a headless DX12 run.
That trial was discarded. This is not a release performance measurement.

## Evidence

The lamp regression read Classic's 77 with specialization on and Soft
Shading off before the fix. The test now exercises both shader paths,
including the first draw after prewarming, lamp removal and off/on/off.
The reflection test toggles a covered floor on the same renderer.

For the comparison, use the same adapter selection in the probe on both
revisions. Run from the checkout with the packaged DXC libraries beside
the probe and the same prepared Bedroom content.

```powershell
$env:WGPU_BACKEND='dx12'
$env:WGPU_DX12_COMPILER='dxc'
$env:BRI_VARIANTS='off:soft=0,ao=1;on:soft=1,ao=1;off-again:soft=0,ao=1'
$env:BRI_MODES='dynamic,unified,classic'
$env:BRI_WIDTH='960'
$env:BRI_HEIGHT='540'
$env:BRI_MSAA='4'
$env:BRI_FRAMES='12'
lighting_probe <content> <output> 'Beta City 16'
```

In the overview the maximum absolute channel change on toggle went from
187 to 1 in Dynamic and 182 to 1 in Unified. Classic stayed identical.
Both spawn and overview reproduced the first off frame exactly after
turning it back off. All six enabled captures matched the previous enabled
captures pixel for pixel. These are sheltered views of another build in
the same room. Outdoors the tint should still be visible. The exact player
save and interactive acceptance remain open.

Scoped checks with `CARGO_PROFILE_DEV_DEBUG=0` included the following.
Windows held the previous vertex-light test executable open during a
relink. After it exited the Vulkan run passed 137 checks with one existing
ignored content sweep. The warmup adjustment was checked again with
`modern_lighting` and `indoor_reflection`.

```powershell
cargo test --locked -p bri-render --lib --test modern_lighting --test indoor_reflection --test lighting_environment --test unified_lighting --test baked_lightmap --test vertex_light --test shader_validation -- --test-threads=1
cargo clippy --locked -p bri-render -p bri-client --lib --bin bri-client --bin lighting_probe --test modern_lighting --test indoor_reflection -- -D warnings
```
