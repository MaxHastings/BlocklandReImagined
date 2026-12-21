# 2026-12-21 Soft Shading under thin overhead geometry

The December 20 receiver sweep still depended on the central column hitting
cover. A narrow gantry aligned with several projectors could remove much
more sky tint than its width warranted. With no lamps or sun, a white
floor under a blue sky turned warmer in stripes.

Resolve local coverage after the static sky field commits or the moving
overlay changes. Each texel stores 24 bits of normalized depth and eight
bits of coverage in the existing buffer. Sixteen rotated samples estimate
nearby support. For distant cover the shader squares that fraction to
discount isolated stripes. Close cover retains the plane-corrected column
test. This approximation trades some shading from small distant objects
for stability. It replaces the per-fragment disc search with a compute
pass over nine 1024-square layers when exposure changes.

The offscreen roof test narrows the roof to 1.5 units at height 10 and
checks an 80×80 patch against the same open floor. On main (8ebd7c1a2) the new assertion failed at 20 red levels on the
first axis-aligned beam against a limit of 6. A regular sample grid
still peaked at 9 red levels at 45 degrees. The final pattern peaked at 3
out of 255 at all three angles and three offsets in both live modes.
A full roof still restores the untinted centre. Removing it restores the
open frame. The reflection test also passed on both shader paths.

Scoped Windows checks used CARGO_PROFILE_DEV_DEBUG=0 and WGPU_BACKEND=vulkan.

    cargo fmt -p bri-render --check
    cargo clippy --locked -p bri-render --lib --test shader_validation --test indoor_reflection --test lighting_environment -- -D warnings
    cargo test --locked -p bri-render --lib --test shader_validation -- --test-threads=1
    cargo test --locked -p bri-render --test indoor_reflection -- --test-threads=1
    cargo test --locked -p bri-render --test lighting_environment roofs_block -- --nocapture

Two existing terrain tests search for LF-only function endings and failed
on the CRLF checkout. All 126 unit and three shader tests passed using the
four unmodified scene shader blobs from Git with LF endings. A Windows
relink also had to wait for the previous test executable to exit.

Keep the client default off. Before enabling it, compare Sand Castle at
the start gantry and sign at day and night with lighting_probe and
BRI_VARIANTS="off:soft=0;on:soft=1". Check narrow roofs and moving
casters, measure GPU cost during motion and get Maxwell's visual review.
The synthetic test does not establish the cause of every screenshot artifact.
