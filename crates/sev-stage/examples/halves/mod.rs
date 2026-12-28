//! Bodies of two halves, the three new kinds at what they do, announced lines and circles: worlds made by hand, seen by the camera of the game at the
//! size of a phone's screen.

use super::*;
use std::f32::consts::TAU;
use ZombieKind::*;

const FULL: (u32, u32) = (2400, 1080);
/// The kinds of the full game.
const FIVE: [ZombieKind; 5] = [Shuffler, Sprinter, Rammer, Lobber, Stitcher];
const NEW: [ZombieKind; 3] = [Rammer, Lobber, Stitcher];
/// Torso and legs.
const SIX: [(ZombieKind, ZombieKind); 6] =
    [(Rammer, Sprinter), (Lobber, Rammer), (Stitcher, Lobber), (Shuffler, Stitcher), (Sprinter, Shuffler), (Rammer, Lobber)];
const UPPER: Parts = Parts::ALL.without(Parts::LEGS);

/// The fair with one samurai and nobody else.
fn empty(hero: Vec2) -> View {
    let sim = Sim::new(RunConfig { scenario: Scenario::Quiet, ..RunConfig::default() });
    let mut view = view_of(&sim);
    view.config.scenario = Scenario::Tryout;
    view.world.players[0] = Samurai::at(hero);
    view.world.pieces[0].pos = vec2(0.0, 40.0);
    view
}

/// Something done for a while: for how long, how fast it goes ahead meanwhile, and its mind so many seconds into it.
struct Beat(f32, f32, Box<dyn Fn(f32) -> Mind>);

fn roam(secs: f32, speed: f32) -> Beat {
    Beat(secs, speed, Box::new(|_| Mind::Roam))
}

/// Wind-up, strike and what comes after it.
fn blow(attack: AttackKind, wind: f32, active: f32, recover: f32, speed: f32) -> Vec<Beat> {
    vec![
        Beat(wind, 0.0, Box::new(move |t| Mind::WindUp { attack, t, total: wind })),
        Beat(active, speed, Box::new(move |t| Mind::Strike { attack, t, total: active })),
        Beat(recover, 0.0, Box::new(move |t| Mind::Recover { t, total: recover })),
    ]
}

/// One of them doing this, one after the other, after a second of walking on the spot where it starts; seen at these moments.
fn film(
    library: &Library,
    (kind, legs): (ZombieKind, ZombieKind),
    parts: Parts,
    yaw: f32,
    beats: &[Beat],
    times: &[f32],
) -> Vec<(Scene, Vec3)> {
    let mut view = empty(vec2(0.0, 3.2));
    let start = vec2(-0.6, 0.0) - vec2(yaw.sin(), yaw.cos()) * 0.8;
    put(&mut view, kind, parts, start, yaw, Mind::Roam);
    view.world.pieces[1].legs = legs;
    let mut stage = Stage::new(library);
    let first = beats[0].1;
    let mut out = Vec::new();
    let mut t = -1.0f32;
    while out.len() < times.len() && t < 30.0 {
        let mut at = t.max(0.0);
        let beat = beats.iter().find(|b| {
            let within = at < b.0;
            at -= if within { 0.0 } else { b.0 };
            within
        });
        let (speed, mind) = match beat {
            Some(b) if t >= 0.0 => (b.1, (b.2)(at)),
            _ => (first, Mind::Roam),
        };
        view.world.tick += 1;
        let p = &mut view.world.pieces[1];
        p.vel = vec2(yaw.sin(), yaw.cos()) * speed;
        // It walks up to where it starts.
        p.pos = if t < 0.0 { start + p.vel * t } else { p.pos + p.vel * DT };
        p.mind = mind;
        let at = p.pos;
        let scene = stage.frame(&view, &[], DT, &StageOptions { reduced_motion: true, ..Default::default() });
        if t >= times[out.len()] {
            out.push((scene.clone(), Vec3::new(at.x, 0.8, at.y)));
        }
        t += DT;
    }
    out
}

fn strip(gpu: &mut Gpu, shots: &[(Scene, Vec3)], size: (u32, u32)) -> Vec<Picture> {
    shots.iter().map(|(scene, at)| window(&gpu.shoot(scene, FULL), scene, *at, size)).collect()
}

/// Everything there is of figures in black, as an outline shows it.
fn dark(scene: &Scene) -> Scene {
    let mut scene = scene.clone();
    for i in &mut scene.instances {
        (i.tint, i.glow, i.flash, i.outline) = ([0.0; 3], [0.0; 3], 0.0, [0.0; 4]);
    }
    scene
}

fn settle(library: &Library, view: &mut View, pictures: usize) -> Scene {
    let mut stage = Stage::new(library);
    for _ in 0..pictures {
        view.world.tick += 1;
        for p in view.world.pieces.iter_mut().skip(1) {
            p.pos += p.vel * DT;
        }
        stage.frame(view, &[], DT, &StageOptions { reduced_motion: true, ..Default::default() });
    }
    stage.scene().clone()
}

fn evenly(from: f32, to: f32, n: usize) -> Vec<f32> {
    (0..n).map(|k| from + (to - from) * k as f32 / (n - 1) as f32).collect()
}

pub fn halves(gpu: &mut Gpu, library: &Library, out: &Path, wanted: &[String]) {
    std::fs::create_dir_all(out).expect("output dir");
    let on = |name: &str| !wanted.iter().any(|w| w.starts_with("h_")) || wanted.iter().any(|w| *w == format!("h_{name}"));
    let save = |name: String, picture: Picture| picture.save(&out.join(format!("{name}.png")));

    // All eight walking towards the samurai, and the same as black outlines.
    if on("kinds") {
        let mut view = empty(vec2(0.0, 3.4));
        for (n, kind) in [Shuffler, Sprinter, Rammer, Lobber, Stitcher, Boxer, Hugger, Drummer].into_iter().enumerate() {
            let at = vec2((n % 5) as f32 * 2.2 - 4.4 + (n / 5) as f32 * 2.2, -0.8 - (n / 5) as f32 * 3.0);
            put(&mut view, kind, Parts::ALL, at - vec2(0.0, 1.2), 0.0, Mind::Roam);
            view.world.pieces.last_mut().unwrap().vel = vec2(0.0, 1.2);
        }
        let scene = settle(library, &mut view, 61);
        save("kinds".into(), gpu.shoot(&scene, FULL));
        save("kinds_dark".into(), gpu.shoot(&dark(&scene), FULL));
    }

    if on("walk") {
        for (from, yaw) in [("front", 0.5f32), ("side", 1.45), ("back", 3.5)] {
            let mut all = Vec::new();
            for kind in NEW {
                let speed = if kind == Rammer { tune::RAMMER_SPEED } else { tune::SHUFFLER_SPEED };
                all.extend(strip(
                    gpu,
                    &film(library, (kind, kind), Parts::ALL, yaw, &[roam(9.0, speed)], &evenly(0.0, 0.98, 8)),
                    (290, 300),
                ));
            }
            save(format!("walk_{from}"), side_by_side(&all, 8));
        }
    }

    if on("strike") {
        use AttackKind::*;
        for kind in NEW {
            let mut all = Vec::new();
            let mut blows: Vec<(Vec<Beat>, f32)> = vec![(blow(Swat, 0.70, 0.15, 0.5, 0.0), 1.5)];
            if kind == Rammer {
                let run = tune::RAM.travel / tune::RAM_SPEED;
                blows.push((blow(Ram, 1.4, run * 0.4, tune::RAM_STUNNED, tune::RAM_SPEED), 4.0));
                blows.push((blow(Slam, 1.2, 0.2, 1.3, 0.0), 2.7));
            }
            blows.push((blow(Headbutt, 0.60, 0.25, 0.6, 2.0), 1.5));
            for (beats, long) in blows {
                all.extend(strip(gpu, &film(library, (kind, kind), Parts::ALL, 0.7, &beats, &evenly(0.05, long, 8)), (290, 320)));
            }
            if kind == Rammer {
                // The slam is the torso's: with both fists, and with the one it has left.
                for parts in [UPPER, UPPER.without(LIMB_R)] {
                    let beats = blow(Slam, 1.2, 0.2, 1.3, 0.0);
                    all.extend(strip(gpu, &film(library, (kind, kind), parts, 0.7, &beats, &evenly(0.05, 2.7, 8)), (290, 320)));
                }
            }
            save(format!("strike_{}", name(kind)), side_by_side(&all, 8));
        }
    }

    // On its face, up again; the torso by itself; the legs by themselves; one leg.
    if on("parts") {
        for kind in NEW {
            let mut all = Vec::new();
            let falls = [Beat(1.2, 0.0, Box::new(|t| Mind::Tripped { t, total: 1.2 }) as Box<dyn Fn(f32) -> Mind>), roam(2.0, 1.0)];
            all.extend(strip(gpu, &film(library, (kind, kind), Parts::ALL, 0.7, &falls, &evenly(0.05, 1.8, 8)), (290, 300)));
            let knocked = [Beat(0.8, 1.0, Box::new(|t| Mind::Tumble { t, total: 0.8 }) as Box<dyn Fn(f32) -> Mind>), roam(2.0, 1.0)];
            all.extend(strip(gpu, &film(library, (kind, kind), Parts::ALL, 0.7, &knocked, &evenly(0.05, 1.2, 8)), (290, 300)));
            for parts in [UPPER, UPPER.without(LIMB_R), Parts::HEAD_TORSO, Parts::LEGS, Parts::LEG_L] {
                let speed = if parts == Parts::LEGS { 1.6 } else { 0.6 };
                all.extend(strip(gpu, &film(library, (kind, kind), parts, 0.7, &[roam(9.0, speed)], &evenly(0.0, 1.4, 8)), (290, 300)));
            }
            save(format!("parts_{}", name(kind)), side_by_side(&all, 8));
        }
    }

    // Six mixtures from in front, from behind and at a blow.
    if on("six") {
        let mut all = Vec::new();
        for (torso, legs) in SIX {
            for yaw in [0.35f32, 3.5] {
                all.extend(strip(gpu, &film(library, (torso, legs), Parts::ALL, yaw, &[roam(9.0, 1.3)], &evenly(0.1, 0.9, 4)), (290, 310)));
            }
        }
        save("six_walk".into(), side_by_side(&all, 8));
        let mut all = Vec::new();
        for (torso, legs) in SIX {
            let beats = blow(AttackKind::Swat, 0.70, 0.15, 0.5, 0.0);
            all.extend(strip(gpu, &film(library, (torso, legs), Parts::ALL, 0.5, &beats, &evenly(0.05, 1.45, 8)), (290, 310)));
        }
        save("six_strike".into(), side_by_side(&all, 8));
    }

    // Every torso on every pair of legs, from in front and from behind: the thread.
    if on("seam") {
        for (from, yaw) in [("front", 0.0f32), ("back", TAU / 2.0)] {
            let mut all = Vec::new();
            for torso in FIVE {
                let mut view = empty(vec2(0.0, 3.6));
                for (n, legs) in FIVE.into_iter().enumerate() {
                    put(&mut view, torso, Parts::ALL, vec2(n as f32 * 2.0 - 4.0, 0.0), yaw, Mind::Roam);
                    view.world.pieces.last_mut().unwrap().legs = legs;
                }
                let scene = settle(library, &mut view, 70);
                all.push(window(&gpu.shoot(&scene, FULL), &scene, Vec3::new(0.0, 0.8, 0.0), (1500, 260)));
            }
            save(format!("seam_{from}"), side_by_side(&all, 1));
        }
    }

    // How many pixels of the thread are in sight, from eight sides, walking: only when asked for by name, for it takes a while.
    if wanted.iter().any(|w| w == "h_thread") {
        thread_in_sight(gpu, library);
    }

    // Lines and circles as announced: bends, a line that is run, circles near and far from landing.
    if on("lines") {
        let mut view = empty(vec2(0.6, 1.4));
        put(&mut view, Rammer, Parts::ALL, vec2(-4.6, -1.8), 1.2, Mind::WindUp { attack: AttackKind::Ram, t: 1.1, total: 1.4 });
        put(&mut view, Sprinter, Parts::LEGS, vec2(5.0, -3.4), -1.9, Mind::WindUp { attack: AttackKind::LegCharge, t: 0.6, total: 0.9 });
        put(&mut view, Lobber, Parts::ALL, vec2(-1.8, -4.6), 0.4, Mind::Roam);
        put(&mut view, Lobber, Parts::ALL, vec2(4.4, 1.0), -1.2, Mind::Roam);
        view.world.pieces[2].legs = Sprinter;
        let tick = view.world.tick + 75;
        let mut points = [Vec2::ZERO; 5];
        points[..2].copy_from_slice(&[vec2(-4.6, -1.8), vec2(5.6, 1.6)]);
        view.world.ways.push(Way { piece: 100 + 1, points, count: 2, half: 0.9, from: tick + 18, ticks: 94 });
        points[..4].copy_from_slice(&[vec2(5.0, -3.4), vec2(1.4, -4.6), vec2(-1.0, 0.4), vec2(-3.6, 2.6)]);
        view.world.ways.push(Way { piece: 100 + 2, points, count: 4, half: 0.45, from: tick + 40, ticks: 70 });
        view.world.circles.push(Circle { piece: 100 + 3, at: vec2(1.4, 1.0), radius: 1.2, lands: tick + 12 });
        view.world.circles.push(Circle { piece: 100 + 4, at: vec2(-2.4, 2.8), radius: 1.2, lands: tick + 60 });
        let scene = settle(library, &mut view, 75);
        save("lines".into(), gpu.shoot(&scene, FULL));
    }

    // A full floor with four samurai among them: every kind, every mixture, halves and limbs.
    if on("floor") {
        let r = |n: u32| (n.wrapping_mul(0x9E37_79B9) >> 8) as f32 / (1u32 << 24) as f32;
        let mut view = empty(vec2(0.0, 1.6));
        view.world.players = [vec2(0.0, 1.6), vec2(-3.4, 0.2), vec2(3.2, -1.2), vec2(1.2, -3.8)].map(Samurai::at).into_iter().collect();
        let small =
            [Parts::LEG_L, UPPER.without(Parts::HEAD_TORSO).without(LIMB_R), Parts::LEG_R, LIMB_R, Parts::PALM_R.with(Parts::FINGERS_R)];
        let mut k = 0;
        while view.world.pieces.len() < 181 {
            k += 1;
            let at = vec2(r(k) * 40.0 - 20.0, r(k ^ 0x5555) * 26.0 - 13.0);
            let clear = view.world.players.iter().all(|s| s.pos.distance(at) > 1.3);
            if !geom::is_free(Arena::fair(), at, 0.45) || !clear {
                continue;
            }
            let n = view.world.pieces.len();
            let kind = FIVE[n / 9 % 5];
            let (parts, legs) = match n % 9 {
                0 | 3 => (Parts::ALL, FIVE[n / 45 % 5]),
                1 => (UPPER, kind),
                2 => (Parts::LEGS, kind),
                _ => (small[n % 5], kind),
            };
            let s = view.world.players.iter().map(|s| s.pos).min_by(|a, b| a.distance(at).total_cmp(&b.distance(at))).unwrap();
            let to = (s - at).normalize();
            let mind = match n {
                9 | 21 | 36 | 66 => Mind::WindUp { attack: AttackKind::Swat, t: 0.4, total: 0.8 },
                _ if n % 9 > 3 && n.is_multiple_of(4) => Mind::Tripped { t: 0.8, total: 1e9 },
                _ => Mind::Roam,
            };
            put(&mut view, kind, parts, at, to.x.atan2(to.y), mind);
            view.world.pieces.last_mut().unwrap().legs = if parts == Parts::ALL { legs } else { kind };
        }
        let scene = settle(library, &mut view, 75);
        println!("  floor: {} pieces, {} shapes", view.world.pieces.len(), scene.instances.len());
        save("floor_four".into(), gpu.shoot(&scene, FULL));
    }
}

/// The same picture with the thread and without it: what differs and has the colour of the thread is thread in sight.
fn thread_in_sight(gpu: &mut Gpu, library: &Library) {
    let models = [&library.shuffler, &library.sprinter, &library.rammer, &library.lobber, &library.stitcher];
    let threads: Vec<u32> = models.iter().filter_map(|m| m.find("seam_waist").and_then(|n| m.nodes[n].mesh)).map(|m| m.0).collect();
    for torso in FIVE {
        let mut seen = [[0usize; 8]; 5];
        for row in 0..8 {
            let side = row as f32 * TAU / 8.0;
            for pictures in [60usize, 73, 86, 99] {
                let mut view = empty(vec2(0.0, 3.6));
                let vel = vec2(side.sin(), side.cos()) * 1.2;
                let at = |n: usize| vec2(n as f32 * 2.3 - 4.6, 0.0);
                for (n, legs) in FIVE.into_iter().enumerate() {
                    put(&mut view, torso, Parts::ALL, at(n) - vel * pictures as f32 * DT, side, Mind::Roam);
                    let p = view.world.pieces.last_mut().unwrap();
                    (p.legs, p.vel) = (legs, vel);
                }
                let scene = settle(library, &mut view, pictures);
                let mut bare = scene.clone();
                bare.instances.retain(|i| !threads.contains(&i.mesh.0));
                let (with, without) = (gpu.shoot(&scene, FULL), gpu.shoot(&bare, FULL));
                for (n, seen) in seen.iter_mut().enumerate() {
                    let here = Vec3::new(at(n).x, 0.8, at(n).y);
                    let (a, b) = (window(&with, &scene, here, (210, 300)), window(&without, &scene, here, (210, 300)));
                    seen[row] += a
                        .rgba
                        .chunks(4)
                        .zip(b.rgba.chunks(4))
                        .filter(|(a, b)| {
                            let off: i32 = (0..3).map(|c| (i32::from(a[c]) - i32::from(b[c])).abs()).sum();
                            off > 60 && (i32::from(a[0]) + i32::from(a[1])) / 2 - i32::from(a[2]) > 50
                        })
                        .count();
                }
            }
        }
        for (n, legs) in FIVE.into_iter().enumerate().filter(|(_, l)| *l != torso) {
            let each = seen[n].map(|s| s / 4);
            println!("  thread {torso:?} on {legs:?}: least {:>3}, round from the front {each:?}", each.iter().min().unwrap());
        }
    }
}

fn name(kind: ZombieKind) -> &'static str {
    match kind {
        Rammer => "rammer",
        Lobber => "lobber",
        _ => "stitcher",
    }
}
