// Soft Shading off: no sky field is read.
fn sky_ambient(position:vec3<f32>,normal:vec3<f32>,ambient:vec3<f32>,room:bool)->vec3<f32> {return ambient;}
fn covered_sky_along(position:vec3<f32>,r:vec3<f32>)->vec3<f32> {return sky_along(r);}
