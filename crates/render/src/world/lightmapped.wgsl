// Shared by Classic and Unified, the modes that read the map's lightmaps.
// Each of them also gives `terrain_light`, `decomposed_lightmap` and
// `shaded_bake`.
fn glint_falloff(d2:f32,radius:f32)->f32 {return 1.0/(1.0+GL_QUADRATIC_ATTENUATION*d2);}
fn baked_texel(uv:vec2<f32>)->vec4<f32> {return textureSampleLevel(lightmap,clamped_exact,uv,0.0);}
// Authored water textures are daylight colours: how the live sky differs.
fn water_light_on(position:vec3<f32>,normal:vec3<f32>)->vec3<f32> {
    let live_up=max(-normalize(camera.sun_direction.xyz).y,0.0);
    let baked_up=max(-baked_sun_direction().y,0.0);
    let daylight=baked_ambient()+baked_sun_color()*baked_up;
    return select(vec3<f32>(1.0),clamp((camera.ambient.rgb+camera.sun_color.rgb*live_up)/max(daylight,vec3<f32>(0.001)),vec3<f32>(0.0),vec3<f32>(4.0)),relit());
}
fn terrain_surface_light(light_uv:vec2<f32>,position:vec3<f32>,normal:vec3<f32>)->vec3<f32> {
    let lit=terrain_light(textureSampleLevel(lightmap,tiled_exact,light_uv,0.0).rgb,position,normal);
    return lit+baked_point_light(position,normal);
}
// A surface of the map that is not a painted object.
fn baked_surface(v:VertexOut,baked:vec4<f32>)->LocalLight {
    if material[1].x==1.0 {
        let lit=decomposed_lightmap(baked.rgb,textureSample(weights0,clamped_exact,v.lightmap_uv),v.lightmap_uv,v.world_position,v.normal)
            +baked_point_light(v.world_position,v.normal);
        return LocalLight(lit,vec3<f32>(0.0));
    }
    var illumination=shaded_bake(v,baked.rgb)+baked_point_light(v.world_position,v.normal);
    // A lightmap without its decomposition: only the ambient light
    // changes with the live environment.
    if relit() {illumination=max(illumination*sky_follow()+(camera.ambient.rgb-baked_ambient())*(1.0-sky_share()),vec3<f32>(0.0));}
    return LocalLight(illumination,vec3<f32>(0.0));
}
// A terrain lightmap under the live environment: its baked sun visibility
// recovered against the map's own sun, then lit again by the live ambient
// and sun (the terrain lightmap holds nothing else).
fn relit_terrain(lightmap:vec3<f32>,position:vec3<f32>,normal:vec3<f32>)->vec3<f32> {
    let n=normal/max(length(normal),0.0001);
    let weights=vec3<f32>(0.2126,0.7152,0.0722);
    let baked_direction=baked_sun_direction();
    let baked_facing=max(dot(n,-baked_direction),0.0);
    let direct=max(lightmap-baked_ambient(),vec3<f32>(0.0));
    // Faces the bake's sun never reached say nothing: open sky.
    var baked=1.0;
    if baked_facing>0.02 {
        baked=clamp(dot(direct,weights)/max(dot(baked_sun_color(),weights)*baked_facing,0.02),0.0,1.0);
    }
    let direction=camera.sun_direction.xyz/max(length(camera.sun_direction.xyz),0.0001);
    let facing=max(dot(n,-direction),0.0);
    var sun=0.0;
    if facing>0.0 {sun=relit_sun(baked,position,n);}
    return min(ambient_at(sun)+camera.sun_color.rgb*facing*sun,vec3<f32>(1.0));
}
// The mission terrain lightmap is ambient plus sun times its baked
// visibility; the visibility is recovered from the lightmap itself, and a
// live shadow removes only the sun share that is there.
fn recovered_terrain_light(lightmap:vec3<f32>,position:vec3<f32>,normal:vec3<f32>)->vec3<f32> {
    let n=normal/max(length(normal),0.0001);
    let direction=camera.sun_direction.xyz/max(length(camera.sun_direction.xyz),0.0001);
    let facing=max(dot(n,-direction),0.0);
    let direct=max(lightmap-camera.ambient.rgb,vec3<f32>(0.0));
    if facing<=0.0 || all(direct<=vec3<f32>(0.004)) {return lightmap;}
    let weights=vec3<f32>(0.2126,0.7152,0.0722);
    let baked=clamp(dot(direct,weights)/max(dot(camera.sun_color.rgb,weights)*facing,0.02),0.0,1.0);
    let live=sun_visibility(position,n);
    return lightmap-direct*(1.0-min(1.0,live/max(baked,0.001)));
}
// An interior lightmap with its decomposition (map_lighting::decompose_sheet
// in material slot 9): RGB the static light, A the share of the sun the bake
// let through. In Unified mode a live shadow takes away only the sun the
// texel actually had, so baked shade is never darkened twice; unshadowed, the
// mission lightmap shows exactly as baked.
fn relit_decomposed_lightmap(mission:vec3<f32>,parts:vec4<f32>,uv:vec2<f32>,position:vec3<f32>,normal:vec3<f32>)->vec3<f32> {
    let n=normal/max(length(normal),0.0001);
    let direction=camera.sun_direction.xyz/max(length(camera.sun_direction.xyz),0.0001);
    let facing=max(dot(n,-direction),0.0);
    var sun=parts.a;
    if facing>0.0 {
        // A relit texel takes relit_sun outright; only the others need the
        // plain live-caster visibility, so a relit texel never pays both.
        if relit() {sun=relit_sun(parts.a,position,n);}
        else if sun>0.0 {sun=min(sun,sun_visibility(position,n));}
    }
    // The bake's own sun, which the live sun replaces.
    let baked_direction=baked_sun_direction();
    let baked_facing=max(dot(n,-baked_direction),0.0);
    // A lamp's live shadow takes away that lamp's share of the texel's
    // static light (as the map compiler lit it: no cosine), and a light
    // dimmed, recoloured or switched off at run time (`light_tint`) takes
    // away the part of its share it no longer gives. Beside the lights it
    // placed the fit is least exact and can claim more light than the
    // texel holds; there a light takes only its proportion of the fitted
    // light (with the mission ambient, which always stays), so a shadow or
    // a switched-off light is never darker than the light it really gave.
    var shaded=vec3<f32>(0.0);
    let tinted=map_lights.count.y!=0u;
    let channels=min(u32(material[1].y),24u);
    if channels>0u && (shadows.lamp_params.x>0.0 || tinted) {
        // The bake's per-texel shares (map_lighting::DynamicSheet), when the
        // material carries them: exactly the light each gave this texel, as
        // the Dynamic mode switches it.
        let seen=channel_shares(uv,channels);
        for(var c=0u;c<channels;c+=1u) {
            let i=channel_light(c);
            if i<min(map_lights.count.z,24u) {
                let light=map_lights.values[i];
                let given=light_given(light,position)*seen[c/4u][c%4u];
                var lit=1.0;
                let slot=lamp_slot(i);
                if slot>=0 {lit=lamp_lit(u32(slot),position,n);}
                shaded+=given*max(vec3<f32>(1.0)-light_tint(light)*lit,vec3<f32>(0.0));
            }
        }
        shaded=min(shaded,parts.rgb);
    } else if shadows.lamp_params.x>0.0 || tinted {
        let vis=map_visibility(position,n);
        var v=vis;
        for(var i=0u;i<min(map_lights.count.x,24u);i+=1u) {
            let slot=lamp_slot(i);
            if slot<0 && !tinted {continue;}
            let light=map_lights.values[i];
            let delta=light.position_inner.xyz-position;
            let distance=length(delta);
            let outer=light.color_outer.w;
            if vis.state==0u || distance>=outer || dot(n,delta)<=0.0 {continue;}
            let seen=light_seen(i,slot,position,n,&v);
            var lit=1.0;
            if slot>=0 {lit=lamp_lit(u32(slot),position,n);}
            if seen<=0.0 {continue;}
            let inner=light.position_inner.w;
            let share=light.color_outer.rgb*clamp((outer-distance)/max(outer-inner,0.001),0.0,1.0)*seen;
            shaded+=share*max(vec3<f32>(1.0)-light_tint(light)*lit,vec3<f32>(0.0));
        }
        if any(shaded>vec3<f32>(0.0)) {
            let total=map_light_total(position,n,vis)+baked_ambient();
            shaded=min(shaded*parts.rgb/max(total,max(parts.rgb,vec3<f32>(0.001))),parts.rgb);
        }
    }
    let baked=min(parts.rgb+baked_sun_color()*baked_facing*parts.a,vec3<f32>(1.0));
    let ambient=(camera.ambient.rgb-baked_ambient())*(1.0-sky_share());
    let live=clamp((parts.rgb-shaded)*sky_follow()+ambient+camera.sun_color.rgb*facing*sun,vec3<f32>(0.0),vec3<f32>(1.0));
    return max(mission-(baked-live),vec3<f32>(0.0));
}
// Every recovered light reaching a map surface as the map compiler lit it
// (no cosine), through the visibility volume (or a shadowed lamp's map
// faces).
fn map_light_total(position:vec3<f32>,n:vec3<f32>,visibility:MapVisibility)->vec3<f32> {
    var total=vec3<f32>(0.0);
    if visibility.state==0u {return total;}
    var vis=visibility;
    for(var i=0u;i<min(map_lights.count.x,24u);i+=1u) {
        let light=map_lights.values[i];
        let delta=light.position_inner.xyz-position;
        let distance=length(delta);
        let outer=light.color_outer.w;
        if distance>=outer || dot(n,delta)<=0.0 {continue;}
        let seen=light_seen(i,lamp_slot(i),position,n,&vis);
        if seen<=0.0 {continue;}
        let inner=light.position_inner.w;
        total+=light.color_outer.rgb*clamp((outer-distance)/max(outer-inner,0.001),0.0,1.0)*seen;
    }
    return total;
}
