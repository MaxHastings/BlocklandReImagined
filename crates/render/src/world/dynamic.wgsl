// Dynamic: independent live illumination and current geometry shadows on
// every surface. No lightmap or baked visibility is read.
fn glint_falloff(d2:f32,radius:f32)->f32 {
    let fade=max(1.0-sqrt(d2)/max(radius,0.0001),0.0);
    return fade*fade;
}
fn baked_texel(uv:vec2<f32>)->vec4<f32> {return vec4<f32>(1.0);}
fn water_light_on(position:vec3<f32>,normal:vec3<f32>)->vec3<f32> {
    return dynamic_illumination(position,normal).diffuse+point_illumination(position,normal);
}
fn terrain_surface_light(light_uv:vec2<f32>,position:vec3<f32>,normal:vec3<f32>)->vec3<f32> {
    let lit=dynamic_illumination(position,normal).diffuse;
    return lit+map_surface_point_light(position,normal,lit);
}
fn baked_surface(v:VertexOut,baked:vec4<f32>)->LocalLight {
    let live=dynamic_illumination(v.world_position,v.normal);
    return LocalLight(live.diffuse+map_surface_point_light(v.world_position,v.normal,live.diffuse),live.specular);
}
fn painted_light(v:VertexOut,normal:vec3<f32>,live_normal:vec3<f32>,facing:f32,strength:f32)->Painted {
    let sun=dynamic_sun(v.world_position,live_normal/max(length(live_normal),0.0001));
    let live=dynamic_illumination_lit(v.world_position,live_normal,sun);
    return Painted(live.diffuse+map_surface_point_light(v.world_position,live_normal,live.diffuse)*strength,live.specular,sun);
}
fn map_light_sum(position:vec3<f32>,normal:vec3<f32>,visibility:MapVisibility,lambert:bool,power:f32)->LocalLight {
    return dynamic_light_sum(position,normal,power);
}
// Nothing baked: the highlights read no visibility volume.
fn sun_visibility_at(position:vec3<f32>,normal:vec3<f32>)->MapVisibility {
    return MapVisibility(vec4<f32>(1.0,0.0,0.0,0.0),vec4<f32>(0.0),vec3<f32>(0.0),0u);
}
fn reached_sun(position:vec3<f32>,normal:vec3<f32>,vis:MapVisibility)->f32 {return dynamic_sun(position,normal);}
fn physical_diffuse(v:VertexOut,n:vec3<f32>)->vec3<f32> {
    let live=dynamic_illumination(v.world_position,n).diffuse;
    return live+map_surface_point_light(v.world_position,n,live);
}
// The point lights on a map surface in Dynamic, which reads no lightmap. The
// overflow lights are drawn unshadowed, so in a hall of many lamps their sum
// shines through every wall and whites the surfaces out. Where the map's baked
// room light (`volume`, which has the map's own shadows) covers the surface,
// they add only what that light holds beyond the light already summed
// (`lit`); without it they add as they are.
fn map_surface_point_light(position:vec3<f32>,normal:vec3<f32>,lit:vec3<f32>)->vec3<f32> {
    let sums=point_sums(position,normal);
    let room=room_light(position,normal);
    if room.w<0.5 {return sums.others+sums.overflow;}
    return sums.others+min(sums.overflow,max(room.rgb-(lit+sums.others),vec3<f32>(0.0)));
}
// The Dynamic lighting path's sun: the same unified PCSS pass over live
// casters and the map layer as object_sun takes, with no visibility volume -
// past the bounded cascade range it fades to unshadowed, never old masks.
fn dynamic_sun(position:vec3<f32>,normal:vec3<f32>)->f32 {
    // A face turned from the sun gets no direct light, and its sun share only
    // tints its ambient: it takes the plain filters (scene_sun_unlit_face).
    let n=normal/max(length(normal),0.0001);
    let toward=-camera.sun_direction.xyz/max(length(camera.sun_direction.xyz),0.0001);
    if dot(n,toward)<=0.0 {return scene_sun_unlit_face(position,normal,1.0);}
    return scene_sun(position,normal,1.0);
}
// Descriptors plus current geometry cubes: no legacy visibility input exists
// in this function. Uniform ambient approximates unreconstructed indirect light.
fn dynamic_light_sum(position:vec3<f32>,normal:vec3<f32>,power:f32)->LocalLight {
    var out=LocalLight(vec3<f32>(0.0),vec3<f32>(0.0));
    let n=normal/max(length(normal),0.0001);
    let eye=normalize(camera.eye.xyz-position);
    for(var i=0u;i<min(map_lights.count.x,24u);i+=1u) {
        let light=map_lights.values[i];
        let delta=light.position_inner.xyz-position;
        let distance=length(delta);
        let facing=max(dot(n,delta)/max(distance,0.0001),0.0);
        if distance>=light.color_outer.w || facing<=0.0 {continue;}
        var seen=1.0;
        if shadows.params.x>0.0 {
            let cube=cube_seen(i,position,n);
            // A first-use cube has no geometry result yet. Keep the current
            // lamp explicitly unshadowed instead of converting -1 to darkness.
            // Geometry refreshes reuse only previously rendered runtime cubes.
            if cube>=0.0 {seen=cube;}
        }
        let slot=lamp_slot(i);
        if slot>=0 {seen*=lamp_lit(u32(slot),position,n);}
        let rgb=light_given(light,position)*light_tint(light)*seen;
        out.diffuse+=rgb*facing;
        out.specular+=rgb*glint(n,delta/max(distance,0.0001),eye,power);
    }
    return out;
}
fn dynamic_illumination(position:vec3<f32>,normal:vec3<f32>)->LocalLight {
    let n=normal/max(length(normal),0.0001);
    return dynamic_illumination_lit(position,normal,dynamic_sun(position,n));
}
// dynamic_illumination for a sun share the caller already evaluated at the
// same position and normal.
fn dynamic_illumination_lit(position:vec3<f32>,normal:vec3<f32>,sun:f32)->LocalLight {
    let n=normal/max(length(normal),0.0001);
    let toward=-camera.sun_direction.xyz/max(length(camera.sun_direction.xyz),0.0001);
    let facing=max(dot(n,toward),0.0);
    let local=dynamic_light_sum(position,n,SPECULAR_POWER);
    let eye=normalize(camera.eye.xyz-position);
    return LocalLight(sky_ambient(position,n,ambient_at(sun),true)+camera.sun_color.rgb*facing*sun+local.diffuse,
        (camera.sun_color.rgb*sun*select(0.0,highlight(n,toward,eye),facing>0.0)+local.specular)*SPECULAR_STRENGTH);
}
