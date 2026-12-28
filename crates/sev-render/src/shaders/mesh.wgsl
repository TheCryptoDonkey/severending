@group(0) @binding(1) var light_map: texture_2d<f32>;
@group(0) @binding(2) var light_samp: sampler;
@group(0) @binding(3) var shadow_map: texture_depth_2d;
@group(0) @binding(4) var shadow_samp: sampler_comparison;

// Set when the pipeline is built, so that neither place pays for what only the other has.
override BATHHOUSE: bool = false;

struct VertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) r0: vec4<f32>,
    @location(4) r1: vec4<f32>,
    @location(5) r2: vec4<f32>,
    @location(6) tint_flash: vec4<f32>,
    @location(7) glow_opacity: vec4<f32>,
    // x: 1 for characters and props, 0 for scenery; y: 1 for figures with an outline
    @location(8) params: vec4<f32>,
}

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) tint_flash: vec4<f32>,
    @location(4) glow_opacity: vec4<f32>,
    // character, has an outline, material
    @location(5) @interpolate(flat) kind: vec3<f32>,
}

@vertex
fn vs_mesh(v: VertexIn) -> VertexOut {
    let p = vec4<f32>(v.pos, 1.0);
    let world = vec3<f32>(dot(v.r0, p), dot(v.r1, p), dot(v.r2, p));
    let n = v.normal.xyz;
    var o: VertexOut;
    o.clip = g.view_proj * vec4<f32>(world, 1.0);
    o.world = world;
    o.normal = vec3<f32>(dot(v.r0.xyz, n), dot(v.r1.xyz, n), dot(v.r2.xyz, n));
    o.color = v.color;
    // The material byte is ten times the material plus the cloth slot.
    let byte = i32(round(v.normal.w * 127.0));
    let slot = byte - 10 * ((byte + 5) / 10);
    let outfit = i32(v.params.z);
    if (outfit > 0 && slot > 0 && slot < 4) {
        o.color = vec4<f32>(v.color.rgb * g.cloth[(outfit - 1) * 3 + slot - 1].rgb, v.color.a);
    }
    o.tint_flash = v.tint_flash;
    o.glow_opacity = v.glow_opacity;
    // A gate fades as a whole: marked by an outline flag below zero, which scenery has no other use for.
    o.kind = vec3<f32>(v.params.x, select(v.params.y, -1.0, v.params.w > 0.5), v.normal.w);
    return o;
}

fn shadow_at(world: vec3<f32>, n: vec3<f32>) -> f32 {
    if (g.key_dir.w < 0.5) {
        return 1.0;
    }
    let c = g.light_vp * vec4<f32>(world + n * 0.045, 1.0);
    let uv = c.xy * vec2<f32>(0.5, -0.5) + 0.5;
    let z = c.z - 0.0006;
    let edge = max(abs(c.x), abs(c.y));
    if (edge >= 1.0 || z >= 1.0) {
        return 1.0;
    }
    let t = g.area.z * 1.35;
    var s = textureSampleCompareLevel(shadow_map, shadow_samp, uv, z) * 2.0;
    if (g.cam_right.w > 0.5) {
        // Each look is already smoothed over four dots of the map: a slanting pair fills in the rest.
        let d = vec2<f32>(t * 0.8, t * 0.55);
        s += textureSampleCompareLevel(shadow_map, shadow_samp, uv + d, z);
        s += textureSampleCompareLevel(shadow_map, shadow_samp, uv - d, z);
        return mix(s / 4.0, 1.0, smoothstep(0.85, 1.0, edge));
    }
    s += textureSampleCompareLevel(shadow_map, shadow_samp, uv + vec2<f32>(t, t * 0.4), z);
    s += textureSampleCompareLevel(shadow_map, shadow_samp, uv + vec2<f32>(-t, -t * 0.4), z);
    s += textureSampleCompareLevel(shadow_map, shadow_samp, uv + vec2<f32>(-t * 0.4, t), z);
    s += textureSampleCompareLevel(shadow_map, shadow_samp, uv + vec2<f32>(t * 0.4, -t), z);
    return mix(s / 6.0, 1.0, smoothstep(0.85, 1.0, edge));
}

// Water in the hollows of the paving: each lantern drawn out towards the eye in a few thin, pale threads with gaps in
// them. Never a filled patch and never amber, which would look like an attack about to land.
fn wet_mirror(world: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    let p = world.xz;
    // Across and along the line of sight. The camera never rolls, so its right is level.
    let across = g.cam_right.xz;
    let q = vec2<f32>(dot(p, across), across.x * p.y - across.y * p.x);
    let ripple = value_noise(vec2<f32>(q.x * 0.55 + g.eye.w * 0.05, q.y * 3.6));
    let thread = value_noise(vec2<f32>(q.x * 5.5 + (ripple - 0.5) * 0.8, q.y * 0.35 + 11.0));
    // Where the mirrored ray passes the height of the lanterns.
    let at = p - v.xz / max(v.y, 0.25) * 2.6 - g.map.xy;
    let lamp = textureSampleLevel(light_map, light_samp, at * g.map.zw, 0.0).rgb;
    let core = smoothstep(0.35, 1.10, lamp.r);
    let pale = mix(vec3<f32>(lamp.g), lamp, 0.30);
    return pale * (core * smoothstep(0.50, 0.74, thread) * smoothstep(0.36, 0.56, ripple) * 0.85 * g.sky.w);
}

// The bathhouse's floor: every tile wet, lying a hair its own way, with the lanterns drawn out long and soft towards
// the eye. Pale, without an edge and never amber or pink, so that none of it looks like an attack.
fn wet_tiles(world: vec3<f32>, v: vec3<f32>, lamp_here: f32) -> vec3<f32> {
    // The grid of the tiles, as `art/arena/bath.py` lays them.
    let cell = (world.xz + vec2<f32>(22.5, 16.2)) / 1.8;
    let id = floor(cell);
    let tilt = fract(sin(dot(id, vec2<f32>(12.9898, 78.233))) * 437.585);
    let lean = vec2<f32>(tilt, fract(tilt * 7.0)) - 0.5;
    // The pool of light underfoot and the one the mirrored ray passes over run together: one long smear. The first
    // has been looked up already.
    let at = world.xz + lean * 0.45 - v.xz / max(v.y, 0.3) * 2.6 - g.map.xy;
    let lamp = textureSampleLevel(light_map, light_samp, at * g.map.zw, 0.0).r;
    let glow = (smoothstep(0.66, 1.0, lamp) + smoothstep(0.72, 1.0, lamp_here)) * 0.5;
    // Dark in the joints, where no water stands to mirror anything.
    let inset = min(fract(cell), 1.0 - fract(cell));
    let joint = mix(0.6, 1.0, smoothstep(0.004, 0.035, min(inset.x, inset.y)));
    let fres = 1.0 - clamp(v.y, 0.0, 1.0);
    let sheen = g.sky.rgb * ((0.015 + 0.20 * fres * fres) * (0.7 + 1.2 * (lean.x + 0.5) * (lean.y + 0.5)));
    return (vec3<f32>(0.19, 0.17, 0.125) * (glow * g.sky.w) + sheen) * joint;
}

const GROUND: i32 = 0;
const SCENERY: i32 = 1;
const FIGURE: i32 = 2;
const EITHER: i32 = 3;

// `part` is known when the shader is built, so that the ground, most of the screen, pays for nothing that only figures
// and buildings need.
fn shade(i: VertexOut, part: i32) -> vec3<f32> {
    let ground = part == GROUND;
    var n = normalize(i.normal);
    let v = normalize(g.eye.xyz - i.world);
    let l = g.key_dir.xyz;
    let time = g.eye.w;
    let key = g.key.rgb;
    let sky = g.sky.rgb;
    let character = select(select(0.0, 1.0, part == FIGURE), i.kind.x, part == EITHER);
    // 1 cloth to 9 wet, and 13 for water.
    let material = i32(round(i.kind.z * 12.7));
    var finish = vec4<f32>(1.0, 0.0, 0.0, 0.0);
    if (!ground && material > 0 && material < 10) {
        finish = g.finish[material];
    }
    // Dimmed figures dim as a whole, their highlights and edges too.
    let dim = max(i.tint_flash.r, max(i.tint_flash.g, i.tint_flash.b));
    var albedo = i.color.rgb * i.tint_flash.rgb;

    // Lantern light and contact darkening, nudged out from walls so they do not sample inside themselves.
    let at = i.world.xz + n.xz * 0.35;
    let lm = textureSampleLevel(light_map, light_samp, (at - g.map.xy) * g.map.zw, 0.0);
    let height = 1.0 - smoothstep(2.0, 4.2, i.world.y) * 0.85;
    let lamp = lm.rgb * g.sky.w;
    let lantern = lamp * height;
    let ao = mix(lm.a, 1.0, smoothstep(0.05, 1.6, i.world.y));
    let shadow = shadow_at(i.world, n);

    // Broad painted value variation keeps large flat areas from looking synthetic.
    if (character < 0.5) {
        let k = value_noise(i.world.xz * 0.55 + i.world.y * 0.9) - 0.5;
        let fine = value_noise(i.world.xz * 2.7) - 0.5;
        albedo *= 1.0 + k * 0.12 + fine * 0.05;
    }

    let water = material == 13 && n.y > 0.7;
    if (water) {
        let p = i.world.xz;
        let dx = cos(p.x * 2.3 + time * 1.1) * 0.5 + cos((p.x + p.y) * 4.1 - time * 1.9) * 0.35;
        let dz = cos(p.y * 3.1 - time * 1.4) * 0.5 + cos((p.x - p.y) * 3.3 + time * 1.3) * 0.35;
        n = normalize(vec3<f32>(dx * 0.16, 1.0, dz * 0.16));
    }

    let ndl = dot(n, l);
    let wrap = clamp((ndl + 0.35) / 1.35, 0.0, 1.0);
    // A gentle two-step painted ramp.
    let ramp = mix(wrap, smoothstep(0.12, 0.42, wrap) * 0.45 + smoothstep(0.55, 0.85, wrap) * 0.55, 0.55 * (1.0 - finish.z));
    let hemi = mix(g.bounce.rgb, sky, n.y * 0.5 + 0.5);
    let facing = 0.62 + 0.38 * clamp(n.y, 0.0, 1.0);
    var light = hemi * ao + key * (ramp * shadow);
    // Characters get a soft fill from the camera so that their fronts never go muddy.
    light += vec3<f32>(0.22, 0.20, 0.24) * (character * max(dot(n, v), 0.0));
    // Skin glows a little where the light runs out.
    light += vec3<f32>(0.50, 0.11, 0.05) * (finish.w * wrap * (1.0 - wrap) * (0.8 + 1.2 * shadow));
    var col = albedo * light;
    // Lantern light sees past some of the surface's own hue, so that pools stay warm on blue paving.
    let grey = dot(albedo, vec3<f32>(0.2126, 0.7152, 0.0722));
    let warm_base = mix(albedo, vec3<f32>(grey * 1.25 + 0.025), 0.6 - 0.45 * character);
    col += warm_base * lantern * (facing * ao * mix(2.35, 1.1, character));

    // Crisp, soft-edged highlights that catch the bevels.
    let h = normalize(l + v);
    // The limits are those of a power curve (60 and 48), so that no power is needed.
    let lo = 0.0100 * finish.y;
    let hi = 0.0050 * finish.y;
    let spec = smoothstep(0.9801 + lo, 0.9921 + hi, dot(n, h));
    let hw = normalize(vec3<f32>(0.45, 0.75, -0.35) + v);
    let warm = smoothstep(0.9784 + lo, 0.9911 + hi, dot(n, hw));
    let gloss = (0.05 + 0.20 * character) * finish.x;
    col += (key * spec * shadow + lantern * warm * 0.9) * gloss * (0.25 * dim + albedo);

    let fres = 1.0 - clamp(dot(n, v), 0.0, 1.0);
    let rim = smoothstep(0.42, 0.80, fres) * character * (0.45 + 0.55 * clamp(n.y + 0.55, 0.0, 1.0));
    // Only the figures that matter most wear a strong one.
    let edge = rim * mix(0.35, 1.0, i.kind.y);
    col += (g.rim.rgb * 0.50 + lantern * 0.45) * edge * (0.30 * dim + albedo * 0.9);
    col += (sky + lantern * 0.6) * (fres * fres * fres * finish.z * 0.7) * (0.05 * dim + albedo);

    if (!ground && (material == 3 || material == 4)) {
        let r = reflect(-v, n);
        let steel = material == 4;
        // Steel mirrors the whole sky down to a hard edge, lacquer only its brightest patch, straight above.
        let sky_edge = select(smoothstep(0.930, 0.960, r.y) * 1.5, smoothstep(-0.60, 0.20, r.y), steel);
        let streak = 1.0 - smoothstep(0.03, 0.10, abs(r.y - 0.66 + r.x * 0.35));
        let shine = (sky + key * 0.5) * sky_edge + key * (streak * select(0.10, 0.85, steel)) + lantern * 0.35;
        col = select(col, col * 0.62, steel) + shine * select(vec3<f32>(0.6 * dim), albedo * 1.1 + 0.12 * dim, steel);
    }

    if (water) {
        let p = i.world.xz;
        let r = reflect(-v, n);
        col += sky * pow(1.0 - clamp(dot(n, v), 0.0, 1.0), 2.0) * 0.55;
        // Short horizontal streaks that drift and break up.
        let bend = sin(p.x * 1.9 + time * 0.8) * 0.5;
        let streak = value_noise(vec2<f32>(p.x * 1.4 + time * 0.35, p.y * 7.0 + bend - time * 0.5));
        let patchy = value_noise(p * 0.8 + vec2<f32>(time * 0.12, -time * 0.09));
        let glint = smoothstep(0.68, 0.90, streak) * smoothstep(0.35, 0.75, patchy);
        col += lamp * (glint * 1.3 + 0.012) + sky * smoothstep(0.72, 0.95, streak) * 0.10;
        col += key * smoothstep(0.985, 0.999, dot(r, l)) * 0.5;
    }

    col += i.color.rgb * i.tint_flash.rgb * (i.color.a * 2.6);

    let lights = i32(g.area.w);
    for (var k = 0; k < lights; k++) {
        let pl = g.point_pos[k];
        let d = pl.xyz - i.world;
        // Out of reach it would add nothing, and most of the screen is out of reach of most.
        if (g.cam_up.w > 0.5 && dot(d, d) >= pl.w * pl.w) {
            continue;
        }
        let len = max(length(d), 0.001);
        let att = clamp(1.0 - len / pl.w, 0.0, 1.0);
        let lambert = clamp((dot(n, d / len) + 0.4) / 1.4, 0.0, 1.0);
        col += (albedo + 0.03) * g.point_col[k].rgb * (att * att * lambert);
    }

    let glow = i.glow_opacity.rgb;
    col += glow * (smoothstep(0.25, 0.85, fres) * 1.8 + 0.12);
    col = mix(col, vec3<f32>(1.7, 1.65, 1.6), i.tint_flash.w);

    // The ground stays quiet so that everything standing on it carries the colour.
    if (character < 0.5 && !water && n.y > 0.9 && i.world.y < 0.3) {
        col = mix(col, vec3<f32>(dot(col, vec3<f32>(0.2126, 0.7152, 0.0722))), 0.16);
        if (material == 9 && !BATHHOUSE) {
            col = col * 0.42 + sky * ((0.06 + 0.5 * fres * fres) * ao) + wet_mirror(i.world, v);
        }
    }

    // The bathhouse: every floor is wet, and steam lies in a quarter of it at a time.
    if (BATHHOUSE) {
        // Waiting zombies: not a samurai, not about to strike.
        let waiting = character * (1.0 - i.kind.y);
        let indoors = all(abs(i.world.xz) < g.area.xy + vec2<f32>(0.6));
        if (character < 0.5 && !water && n.y > 0.9 && i.world.y < 0.3 && indoors) {
            // Lifted, so that a crowd stands out against it. A puddle is darker and shinier.
            let puddle = select(1.0, 0.0, material == 9);
            col = col * mix(0.82, 1.18, puddle) + wet_tiles(i.world, v, lm.r) * (ao * mix(1.5, 1.0, puddle));
        }
        // A pale teal line round every one of them, on the side away from the eye.
        col += vec3<f32>(0.20, 0.52, 0.56) * (waiting * smoothstep(0.45, 0.85, fres) * 0.6 * dim);
        if (g.steam.x + g.steam.y + g.steam.z + g.steam.w > 0.0) {
            // Samurai and attackers wear outlines and always show through, as does whatever gives its own light.
            let shows = max(character * i.kind.y, clamp(i.color.a * 8.0, 0.0, 1.0));
            let s = steam_at_floor(i.world.xz, g.steam, time);
            // It lies low: the heads of things standing in it rise clear. A figure is shaded to its full height.
            let low = 1.0 - smoothstep(0.35, 2.3, i.world.y) * (1.0 - waiting);
            let cover = s.x * low * (1.0 - shows);
            if (cover > 0.0) {
                // Pale rolls over a teal body, gold where a lantern stands in it.
                let rolls = smoothstep(0.35, 1.05, s.y);
                let cloud = vec3<f32>(0.065, 0.215, 0.255) + vec3<f32>(0.13, 0.23, 0.24) * rolls + lamp * vec3<f32>(0.24, 0.13, 0.045);
                // A waiting zombie is a dark shape in the cloud with a bright line round it.
                let inside = min(s.x * 2.5, 1.0) * waiting;
                col *= 1.0 - 0.55 * inside;
                col = mix(col, cloud, cover * (1.0 - 0.7 * waiting));
                col += vec3<f32>(0.42, 0.72, 0.74) * (inside * smoothstep(0.55, 0.85, fres));
            }
            // A pale curling lip along the edge, on the floor: where the steam begins, told at a glance.
            if (character < 0.5 && !water && n.y > 0.9 && i.world.y < 0.3 && indoors) {
                let lip = max(1.0 - abs(s.x - 0.31 - 0.04 * (s.y - 0.5)) / 0.11, 0.0);
                col += vec3<f32>(0.30, 0.40, 0.40) * (lip * (0.35 + 0.65 * s.y));
            }
        }
    }

    // Dusk haze beyond the play area.
    let out_by = max(abs(i.world.xz) - g.area.xy, vec2<f32>(0.0));
    let haze = smoothstep(0.0, 11.0, length(out_by)) * 0.9;
    return mix(col, g.haze.rgb, haze);
}

@fragment
fn fs_solid(i: VertexOut) -> @location(0) vec4<f32> {
    return vec4<f32>(shade(i, FIGURE), 1.0);
}

@fragment
fn fs_scenery(i: VertexOut) -> @location(0) vec4<f32> {
    return vec4<f32>(shade(i, SCENERY), 1.0);
}

@fragment
fn fs_floor(i: VertexOut) -> @location(0) vec4<f32> {
    return vec4<f32>(shade(i, GROUND), 1.0);
}

// Scenery in the way opens in a clean round window about the hero, like an iris, with a pale rim. What is lower than the sill stays, so that
// everybody still sees where the walls are. Metres from the line of sight; metres above the floor.
const WINDOW: f32 = 3.0;
const WINDOW_RIM: f32 = 0.075;
const SILL: f32 = 0.7;

@fragment
fn fs_dither(i: VertexOut) -> @location(0) vec4<f32> {
    let opacity = i.glow_opacity.w;
    let grain = ign(floor(i.clip.xy));
    let to_hero = g.hero.xyz - g.eye.xyz;
    let ray = normalize(i.world - g.eye.xyz);
    let away = length(to_hero - ray * dot(to_hero, ray));
    let pixel = fwidth(away);
    if (i.kind.x >= 0.5 || i.kind.y < -0.5) {
        if (grain >= opacity) {
            discard;
        }
        return vec4<f32>(shade(i, EITHER), 1.0);
    }
    let past = away - WINDOW * clamp((1.0 - opacity) * 1.2, 0.0, 1.0);
    if (past < (grain - 0.5) * pixel * 1.5 && i.world.y > SILL) {
        discard;
    }
    let rim = clamp((WINDOW_RIM - past) / max(pixel, 0.001) + 0.5, 0.0, 1.0) * step(SILL, i.world.y);
    return vec4<f32>(mix(shade(i, EITHER), vec3<f32>(0.95, 0.80, 0.62), rim * 0.7), 1.0);
}
