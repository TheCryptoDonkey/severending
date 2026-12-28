struct PostParams {
    // peril, flash, fade, 1 when the target is sRGB
    a: vec4<f32>,
    // bloom strength, dawn
    b: vec4<f32>,
}

@group(0) @binding(0) var samp: sampler;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var other: texture_2d<f32>;
@group(0) @binding(3) var<uniform> params: PostParams;

struct FullOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> FullOut {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    var o: FullOut;
    o.clip = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    o.uv = uv;
    return o;
}

fn box4(uv: vec2<f32>) -> vec3<f32> {
    let t = 1.0 / vec2<f32>(textureDimensions(src));
    var c = textureSampleLevel(src, samp, uv + t * vec2<f32>(-1.0, -1.0), 0.0).rgb;
    c += textureSampleLevel(src, samp, uv + t * vec2<f32>(1.0, -1.0), 0.0).rgb;
    c += textureSampleLevel(src, samp, uv + t * vec2<f32>(-1.0, 1.0), 0.0).rgb;
    c += textureSampleLevel(src, samp, uv + t * vec2<f32>(1.0, 1.0), 0.0).rgb;
    return c * 0.25;
}

@fragment
fn fs_bright(i: FullOut) -> @location(0) vec4<f32> {
    let c = min(box4(i.uv), vec3<f32>(8.0));
    let peak = max(c.r, max(c.g, c.b));
    // Soft knee around 0.95: only emissive things and effects bloom.
    let soft = clamp(peak - 0.70, 0.0, 0.5);
    let k = max(soft * soft, peak - 0.95) / max(peak, 0.001);
    return vec4<f32>(c * k, 1.0);
}

@fragment
fn fs_down(i: FullOut) -> @location(0) vec4<f32> {
    let centre = textureSampleLevel(src, samp, i.uv, 0.0).rgb;
    return vec4<f32>(mix(box4(i.uv), centre, 0.2), 1.0);
}

// `src` is the smaller level being blurred up, `other` the level being added to.
@fragment
fn fs_up(i: FullOut) -> @location(0) vec4<f32> {
    let t = 1.0 / vec2<f32>(textureDimensions(src));
    var c = textureSampleLevel(src, samp, i.uv, 0.0).rgb * 4.0;
    c += textureSampleLevel(src, samp, i.uv + t * vec2<f32>(-1.0, 0.0), 0.0).rgb * 2.0;
    c += textureSampleLevel(src, samp, i.uv + t * vec2<f32>(1.0, 0.0), 0.0).rgb * 2.0;
    c += textureSampleLevel(src, samp, i.uv + t * vec2<f32>(0.0, -1.0), 0.0).rgb * 2.0;
    c += textureSampleLevel(src, samp, i.uv + t * vec2<f32>(0.0, 1.0), 0.0).rgb * 2.0;
    c += textureSampleLevel(src, samp, i.uv + t * vec2<f32>(-1.0, -1.0), 0.0).rgb;
    c += textureSampleLevel(src, samp, i.uv + t * vec2<f32>(1.0, -1.0), 0.0).rgb;
    c += textureSampleLevel(src, samp, i.uv + t * vec2<f32>(-1.0, 1.0), 0.0).rgb;
    c += textureSampleLevel(src, samp, i.uv + t * vec2<f32>(1.0, 1.0), 0.0).rgb;
    let base = textureSampleLevel(other, samp, i.uv, 0.0).rgb;
    return vec4<f32>(base + c / 16.0, 1.0);
}

// Khronos PBR neutral: keeps lime, vermilion and turquoise at their painted hue and saturation.
fn tonemap(c: vec3<f32>) -> vec3<f32> {
    let start = 0.76;
    let x = min(c.r, min(c.g, c.b));
    let offset = select(0.04, x - 6.25 * x * x, x < 0.08);
    var col = c - offset;
    let peak = max(col.r, max(col.g, col.b));
    if (peak < start) {
        return col;
    }
    let d = 1.0 - start;
    let new_peak = 1.0 - d * d / (peak + d - start);
    col *= new_peak / peak;
    let g = 1.0 - 1.0 / (0.15 * (peak - new_peak) + 1.0);
    return mix(col, vec3<f32>(new_peak), g);
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn decode(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

@fragment
fn fs_composite(i: FullOut) -> @location(0) vec4<f32> {
    let peril = params.a.x;
    let flash = params.a.y;
    let fade = params.a.z;
    var c = textureSampleLevel(src, samp, i.uv, 0.0).rgb;
    c += textureSampleLevel(other, samp, i.uv, 0.0).rgb * params.b.x;
    c *= 1.0 + flash * 0.75;
    c = tonemap(c);

    var lum = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    // Split tone: cool shadows, warm highlights, and a touch more colour.
    c *= mix(vec3<f32>(0.93, 0.97, 1.10), vec3<f32>(1.04, 1.0, 0.93), smoothstep(0.03, 0.55, lum));
    // First light: the blue of the shadows turns to rose, and nothing is quite dark any more.
    let rose = vec3<f32>(c.r * 1.04 + c.b * 0.26, c.g + c.b * 0.10, c.b * 0.74);
    c = mix(c, rose + vec3<f32>(0.050, 0.030, 0.022) * (1.0 - lum), params.b.y);
    c = max(mix(vec3<f32>(lum), c, 1.03), vec3<f32>(0.0));

    let r = length((i.uv - 0.5) * vec2<f32>(1.15, 1.0));
    c *= 1.0 - smoothstep(0.34, 0.86, r) * 0.38;

    lum = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let edge = smoothstep(0.18, 0.72, r);
    c = mix(c, vec3<f32>(lum), peril * (0.35 + 0.65 * edge));
    c *= 1.0 - peril * edge * 0.6;
    c += vec3<f32>(flash * 0.05);
    c = mix(c, vec3<f32>(0.006, 0.004, 0.016), fade);

    let n = fract(52.9829189 * fract(dot(floor(i.clip.xy), vec2<f32>(0.06711056, 0.00583715))));
    // A target that converts by itself can be dithered where the light still is: one step of sRGB is about this much of it.
    if (params.a.w > 0.5 && params.b.z > 0.5) {
        let step_ = max(sqrt(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0))) * 2.2, vec3<f32>(0.0774)) / 255.0;
        return vec4<f32>(clamp(c + (n - 0.5) * step_, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
    }
    var e = encode(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)));
    e = clamp(e + (n - 0.5) / 255.0, vec3<f32>(0.0), vec3<f32>(1.0));
    if (params.a.w > 0.5) {
        e = decode(e);
    }
    return vec4<f32>(e, 1.0);
}
