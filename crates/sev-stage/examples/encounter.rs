//! The Rammer as a phone has it: found in runs that nobody has arranged, written as sound and measured against all the rest.
//! `cargo run -p sev-stage --example encounter -- <what> ...`, nothing is played:
//! `shares`: how much of each sound that may warn of it lies above 300 Hz.
//! `scan <fair|bath> <seeds>`: when its first run and its first slam begin by the rules in a night of one scripted player.
//! `clip <fair|bath> <seed> <from tick> <to tick> <file.wav>`: that piece of that night.
//! `levels <seeds> <file.tsv>`: how loud each of its warnings is in a full place, whose clock is put forward by hand.

use glam::{Vec2, Vec3};
use sev_audio::{Offline, Sfx, SR};
use sev_net::{Phase, View};
use sev_render::{load_library, Library};
use sev_sim::bot::Bot;
use sev_sim::*;
use sev_stage::{Sound, Stage, StageOptions};
use std::collections::BTreeMap;
use std::io::Write;

/// The mixer's.
const CEILING: f32 = 0.84;

fn library() -> Library {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/assets/models");
    let zombies = ["shuffler", "sprinter", "boxer", "hugger", "drummer", "stitcher", "rammer", "lobber"].map(|n| format!("zombie_{n}"));
    let others = ["samurai_a", "samurai_b", "samurai_c", "samurai_d", "props"].map(String::from);
    let names: Vec<String> = zombies.into_iter().chain(others).collect();
    let read = |n: &String| std::fs::read(dir.join(format!("{n}.glb"))).unwrap_or_else(|e| panic!("{n}.glb: {e}"));
    let files: Vec<(&str, Vec<u8>)> = names.iter().map(|n| (n.as_str(), read(n))).collect();
    let files: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (*n, b.as_slice())).collect();
    load_library(&files).expect("models").0
}

/// The sounds as a new player has them in this place.
fn phone_at(place: Place) -> Offline {
    let mut phone = Offline::at(if place == Place::Bath { sev_audio::Place::Bath } else { sev_audio::Place::Fair });
    phone.set_volumes(0.7, 0.9, 0.8);
    phone.watch();
    phone
}

fn view_of(world: &World, config: RunConfig) -> View {
    View { world: world.clone(), config, seats: Vec::new(), me: 0, phase: Phase::Playing, rtt_ms: None, partner_left: false }
}

/// What lies above `f`: a Butterworth of the eighth order, as four of the second.
fn above(x: &[f32], f: f32) -> Vec<f32> {
    let w = (std::f32::consts::PI * f / SR).tan();
    let mut y = x.to_vec();
    for k in 0..4 {
        let q = 0.5 / (std::f32::consts::PI * (2 * k + 1) as f32 / 16.0).cos();
        let n = 1.0 / (1.0 + w / q + w * w);
        let (b0, b1) = (n, -2.0 * n);
        let (a1, a2) = (2.0 * (w * w - 1.0) * n, (1.0 - w / q + w * w) * n);
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        for s in &mut y {
            let out = b0 * *s + b1 * x1 + b0 * x2 - a1 * y1 - a2 * y2;
            (x2, x1, y2, y1) = (x1, *s, y1, out);
            *s = out;
        }
    }
    y
}

fn energy(x: &[f32]) -> f64 {
    x.iter().map(|s| f64::from(*s) * f64::from(*s)).sum()
}

fn db(a: f64, b: f64) -> f64 {
    10.0 * (a.max(1e-12) / b.max(1e-12)).log10()
}

fn shares() {
    let phone = phone_at(Place::Fair);
    for sfx in [Sfx::Squeak, Sfx::Kick, Sfx::Bat, Sfx::Thump, Sfx::DrumHup] {
        for pitch in [0.8, 0.9, 1.0, 1.1, 1.2, 1.35, 1.5] {
            let share = |d: &&[f32]| {
                // Played faster everything in it is higher.
                let d: Vec<f32> = d.iter().copied().chain(std::iter::repeat_n(0.0, 4800)).collect();
                format!("{:.0}", 100.0 * energy(&above(&d, 300.0 / pitch)) / energy(&d))
            };
            let all: Vec<String> = phone.variants(sfx).iter().map(share).collect();
            println!("{sfx:?} at {pitch:.2}: above 300 Hz in 100: {}", all.join(" "));
        }
        let long: Vec<String> = phone.variants(sfx).iter().map(|d| format!("{:.2}", d.len() as f32 / SR)).collect();
        println!("{sfx:?}: {} s long, level {:.2}", long.join(" "), Offline::level(sfx));
        // As it is asked for at gain 1, in the first 0.3 s: what there is of it above 300 Hz, and its highest peak.
        let loud = |d: &&[f32]| {
            let d: Vec<f32> = d.iter().take((0.3 * SR) as usize).map(|s| s * Offline::level(sfx)).collect();
            let peak = d.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            format!("{:.1}/{peak:.2}", db(energy(&above(&d, 300.0)), 0.3 * f64::from(SR)))
        };
        let loud: Vec<String> = phone.variants(sfx).iter().map(loud).collect();
        println!("{sfx:?}: above 300 Hz in dB, and peak: {}", loud.join(" "));
    }
}

/// A night of one scripted player, as the app plays it.
struct Night {
    sim: Sim,
    bot: Bot,
    config: RunConfig,
}

impl Night {
    fn new(place: Place, seed: u64) -> Night {
        let config = RunConfig { players: 1, scenario: Scenario::Night, seed, place, ..RunConfig::default() };
        Night { sim: Sim::new(config), bot: Bot::new(0, seed, 20), config }
    }
    fn step(&mut self) {
        let input = self.bot.input(self.sim.world());
        self.sim.step(&[input]);
    }
}

fn scan(place: Place, seeds: u64) {
    for seed in 1..=seeds {
        let mut night = Night::new(place, seed);
        let (mut runs, mut legs, mut slams) = (Vec::new(), Vec::new(), Vec::new());
        while night.sim.world().over.is_none() && night.sim.world().tick < 150 * TICK_HZ {
            night.step();
            let w = night.sim.world();
            for e in night.sim.events() {
                let Event::WindUp { piece, attack } = *e else { continue };
                let Some(p) = w.pieces.iter().find(|p| p.id == piece) else { continue };
                let s = &w.players[0];
                let near = w.pieces.iter().filter(|q| q.pos.distance(s.pos) < 8.0).count();
                let said = format!("{} ({:.1} m, {near} near, balance {})", w.tick, p.pos.distance(s.pos), s.balance);
                match (attack, p.shape) {
                    (AttackKind::Ram, Shape::Whole) => runs.push(said),
                    (AttackKind::Ram, _) => legs.push(said),
                    (AttackKind::Slam, _) => slams.push(said),
                    _ => {}
                }
            }
        }
        let first = |x: &[String]| x.iter().take(2).cloned().collect::<Vec<_>>().join(", ");
        let over = night.sim.world().tick;
        println!("{place:?} {seed}, to {over}: runs {} | legs {} | slams {}", first(&runs), first(&legs), first(&slams));
    }
}

/// Where a sound at `at` is heard: left or right, and how much of it is left.
fn heard_at(at: Vec2, ear: Vec3, yaw: f32) -> (f32, f32) {
    let d = Vec3::new(at.x, 0.4, at.y) - ear;
    let far = d.length();
    let fades = ((far - 18.0) / 12.0).clamp(0.0, 1.0);
    let pan = (d.dot(Vec3::new(-yaw.cos(), 0.0, yaw.sin())) / 9.0).clamp(-0.85, 0.85);
    (pan, 1.0 / (1.0 + (far / 9.0).powi(2)) * (1.0 - fades))
}

/// Whose run a warning tells of, if it is one: of those winding up the one it comes from.
fn whose(s: &Sound, world: &World, events: &[Event], ear: Vec3, yaw: f32) -> Option<PieceId> {
    let runs = |p: &&Piece| matches!(p.mind, Mind::WindUp { attack: AttackKind::Ram, .. });
    let here = |p: &&Piece| {
        let (pan, near) = heard_at(p.pos, ear, yaw);
        let begins = events.iter().any(|e| matches!(e, Event::WindUp { piece, .. } if *piece == p.id));
        // The squeak it used to have came once, as it began.
        let squeak = s.sfx != Sfx::Squeak || begins && (s.gain / near - 0.8).abs() < 1e-3;
        // A torso that slams where its legs run calls higher.
        (s.pan - pan).abs() < 1e-4 && squeak && !(s.sfx == Sfx::DrumHup && s.pitch > 1.2)
    };
    let own = matches!(s.sfx, Sfx::Squeak | Sfx::Kick | Sfx::Bat | Sfx::Thump | Sfx::DrumHup);
    world.pieces.iter().filter(runs).find(here).filter(|_| own).map(|p| p.id)
}

struct Told {
    line: String,
    sfx: Sfx,
    nth: usize,
    legs: bool,
    all: f64,
    high: f64,
}

/// Warnings that did not play to their end, by kind, in all runs whether they are measured or not.
#[derive(Default)]
struct Lost {
    asked: usize,
    left_out: BTreeMap<String, usize>,
    cut: BTreeMap<String, usize>,
}

/// As the full place of the tests: a minute of it, after twenty seconds in which it fills up.
fn full(library: &Library, place: Place, players: u8, seed: u64, lost: &mut Lost) -> Vec<Told> {
    let config = RunConfig { players, scenario: Scenario::Run, seed, place, ..RunConfig::default() };
    let mut sim = Sim::new(config);
    let late = 150 * TICK_HZ;
    (sim.world_mut().tick, sim.world_mut().score.ticks) = (late, late);
    let mut bots: Vec<Bot> = (0..players as usize).map(|k| Bot::new(k, seed * 7 + k as u64, 8)).collect();
    let (mut stage, mut phone) = (Stage::new(library), phone_at(place));
    // Every warning asked for, and of whose run it tells: piece, when that began, legs or not.
    let mut asked: Vec<Option<(PieceId, u32, bool)>> = Vec::new();
    let mut began: Vec<(PieceId, u32)> = Vec::new();
    let mut loudest = 0.0f32;
    for _ in 0..80 * TICK_HZ {
        sim.world_mut().players.iter_mut().for_each(|p| p.balance = 3);
        let inputs: Vec<PlayerInput> = bots.iter_mut().map(|b| b.input(sim.world())).collect();
        sim.step(&inputs);
        let (ear, yaw) = (stage.scene().camera.target, stage.camera_yaw());
        stage.frame(&view_of(sim.world(), config), sim.events(), DT, &StageOptions::default());
        phone.set_mood(stage.mood());
        let w = sim.world();
        for e in sim.events() {
            if let Event::WindUp { piece, attack: AttackKind::Ram } = *e {
                began.retain(|b| b.0 != piece);
                began.push((piece, w.tick));
            }
        }
        let (first, out) = (asked.len(), phone.watched().left_out);
        let mut now = Vec::new();
        for s in stage.sounds() {
            if s.warns {
                now.push((s.sfx, s.gain));
                phone.warn(s.sfx, s.gain, s.pan, s.pitch, s.due);
                asked.push(whose(s, w, sim.events(), ear, yaw).map(|id| {
                    let legs = w.pieces.iter().any(|p| p.id == id && p.shape != Shape::Whole);
                    (id, began.iter().find(|b| b.0 == id).map_or(0, |b| b.1), legs)
                }));
            } else {
                phone.play(s.sfx, s.gain, s.pan, s.pitch);
            }
        }
        loudest = phone.render(DT).iter().fold(loudest, |m, s| m.max(s.abs()));
        if phone.watched().left_out > out {
            for ((sfx, gain), own) in now.iter().zip(&asked[first..]) {
                let whose = if own.is_some() { "a run's" } else { "another's" };
                println!("  left out in tick {}, one of: {sfx:?} at {gain:.2}, {whose}", sim.world().tick);
            }
        }
    }
    let watch = phone.watched();
    println!("{place:?} {players} {seed}: {} warnings asked for, {} played, {} left out", asked.len(), watch.begun.len(), watch.left_out);
    lost.asked += asked.len();
    watch.given_up.iter().for_each(|s| *lost.left_out.entry(format!("{s:?}")).or_default() += 1);
    watch.cut.iter().for_each(|(a, b)| *lost.cut.entry(format!("{a:?} by {b:?}")).or_default() += 1);
    let window = (0.3 * SR) as usize;
    let held = limits(&watch.all);
    crowded(&phone, &held, loudest);
    let mut told: Vec<Told> = Vec::new();
    let mut before: Vec<(PieceId, u32)> = Vec::new();
    for b in &watch.begun {
        let Some((id, tick, legs)) = asked[b.asked] else { continue };
        before.push((id, tick));
        if b.at < 20 * SR as u64 || b.at as usize + window > watch.all.len() {
            continue;
        }
        let nth = before.iter().filter(|x| **x == (id, tick)).count();
        let (alone, all) = (phone.alone(b, 0.3), &watch.all[b.at as usize..][..window]);
        let mut sums = [0.0f64; 4];
        for k in 0..2 {
            let one: Vec<f32> = alone.iter().map(|s| s[k]).collect();
            let rest: Vec<f32> = all.iter().zip(&one).map(|(a, o)| a[k] - o).collect();
            let parts = [energy(&one), energy(&rest), energy(&above(&one, 300.0)), energy(&above(&rest, 300.0))];
            sums.iter_mut().zip(parts).for_each(|(s, p)| *s += p);
        }
        let (all, high) = (db(sums[0], sums[1]), db(sums[2], sums[3]));
        let down = held[b.at as usize..][..window].iter().copied().fold(1.0f32, f32::min);
        let down = 20.0 * down.log10();
        let line = format!(
            "{place:?}\t{players}\t{seed}\t{id}\t{tick}\t{legs}\t{:?}\t{nth}\t{:.2}\t{all:.2}\t{high:.2}\t{down:.2}",
            b.sfx,
            b.at as f32 / SR
        );
        told.push(Told { line, sfx: b.sfx, nth, legs, all, high });
    }
    told
}

/// How many warnings sound at once at most, how loud everything is before and after the limiter, and what it takes off.
fn crowded(phone: &Offline, held: &[f32], loudest: f32) {
    let watch = phone.watched();
    let mut ends: Vec<(u64, Sfx)> = Vec::new();
    let (mut most, mut alike, mut over) = (0, 0, 0);
    for (n, b) in watch.begun.iter().enumerate() {
        ends.retain(|e| e.0 > b.at);
        let cut = watch.cuts.iter().find(|c| c.which == n).map(|c| c.at);
        ends.push((cut.unwrap_or(b.at + (phone.long(b) * SR) as u64), b.sfx));
        // Whoever makes room for this one is gone by its beginning.
        ends.retain(|e| e.0 > b.at);
        let same = ends.iter().filter(|e| e.1 == b.sfx).count();
        (most, alike, over) = (most.max(ends.len()), alike.max(same), over + usize::from(same > 4));
    }
    let before = watch.all.iter().fold(0.0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()));
    let share = |db: f32| {
        let least = 10.0f32.powf(-db / 20.0);
        100.0 * held.iter().filter(|h| **h < least).count() as f32 / held.len() as f32
    };
    let lowest = held.iter().copied().fold(1.0f32, f32::min);
    println!(
        "  at once: {most} warnings, {alike} of a kind, {over} times more than four; peak before the limiter {before:.3}, after it {loudest:.4}; \
         it takes off {:.1} dB at most, over 1 dB in {:.2} of 100 of the time, over 3 dB in {:.2}, over 6 dB in {:.2}",
        -20.0 * lowest.log10(),
        share(1.0),
        share(3.0),
        share(6.0)
    );
}

/// How far the limiter holds everything down, sample by sample, as in the mixer.
fn limits(all: &[[f32; 2]]) -> Vec<f32> {
    let mut limit = 1.0f32;
    let one = |x: &[f32; 2]| {
        let need = (CEILING / x[0].abs().max(x[1].abs())).min(1.0);
        limit += (need - limit) * if need < limit { 0.08 } else { 0.000_15 };
        limit
    };
    all.iter().map(one).collect()
}

fn middle(mut x: Vec<f64>) -> String {
    x.sort_by(f64::total_cmp);
    let at = |k: usize| x[(x.len() - 1) * k / 100];
    format!("middle {:.1} dB, 5th {:.1}, 95th {:.1}", at(50), at(5), at(95))
}

fn levels(seeds: u64, file: &str) {
    let library = library();
    let mut out = String::from("place\tplayers\tseed\tpiece\tbegan\tlegs\tsound\tnth\tat\tall\thigh\tlimiter\n");
    for place in [Place::Fair, Place::Bath] {
        let (mut all, mut lost) = (Vec::new(), Lost::default());
        for players in [1, 2] {
            for seed in 1..=seeds {
                all.extend(full(&library, place, players, seed, &mut lost));
            }
        }
        println!("## {place:?}, all runs: {} asked for; left out {:?}; cut off {:?}", lost.asked, lost.left_out, lost.cut);
        for t in &all {
            out += &format!("{}\n", t.line);
        }
        for legs in [false, true] {
            for nth in 1..=4 {
                let those: Vec<&Told> = all.iter().filter(|t| t.legs == legs && t.nth == nth).collect();
                let mut kinds: Vec<Sfx> = those.iter().map(|t| t.sfx).collect();
                kinds.dedup();
                if !those.is_empty() {
                    let (a, b) = those.iter().map(|t| (t.all, t.high)).unzip();
                    let who = if legs { "legs" } else { "whole" };
                    println!(
                        "## {place:?}, {who}, warning {nth} {:?}, {}: {}; above 300 Hz: {}",
                        kinds.first(),
                        those.len(),
                        middle(a),
                        middle(b)
                    );
                }
            }
        }
    }
    std::fs::write(file, out).expect("the table");
}

fn wav(path: &str, data: &[f32]) -> std::io::Result<()> {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let (bytes, rate) = (data.len() as u32 * 2, SR as u32);
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + bytes).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    for n in [1u16, 2] {
        f.write_all(&n.to_le_bytes())?;
    }
    f.write_all(&rate.to_le_bytes())?;
    f.write_all(&(rate * 4).to_le_bytes())?;
    for n in [4u16, 16] {
        f.write_all(&n.to_le_bytes())?;
    }
    f.write_all(b"data")?;
    f.write_all(&bytes.to_le_bytes())?;
    for s in data {
        f.write_all(&((s * 32767.0).round() as i16).to_le_bytes())?;
    }
    f.flush()
}

fn clip(place: Place, seed: u64, from: u32, to: u32, file: &str) {
    let library = library();
    let mut night = Night::new(place, seed);
    let (mut stage, mut phone) = (Stage::new(&library), phone_at(place));
    let mut out = Vec::new();
    while night.sim.world().tick < to && night.sim.world().over.is_none() {
        night.step();
        let w = night.sim.world();
        let (ear, yaw) = (stage.scene().camera.target, stage.camera_yaw());
        stage.frame(&view_of(w, night.config), night.sim.events(), DT, &StageOptions::default());
        phone.set_mood(stage.mood());
        let at = (w.tick as f32 - from as f32) * DT;
        for s in stage.sounds() {
            if s.warns {
                phone.warn(s.sfx, s.gain, s.pan, s.pitch, s.due);
                if at >= 0.0 {
                    let of = whose(s, w, night.sim.events(), ear, yaw).map_or("", |_| " <- a Rammer's run");
                    println!("  {at:5.2} s: warning {:?} at {:.2}, loud {:.2}, side {:.2}{of}", s.sfx, s.pitch, s.gain, s.pan);
                }
            } else {
                phone.play(s.sfx, s.gain, s.pan, s.pitch);
            }
        }
        if at >= 0.0 {
            for e in night.sim.events() {
                match e {
                    Event::WindUp { attack: AttackKind::Ram | AttackKind::Slam, .. }
                    | Event::Strike { attack: AttackKind::Ram | AttackKind::Slam, .. }
                    | Event::Hurt { .. } => println!("  {at:5.2} s: {e:?}"),
                    _ => {}
                }
            }
        }
        let heard = phone.render(DT);
        if at >= 0.0 {
            out.extend(heard);
        }
    }
    let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    println!(
        "{file}: {:.1} s, peak {:.1} dBFS, rms {:.1} dBFS",
        out.len() as f32 / 2.0 / SR,
        db(f64::from(peak * peak), 1.0),
        db(energy(&out), out.len() as f64)
    );
    wav(file, &out).expect("the file");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let place = |p: &str| if p == "bath" { Place::Bath } else { Place::Fair };
    let num = |n: &str| n.parse::<u32>().expect("a number");
    match args[..] {
        ["shares"] => shares(),
        ["scan", p, seeds] => scan(place(p), num(seeds).into()),
        ["clip", p, seed, from, to, file] => clip(place(p), num(seed).into(), num(from), num(to), file),
        ["levels", seeds, file] => levels(num(seeds).into(), file),
        _ => eprintln!("shares | scan PLACE SEEDS | clip PLACE SEED FROM TO FILE | levels SEEDS FILE"),
    }
}
