// Resolve a depth and a local coverage fraction per projector texel.
// Keep the same four bytes per texel and the same scene bindings.
struct SkyExposure {
    matrices:array<mat4x4<f32>,9>, directions:array<vec4<f32>,9>,
    centre:vec4<f32>, params:vec4<f32>,
};
@group(0) @binding(0) var source:texture_depth_2d_array;
@group(0) @binding(1) var<storage,read_write> resolved:array<u32>;
@group(0) @binding(2) var<uniform> sky:SkyExposure;

@compute @workgroup_size(8,8)
fn resolve(@builtin(global_invocation_id) id:vec3<u32>) {
    let size=textureDimensions(source);
    if any(id.xy>=size) {return;}
    let p=vec2<i32>(id.xy);
    let layer=i32(id.z);
    let d=textureLoad(source,p,layer,0);
    var count=0u;
    if d<1.0 {
        // Symmetric samples across an eight-texel footprint. Exclude the
        // centre so a single isolated hit cannot vote for its own coverage.
        // Allow a horizontal roof's depth gradient on the 30-degree ring
        // (cot(30) per vertical texel), and one texel for surface relief.
        let unit=sky.params.w*sky.params.x/(6.0*sky.centre.w*sky.centre.w)*sky.params.y;
        // Rotate four spokes instead of using a regular grid, which
        // overcounts beams aligned with its rows or diagonals.
        let offsets=array<vec2<i32>,4>(vec2<i32>(2,0),vec2<i32>(1,3),
                                      vec2<i32>(-2,4),vec2<i32>(4,3));
        for(var i=0u;i<4u;i++) {
            var delta=offsets[i];
            for(var j=0u;j<4u;j++) {
                let limit=d+unit*(1.0+select(1.73205,0.0,layer==0)*f32(abs(delta.y)));
                let at=clamp(p+delta,vec2<i32>(0),vec2<i32>(size)-1);
                let neighbour=textureLoad(source,at,layer,0);
                count+=select(0u,1u,neighbour<1.0 && neighbour<=limit);
                delta=vec2<i32>(-delta.y,delta.x);
            }
        }
    }
    let index=(id.z*size.y+id.y)*size.x+id.x;
    resolved[index]=u32(round(d*16777215.0)) | (((count*255u+8u)/16u)<<24u);
}
