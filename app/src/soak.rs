//! A long run without a window, to find what only turns up after a while: the real game on the screenshot mode's clock, played by the
//! scripted player and drawn all the way. It writes a line a second, and says what was reached, what was wrong and what it cost.

use crate::audio_glue::Audio;
use crate::cli::Options;
use crate::game::{FrameIn, Game, Insets};
use crate::gfx::{Gpu, Offscreen, Painter, Quality, SHOT_FORMAT};
use crate::net_glue::Run;
use crate::platform::Desktop;
use crate::settings::Graphics;
use glam::Vec2;
use sev_audio::Sfx;
use sev_net::{Phase, Seat, View};
use sev_sim::{
    charge_of, tune, Event, Mind, Parts, PieceId, PlayerInput, RunConfig, Shape, Sim, World, DT,
};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::time::Instant;

/// A run in which the samurai gets its balance back before every tick, so that it goes on for ever. It has no session round it.
struct Steady {
    sim: Sim,
    view: View,
    owed: f32,
    events: Vec<Event>,
    /// Who has had the word to go home, and is on its way.
    sent: Vec<PieceId>,
}

impl Steady {
    fn new(config: RunConfig, seat: Seat) -> Steady {
        let sim = Sim::new(config);
        let view = View {
            world: sim.world().clone(),
            config,
            seats: vec![seat],
            me: 0,
            phase: Phase::Playing,
            rtt_ms: None,
            partner_left: false,
        };
        Steady {
            sim,
            view,
            owed: 0.0,
            events: Vec::new(),
            sent: Vec::new(),
        }
    }
}

impl Run for Steady {
    fn update(&mut self, dt: f32, input: PlayerInput) {
        self.owed += dt;
        while self.owed > DT * 0.5 {
            self.owed -= DT;
            for s in &mut self.sim.world_mut().players {
                s.balance = tune::BALANCE;
            }
            self.sim.step(&[input]);
            self.events.extend_from_slice(self.sim.events());
            for e in self.sim.events() {
                if let Event::Homeward { piece, .. } = e {
                    self.sent.push(*piece);
                }
            }
            let truly = |id: &PieceId| self.sim.homeward().any(|(part, _)| part == *id);
            self.sent.retain(truly);
        }
        self.view.world.clone_from(self.sim.world());
        if self.view.world.over.is_some() {
            self.view.phase = Phase::Results;
        }
    }
    fn view(&self) -> &View {
        &self.view
    }
    fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
    fn homeward(&self) -> Option<Vec<PieceId>> {
        Some(self.sent.clone())
    }
    fn set_ready(&mut self, _: bool) {}
    fn start_now(&mut self) {}
    fn pause(&mut self) {}
    fn resume(&mut self) {}
    fn play_again(&mut self) {}
    fn leave(&mut self) {}
}

/// What there is of everything at one moment.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Count {
    feet: usize,
    heads: usize,
    small: usize,
    pieces: usize,
    ways: usize,
}

impl Count {
    fn of(w: &World) -> Count {
        let n = |f: &dyn Fn(&sev_sim::Piece) -> bool| w.pieces.iter().filter(|p| f(p)).count();
        Count {
            feet: n(&|p| p.shape == Shape::Whole),
            heads: n(&|p| p.parts.has(Parts::HEAD_TORSO)),
            small: n(&|p| !matches!(p.shape, Shape::Whole | Shape::Upper | Shape::Legs)),
            pieces: w.pieces.len(),
            ways: n(&|p| charge_of(p, w.ground()).is_some()),
        }
    }

    fn most(self, o: Count) -> Count {
        Count {
            feet: self.feet.max(o.feet),
            heads: self.heads.max(o.heads),
            small: self.small.max(o.small),
            pieces: self.pieces.max(o.pieces),
            ways: self.ways.max(o.ways),
        }
    }
}

/// What is wrong with the picture of this world: every piece has to be in it once, whole and solid enough to be seen.
fn missing(game: &Game, w: &World) -> Vec<String> {
    let mut bad = Vec::new();
    let mut shown = 0;
    for (id, shapes) in game.stage.figures() {
        shown += 1;
        let Some(p) = w.pieces.iter().find(|p| p.id == id) else {
            bad.push(format!("piece {id} is drawn and does not exist"));
            continue;
        };
        if shapes.is_empty() {
            bad.push(format!("nothing is drawn of piece {id}, {:?}", p.shape));
        }
        for i in shapes {
            if !i.transform.is_finite() || i.opacity < 0.2 {
                bad.push(format!("piece {id}, {:?}, cannot be seen", p.shape));
                break;
            }
        }
    }
    if shown != w.pieces.len() {
        bad.push(format!("{shown} of {} pieces are drawn", w.pieces.len()));
    }
    bad
}

/// The parts that run home, as the rules have them and as they are shown.
#[derive(Default)]
struct Homeward {
    /// Since how many frames each of them runs and is not shown so.
    off: BTreeMap<PieceId, u32>,
    /// Where everybody was in the last frame.
    was: BTreeMap<PieceId, Vec2>,
    /// Since how many frames each is shown as on its way that is not.
    past: BTreeMap<PieceId, u32>,
    sent: usize,
    most: usize,
    /// Frames in which one of them stands and waits, runs, and runs without being shown so.
    waits: u32,
    runs: u32,
    unseen: u32,
    unseen_longest: u32,
    past_longest: u32,
    /// Seconds since anybody wound up.
    calm: f32,
}

impl Homeward {
    /// Metres a second it has really come since the last frame, stuck or not.
    fn pace(&self, p: &sev_sim::Piece) -> f32 {
        self.was
            .get(&p.id)
            .map_or(0.0, |at| at.distance(p.pos) / DT)
    }

    /// One more frame. What looks or sounds like an attack on one that only runs home is wrong.
    fn look(&mut self, game: &Game, w: &World, truly: &[PieceId]) -> Vec<String> {
        let mut bad = Vec::new();
        let shown: Vec<PieceId> = game.stage.homing().collect();
        self.off.retain(|id, _| truly.contains(id));
        self.past
            .retain(|id, _| shown.contains(id) && !truly.contains(id));
        self.most = self.most.max(truly.len());
        for id in truly {
            let moves = w.pieces.iter().any(|p| p.id == *id && self.pace(p) > 3.0);
            let unseen = self.off.entry(*id).or_insert_with(|| {
                self.sent += 1;
                0
            });
            if !moves {
                self.waits += 1;
                *unseen = 0;
                continue;
            }
            self.runs += 1;
            if shown.contains(id) {
                *unseen = 0;
            } else {
                *unseen += 1;
                self.unseen += 1;
                self.unseen_longest = self.unseen_longest.max(*unseen);
            }
        }
        for id in shown.iter().filter(|id| !truly.contains(id)) {
            let since = self.past.entry(*id).or_default();
            *since += 1;
            self.past_longest = self.past_longest.max(*since);
            // Three tenths of a second is how long it may take to notice.
            if *since == 19 {
                bad.push(format!("piece {id} is shown running home and is not"));
            }
        }
        for (id, signs) in game.stage.signs() {
            if truly.contains(&id) && !signs.is_empty() {
                bad.push(format!("piece {id} runs home under the sign of an attack"));
            }
        }
        for (id, shapes) in game.stage.figures().filter(|f| truly.contains(&f.0)) {
            if shapes
                .iter()
                .any(|i| i.outline[3] > 0.0 || i.glow != [0.0; 3])
            {
                bad.push(format!("piece {id} runs home and glows"));
            }
        }
        // Words and sounds of an attack are said of whoever winds up, and of nobody else.
        let winds = |id: &PieceId| {
            w.pieces
                .iter()
                .any(|p| p.id == *id && matches!(p.mind, Mind::WindUp { .. }))
        };
        if let Some(id) = truly.iter().find(|id| winds(id)) {
            bad.push(format!("piece {id} runs home and winds up"));
        }
        let calm = !w
            .pieces
            .iter()
            .any(|p| matches!(p.mind, Mind::WindUp { .. } | Mind::Strike { .. }));
        self.calm = if calm { self.calm + DT } else { 0.0 };
        let warns = |s: Sfx| {
            matches!(
                s,
                Sfx::Squeak
                    | Sfx::GloveTap
                    | Sfx::HugAww
                    | Sfx::DrumHup
                    | Sfx::Groan
                    | Sfx::Scuttle
            )
        };
        if let Some(s) = game.stage.sounds().iter().find(|s| warns(s.sfx)) {
            if self.calm > 1.0 {
                bad.push(format!("{:?} is heard and nobody winds up", s.sfx));
            }
        }
        bad
    }

    /// The same where nobody says who runs home: whoever goes at that pace for as long as nobody else can has to be shown so.
    fn guess(&mut self, game: &Game, w: &World) -> Vec<String> {
        let shown: Vec<PieceId> = game.stage.homing().collect();
        let mut bad = Vec::new();
        for p in &w.pieces {
            let told = p.mind == Mind::Roam && p.vel.length() > 0.9 * tune::HOME_SPEED;
            let runs = told && self.pace(p) > 0.65 * tune::HOME_SPEED;
            if !runs {
                self.off.remove(&p.id);
                continue;
            }
            let since = self.off.entry(p.id).or_default();
            *since += 1;
            self.runs += 1;
            if shown.contains(&p.id) {
                *since = 0;
            } else {
                self.unseen += 1;
                self.unseen_longest = self.unseen_longest.max(*since);
                if *since == 30 {
                    bad.push(format!("piece {} runs home and is not shown so", p.id));
                }
            }
        }
        for id in &shown {
            if !self.past.contains_key(id) {
                self.sent += 1;
            }
            self.past.insert(*id, 0);
        }
        self.past.retain(|id, _| shown.contains(id));
        self.most = self.most.max(shown.len());
        for (id, signs) in game.stage.signs() {
            if shown.contains(&id) && !signs.is_empty() {
                bad.push(format!("piece {id} runs home under the sign of an attack"));
            }
        }
        bad
    }

    fn told(&self) -> String {
        let secs = |frames: u32| frames as f32 * DT;
        format!(
            "{} sent home, at most {} at once; {:.0} s of running and {:.0} s of waiting; {:.1} s of running not shown so, \
             {:.2} s at a stretch; shown so for {:.2} s too long at most",
            self.sent,
            self.most,
            secs(self.runs),
            secs(self.waits),
            secs(self.unseen),
            secs(self.unseen_longest),
            secs(self.past_longest)
        )
    }
}

/// Megabytes this program holds, those too that the system has put away on the disk.
fn memory() -> f32 {
    let told = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let of = |name| {
        let line = told.lines().find_map(|l| l.strip_prefix(name));
        line.and_then(|l| l.split_whitespace().next()?.parse::<f32>().ok())
    };
    (of("VmRSS:").unwrap_or(0.0) + of("VmSwap:").unwrap_or(0.0)) / 1000.0
}

/// The value below which `share` of them lie.
fn below(sorted: &[f32], share: f32) -> f32 {
    let at = (sorted.len() as f32 * share) as usize;
    sorted
        .get(at.min(sorted.len().saturating_sub(1)))
        .copied()
        .unwrap_or(0.0)
}

pub fn run(mut opts: Options) -> Result<(), String> {
    let seconds = opts.soak.ok_or("no --soak seconds")?;
    let table = opts.out.clone().ok_or("no --out file for the table")?;
    opts.bot = true;
    let (size, ppp) = (opts.size, opts.ppp);
    let place = opts.place.unwrap_or_default();
    let steady = opts.steady;
    let gpu = Gpu::headless()?;
    let mut quality = Quality::new(&gpu.adapter);
    quality.update(Graphics::High, 0.0);
    if let Some((tier, scale)) = opts.quality {
        (quality.tier, quality.scale) = (tier, scale);
    }
    let mut painter = Painter::new(&gpu, SHOT_FORMAT, quality.tier, place);
    let (library, _) = crate::render_glue::library(place);
    let mut game = Game::new(opts, None, &library, Box::new(Desktop), Audio::silent());
    if steady {
        let config = game.config(1);
        let seat = game.run.as_ref().map(|r| r.view().seats[0].clone());
        game.run = Some(Box::new(Steady::new(config, seat.ok_or("no run")?)));
    }
    let target = Offscreen::new(&gpu.device, size.0, size.1);
    let mut file = std::fs::File::create(&table).map_err(|e| e.to_string())?;
    let mut line = |s: String| writeln!(file, "{s}").map_err(|e| e.to_string());
    line("second,phase,run,tick,feet,heads,small,pieces,ways,shapes,memory_mb,frame_ms,worst_ms,game_ms".into())?;

    let frames = (seconds / DT) as u32;
    let (mut most, mut runs, mut was) = (Count::default(), 0, 0);
    let (mut faults, mut wrong) = (Vec::new(), 0);
    let mut home = Homeward::default();
    let (mut all, mut busy) = (Vec::new(), Vec::new());
    let mut second: Vec<(f32, f32)> = Vec::new();
    let (mut early, mut busiest, mut still) = (0.0, 0, 0);
    let began = Instant::now();
    for i in 0..frames {
        let start = Instant::now();
        let (out, ui_ppp) = game.frame(&FrameIn {
            dt: DT,
            size_px: size,
            native_ppp: ppp,
            mm_per_px: 0.15875 / crate::game::ui_ppp(size, ppp),
            insets: Insets::default(),
        });
        let thought = start.elapsed().as_secs_f32() * 1000.0;
        painter.stand_in(&gpu, game.place(), true);
        painter.paint(
            &gpu,
            &target.view,
            size,
            &quality,
            game.scene(),
            &game.egui,
            out,
            ui_ppp,
        );
        // The picture is done when the card says so.
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let took = start.elapsed().as_secs_f32() * 1000.0;
        second.push((took, thought));

        let Some(view) = game.run.as_ref().map(|r| r.view()) else {
            return Err(format!("the run was gone after {i} frames"));
        };
        let w = &view.world;
        let now = Count::of(w);
        if view.phase == Phase::Playing {
            runs += u32::from(w.tick < was || runs == 0);
            // A run that stands still proves nothing.
            still = if w.tick == was { still + 1 } else { 0 };
            was = w.tick;
            let mut bad = missing(&game, w);
            if still > 30 {
                bad.push("the run stands still".into());
            }
            if game.opts.tryout && now.ways > 2 {
                bad.push(format!("{} crooked ways at once", now.ways));
            }
            if game.opts.tryout {
                bad.extend(match game.run.as_ref().and_then(|r| r.homeward()) {
                    Some(truly) => home.look(&game, w, &truly),
                    None => home.guess(&game, w),
                });
                home.was = w.pieces.iter().map(|p| (p.id, p.pos)).collect();
            }
            let full = now.heads > tune::TRYOUT_ZOMBIES || now.feet > tune::TRYOUT_WHOLES;
            if game.opts.tryout && full {
                bad.push(format!("too many: {now:?}"));
            }
            wrong += u32::from(!bad.is_empty());
            for b in bad {
                if faults.len() < 20 {
                    faults.push(format!("{:.1} s: {b}", i as f32 * DT));
                }
            }
            most = most.most(now);
            // The first moments load and compile things.
            if i > 120 {
                all.push(took);
                if now.heads + 2 >= tune::TRYOUT_ZOMBIES {
                    busy.push(took);
                }
            }
            if now.pieces >= busiest + 4 && now.pieces > 30 {
                busiest = now.pieces;
                target.save_png(&gpu, &table.with_extension("png"))?;
            }
        }
        if (i + 1) % 60 == 0 {
            let n = second.len() as f32;
            let held = memory();
            if i < 60 * 60 {
                early = held;
            }
            line(format!(
                "{},{},{runs},{},{},{},{},{},{},{},{held:.0},{:.2},{:.2},{:.2}",
                (i + 1) / 60,
                format!("{:?}", view.phase)
                    .split(['(', ' '])
                    .next()
                    .unwrap_or(""),
                w.tick,
                now.feet,
                now.heads,
                now.small,
                now.pieces,
                now.ways,
                game.scene().instances.len(),
                second.iter().map(|s| s.0).sum::<f32>() / n,
                second.iter().map(|s| s.0).fold(0.0, f32::max),
                second.iter().map(|s| s.1).sum::<f32>() / n,
            ))?;
            second.clear();
        }
    }
    let name = |p: &Path| p.display().to_string();
    println!(
        "{}: {:.1} minutes in {:.0} s on {}, {runs} runs",
        name(&table),
        seconds / 60.0,
        began.elapsed().as_secs_f32(),
        gpu.adapter.get_info().name
    );
    println!("  most at once: {most:?}");
    if home.sent > 0 {
        println!("  {}", home.told());
    }
    println!(
        "  memory after a minute {early:.0} MB, at the end {:.0} MB",
        memory()
    );
    for (what, mut ms) in [("all", all), ("busy", busy)] {
        if ms.is_empty() {
            continue;
        }
        ms.sort_by(f32::total_cmp);
        let mean = ms.iter().sum::<f32>() / ms.len() as f32;
        println!(
            "  {what}: {} frames, {:.0} a second, {:.0} for the slowest one in a hundred",
            ms.len(),
            1000.0 / mean.max(0.001),
            1000.0 / below(&ms, 0.99).max(0.001)
        );
    }
    if wrong > 0 {
        return Err(format!(
            "{wrong} frames were wrong:\n  {}",
            faults.join("\n  ")
        ));
    }
    println!("  nothing wrong");
    Ok(())
}
