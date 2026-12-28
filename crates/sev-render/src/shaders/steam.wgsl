// The bathhouse's steam: which spots it lies over and how thick. No uniforms here, so that a test can run it by itself.

@group(0) @binding(5) var noise_map: texture_2d<f32>;
@group(0) @binding(6) var noise_samp: sampler;

// Looked up, not worked out: this runs for every scrap of ground on the screen. Repeats every 64.
fn value_noise(p: vec2<f32>) -> f32 {
    return textureSampleLevel(noise_map, noise_samp, p / 64.0, 0.0).r;
}

// Half the pool and half the bathhouse, metres.
const POOL_HALF: vec2<f32> = vec2<f32>(8.0, 5.0);
const HALL_HALF: vec2<f32> = vec2<f32>(22.0, 16.0);
// The edge starts this far inside a full quarter and is gone this far outside it, before the billows push it on.
const EDGE_IN: f32 = -1.0;
const EDGE_OUT: f32 = 4.0;
const PUSH: f32 = 0.7;
// Of the view behind it that the thinnest and the thickest of a full quarter take.
const THIN: f32 = 0.45;
const THICK: f32 = 0.60;

// x how much of the floor at `p` the steam hides, y the billow there, for its light and shade. `thick` is how full
// the north-west, north-east, south-east and south-west quarters are.
fn steam_at_floor(p: vec2<f32>, thick: vec4<f32>, time: f32) -> vec2<f32> {
    // How far outside each quarter, round at its corner.
    let w = max(-p, vec2<f32>(0.0));
    let e = max(p, vec2<f32>(0.0));
    let away = vec4<f32>(length(e), length(vec2<f32>(w.x, e.y)), length(w), length(vec2<f32>(e.x, w.y)));
    // Most of the hall is out of reach of any steam there is, and is spared the rest.
    if (!any((away < vec4<f32>(EDGE_OUT + PUSH)) & (thick > vec4<f32>(0.0)))) {
        return vec2<f32>(0.0);
    }
    // One slow drift of broad rolls that moves the edge; the curls within are folded out of the same, at little cost.
    let roll = value_noise(p * 0.19 + vec2<f32>(time * 0.11, time * 0.06));
    // While it thickens it has not rolled so far yet.
    let out_by = away - vec4<f32>(roll * PUSH) + (vec4<f32>(1.0) - thick) * 1.4;
    // Half full already hides things, so it looks well on the way by then.
    let k = thick * (vec4<f32>(2.0) - thick) * (vec4<f32>(1.0) - smoothstep(vec4<f32>(EDGE_IN), vec4<f32>(EDGE_OUT), out_by));
    var cover = max(max(k.x, k.y), max(k.z, k.w));
    // Thinning out over the water, so that the bridges stay clear, and none past the walls.
    let off_pool = abs(p) - POOL_HALF;
    let pool = length(max(off_pool, vec2<f32>(0.0))) + min(max(off_pool.x, off_pool.y), 0.0);
    cover *= smoothstep(-1.8, 0.6, pool);
    // Never over the two bridges: clear from their first step, coming in over a stride and a half beside them.
    let deck = vec2<f32>(abs(abs(p.x) - 4.0) - 1.2, abs(p.y) - POOL_HALF.y);
    cover *= smoothstep(0.0, 1.3, length(max(deck, vec2<f32>(0.0))));
    cover *= 1.0 - smoothstep(0.0, 4.5, length(max(abs(p) - HALL_HALF, vec2<f32>(0.0))));
    let billow = 0.5 + 0.5 * sin(p.x * 0.9 + roll * 3.0 - time * 0.5) * sin(p.y * 0.75 - roll * 2.5 + time * 0.35);
    return vec2<f32>(cover * mix(THIN, THICK, roll), billow);
}
