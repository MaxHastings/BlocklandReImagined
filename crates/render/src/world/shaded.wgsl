// Shared by Unified and Dynamic, which light objects from the map's own
// lights. Each gives `map_light_sum`, `reached_sun` and `sun_visibility_at`.
fn map_glint(position:vec3<f32>,normal:vec3<f32>,power:f32)->vec3<f32> {
    return map_light_sum(position,normal,sun_visibility_at(position,normal),true,power).specular;
}
// The sun and the map's lights mirrored in a metal or physical surface.
fn direct_highlights(radiance:vec3<f32>,position:vec3<f32>,n:vec3<f32>,e:vec3<f32>,alpha:f32,f0:vec3<f32>,sun_rgb:vec3<f32>)->vec3<f32> {
    var out=radiance;
    let toward_sun=-(camera.sun_direction.xyz/max(length(camera.sun_direction.xyz),0.0001));
    let vis=sun_visibility_at(position,n);
    var share=0.0;
    if dot(n,toward_sun)>0.0 {share=reached_sun(position,n,vis);}
    out+=sun_rgb*ggx_light(n,toward_sun,e,alpha,f0)*share;
    // The map's lights as Blinn-Phong lobes of matching width, normalised.
    let power=clamp(2.0/(alpha*alpha)-2.0,4.0,4096.0);
    let local=map_light_sum(position,n,vis,false,power);
    out+=linear_color(min(local.specular,vec3<f32>(1.0)))*f0*(power+8.0)/(8.0*PI);
    return out;
}
