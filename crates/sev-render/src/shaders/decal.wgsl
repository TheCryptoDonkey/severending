struct DecalOut {
    @builtin(position) clip: vec4<f32>,
    // lateral, forward in metres
    @location(0) q: vec2<f32>,
    @location(1) shape: vec4<f32>,
    @location(2) color: vec4<f32>,
    // fill, dashed
    @location(3) state: vec2<f32>,
}

const BLOB: i32 = 0;
const ARC: i32 = 1;
const LANE: i32 = 2;
const DISC: i32 = 3;
const RING: i32 = 4;
const CHEVRONS: i32 = 5;
const SHOCK: i32 = 6;
// A small solid chevron on a samurai's ring: which way it faces. Size x is half its width.
const ARROW: i32 = 7;

@vertex
fn vs_decal(
    @builtin(vertex_index) vi: u32,
    @location(0) pos_yaw: vec4<f32>,
    // size x, size y, shape, parameter
    @location(1) shape: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) state: vec4<f32>,
) -> DecalOut {
    let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u)) * 2.0 - 1.0;
    let kind = i32(shape.z);
    var q: vec2<f32>;
    if (kind == LANE || kind == CHEVRONS) {
        q = vec2<f32>(corner.x * (shape.x + 0.15), (corner.y * 0.5 + 0.5) * (shape.y + 0.3) - 0.15);
    } else {
        q = corner * (shape.x * 1.08 + 0.15);
    }
    let s = sin(pos_yaw.w);
    let c = cos(pos_yaw.w);
    let world = pos_yaw.xyz + vec3<f32>(c * q.x + s * q.y, 0.025, -s * q.x + c * q.y);
    var o: DecalOut;
    o.clip = g.view_proj * vec4<f32>(world, 1.0);
    o.q = q;
    o.shape = shape;
    o.color = color;
    o.state = state.xy;
    return o;
}

// Coverage of the inside of a signed distance, antialiased over one pixel.
fn cover(d: f32, aa: f32) -> f32 {
    return clamp(0.5 - d / aa, 0.0, 1.0);
}

@fragment
fn fs_decal(i: DecalOut) -> @location(0) vec4<f32> {
    let kind = i32(i.shape.z);
    let q = i.q;
    let r = max(i.shape.x, 0.001);
    let len = length(q);
    let aa = max(length(fwidth(q)) * 0.75, 0.002);
    let time = g.eye.w;
    let fill = clamp(i.state.x, 0.0, 1.0);
    let base = i.color;

    if (kind == BLOB) {
        let a = base.a * (1.0 - smoothstep(0.25, 1.0, len / r));
        return vec4<f32>(base.rgb * a, a);
    }

    var d = len - r;
    // Distance along the outline, for dashes.
    var along = 0.0;
    // 0 to 1 progress of the telegraph fill at this point, and its length in metres.
    var progress = len / r;
    var span = r;

    if (kind == ARC) {
        let a = clamp(i.shape.w, 0.02, 3.14159);
        let p = vec2<f32>(abs(q.x), q.y);
        let c = vec2<f32>(sin(a), cos(a));
        let m = length(p - c * clamp(dot(p, c), 0.0, r));
        let side = m * sign(c.y * p.x - c.x * p.y);
        if (a < 3.13) {
            d = max(len - r, side);
        }
        along = select(len, atan2(q.x, q.y) * r, abs(len - r) < m);
    } else if (kind == DISC) {
        along = atan2(q.x, q.y) * r;
    } else if (kind == LANE || kind == CHEVRONS) {
        let length_ = max(i.shape.y, 0.001);
        let half = vec2<f32>(r, length_ * 0.5);
        let soft = min(min(r, half.y) * 0.6, 0.2);
        let e = abs(q - vec2<f32>(0.0, half.y)) - half + soft;
        d = length(max(e, vec2<f32>(0.0))) + min(max(e.x, e.y), 0.0) - soft;
        along = select(q.x, q.y, e.x > e.y);
        progress = q.y / length_;
        span = length_;
    }

    if (kind == ARROW) {
        // The tip points along the yaw.
        let tip = r - q.y - abs(q.x) * 1.1;
        let d = max(abs(tip - r * 0.55) - r * 0.45, abs(q.x) - r);
        let a = cover(d, aa) * base.a;
        let edge = cover(abs(d) - 0.025, aa) * base.a * 0.6;
        return vec4<f32>(base.rgb * a * 1.6 * (1.0 - edge), clamp(a + edge, 0.0, 1.0));
    }

    if (kind == RING) {
        let th = max(i.shape.w, 0.03);
        let ring = abs(len - (r - th * 0.5)) - th * 0.5;
        // Clockwise seen from above, starting at the yaw.
        let turn = fract(atan2(q.x, q.y) / 6.2831853 + 1.0);
        let lit = select(0.0, 1.0, turn <= fill);
        let a = cover(ring, aa) * base.a * mix(0.28, 1.0, lit);
        let edge = cover(abs(ring) - 0.015, aa) * base.a * 0.5;
        return vec4<f32>(base.rgb * (a * (1.0 + lit * 0.9) + edge), clamp(a + edge, 0.0, 1.0));
    }

    if (kind == SHOCK) {
        var radius = r;
        var fade = 1.0;
        if (i.state.x > 0.0) {
            radius = r * mix(0.15, 1.0, fill);
            fade = 1.0 - fill * fill;
        }
        let x = len - radius;
        let inner = smoothstep(-radius * 0.45, 0.0, x) * cover(x, aa);
        let line = cover(abs(x) - 0.05, aa);
        let a = base.a * fade;
        return vec4<f32>(base.rgb * a * (inner * 0.45 + line * 2.0), a * (inner * 0.25 + line * 0.6));
    }

    if (kind == CHEVRONS) {
        let inside = cover(d, aa);
        let pitch = 1.25;
        let v = q.y + abs(q.x) * 0.75 - time * 2.4;
        let band = abs(fract(v / pitch) - 0.5) * pitch - pitch * 0.17;
        let chevron = cover(band, aa) * cover(abs(q.x) - r * 0.72, aa);
        let ends = smoothstep(0.0, 1.0, q.y) * smoothstep(0.0, 1.0, i.shape.y - q.y);
        let rail = cover(abs(d + 0.09) - 0.045, aa);
        let a = inside * base.a * (0.10 + chevron * 0.75 * ends + rail * 0.9);
        let hot = 1.0 + chevron * 1.4 + rail * 1.1;
        return vec4<f32>(base.rgb * a * hot, clamp(a * 0.75, 0.0, 1.0));
    }

    // Telegraphs: translucent body that fills, under a bright outline.
    let inside = cover(d, aa);
    let filled = cover((progress - fill) * span, aa) * step(0.001, fill);
    let front = (1.0 - smoothstep(0.0, 0.22, abs((progress - fill) * span))) * step(0.001, fill) * step(fill, 0.999);
    let width = max(0.075, aa * 1.6);
    var outline = cover(abs(d + width * 0.5) - width * 0.5, aa);
    if (i.state.y > 0.5) {
        let dash = (abs(fract(along / 0.46 - time * 0.6) - 0.5) - 0.30) * 0.46;
        outline *= cover(dash, aa);
    }
    // It comes from somebody: a hot patch at the attacker's feet, and arrowheads (rings, for a sweep) that run from there to where it lands,
    // strongest where they start. They fade out where they would be too fine.
    let lane = kind == LANE;
    let run = select(len, q.y + abs(q.x) * 0.8, lane);
    let head = abs(fract(run / 0.8 - time * 1.1) - 0.5) * 0.8 - 0.2;
    let stripe = mix(0.5, 1.0 - smoothstep(-0.07, 0.07, head), clamp(1.5 - aa * 5.0, 0.0, 1.0));
    let from_him = mix(1.25, 0.55, clamp(progress, 0.0, 1.0));
    let feet = min(r * 0.95, 0.62) * select(1.0, step(r * 1.5, span), lane);
    let root = (1.0 - smoothstep(feet * 0.55, max(feet, 0.001), len)) * step(0.001, feet);
    let body = inside * min((0.10 + 0.15 * stripe + (0.12 + 0.36 * stripe) * filled) * from_him + 0.35 * front + 0.5 * root, 0.9) * base.a;
    let keyline = cover(abs(d - 0.035) - 0.035, aa) * 0.45 * base.a;
    let line = outline * min(base.a * 1.35, 1.0);
    var rgb = base.rgb * body * (1.0 + filled * 0.25 + front + root);
    var a = body;
    // Dark keyline outside, so the shape holds on warm paving.
    rgb = rgb * (1.0 - keyline);
    a = a + keyline * (1.0 - a);
    rgb = rgb * (1.0 - line) + base.rgb * line * 2.1;
    a = a + line * (1.0 - a);
    return vec4<f32>(rgb, a);
}
