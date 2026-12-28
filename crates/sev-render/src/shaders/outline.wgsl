// A copy of the figure, pushed outwards on the screen. The stencil says where it may show: past the edge of the
// figure its front faces draw the line, and where the figure stands behind something its back faces fill it faintly.

const FILL: f32 = 0.34;

struct HullOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
}

@vertex
fn vs_outline(
    @location(0) pos: vec3<f32>,
    @location(1) out_: vec4<f32>,
    @location(3) r0: vec4<f32>,
    @location(4) r1: vec4<f32>,
    @location(5) r2: vec4<f32>,
    @location(7) glow_opacity: vec4<f32>,
    @location(9) outline: vec4<f32>,
) -> HullOut {
    let p = vec4<f32>(pos, 1.0);
    let n = out_.xyz;
    let world = vec3<f32>(dot(r0, p), dot(r1, p), dot(r2, p));
    let push = vec3<f32>(dot(r0.xyz, n), dot(r1.xyz, n), dot(r2.xyz, n));
    var clip = g.view_proj * vec4<f32>(world, 1.0);
    let to = g.view_proj * vec4<f32>(push, 0.0);
    // The way the corner moves on the screen, in units of its height, whatever its slant towards the eye.
    let way = (to.xy * clip.w - clip.xy * to.w) * vec2<f32>(g.frame.x, 1.0);
    let len = max(length(way), 1e-6);
    let width = clamp(outline.w * g.frame.y / max(clip.w, 0.1), g.frame.z, g.frame.w);
    clip += vec4<f32>(way / len * vec2<f32>(1.0 / g.frame.x, 1.0) * (width * clip.w), 0.0, 0.0);
    var o: HullOut;
    o.clip = clip;
    o.color = vec4<f32>(outline.rgb, glow_opacity.w);
    return o;
}

@fragment
fn fs_outline(i: HullOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let a = select(FILL, 1.0, front);
    return vec4<f32>(i.color.rgb * a, a);
}

@fragment
fn fs_outline_dither(i: HullOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    // The same holes as in the fading figure, or its colour would flood them.
    if (ign(floor(i.clip.xy)) >= i.color.a) {
        discard;
    }
    let a = select(FILL, 1.0, front);
    return vec4<f32>(i.color.rgb * a, a);
}
