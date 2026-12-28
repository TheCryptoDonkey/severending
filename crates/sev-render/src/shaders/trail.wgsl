struct TrailOut {
    @builtin(position) clip: vec4<f32>,
    // x: 0 oldest to 1 newest; y: 0 inner edge to 1 outer edge
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
}

@vertex
fn vs_trail(@location(0) pos: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) color: vec4<f32>) -> TrailOut {
    var o: TrailOut;
    o.clip = g.view_proj * vec4<f32>(pos, 1.0);
    o.uv = uv;
    o.color = color;
    return o;
}

@fragment
fn fs_trail(i: TrailOut) -> @location(0) vec4<f32> {
    let u = clamp(i.uv.x, 0.0, 1.0);
    let v = clamp(i.uv.y, 0.0, 1.0);
    // The tail thins towards the outer edge, giving a crescent.
    let inner = smoothstep(1.0 - (0.2 + 0.8 * u), 1.0, v);
    let soft = 1.0 - smoothstep(0.93, 1.0, v);
    let body = inner * inner * soft * u * u * (3.0 - 2.0 * u);
    let edge = smoothstep(0.80, 0.94, v) * soft * smoothstep(0.05, 0.9, u);
    let hot = clamp(edge * u * u + pow(u, 8.0) * inner, 0.0, 1.0);
    let col = mix(i.color.rgb, vec3<f32>(1.0, 0.98, 0.95), hot);
    let strength = (body * 0.85 + edge * 1.25 + hot * 0.9) * i.color.a;
    return vec4<f32>(col * strength, 0.0);
}
