//! What a frame costs to draw, on this computer's graphics chip: the busiest scene at the medium tier.
//! `cargo run --release -p sev-stage --example cost [-- ROUNDS]`
//! Counts first, then times: each variant in turn, round after round, so that a warm or a busy machine treats them alike.

use glam::{vec2, Vec2};
use sev_net::{Phase, View};
use sev_render::*;
use sev_sim::*;
use sev_stage::{Stage, StageOptions};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// A phone's screen, on its side.
const SIZE: (u32, u32) = (2400, 1080);
const SCALE: f32 = 0.72;

const MODELS: [&str; 14] = [
    "zombie_shuffler",
    "zombie_sprinter",
    "zombie_boxer",
    "zombie_hugger",
    "zombie_drummer",
    "zombie_stitcher",
    "zombie_rammer",
    "zombie_lobber",
    "samurai_a",
    "samurai_b",
    "samurai_c",
    "samurai_d",
    "arena",
    "props",
];

fn play(w: &World, me: usize, n: u32) -> PlayerInput {
    let s = &w.players[me];
    let near = w.pieces.iter().min_by(|a, b| a.pos.distance_squared(s.pos).total_cmp(&b.pos.distance_squared(s.pos)));
    let round = n as f32 * 0.012 + me as f32 * 2.0;
    let mv = (vec2(round.sin() * 5.0, round.cos() * 3.4 - 0.5) - s.pos).clamp_length_max(1.0);
    let num = n / 40 + 1;
    let swings = [Swing::Right, Swing::Left, Swing::DownRight, Swing::UpLeft];
    match near {
        Some(p) if p.pos.distance(s.pos) < 2.7 => {
            let action = if num.is_multiple_of(5) { Action::Spin { clockwise: true } } else { Action::Slash(swings[num as usize % 4]) };
            PlayerInput { mv, action: Some(action), action_num: num }
        }
        _ => PlayerInput { mv, ..Default::default() },
    }
}

/// `BATH=1`: the same in the bathhouse.
fn place() -> Place {
    if std::env::var_os("BATH").is_some() {
        Place::Bath
    } else {
        Place::Fair
    }
}

/// `PIECES=1`: the Try-out's floor with so many pieces on it, more than there is room for among them. A third of them stand or sit, the rest is small;
/// two wind up, and as many as may be off at once run home. The same spread over the square for each, so that more pieces are more in the picture.
/// `mixed`: the kinds of the full game, and every whole one on the legs of another.
fn floor(library: &Library, many: usize, mixed: bool) -> Vec<Scene> {
    const SMALL: [Parts; 5] = [
        Parts::LEG_L,
        Parts::ARM_L.with(Parts::PALM_L).with(Parts::FINGERS_L),
        Parts::LEG_R,
        Parts::PALM_R.with(Parts::FINGERS_R),
        Parts::ARM_R.with(Parts::PALM_R).with(Parts::FINGERS_R),
    ];
    const TODAY: [ZombieKind; 5] = [ZombieKind::Shuffler, ZombieKind::Sprinter, ZombieKind::Boxer, ZombieKind::Hugger, ZombieKind::Drummer];
    const FULL: [ZombieKind; 5] =
        [ZombieKind::Shuffler, ZombieKind::Sprinter, ZombieKind::Rammer, ZombieKind::Lobber, ZombieKind::Stitcher];
    let kinds = if mixed { FULL } else { TODAY };
    let mut sim = Sim::new(RunConfig { scenario: Scenario::Tryout, seed: 7, ..RunConfig::default() });
    sim.spawn_zombie(ZombieKind::Shuffler, Vec2::ZERO, 0.0);
    let mut view = view_of(&sim);
    let some = view.world.pieces[0].clone();
    view.world.pieces.clear();
    view.world.players[0] = Samurai::at(vec2(0.0, 1.0));
    let r = |n: u32| (n.wrapping_mul(0x9E37_79B9) >> 8) as f32 / (1u32 << 24) as f32;
    let mut k = 0;
    while view.world.pieces.len() < many {
        k += 1;
        let at = vec2(r(k) * 40.0 - 20.0, r(k ^ 0x5555) * 26.0 - 13.0);
        if !geom::is_free(Arena::fair(), at, 0.45) {
            continue;
        }
        let n = view.world.pieces.len();
        let parts = match n % 9 {
            0 => Parts::ALL,
            1 => Parts::HEAD_TORSO.with(SMALL[1]).with(SMALL[4]),
            2 => Parts::LEGS,
            _ => SMALL[n % 5],
        };
        let mut p = some.clone();
        (p.id, p.origin, p.phase) = (100 + n as u32, 100 + n as u32, r(n as u32 + 77));
        (p.kind, p.parts, p.shape, p.pos, p.yaw) = (kinds[n / 9 % 5], parts, cut::shape_of(parts), at, r(k ^ 0x99) * std::f32::consts::TAU);
        p.legs = if mixed && parts == Parts::ALL { kinds[(n / 9 + 1 + n / 45) % 5] } else { p.kind };
        (p.aim, p.vel) = (p.yaw, Vec2::ZERO);
        p.mind = match n {
            9 | 18 => Mind::WindUp { attack: AttackKind::Swat, t: 0.4, total: 0.8 },
            _ if n % 9 > 2 && n.is_multiple_of(4) => Mind::Tripped { t: 0.8, total: 1e9 },
            _ => Mind::Roam,
        };
        view.world.pieces.push(p);
    }
    let runners: Vec<usize> = (0..many).filter(|n| n % 9 > 2 && n % 4 != 0).take(tune::HOME_ABOVE).collect();
    let mut stage = Stage::new(library);
    let mut out = Vec::new();
    for n in 0..240u32 {
        view.world.tick += 1;
        let mut events = Vec::new();
        for &i in &runners {
            let p = &mut view.world.pieces[i];
            p.yaw += 0.02;
            p.aim = p.yaw;
            p.vel = vec2(p.yaw.sin(), p.yaw.cos()) * tune::HOME_SPEED;
            p.pos += p.vel * DT;
            p.homeward = n >= 60;
            if n == 60 {
                events.push(Event::Homeward { piece: p.id, home: 100 });
            }
        }
        let scene = stage.frame(&view, &events, DT, &StageOptions::default());
        if n >= 90 && n % 15 == 0 {
            out.push(scene.clone());
        }
    }
    out
}

/// Today's Try-out as it is played, from half a minute on, with about so many pieces on the floor.
fn played(library: &Library, many: usize) -> Vec<Scene> {
    let mut out = Vec::new();
    for seed in 1..=4 {
        let mut sim = Sim::new(RunConfig { scenario: Scenario::Tryout, seed, ..RunConfig::default() });
        let mut stage = Stage::new(library);
        for n in 0..240 * TICK_HZ {
            sim.world_mut().players[0].balance = 3;
            let input = play(sim.world(), 0, n);
            sim.step(&[input]);
            let scene = stage.frame(&view_of(&sim), sim.events(), DT, &StageOptions::default());
            if n > 30 * TICK_HZ && n % 60 == 0 && sim.world().pieces.len().abs_diff(many) <= 2 && out.len() < 10 * seed as usize {
                out.push(scene.clone());
            }
        }
    }
    out
}

fn view_of(sim: &Sim) -> View {
    View {
        world: sim.world().clone(),
        config: *sim.config(),
        seats: Vec::new(),
        me: 0,
        phase: Phase::Playing,
        rtt_ms: None,
        partner_left: false,
    }
}

/// How many draws the figures of a picture are: into the picture, once more for lines around them, and into the shadow map. One for every mesh that is
/// there, apart for those that are see-through and those with a line around them, as the renderer sorts them.
fn draws(scene: &Scene) -> (usize, usize, usize) {
    let mut all = std::collections::BTreeSet::new();
    let mut casters = std::collections::BTreeSet::new();
    for i in scene.instances.iter().filter(|i| i.opacity > 0.004) {
        let run = (i.mesh.0, i.opacity < 0.995, i.outline[3] > 0.0);
        all.insert(run);
        if i.casts_shadow && i.opacity >= 0.5 {
            casters.insert(run);
        }
    }
    (all.len(), all.iter().filter(|r| r.2).count(), casters.len())
}

/// What a picture costs with more and more pieces, and whether each of them is asked of the graphics chip.
fn by_pieces(library: &Library, store: MeshStore, rounds: usize) {
    let mut sets: Vec<(String, Vec<Scene>)> = vec![("played, 72 pieces".into(), played(library, 72))];
    sets.extend([72, 95, 112, 137, 180].map(|n| (format!("{n} pieces"), floor(library, n, false))));
    sets.push(("180 of the full game".into(), floor(library, 180, true)));
    let of = |s: &Scene| s.instances.iter().map(|i| store.triangle_count(i.mesh) as u64).sum::<u64>();
    let own: Vec<Vec<u64>> = sets.iter().map(|s| s.1.iter().map(of).collect()).collect();
    let mut gpu = Gpu::new(library, store);
    if let Some(out) = std::env::var_os("PICTURES") {
        gpu.draw(&sets[5].1[4]);
        let rgba = gpu.read();
        save(&PathBuf::from(out).join("floor_of_180.png"), &rgba);
    }
    gpu.renderer.set_savings(0);
    let mut empty = sets[1].1[0].clone();
    empty.instances.clear();
    gpu.draw(&empty);
    println!("with no figure at all: {:?}", gpu.renderer.triangles());
    for ((name, scenes), own) in sets.iter().zip(&own) {
        for (s, own) in scenes.iter().zip(own).take(2) {
            gpu.draw(s);
            println!("  {name}: {own} triangles of figures in the scene, the renderer counts {:?}", gpu.renderer.triangles());
        }
        let shapes: usize = scenes.iter().map(|s| s.instances.len()).sum::<usize>() / scenes.len().max(1);
        let n = scenes.len().max(1);
        println!("{name}: {} scenes, {shapes} shapes, {} triangles", scenes.len(), own.iter().sum::<u64>() / n as u64);
        let [a, b, c] = scenes.iter().map(draws).fold([0; 3], |s, d| [s[0] + d.0, s[1] + d.1, s[2] + d.2]).map(|v| v as f32 / n as f32);
        println!("  draws of figures: {a:.1} into the picture, {b:.1} lines around, {c:.1} into the shadow map, {:.1} in all", a + b + c);
    }
    // At Medium with everything saved that the game saves there, as a phone draws it, and then plainly.
    let all = SAVE_LIGHTS | SAVE_CASTERS | SAVE_TAPS | SAVE_DITHER;
    for (what, savings) in [("all savings", all), ("no savings", 0)] {
        gpu.renderer.set_savings(savings);
        let mut times = vec![Vec::new(); sets.len()];
        for set in &sets {
            gpu.time(&set.1, 2);
        }
        for round in 0..rounds {
            for k in 0..sets.len() {
                let k = if round % 2 == 0 { k } else { sets.len() - 1 - k };
                times[k].push(gpu.time(&sets[k].1, 3));
            }
        }
        println!("{what}:");
        for (t, (name, ..)) in times.iter_mut().zip(&sets) {
            let m = median(t);
            println!("  {name:20} {m:6.2} ms (from {:.2} to {:.2})", t[0], t[t.len() - 1]);
        }
    }
}

/// The busiest scene, seed 7, a picture every two seconds from 8 to 36.
fn scenes(library: &Library) -> Vec<Scene> {
    let mut sim = Sim::new(RunConfig { players: 2, scenario: Scenario::Stress, seed: 7, place: place(), ..RunConfig::default() });
    let mut stage = Stage::new(library);
    let mut out = Vec::new();
    for n in 0..=36 * 60u32 {
        for s in &mut sim.world_mut().players {
            s.balance = 3;
        }
        let w = sim.world();
        sim.step(&[play(w, 0, n), play(w, 1, n)]);
        let view = View {
            world: sim.world().clone(),
            config: *sim.config(),
            seats: Vec::new(),
            me: 0,
            phase: Phase::Playing,
            rtt_ms: None,
            partner_left: false,
        };
        let scene = stage.frame(&view, sim.events(), DT, &StageOptions::default());
        if n >= 8 * 60 && n % 120 == 0 {
            out.push(scene.clone());
        }
    }
    out
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    view: wgpu::TextureView,
    texture: wgpu::Texture,
}

impl Gpu {
    fn new(library: &Library, store: MeshStore) -> Gpu {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::VULKAN;
        let instance = wgpu::Instance::new(descriptor);
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .expect("adapter");
        println!("adapter: {}", adapter.get_info().name);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features: pick_adapter_features(&adapter),
            required_limits: pick_adapter_limits(&adapter),
            ..Default::default()
        }))
        .expect("device");
        let arena = Arena::of(place());
        let lanterns: Vec<Lantern> =
            arena.lanterns.iter().map(|l| Lantern { pos: l.pos.into(), radius: l.radius, intensity: l.intensity }).collect();
        let blockers: Vec<(Vec2, Vec2, f32)> = arena.blocks.iter().map(|b| (b.min, b.max, b.height)).collect();
        let mut renderer = Renderer::new(&device, &queue, FORMAT, store, library, &lanterns, &blockers, Tier::Medium);
        renderer.resize(&device, SIZE.0, SIZE.1);
        renderer.set_render_scale(&device, SCALE);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Gpu { device, queue, renderer, view, texture }
    }

    fn draw(&mut self, scene: &Scene) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.renderer.render(&self.device, &self.queue, &mut encoder, &self.view, scene);
        self.queue.submit([encoder.finish()]);
    }

    /// The last frame drawn.
    fn read(&mut self) -> Vec<u8> {
        let stride = (SIZE.0 * 4).next_multiple_of(256);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(stride * SIZE.1),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: None },
            },
            wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 },
        );
        self.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let data = buffer.slice(..).get_mapped_range();
        data.chunks(stride as usize).flat_map(|row| &row[..(SIZE.0 * 4) as usize]).copied().collect()
    }

    /// Milliseconds a frame, waiting for each to be finished.
    fn time(&mut self, scenes: &[Scene], times: usize) -> f64 {
        let start = Instant::now();
        for _ in 0..times {
            for scene in scenes {
                self.draw(scene);
                self.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
            }
        }
        start.elapsed().as_secs_f64() * 1000.0 / (times * scenes.len()) as f64
    }
}

/// The same frame as before and with what is saved, at Medium and at High, and how far apart the two are.
fn pictures(gpu: &mut Gpu, scene: &Scene, all: u32, out: &std::path::Path) {
    std::fs::create_dir_all(out).expect("output dir");
    for (tier, scale, savings, name) in [(Tier::Medium, SCALE, all, "medium"), (Tier::High, 1.0, SAVE_LIGHTS, "high")] {
        gpu.renderer.set_tier(&gpu.device, tier);
        gpu.renderer.set_render_scale(&gpu.device, scale);
        let [before, after] = [(0, "before"), (savings, "after")].map(|(bits, when)| {
            gpu.renderer.set_savings(bits);
            gpu.draw(scene);
            let rgba = gpu.read();
            save(&out.join(format!("cost_{name}_{when}.png")), &rgba);
            rgba
        });
        let apart: Vec<u8> = before.iter().zip(&after).map(|(a, b)| a.abs_diff(*b)).collect();
        let worst = apart.iter().copied().max().unwrap_or(0);
        let many = apart.chunks(4).filter(|p| p[..3].iter().any(|&d| d > 6)).count();
        println!("{name}: furthest apart {worst}/255, {:.2}% of pixels more than 6 apart", many as f64 * 400.0 / apart.len() as f64);
        let loud: Vec<u8> =
            apart.chunks(4).flat_map(|p| [p[0].saturating_mul(8), p[1].saturating_mul(8), p[2].saturating_mul(8), 255]).collect();
        save(&out.join(format!("cost_{name}_apart_x8.png")), &loud);
    }
}

fn save(path: &std::path::Path, rgba: &[u8]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("create png"));
    let mut png = png::Encoder::new(file, SIZE.0, SIZE.1);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header().and_then(|mut w| w.write_image_data(rgba)).expect("write png");
}

fn group_of(library: &Library) -> BTreeMap<u32, &'static str> {
    let mut out = BTreeMap::new();
    let models = [
        (&library.shuffler, "zombie"),
        (&library.sprinter, "zombie"),
        (&library.boxer, "zombie"),
        (&library.hugger, "zombie"),
        (&library.drummer, "zombie"),
        (&library.stitcher, "zombie"),
        (&library.rammer, "zombie"),
        (&library.lobber, "zombie"),
        (&library.samurai_a, "samurai"),
        (&library.samurai_b, "samurai"),
        (&library.samurai_c, "samurai"),
        (&library.samurai_d, "samurai"),
        (&library.props, "props"),
        (&library.arena, "stalls"),
    ];
    for (model, name) in models {
        for n in &model.nodes {
            if let Some(mesh) = n.mesh {
                out.insert(mesh.0, if n.name.starts_with("cap_") { "caps" } else { name });
            }
        }
    }
    out
}

fn counts(scenes: &[Scene], library: &Library, store: &MeshStore) {
    let groups = group_of(library);
    let n = scenes.len() as f32;
    let mut tris: BTreeMap<&str, f32> = BTreeMap::new();
    let (mut instances, mut casters, mut outlined, mut sprites) = (0.0, 0.0, 0.0, 0.0);
    let mut decals: BTreeMap<String, (f32, f32)> = BTreeMap::new();
    for s in scenes {
        for i in &s.instances {
            let t = store.triangle_count(i.mesh) as f32 / n;
            *tris.entry(groups.get(&i.mesh.0).copied().unwrap_or("?")).or_default() += t;
            instances += 1.0 / n;
            if i.casts_shadow && i.opacity >= 0.5 {
                casters += t;
            }
            if i.outline[3] > 0.0 {
                outlined += t;
            }
        }
        sprites += s.sprites.len() as f32 / n;
        for d in &s.decals {
            let name = format!("{:?}", d.shape);
            let name = name.split([' ', '{']).next().unwrap_or("").to_string();
            let area = match d.shape {
                DecalShape::Lane => (d.size.x + 0.15) * 2.0 * (d.size.y + 0.3),
                _ => (d.size.x * 1.08 + 0.15).powi(2) * 4.0,
            };
            let e = decals.entry(name).or_default();
            e.0 += 1.0 / n;
            e.1 += area / n;
        }
    }
    let lights: f32 = scenes.iter().map(|s| s.lights.len() as f32).sum::<f32>() / n;
    let radii: Vec<f32> = scenes.iter().flat_map(|s| s.lights.iter().map(|l| l.radius)).collect();
    println!("lights {lights:.1}, radius {:.1} on average", radii.iter().sum::<f32>() / radii.len().max(1) as f32);
    let arena: usize = library.arena.nodes.iter().filter_map(|n| n.mesh).map(|m| store.triangle_count(m)).sum();
    println!("arena triangles {arena}");
    println!("instances {instances:.0}, sprites {sprites:.0}");
    // One draw for every mesh there is in a frame.
    let meshes: usize = scenes.iter().map(|s| s.instances.iter().map(|i| i.mesh.0).collect::<std::collections::BTreeSet<_>>().len()).sum();
    let l = library;
    let models = [&l.shuffler, &l.sprinter, &l.boxer, &l.hugger, &l.drummer, &l.stitcher, &l.rammer, &l.lobber];
    let extra: std::collections::BTreeSet<u32> = models
        .iter()
        .flat_map(|m| m.nodes.iter())
        .filter(|n| n.name.ends_with("_1") || n.name.ends_with("_2"))
        .filter_map(|n| n.mesh.map(|m| m.0))
        .collect();
    let worn: usize = scenes
        .iter()
        .map(|s| s.instances.iter().map(|i| i.mesh.0).filter(|m| extra.contains(m)).collect::<std::collections::BTreeSet<_>>().len())
        .sum();
    println!("meshes in a frame {:.0}, of which second and third heads {:.0}", meshes as f32 / n, worn as f32 / n);
    println!("triangles drawn, by part: {:?}", tris.iter().map(|(k, v)| (*k, *v as u32)).collect::<Vec<_>>());
    println!("triangles casting shadows (moving things) {casters:.0}, outlined {outlined:.0}");
    for (name, (count, area)) in decals {
        println!("decals {name}: {count:.0}, {area:.0} m2");
    }
}

/// The scene with one part of it taken away, to see what that part costs.
fn without(scenes: &[Scene], what: &str) -> Vec<Scene> {
    let mut out = scenes.to_vec();
    for s in &mut out {
        match what {
            "decals" => s.decals.clear(),
            "blobs" => s.decals.retain(|d| d.shape != DecalShape::Blob),
            "outlines" => s.instances.iter_mut().for_each(|i| i.outline = [0.0; 4]),
            "shadow casters" => s.instances.iter_mut().for_each(|i| i.casts_shadow = false),
            "figures" => s.instances.clear(),
            "sprites and trails" => {
                s.sprites.clear();
                s.trails.clear();
            }
            "lights" => s.lights.clear(),
            _ => {}
        }
    }
    out
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let rounds: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(7);
    let files: Vec<(&str, Vec<u8>)> = MODELS
        .iter()
        .filter_map(|n| {
            let file = if *n == "arena" && place() == Place::Bath { "bath" } else { n };
            std::fs::read(root.join(format!("app/assets/models/{file}.glb"))).ok().map(|b| (*n, b))
        })
        .collect();
    let files: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (*n, b.as_slice())).collect();
    let (library, store) = load_library(&files).expect("models");
    if std::env::var_os("PIECES").is_some() {
        return by_pieces(&library, store, rounds);
    }
    let scenes = scenes(&library);
    counts(&scenes, &library, &store);
    let mut gpu = Gpu::new(&library, store);
    if std::env::var_os("PICTURES").is_some() {
        pictures(&mut gpu, &scenes[4], SAVE_LIGHTS | SAVE_CASTERS | SAVE_TAPS | SAVE_DITHER, &root.join("docs/local/stage"));
        return;
    }
    let all = SAVE_LIGHTS | SAVE_CASTERS | SAVE_TAPS | SAVE_DITHER;
    let parts = ["figures", "shadow casters", "outlines", "decals", "blobs", "sprites and trails", "lights"];
    let mut variants: Vec<(String, Vec<Scene>, u32)> = vec![("as before".into(), scenes.clone(), 0)];
    for (name, bit) in [("lights", SAVE_LIGHTS), ("shadow casters", SAVE_CASTERS), ("shadow taps", SAVE_TAPS), ("dither", SAVE_DITHER)] {
        variants.push((format!("only saving {name}"), scenes.clone(), bit));
    }
    variants.push(("all savings".into(), scenes.clone(), all));
    if std::env::var_os("PARTS").is_some() {
        variants.extend(parts.iter().map(|p| (format!("as before without {p}"), without(&scenes, p), 0)));
    }
    for (name, savings) in [("as before", 0), ("all savings", all)] {
        gpu.renderer.set_savings(savings);
        let (mut shadow, mut picture) = (0, 0);
        for s in &scenes {
            gpu.draw(s);
            shadow += gpu.renderer.triangles().0;
            picture += gpu.renderer.triangles().1;
        }
        let n = scenes.len() as u64;
        println!("{name}: {} triangles into the shadow map, {} into the picture", shadow / n, picture / n);
    }
    gpu.time(&scenes, 3);
    let mut times = vec![Vec::new(); variants.len()];
    for round in 0..rounds {
        for k in 0..variants.len() {
            // Every other round backwards.
            let k = if round % 2 == 0 { k } else { variants.len() - 1 - k };
            gpu.renderer.set_savings(variants[k].2);
            times[k].push(gpu.time(&variants[k].1, 3));
        }
    }
    let mut base = times[0].clone();
    let base = median(&mut base);
    // Against the same round's "as before", so that a slow spell of the machine counts for neither side.
    let paired: Vec<Vec<f64>> = times.iter().map(|t| t.iter().zip(&times[0]).map(|(a, b)| a - b).collect()).collect();
    for (k, (name, ..)) in variants.iter().enumerate() {
        let mut d = paired[k].clone();
        let m = median(&mut times[k]);
        let d = median(&mut d);
        println!("{name:40} {m:6.2} ms (from {:.2} to {:.2})  {d:+.2} ms {:+.1}%", times[k][0], times[k][rounds - 1], d / base * 100.0);
    }
}
