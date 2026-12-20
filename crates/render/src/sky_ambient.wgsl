// Sky-tinted ambient (camera.shading, Unified and Dynamic only): faces turned
// up take the ambient light in the sky's colour at the same brightness, faces
// turned down a darker one, level faces the flat ambient unchanged. Nothing
// gets brighter, so enclosed rooms stay as dark as before. `normal` is unit
// length.
override MODERN_SKY_SHADING:bool=false;
const HEMISPHERE_DOWN:f32=0.75;
struct SkyExposure {
    matrices:array<mat4x4<f32>,9>, directions:array<vec4<f32>,9>,
    centre:vec4<f32>, params:vec4<f32>,
};
@group(0) @binding(19) var<storage,read> sky_depths:array<f32>;
@group(0) @binding(20) var<uniform> sky_exposure:SkyExposure;
// Cosine-weighted visibility of the upper hemisphere, independent of sun
// direction. Preserve authored ambient beyond this view's measured region.
fn sky_exposure_at(position:vec3<f32>,normal:vec3<f32>,surface:bool)->vec2<f32> {
    // An allocated field may still hold the last enabled frame. Mirrors
    // also call this function, independently of the diffuse ambient path.
    if camera.shading.x<=0.0 || sky_exposure.params.z<0.5 {return vec2<f32>(0.0);}
    // The nine projectors each reach RADIUS*sqrt(3) laterally, so every
    // direction sees the point while its distance from the centre stays
    // inside that span; fade across the last stretch, where taps would
    // clamp at the map edges. A Chebyshev box at 0.65/0.85 of RADIUS cut
    // the measured region two thirds inside the coverage the maps hold
    // (issue #459's square rode its edge), leaving rooms beyond it
    // unmeasured to fade the wrong way.
    let distance=length(position-sky_exposure.centre.xyz);
    let fade=1.0-smoothstep(sky_exposure.centre.w*1.4722,sky_exposure.centre.w*1.7321,distance);
    if fade<=0.0 {return vec2<f32>(0.0);}
    let size=i32(sky_exposure.params.x);
    // A small world-space normal offset avoids self occlusion without moving
    // a receiver across thin walls or using view-dependent depth.
    let p=position+normal*0.025;
    // A tap only counts as cover when the stored surface sits a world unit
    // nearer the projector than the receiver plane. The map cannot tell
    // "above me" from "beside me": a plate seam one step up stores the
    // taller neighbour's top in the straddling texel, and a ring projector
    // looking across the receiver's own plane at 30 degrees compares the
    // receiver with the ground it lies on - both flip a lone tap on one
    // texel of contour. A course of brick is a world unit, so seam steps
    // and self-depth residuals stop counting while a roof or gantry a
    // course up still occludes. Depth spans reach+span over the ortho
    // range and params.w precombines the lateral texel scale with
    // 1/(reach+span), so one world unit of depth is
    // params.w * size / (6 * radius^2), the span being radius * sqrt(3).
    let slack=sky_exposure.params.w*f32(size)/(6.0*sky_exposure.centre.w*sky_exposure.centre.w);
    var open=0.0;
    var weight=0.0;
    for(var i=0u;i<9u;i+=1u) {
        let projector=sky_exposure.matrices[i];
        let clip=projector*vec4<f32>(p,1.0);
        // Compare each bilinear tap at the depth of the receiver plane
        // there. A constant normal bias alone puts half of a sloping floor
        // behind its own depth. A reflection direction defines no plane.
        var slope=vec2<f32>(0.0);
        if surface {
            let facing=dot(normal,sky_exposure.directions[i].xyz);
            let projected=(projector*vec4<f32>(normal,0.0)).xy;
            let scale=sky_exposure.params.w*sign(facing)/max(abs(facing),0.1);
            slope=projected*vec2<f32>(scale,-scale);
        }
        let uv=clip.xy*vec2<f32>(0.5,-0.5)+vec2<f32>(0.5);
        let pixel=uv*f32(size)-vec2<f32>(0.5);
        let base=vec2<i32>(floor(pixel));
        let part=fract(pixel);
        let share=sky_exposure.directions[i].y;
        var seen=0.0;
        var pj=-1.0;
        for(var y=0;y<2;y+=1) {for(var x=0;x<2;x+=1) {
            let at=clamp(base+vec2<i32>(x,y),vec2<i32>(0),vec2<i32>(size-1));
            let index=i*u32(size*size)+u32(at.y*size+at.x);
            let depth=clip.z+dot(slope,vec2<f32>(at)-pixel);
            let tap=select(0.0,1.0,depth-slack<=sky_depths[index]+0.000001);
            pj=max(pj,depth-sky_depths[index]);
            let wx=select(1.0-part.x,part.x,x==1);
            let wy=select(1.0-part.y,part.y,y==1);
            seen+=tap*wx*wy;
        }}
        // The column verdict answers "is cover above this texel", but a
        // bin's weight stands for a cone of directions: a gantry one brick
        // wide, ten units up, crosses the zenith column and the two rings
        // that run along it while shading only a few percent of the dome,
        // so a lone blocked tap charges the whole bin and paints a warm
        // band across lit ground under it (the Sand Castle's catwalk: e.x
        // 0.6 for ~5% of cover). When any tap reads cover, average the
        // same verdict over the cone's footprint on the map - a disc of
        // radius (path length to that cover) * tan(half-angle), 30 degrees
        // for the zenith cap and 22.5 for a ring's azimuth wedge - so thin
        // cover costs its solid angle while a roof that fills the footprint
        // still costs the bin whole. The slack keeps sub-texel seams from
        // triggering the sweep, which could not resolve them anyway.
        if seen<1.0 {
            let rs=6.0*sky_exposure.centre.w*sky_exposure.centre.w/(sky_exposure.params.x*sky_exposure.params.w);
            // The footprint slides across the cover's own texel pattern as
            // the receiver moves, so the tap fraction steps at that period -
            // the bands beside the footprint. A wider footprint averages the
            // pattern toward its mean coverage for the same tap count: the
            // steps become one smooth dip instead of parallel ripples.
            let rho=pj*rs*select(0.4142136,0.5773503,i==0)*2.5/sky_exposure.params.y;
            var ring_open=0.0;
            let offs=array<vec2<f32>,4>(vec2<f32>(rho,0.0),vec2<f32>(-rho,0.0),vec2<f32>(0.0,rho),vec2<f32>(0.0,-rho));
            for(var k=0u;k<4u;k+=1u) {
                let at=clamp(vec2<i32>(floor(pixel+offs[k])),vec2<i32>(0),vec2<i32>(size-1));
                let dq=clip.z+dot(slope,vec2<f32>(at)-pixel);
                ring_open+=select(0.0,1.0,dq-slack<=sky_depths[i*u32(size*size)+u32(at.y*size+at.x)]+0.000001);
            }
            var swept=1.0;
            if ring_open==0.0 {
                // Cover reaches every extreme: the disc is full, as before.
                swept=0.0;
            } else {
                var disc_open=0.0;
                var disc_total=0.0;
                let spacing=rho/3.0;
                for(var a=-3;a<=3;a+=1) {for(var b=-3;b<=3;b+=1) {
                    if f32(a*a+b*b)>9.0 {continue;}
                    let at=clamp(vec2<i32>(floor(pixel+vec2<f32>(f32(a),f32(b))*spacing)),vec2<i32>(0),vec2<i32>(size-1));
                    let dq=clip.z+dot(slope,vec2<f32>(at)-pixel);
                    disc_total+=1.0;
                    disc_open+=select(0.0,1.0,dq-slack<=sky_depths[i*u32(size*size)+u32(at.y*size+at.x)]+0.000001);
                }}
                swept=disc_open/disc_total;
            }
            // Blend by the column's bilinear deficit so handing over from the
            // column verdict to the disc is continuous: the deficit goes to
            // zero exactly where the disc is about to fade back to open, so
            // the switch cannot step. Swapping the estimators outright left a
            // full-bin jump on the texel contour around every cover edge -
            // one-pixel warm hairlines along the catwalk's footprint at every
            // sun angle, the column verdict 0.98 just outside and the disc
            // 0.86 just inside. A roof keeps its deficit of one and stays
            // fully blocked; open ground keeps its zero and pays no taps.
            seen=mix(1.0,swept,1.0-seen);
        }
        open+=seen*share;
        weight+=share;
    }
    return vec2<f32>(open/max(weight,0.0001),fade);
}
// Tint and room lighting use the same nine projectors. Sample them once,
// and only when they can change this pixel's ambient term.
fn sky_ambient(position:vec3<f32>,normal:vec3<f32>,ambient:vec3<f32>,room:bool)->vec3<f32> {
    if !MODERN_SKY_SHADING || camera.shading.x<=0.0 || sky_exposure.params.z<0.5 {return ambient;}
    let enclosed=room && camera.enclosed.w>=0.5;
    let tint=camera.shading.x>0.0 && lighting_mode()!=0;
    let colour=select(mix(vec3<f32>(1.0),vec3<f32>(HEMISPHERE_DOWN),-normal.y),
        mix(vec3<f32>(1.0),camera.shading.yzw,normal.y),normal.y>0.0);
    if !enclosed && (!tint || all(colour==vec3<f32>(1.0))) {return ambient;}
    var e=sky_exposure_at(position,normal,true);
    var outside=ambient;
    if tint {
        // Preserve the authored tint beyond coverage (#459). Cube measured
        // openness so a window or doorway doesn't tint a whole room.
        let visibility=mix(1.0,e.x*e.x*e.x,e.y);
        outside*=mix(vec3<f32>(1.0),colour,camera.shading.x*visibility);
    }
    if !enclosed {return outside;}
    return mix(outside,camera.enclosed.rgb,e.y*(1.0-e.x));
}
