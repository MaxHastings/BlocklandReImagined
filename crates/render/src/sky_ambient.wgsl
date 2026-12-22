// Sky-tinted ambient (camera.shading, Unified and Dynamic only): faces turned
// up take the ambient light in the sky's colour at the same brightness, faces
// turned down a darker one, level faces the flat ambient unchanged. Nothing
// gets brighter, so enclosed rooms stay as dark as before. `normal` is unit
// length.
override MODERN_SKY_SHADING:bool=false;
const HEMISPHERE_DOWN:f32=0.75;
// The field `sky_visibility.rs` builds: per cascade the position of voxel
// zero and the voxel spacing (zero: nothing to read yet), finest first.
struct SkyVisibility {cascades:array<vec4<f32>,3>,};
@group(0) @binding(19) var<storage,read> sky_field:array<vec2<u32>>;
@group(0) @binding(20) var<uniform> sky_placement:SkyVisibility;
const SKY_DIMS=vec3<i32>(128,64,128);
// How open the sky is at `position` for a face turned `normal`, from the
// eight voxels around a point just off the face. Voxels behind the face are
// left out, so a floor never reads the room under it and a wall never reads
// the other side.
fn sky_cascade(placement:vec4<f32>,first:i32,position:vec3<f32>,normal:vec3<f32>,surface:bool)->f32 {
    let spacing=placement.w;
    let at=(position+normal*spacing*0.5-placement.xyz)/spacing;
    let base=clamp(vec3<i32>(floor(at)),vec3<i32>(0),SKY_DIMS-vec3<i32>(2));
    let part=clamp(at-vec3<f32>(base),vec3<f32>(0.0),vec3<f32>(1.0));
    // The five openness values (up, +x, -x, +z, -z) a face turned `normal`
    // takes: by the square of each normal component, down reading up.
    let square=normal*normal;
    var open=0.0;
    var total=0.0;
    for(var k=0;k<8;k+=1) {
        let corner=vec3<i32>(k&1,(k>>1)&1,k>>2);
        let voxel=base+corner;
        let trilinear=mix(vec3<f32>(1.0)-part,part,vec3<f32>(corner));
        var weight=trilinear.x*trilinear.y*trilinear.z;
        if surface {
            let height=dot(placement.xyz+vec3<f32>(voxel)*spacing-position,normal)/spacing;
            weight*=clamp(height*8.0,0.0001,1.0);
        }
        let packed=sky_field[first+voxel.x+SKY_DIMS.x*(voxel.y+SKY_DIMS.y*voxel.z)];
        let near=unpack4x8unorm(packed.x);
        let x=select(near.z,near.y,normal.x>0.0);
        let z=select(unpack4x8unorm(packed.y).x,near.w,normal.z>0.0);
        open+=weight*(square.x*x+square.y*near.x+square.z*z);
        total+=weight;
    }
    return open/max(total,0.000001);
}
// x: sky openness; y: how far to trust it (0 beyond the measured region,
// where the authored ambient stands).
fn sky_exposure_at(position:vec3<f32>,normal:vec3<f32>,surface:bool)->vec2<f32> {
    // A field may still hold the last enabled frame. Mirrors also call this
    // function, independently of the diffuse ambient path.
    if camera.shading.x<=0.0 {return vec2<f32>(0.0);}
    var open=0.0;
    var covered=0.0;
    for(var c=0;c<3;c+=1) {
        let placement=sky_placement.cascades[c];
        if placement.w<=0.0 {continue;}
        // Voxels in from the nearest face of this cascade; the outer eight
        // hand over to the next.
        let at=(position-placement.xyz)/placement.w;
        let inside=min(at,vec3<f32>(SKY_DIMS-vec3<i32>(1))-at);
        let share=(1.0-covered)*clamp((min(inside.x,min(inside.y,inside.z))-1.0)/8.0,0.0,1.0);
        if share<=0.0 {continue;}
        open+=share*sky_cascade(placement,c*SKY_DIMS.x*SKY_DIMS.y*SKY_DIMS.z,position,normal,surface);
        covered+=share;
        if covered>=1.0 {break;}
    }
    return vec2<f32>(open/max(covered,0.000001),covered);
}
// Tint and room lighting read the same field. Sample it once, and only when
// it can change this pixel's ambient term.
fn sky_ambient(position:vec3<f32>,normal:vec3<f32>,ambient:vec3<f32>,room:bool)->vec3<f32> {
    if !MODERN_SKY_SHADING || camera.shading.x<=0.0 {return ambient;}
    let enclosed=room && camera.enclosed.w>=0.5;
    let tint=lighting_mode()!=0;
    let colour=select(mix(vec3<f32>(1.0),vec3<f32>(HEMISPHERE_DOWN),-normal.y),
        mix(vec3<f32>(1.0),camera.shading.yzw,normal.y),normal.y>0.0);
    if !enclosed && (!tint || all(colour==vec3<f32>(1.0))) {return ambient;}
    let e=sky_exposure_at(position,normal,true);
    var outside=ambient;
    if tint {
        // The tint follows the sky actually seen; the authored tint stands
        // beyond the measured region (#459).
        let visibility=mix(1.0,e.x,e.y);
        outside*=mix(vec3<f32>(1.0),colour,camera.shading.x*visibility);
    }
    if !enclosed {return outside;}
    return mix(outside,camera.enclosed.rgb,e.y*(1.0-e.x));
}
