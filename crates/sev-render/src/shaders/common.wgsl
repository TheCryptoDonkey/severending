struct Globals {
    view_proj: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    // xyz eye, w time
    eye: vec4<f32>,
    // xyz towards the key light, w 1 when the shadow map is live
    key_dir: vec4<f32>,
    cam_right: vec4<f32>,
    cam_up: vec4<f32>,
    // light map: xy world min, zw one over size
    map: vec4<f32>,
    // xy play half extents, z shadow texel size in uv
    area: vec4<f32>,
    // aspect, height of one metre a metre away, then the narrowest and widest outline, in half screen heights
    frame: vec4<f32>,
    // xyz the middle of the hero's body
    hero: vec4<f32>,
    // the light of the hour: key, sky (w: strength of the lanterns), bounce, haze and the rim of figures
    key: vec4<f32>,
    sky: vec4<f32>,
    bounce: vec4<f32>,
    haze: vec4<f32>,
    rim: vec4<f32>,
    // see FINISH in renderer.rs
    finish: array<vec4<f32>, 10>,
    point_pos: array<vec4<f32>, 8>,
    point_col: array<vec4<f32>, 8>,
    // Outfit colours over the painted ones, see outfits.rs
    cloth: array<vec4<f32>, 72>,
    // the bathhouse: how thick the steam is in each quarter
    steam: vec4<f32>,
}

@group(0) @binding(0) var<uniform> g: Globals;

fn ign(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}
