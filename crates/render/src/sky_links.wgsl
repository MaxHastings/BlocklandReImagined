// Where surfaces cross the sky visibility lattice (`sky_visibility.rs`). The
// geometry is drawn along each lattice axis with one pixel per lattice line,
// so a fragment is exactly a surface crossing that line.
struct Axis {
    // World to this axis's clip space.
    clip_from_world: mat4x4<f32>,
    // World position of voxel zero; w: 1 / voxel spacing.
    lattice: vec4<f32>,
    // x: the axis (0 x, 1 y, 2 z) the lines run along.
    along: vec4<u32>,
};
@group(0) @binding(0) var<uniform> axis: Axis;
@group(0) @binding(1) var tiled: sampler;
// Six words a voxel: the nearest and farthest crossing of its +x, +y and +z
// edge, as fractions of the edge.
@group(0) @binding(2) var<storage, read_write> crossings: array<atomic<u32>>;
@group(1) @binding(0) var layer0: texture_2d<f32>;
@group(1) @binding(15) var<uniform> material: array<vec4<f32>, 5>;

// Must match `sky_visibility::DIMS`, `sky_visibility.wgsl` and `sky_ambient.wgsl`.
const DIMS = vec3<i32>(128, 64, 128);

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    // Position in voxels from voxel zero.
    @location(0) lattice: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) alpha: f32,
    // Signed distance past the instance's clip plane; cut below zero.
    @location(3) clip: f32,
};

@vertex fn vs_main(@location(0) local_position: vec3<f32>, @location(1) local_normal: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) lightmap_uv: vec2<f32>, @location(4) local_color: vec4<f32>,
    @location(5) m0: vec4<f32>, @location(6) m1: vec4<f32>, @location(7) m2: vec4<f32>, @location(8) m3: vec4<f32>, @location(9) tint: vec4<f32>,
    @location(11) clip: vec4<f32>) -> VertexOut {
    let world = mat4x4<f32>(m0, m1, m2, m3) * vec4<f32>(local_position, 1.0);
    var out: VertexOut;
    out.position = axis.clip_from_world * world;
    out.lattice = (world.xyz - axis.lattice.xyz) * axis.lattice.w;
    out.clip = dot(clip.xyz, world.xyz) + clip.w;
    out.uv = uv;
    out.alpha = local_color.a * tint.a;
    return out;
}

fn record(lattice: vec3<f32>) {
    let a = axis.along.x;
    // Whole across the lines (pixel centres), the edge's start along them.
    // Chosen by vector, not stored by index: FXC cannot do the latter.
    let line = vec3<bool>(a == 0u, a == 1u, a == 2u);
    let voxel = select(vec3<i32>(round(lattice)), vec3<i32>(floor(lattice)), line);
    if any(voxel < vec3<i32>(0)) || any(voxel >= DIMS) {
        return;
    }
    let at = u32(clamp(lattice[a] - f32(voxel[a]), 0.0, 1.0) * 65535.0);
    let word = u32(voxel.x + DIMS.x * (voxel.y + DIMS.y * voxel.z)) * 6u + a * 2u;
    atomicMin(&crossings[word], at);
    // One past, so that zero stays "no crossing".
    atomicMax(&crossings[word + 1u], at + 1u);
}

@fragment fn fs_solid(v: VertexOut) {
    if v.clip < 0.0 {
        discard;
    }
    record(v.lattice);
}

@fragment fn fs_masked(v: VertexOut) {
    let alpha = textureSample(layer0, tiled, v.uv).a * v.alpha;
    if v.clip < 0.0 || alpha <= material[0].y {
        discard;
    }
    record(v.lattice);
}
