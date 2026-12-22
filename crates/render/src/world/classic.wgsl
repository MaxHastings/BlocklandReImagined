// Classic, the v20 look: baked maps, sun-lit bricks, and live shadows that
// darken lightmaps by a fixed share.
fn terrain_light(lightmap:vec3<f32>,position:vec3<f32>,normal:vec3<f32>)->vec3<f32> {
    if relit() {return relit_terrain(lightmap,position,normal);}
    return shadowed_lightmap(lightmap,position,normal);
}
fn decomposed_lightmap(mission:vec3<f32>,parts:vec4<f32>,uv:vec2<f32>,position:vec3<f32>,normal:vec3<f32>)->vec3<f32> {
    if !relit() {return shadowed_lightmap(mission,position,normal);}
    return relit_decomposed_lightmap(mission,parts,uv,position,normal);
}
fn shaded_bake(v:VertexOut,baked:vec3<f32>)->vec3<f32> {
    return shadowed_lightmap(baked,v.world_position,v.normal);
}
// Interior lights exist only in lightmaps: the brighter of the sun and that
// baked light, so dark maps' lamps light players and bricks.
fn painted_light(v:VertexOut,normal:vec3<f32>,live_normal:vec3<f32>,facing:f32,strength:f32)->Painted {
    var reach=0.0;
    var sun=0.0;
    var share=0.0;
    if facing>0.0 {reach=sun_visibility(v.world_position,normal);sun=facing*reach;share=reach;}
    let illumination=max(ambient_at(reach)+camera.sun_color.rgb*sun,baked_surroundings(v.world_position,v.normal))
        +object_point_light(v)*strength;
    return Painted(illumination,vec3<f32>(0.0),share);
}
fn map_glint(position:vec3<f32>,normal:vec3<f32>,power:f32)->vec3<f32> {return vec3<f32>(0.0);}
fn direct_highlights(radiance:vec3<f32>,position:vec3<f32>,n:vec3<f32>,e:vec3<f32>,alpha:f32,f0:vec3<f32>,sun_rgb:vec3<f32>)->vec3<f32> {
    let toward_sun=-(camera.sun_direction.xyz/max(length(camera.sun_direction.xyz),0.0001));
    return radiance+sun_rgb*ggx_light(n,toward_sun,e,alpha,f0)*sun_visibility(position,n);
}
fn physical_diffuse(v:VertexOut,n:vec3<f32>)->vec3<f32> {
    let p=v.world_position;
    let toward_sun=-camera.sun_direction.xyz/max(length(camera.sun_direction.xyz),0.0001);
    let facing=max(dot(n,toward_sun),0.0);
    var reach=0.0;
    if facing>0.0 {reach=sun_visibility(p,n);}
    return max(ambient_at(reach)+camera.sun_color.rgb*facing*reach,baked_surroundings(p,v.normal))+object_point_light(v);
}
