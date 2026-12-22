// Builds the sky visibility field (`sky_visibility.rs`). Each direction's
// depth map is gathered into per-voxel sums; `resolve` turns the sums into
// the five openness values the scene shaders read (`sky_ambient.wgsl`), and
// packs beside them where surfaces cross the voxel's edges (`sky_links.wgsl`).
// A field voxel is three words: up, +x, -x, +z | -z, x near, x far, y near |
// y far, z near, z far.
struct Gather {
    // Voxel index (x, y, z, 1) to this direction's clip space.
    clip_from_voxel: mat4x4<f32>,
    // This direction's five weights, packed as the sums are.
    add: vec4<u32>,
    // x: depth slack in clip units.
    bias: vec4<f32>,
};
struct Resolve {
    // The five weights summed over the directions gathered: up, +x, -x, +z.
    totals: vec4<f32>,
    // x: the -z total.
    rest: vec4<f32>,
    // x: the first voxel of this cascade in the field.
    first: vec4<u32>,
};
@group(0) @binding(0) var<uniform> gather_step: Gather;
@group(0) @binding(1) var direction_depth: texture_depth_2d;
@group(0) @binding(2) var<storage, read_write> sums: array<array<u32, 3>>;
@group(0) @binding(3) var<uniform> resolve_step: Resolve;
@group(0) @binding(4) var<storage, read_write> field: array<u32>;
@group(0) @binding(5) var<storage, read_write> crossings: array<array<u32, 6>>;

// Must match `sky_visibility::DIMS` and `sky_ambient.wgsl`.
const DIMS = vec3<u32>(128u, 64u, 128u);

fn voxel(id: vec3<u32>) -> u32 {
    return id.x + DIMS.x * (id.y + DIMS.y * id.z);
}

@compute @workgroup_size(4, 4, 4)
fn clear(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = voxel(id);
    sums[i] = array<u32, 3>(0u, 0u, 0u);
    crossings[i] = array<u32, 6>(0xffffffffu, 0u, 0xffffffffu, 0u, 0xffffffffu, 0u);
}

@compute @workgroup_size(4, 4, 4)
fn gather(@builtin(global_invocation_id) id: vec3<u32>) {
    let clip = gather_step.clip_from_voxel * vec4<f32>(vec3<f32>(id), 1.0);
    let size = vec2<f32>(textureDimensions(direction_depth));
    let texel = vec2<i32>(floor((clip.xy * vec2<f32>(0.5, -0.5) + 0.5) * size));
    if all(texel >= vec2<i32>(0)) && all(texel < vec2<i32>(size)) {
        if clip.z - gather_step.bias.x > textureLoad(direction_depth, texel, 0) {
            return;
        }
    }
    let i = voxel(id);
    sums[i][0] += gather_step.add.x;
    sums[i][1] += gather_step.add.y;
    sums[i][2] += gather_step.add.z;
}

// A crossing as a byte: 0 to 254 along the edge, 255 for none.
fn edge_byte(at: u32) -> f32 {
    return round(f32(at) / 65535.0 * 254.0) / 255.0;
}

@compute @workgroup_size(4, 4, 4)
fn resolve(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = voxel(id);
    let s = sums[i];
    let seen = vec4<f32>(
        f32(s[0] & 0xffffu), f32(s[0] >> 16u),
        f32(s[1] & 0xffffu), f32(s[1] >> 16u),
    );
    let open = seen / max(resolve_step.totals, vec4<f32>(1.0));
    let last = f32(s[2]) / max(resolve_step.rest.x, 1.0);
    var edge: array<f32, 6>;
    for (var a = 0u; a < 3u; a += 1u) {
        let found = crossings[i][a * 2u + 1u] != 0u;
        edge[a * 2u] = select(1.0, edge_byte(crossings[i][a * 2u]), found);
        edge[a * 2u + 1u] = select(1.0, edge_byte(crossings[i][a * 2u + 1u] - 1u), found);
    }
    let at = (resolve_step.first.x + i) * 3u;
    field[at] = pack4x8unorm(open);
    field[at + 1u] = pack4x8unorm(vec4<f32>(last, edge[0], edge[1], edge[2]));
    field[at + 2u] = pack4x8unorm(vec4<f32>(edge[3], edge[4], edge[5], 0.0));
}
