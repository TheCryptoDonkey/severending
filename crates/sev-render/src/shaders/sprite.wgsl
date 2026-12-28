struct SpriteOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) p: vec2<f32>,
    @location(1) color: vec4<f32>,
    // shape, additive
    @location(2) kind: vec2<f32>,
}

@vertex
fn vs_sprite(
    @builtin(vertex_index) vi: u32,
    @location(0) pos_size: vec4<f32>,
    @location(1) color: vec4<f32>,
    // rotation, shape, additive
    @location(2) state: vec4<f32>,
) -> SpriteOut {
    let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u)) * 2.0 - 1.0;
    let s = sin(state.x);
    let c = cos(state.x);
    let turned = vec2<f32>(c * corner.x - s * corner.y, s * corner.x + c * corner.y) * (pos_size.w * 0.5);
    let world = pos_size.xyz + g.cam_right.xyz * turned.x + g.cam_up.xyz * turned.y;
    var o: SpriteOut;
    o.clip = g.view_proj * vec4<f32>(world, 1.0);
    o.p = corner;
    o.color = color;
    o.kind = state.yz;
    return o;
}

fn star(p: vec2<f32>) -> f32 {
    let k1 = vec2<f32>(0.809017, -0.587785);
    let k2 = vec2<f32>(-k1.x, k1.y);
    var q = vec2<f32>(abs(p.x), p.y);
    q -= 2.0 * max(dot(k1, q), 0.0) * k1;
    q -= 2.0 * max(dot(k2, q), 0.0) * k2;
    q.x = abs(q.x);
    q.y -= 0.95;
    let ba = 0.48 * vec2<f32>(-k1.y, k1.x) - vec2<f32>(0.0, 1.0);
    let h = clamp(dot(q, ba) / dot(ba, ba), 0.0, 0.95);
    return length(q - ba * h) * sign(q.y * ba.x - q.x * ba.y);
}

@fragment
fn fs_sprite(i: SpriteOut) -> @location(0) vec4<f32> {
    let p = i.p;
    let shape = i32(i.kind.x);
    let aa = max(length(fwidth(p)) * 0.75, 0.01);
    var a = 0.0;
    var shade = 1.0;
    if (shape == 0) {
        // Star
        let d = star(p);
        a = clamp(0.5 - d / aa, 0.0, 1.0);
        shade = 1.0 + 0.5 * (1.0 - smoothstep(0.0, 0.5, length(p)));
    } else if (shape == 1) {
        // Spark: a long needle with a hot core
        let d = abs(p.x) + abs(p.y) * 6.0 - 1.0;
        a = clamp(0.5 - d / (aa * 6.0), 0.0, 1.0);
        a = max(a, pow(max(1.0 - length(p * vec2<f32>(1.0, 2.5)), 0.0), 2.0) * 0.6);
        shade = 1.0 + 1.5 * (1.0 - abs(p.x));
    } else if (shape == 2) {
        // Puff: three soft lobes
        let d = min(min(length(p - vec2<f32>(-0.32, -0.12)) - 0.55, length(p - vec2<f32>(0.34, -0.08)) - 0.50),
                    length(p - vec2<f32>(0.02, 0.30)) - 0.58);
        a = 1.0 - smoothstep(-0.28, 0.06, d);
        shade = 0.86 + 0.22 * clamp(p.y - p.x * 0.4, -0.6, 0.8);
    } else if (shape == 3) {
        // Petal
        let q = vec2<f32>(abs(p.x) + 0.55, p.y);
        let d = max(length(q) - 1.05, -0.99 - p.y);
        a = clamp(0.5 - d / aa, 0.0, 1.0);
        shade = 0.85 + 0.3 * smoothstep(-0.8, 0.8, p.y);
    } else if (shape == 4) {
        // Glow
        let r = length(p);
        a = pow(max(1.0 - r, 0.0), 2.2);
    } else {
        // Paper: a folded square
        let d = max(abs(p.x), abs(p.y)) - 0.66;
        a = clamp(0.5 - d / aa, 0.0, 1.0);
        shade = select(0.72, 1.08, p.x + p.y > 0.0);
    }
    a *= i.color.a;
    if (a <= 0.002) {
        discard;
    }
    if (i.kind.y > 0.5) {
        return vec4<f32>(i.color.rgb * shade * a * 1.7, 0.0);
    }
    return vec4<f32>(i.color.rgb * shade * a, a);
}
