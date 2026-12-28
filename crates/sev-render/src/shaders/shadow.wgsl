@vertex
fn vs_shadow(
    @location(0) pos: vec3<f32>,
    @location(3) r0: vec4<f32>,
    @location(4) r1: vec4<f32>,
    @location(5) r2: vec4<f32>,
) -> @builtin(position) vec4<f32> {
    let p = vec4<f32>(pos, 1.0);
    return g.light_vp * vec4<f32>(dot(r0, p), dot(r1, p), dot(r2, p), 1.0);
}
