// Unified (map_lighting.rs): the map's own model. Sun where the map's
// geometry and live casters let it through, the recovered lights through
// their visibility, and highlights on objects.
fn terrain_light(lightmap:vec3<f32>,position:vec3<f32>,normal:vec3<f32>)->vec3<f32> {
    if relit() {return relit_terrain(lightmap,position,normal);}
    return recovered_terrain_light(lightmap,position,normal);
}
fn decomposed_lightmap(mission:vec3<f32>,parts:vec4<f32>,uv:vec2<f32>,position:vec3<f32>,normal:vec3<f32>)->vec3<f32> {
    return relit_decomposed_lightmap(mission,parts,uv,position,normal);
}
// A lightmap shaded through both layers, as bricks and models are: the
// casters and the map's own geometry (the map layer), so a distant surface
// keeps its sun shadow at the last cascade's coarse texel size.
fn shaded_bake(v:VertexOut,baked:vec3<f32>)->vec3<f32> {
    let vis=map_visibility(v.world_position,v.normal);
    let reach=object_sun(v.world_position,v.normal,vis);
    return baked*mix(lightmap_shade(),1.0,reach);
}
fn painted_light(v:VertexOut,normal:vec3<f32>,live_normal:vec3<f32>,facing:f32,strength:f32)->Painted {
    // The light the fit leaves over is the residual volume bound here.
    let vis=map_visibility(v.world_position,normal);
    var sun_share=0.0;
    if facing>0.0 {sun_share=object_sun(v.world_position,normal,vis);}
    let sun=facing*sun_share;
    let local=map_light_sum(v.world_position,normal,vis,true,SPECULAR_POWER);
    let illumination=sky_ambient(v.world_position,normal,ambient_at(sun_share),false)+camera.sun_color.rgb*sun+local.diffuse*strength
        +baked_surroundings(v.world_position,v.normal)
        +object_point_light(v)*strength;
    let toward_eye=normalize(camera.eye.xyz-v.world_position);
    let sun_toward=-camera.sun_direction.xyz/max(length(camera.sun_direction.xyz),0.0001);
    let specular=(camera.sun_color.rgb*sun_share*select(0.0,highlight(normal,sun_toward,toward_eye),facing>0.0)
        +local.specular)*SPECULAR_STRENGTH;
    return Painted(illumination,specular,sun_share);
}
fn sun_visibility_at(position:vec3<f32>,normal:vec3<f32>)->MapVisibility {return map_visibility(position,normal);}
fn reached_sun(position:vec3<f32>,normal:vec3<f32>,vis:MapVisibility)->f32 {return object_sun(position,normal,vis);}
fn physical_diffuse(v:VertexOut,n:vec3<f32>)->vec3<f32> {
    let p=v.world_position;
    let toward_sun=-camera.sun_direction.xyz/max(length(camera.sun_direction.xyz),0.0001);
    let facing=max(dot(n,toward_sun),0.0);
    let vis=map_visibility(p,n);
    var share=0.0;
    if facing>0.0 {share=object_sun(p,n,vis);}
    let local=map_light_sum(p,n,vis,true,SPECULAR_POWER);
    return ambient_at(share)+camera.sun_color.rgb*facing*share+local.diffuse
        +baked_surroundings(p,v.normal)+object_point_light(v);
}
// `power` sharpens the highlights (SPECULAR_POWER for painted surfaces).
fn map_light_sum(position:vec3<f32>,normal:vec3<f32>,visibility:MapVisibility,lambert:bool,power:f32)->LocalLight {
    var out=LocalLight(vec3<f32>(0.0),vec3<f32>(0.0));
    if visibility.state==0u {return out;}
    var vis=visibility;
    let n=normal/max(length(normal),0.0001);
    let toward_eye=normalize(camera.eye.xyz-position);
    for(var i=0u;i<min(map_lights.count.x,24u);i+=1u) {
        let light=map_lights.values[i];
        let delta=light.position_inner.xyz-position;
        let distance=length(delta);
        let outer=light.color_outer.w;
        if distance>=outer || dot(n,delta)<=0.0 {continue;}
        // A shadowed lamp's reach comes from its own faces: the map's walls,
        // then the casters.
        let slot=lamp_slot(i);
        var seen=light_seen(i,slot,position,n,&vis);
        if slot>=0 {seen*=lamp_lit(u32(slot),position,n);}
        if seen<=0.0 {continue;}
        let inner=light.position_inner.w;
        let light_rgb=light.color_outer.rgb*light_tint(light)*clamp((outer-distance)/max(outer-inner,0.001),0.0,1.0)*seen;
        out.diffuse+=light_rgb*select(1.0,LAMBERT_FLOOR+(1.0-LAMBERT_FLOOR)*dot(n,delta)/max(distance,0.0001),lambert);
        out.specular+=light_rgb*glint(n,delta/max(distance,0.0001),toward_eye,power);
    }
    return out;
}
