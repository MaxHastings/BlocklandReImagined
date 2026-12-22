// Sky-tinted ambient (camera.shading, Unified and Dynamic only): faces turned
// up take the ambient light in the sky's colour at the same brightness, faces
// turned down a darker one, level faces the flat ambient unchanged. Nothing
// gets brighter, so enclosed rooms stay as dark as before. `normal` is unit
// length.
const HEMISPHERE_DOWN:f32=0.75;
// The field `sky_visibility.rs` builds: per cascade the position of voxel
// zero and the voxel spacing (zero: nothing to read yet), finest first.
struct SkyVisibility {cascades:array<vec4<f32>,3>,};
@group(0) @binding(19) var<storage,read> sky_field:array<u32>;
@group(0) @binding(20) var<uniform> sky_placement:SkyVisibility;
const SKY_DIMS=vec3<i32>(128,64,128);
// How far off a surface its receiver stands, in world units: clear of the
// coarsest crossing's rounding.
const SKY_CLEARANCE:f32=0.05;
// The say of a voxel judged by its own lines alone, beside one no wall cuts
// off: it only shows where there is none.
const SKY_FALLBACK:f32=0.001953125;
// What the lattice lines along `axis` around a cell say stands between
// `receiver` (in voxels) and the cell's two voxel planes. `plane` (x the
// lower, y the upper): how far a surface spanning the cell cuts that plane
// off, 1 once lines holding half the cell's weight meet it, so a wall does
// and something clipping one corner barely counts. `lines`: bit
// 2*line+side, set where that line meets a surface before that side's plane.
// The receiver is within half a voxel of the cell, so three edges a line
// reach it from either plane; the tests are written without inner loops
// because FXC, which inlines this many times over, would unroll them.
struct SkyCut {plane:vec2<f32>,lines:u32,};
// The nearest and farthest crossing of the edge of `voxel` along `axis`, in
// voxels along it; far outside the field where there is none.
fn sky_edge(first:i32,axis:i32,voxel:vec3<i32>)->vec2<f32> {
    let word=(first+voxel.x+SKY_DIMS.x*(voxel.y+SKY_DIMS.y*voxel.z))*3;
    let low=unpack4x8unorm(sky_field[word+1]);
    let high=unpack4x8unorm(sky_field[word+2]);
    var edge=low.yz;
    if axis==1 {edge=vec2<f32>(low.w,high.x);}
    if axis==2 {edge=high.yz;}
    // 255 (read as 1) marks no crossing.
    let at=dot(vec3<f32>(voxel),vec3<f32>(f32(axis==0),f32(axis==1),f32(axis==2)));
    return select(vec2<f32>(at)+edge*(255.0/254.0),vec2<f32>(-1000.0),edge>=vec2<f32>(1.0));
}
fn sky_cut(first:i32,axis:i32,base:vec3<i32>,part:vec3<f32>,receiver:vec3<f32>)->SkyCut {
    let u=(axis+1)%3;
    let v=(axis+2)%3;
    let one=vec3<i32>(i32(axis==0),i32(axis==1),i32(axis==2));
    let at=receiver[axis];
    let lower=f32(base[axis]);
    // Strictly between the receiver and each of the two planes.
    let low=min(vec2<f32>(at),vec2<f32>(lower,lower+1.0));
    let high=max(vec2<f32>(at),vec2<f32>(lower,lower+1.0));
    var cut=SkyCut(vec2<f32>(0.0),0u);
    for(var line=0;line<4;line+=1) {
        let du=line&1;
        let dv=line>>1;
        let share=select(1.0-part[u],part[u],du==1)*select(1.0-part[v],part[v],dv==1);
        // Stepped by vectors, not stored by index: FXC cannot do the latter.
        let corner=base+du*vec3<i32>(one.z,one.x,one.y)+dv*vec3<i32>(one.y,one.z,one.x);
        let top=SKY_DIMS-vec3<i32>(1);
        let a=sky_edge(first,axis,clamp(corner-one,vec3<i32>(0),top));
        let b=sky_edge(first,axis,corner);
        let c=sky_edge(first,axis,min(corner+one,top));
        let near=vec3<f32>(a.x,b.x,c.x);
        let far=vec3<f32>(a.y,b.y,c.y);
        let hit=vec2<bool>(
            any(((near>vec3<f32>(low.x)) & (near<vec3<f32>(high.x))) | ((far>vec3<f32>(low.x)) & (far<vec3<f32>(high.x)))),
            any(((near>vec3<f32>(low.y)) & (near<vec3<f32>(high.y))) | ((far>vec3<f32>(low.y)) & (far<vec3<f32>(high.y)))),
        );
        cut.plane+=share*vec2<f32>(hit);
        cut.lines|=(u32(hit.x)|(u32(hit.y)<<1u))<<u32(2*line);
    }
    cut.plane=min(cut.plane*2.0,vec2<f32>(1.0));
    return cut;
}
// Whether the line through a voxel (`line` of its axis, `side` of the cell)
// reaches the receiver: 1 if so.
fn sky_clear(cut:SkyCut,line:i32,side:i32)->f32 {
    return 1.0-f32((cut.lines>>u32(2*line+side))&1u);
}
// How open the sky is at `position` for a face turned `normal`, from the
// eight voxels around a point just off the face. A voxel a wall cuts off is
// left out, so walls of any thickness keep the two sides apart. Where that
// leaves nothing (crowded geometry, which no one plane describes), each voxel
// is judged by its own three lines; a place none of them reaches reads closed.
fn sky_cascade(placement:vec4<f32>,first:i32,position:vec3<f32>,normal:vec3<f32>,surface:bool)->f32 {
    let spacing=placement.w;
    let at=(position+normal*spacing*0.5-placement.xyz)/spacing;
    let base=clamp(vec3<i32>(floor(at)),vec3<i32>(0),SKY_DIMS-vec3<i32>(2));
    let part=clamp(at-vec3<f32>(base),vec3<f32>(0.0),vec3<f32>(1.0));
    // A surface is looked at from just off itself, so it never blocks itself.
    let receiver=(position+normal*select(0.0,SKY_CLEARANCE,surface)-placement.xyz)/spacing;
    let x_cut=sky_cut(first,0,base,part,receiver);
    let y_cut=sky_cut(first,1,base,part,receiver);
    let z_cut=sky_cut(first,2,base,part,receiver);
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
        let walls=(1.0-x_cut.plane[corner.x])*(1.0-y_cut.plane[corner.y])*(1.0-z_cut.plane[corner.z]);
        // The voxel's own lines: (y,z) along x, (z,x) along y, (x,y) along z.
        let own=sky_clear(x_cut,corner.y+2*corner.z,corner.x)
            *sky_clear(y_cut,corner.z+2*corner.x,corner.y)
            *sky_clear(z_cut,corner.x+2*corner.y,corner.z);
        weight*=walls+own*SKY_FALLBACK;
        if surface {
            let height=dot(placement.xyz+vec3<f32>(voxel)*spacing-position,normal)/spacing;
            weight*=clamp(height*8.0,0.0001,1.0);
        }
        let word=(first+voxel.x+SKY_DIMS.x*(voxel.y+SKY_DIMS.y*voxel.z))*3;
        let near=unpack4x8unorm(sky_field[word]);
        let x=select(near.z,near.y,normal.x>0.0);
        let z=select(unpack4x8unorm(sky_field[word+1]).x,near.w,normal.z>0.0);
        open+=weight*(square.x*x+square.y*near.x+square.z*z);
        total+=weight;
    }
    // Only a sliver of the cell in sight counts for only a sliver.
    return open/max(total,SKY_FALLBACK*0.03125);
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
    if camera.shading.x<=0.0 {return ambient;}
    let enclosed=room && camera.enclosed.w>=0.5;
    let colour=select(mix(vec3<f32>(1.0),vec3<f32>(HEMISPHERE_DOWN),-normal.y),
        mix(vec3<f32>(1.0),camera.shading.yzw,normal.y),normal.y>0.0);
    if !enclosed && all(colour==vec3<f32>(1.0)) {return ambient;}
    let e=sky_exposure_at(position,normal,true);
    var outside=ambient;
    // The tint follows the sky actually seen; the authored tint stands
    // beyond the measured region (#459).
    let visibility=mix(1.0,e.x,e.y);
    outside*=mix(vec3<f32>(1.0),colour,camera.shading.x*visibility);
    if !enclosed {return outside;}
    return mix(outside,camera.enclosed.rgb,e.y*(1.0-e.x));
}
// What a mirror sees along `r` with no probe to ask: the sky where it is
// open overhead, the room's own ambient where something covers it.
fn covered_sky_along(position:vec3<f32>,r:vec3<f32>)->vec3<f32> {
    let sky=sky_along(r);
    let e=sky_exposure_at(position,r,false);
    let room=linear_color(clamp(select(camera.ambient.rgb,camera.enclosed.rgb,camera.enclosed.w>=0.5),vec3<f32>(0.0),vec3<f32>(1.0)));
    return mix(sky,room,e.y*(1.0-e.x));
}
