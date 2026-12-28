//! Whether the phone that joined has everybody where the host has them, above all whoever is about to strike: a blow that is drawn beside the body that
//! strikes it can hurt without touching anybody to be seen.
//!
//! Whole games are counted by hand:
//! `LINK=good|blue|bad|poor SEEDS=5000,5070 cargo test --release -p sev-net where_both_phones -- --nocapture`. With `KEEP=folder` both thumbs are written
//! down there as they go, or played back if they are there already: so two builds are compared over the very same games. `ONE=5067,4,9400,9480` tells
//! what becomes of one piece in one game from tick to tick, on both phones.

use super::felt::Rusher;
use super::net::*;
use super::repairs::{a_full_place_and_a_small_part, put_to};
use super::review6::{phone_with, GUEST_FRAME};
use super::warning::gap;
use crate::ahead::{foretold, FORETOLD};
use crate::among::Word;
use crate::predict::Predictor;
use crate::rules::REAL;
use crate::snapshot::tests::busy_world;
use crate::wire::{control, snapshot_message, SeatInfo, ToGuest};
use crate::{Carrier, Phase};
use glam::{vec2, Vec2};
use sev_sim::cut::shape_of;
use sev_sim::tune::AWAY_TIME;
use sev_sim::{
    is_charge, Action, AttackKind, Event, Mind, Parts, PieceId, Place, PlayerInput, RunConfig,
    Samurai, Scenario, Shape, Sim, Stance, Swing, World, ZombieKind, DT,
};
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write;

// ------------------------------------------------------------------------------------------------------------------------------- both thumbs again

const ACTIONS: [Action; 11] = [
    Action::Slash(Swing::Left),
    Action::Slash(Swing::Right),
    Action::Slash(Swing::UpLeft),
    Action::Slash(Swing::UpRight),
    Action::Slash(Swing::DownLeft),
    Action::Slash(Swing::DownRight),
    Action::Spin { clockwise: true },
    Action::Spin { clockwise: false },
    Action::Jump,
    Action::Roll,
    Action::Ping,
];

pub type Move = (Vec2, Option<Action>);

/// Two who run and roll into everybody, or what they did in another build in the same game.
pub struct Thumbs {
    live: Option<[Rusher; 2]>,
    written: String,
    last: [Move; 2],
    /// Millisecond, whose, and what, the first to come at the end.
    kept: Vec<(u64, usize, Move)>,
    file: Option<String>,
}

impl Thumbs {
    pub fn new(link: &str, seed: u64) -> Thumbs {
        let file = std::env::var("KEEP").ok();
        let file = file.map(|dir| format!("{dir}/{link}_{seed}.txt"));
        let kept = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok());
        let read = |line: &str| {
            let n: Vec<u64> = line.split(' ').map(|n| n.parse().unwrap()).collect();
            let mv = Vec2::new(f32::from_bits(n[2] as u32), f32::from_bits(n[3] as u32));
            (
                n[0],
                n[1] as usize,
                (mv, ACTIONS.get(n[4] as usize).copied()),
            )
        };
        Thumbs {
            live: kept
                .is_none()
                .then(|| [0, 1].map(|i| Rusher::new(i, seed * 16 + i as u64))),
            written: String::new(),
            last: [(Vec2::NAN, None); 2],
            kept: kept.map_or(vec![], |k| k.lines().rev().map(read).collect()),
            file,
        }
    }

    pub fn input(&mut self, ms: u64, duo: &Duo) -> [Move; 2] {
        let Some(live) = &mut self.live else {
            // A tap is for once, a direction until there is another.
            self.last.iter_mut().for_each(|l| l.1 = None);
            while let Some((_, who, what)) = self.kept.pop_if(|k| k.0 <= ms) {
                self.last[who] = what;
            }
            return self.last;
        };
        let now = [
            live[0].input(duo.host.world()),
            live[1].input(duo.guest.world()),
        ];
        for (who, (mv, tap)) in now.iter().enumerate() {
            if *mv != self.last[who].0 || tap.is_some() {
                let tap = tap.map_or(99, |t| ACTIONS.iter().position(|a| *a == t).unwrap());
                let (x, y) = (mv.x.to_bits(), mv.y.to_bits());
                writeln!(self.written, "{ms} {who} {x} {y} {tap}").unwrap();
            }
        }
        self.last = now;
        now
    }

    pub fn keep(&self) {
        if let (Some(file), Some(_)) = (&self.file, &self.live) {
            std::fs::write(file, &self.written).unwrap();
        }
    }
}

// ------------------------------------------------------------------------------------------------------------------------- where the host has them

#[derive(Clone, Copy)]
struct There {
    at: Vec2,
    mind: Mind,
}

#[derive(Default)]
struct HostTick {
    pieces: BTreeMap<PieceId, There>,
    samurai: Vec<Samurai>,
    /// Whom the samurai of whoever joined was hurt by.
    hurt_by: Vec<PieceId>,
    what: Vec<String>,
}

thread_local! {
    static HOST: RefCell<BTreeMap<u32, HostTick>> = RefCell::default();
    /// Hurts by somebody who did not strike in that tick, or was down in the one before.
    static BY_THE_FALLEN: RefCell<Vec<String>> = RefCell::default();
}

fn is_down(m: &Mind) -> bool {
    matches!(
        m,
        Mind::Tumble { .. } | Mind::Tripped { .. } | Mind::Held { .. }
    )
}

fn each_tick(world: &World, events: &[Event]) {
    let mut now = HostTick {
        samurai: world.players.clone(),
        ..Default::default()
    };
    now.pieces = world
        .pieces
        .iter()
        .map(|p| {
            (
                p.id,
                There {
                    at: p.pos,
                    mind: p.mind,
                },
            )
        })
        .collect();
    HOST.with_borrow_mut(|h| {
        for e in events {
            if let Event::Hurt { player, piece, .. } | Event::Tripped { player, piece } = *e {
                if player == 1 {
                    now.hurt_by.push(piece);
                }
                let before = h.last_key_value().and_then(|h| h.1.pieces.get(&piece));
                let strikes = |t: &There| matches!(t.mind, Mind::Strike { .. });
                let fell = before.is_some_and(|t| is_down(&t.mind));
                if fell || !now.pieces.get(&piece).is_some_and(strikes) {
                    let is = now.pieces.get(&piece).map(|t| t.mind);
                    let line = format!(
                        "tick {} {e:?}: {is:?} after {:?}",
                        world.tick,
                        before.map(|t| t.mind)
                    );
                    BY_THE_FALLEN.with_borrow_mut(|b| b.push(line));
                }
            }
            if matches!(
                e,
                Event::Bumped { .. }
                    | Event::Hurt { .. }
                    | Event::Cut { .. }
                    | Event::Flung { .. }
                    | Event::Bat { .. }
            ) {
                now.what.push(format!("{e:?}"));
            }
        }
        h.insert(world.tick, now);
        while h.len() > 400 {
            h.pop_first();
        }
    });
}

fn host_at(moment: f64, id: PieceId) -> Option<There> {
    HOST.with_borrow(|h| {
        let a = h.get(&(moment.floor() as u32))?.pieces.get(&id)?;
        let b = h.get(&(moment.ceil() as u32))?.pieces.get(&id)?;
        let at = a.at.lerp(b.at, moment.fract() as f32);
        Some(There { at, ..*a })
    })
}

// ---------------------------------------------------------------------------------------------------------------------------------- what is counted

#[derive(Clone)]
struct Look {
    seed: u64,
    now: f64,
    id: PieceId,
    mind: Mind,
    shape: Shape,
    at: Vec2,
    me: Vec2,
    /// The moment it is shown at as an attacker, and the own clock.
    shown: f64,
    own: f64,
    /// How much of it is drawn by the own clock because it is near.
    share: f32,
    hid: f32,
    /// What is still hidden of corrections, in what is drawn: in this picture and in the one before.
    hides: [f32; 2],
    begins: bool,
    newest: u32,
    step: f32,
    /// Drawn striking, it gets to the samurai as drawn.
    touches: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Does {
    WindsUp,
    Strikes,
    IsDown,
    Else,
}

fn does(m: &Mind) -> Does {
    match m {
        Mind::WindUp { .. } => Does::WindsUp,
        Mind::Strike { .. } => Does::Strikes,
        _ if is_down(m) => Does::IsDown,
        _ => Does::Else,
    }
}

/// One picture of somebody: by how much it is off, and how far it went since the one before.
struct Off {
    by: f32,
    step: f32,
    does: Does,
    /// Something of a correction was hidden in it, or in the one before.
    hides: bool,
    /// A blade or a blow has sent it off, on this screen or on the host.
    struck: bool,
}

/// A blow drawn beginning.
struct Begun {
    look: Look,
    by: f32,
    host: There,
    hurts: bool,
    /// In which tick of the blow that is, on the host.
    hurts_in: Option<u32>,
    /// What was hidden in each picture of the blow until the first with nothing, and in which one there was word of a hurt by it.
    made_up: Vec<f32>,
    told_in: Option<usize>,
    why: String,
}

/// A blow drawn of somebody whom the host has down by that moment.
struct Fallen {
    look: Look,
    /// It began to be drawn after that.
    begins: bool,
    touches: bool,
    pictures: u32,
}

#[derive(Default)]
struct Count {
    offs: Vec<Off>,
    begun: Vec<Begun>,
    fallen: Vec<Fallen>,
    by_the_fallen: Vec<String>,
}

impl Count {
    fn add(&mut self, mut more: Count) {
        self.offs.append(&mut more.offs);
        self.begun.append(&mut more.begun);
        self.fallen.append(&mut more.fallen);
        self.by_the_fallen.append(&mut more.by_the_fallen);
    }
}

/// What went on before a blow that is drawn elsewhere than it is struck.
fn why(w: &Look) -> String {
    HOST.with_borrow(|h| {
        let there = |t: u32| h.get(&t).and_then(|h| h.pieces.get(&w.id)).copied();
        let end = w.shown.ceil() as u32;
        let is = |t: &u32, d: Does| there(*t).is_some_and(|p| does(&p.mind) == d);
        let Some(strikes) = (end - 4..=end + 1).find(|t| is(t, Does::Strikes)) else {
            return "came to nothing on the host".into();
        };
        let mut since = strikes - 1;
        while is(&(since - 1), Does::WindsUp) {
            since -= 1;
        }
        let (place, struck) = (there(since).unwrap().at, there(strikes).unwrap().at);
        // Who was nearest as it was last moved away from its place.
        let mut last = String::from("never moved away");
        for t in since + 1..strikes {
            let (a, b) = (there(t - 1).unwrap().at, there(t).unwrap().at);
            if b.distance(place) > a.distance(place) + 0.02 {
                let s = &h[&t].samurai;
                let far = |k: &usize| s[*k].pos.distance(b);
                let who = (0..s.len()).min_by(|x, y| far(x).total_cmp(&far(y))).unwrap();
                let rolls = matches!(s[who].stance, Stance::Roll { .. });
                last = format!("last moved away {} ticks before by {who}{}", strikes - t, if rolls { " rolling" } else { "" });
            }
        }
        let class = match (struck.distance(place) > 0.1, w.at.distance(place) > 0.15) {
            (true, false) => "host did not get back, joiner drew it at its place",
            (true, true) => "host did not get back, joiner drew it elsewhere",
            (false, true) => "host got back, joiner drew it elsewhere",
            (false, false) => "small on both sides",
        };
        format!("{class}; {last}; host off its place {:.2}, joiner {:.2}; newest word {} before the blow", struck.distance(place), w.at.distance(place), strikes as i64 - w.newest as i64)
    })
}

/// Whether the blow that is drawn beginning here hurts whoever joined, on the host.
fn hurts(w: &Look) -> Option<u32> {
    HOST.with_borrow(|h| {
        let from = w.shown.ceil() as u32 - 4;
        let (mut struck, mut since) = (false, 0);
        for (tick, now) in h.range(from..) {
            let strikes = now
                .pieces
                .get(&w.id)
                .is_some_and(|p| does(&p.mind) == Does::Strikes);
            if strikes && !struck {
                since = *tick;
            }
            if strikes && now.hurt_by.contains(&w.id) {
                return Some(tick - since);
            }
            if struck && !strikes {
                return None;
            }
            struck |= strikes;
        }
        None
    })
}

/// What came of a blow that was drawn beginning, once it is over.
fn end_of(b: Begun, blows: &BTreeMap<PieceId, (f64, Vec<f32>, Option<usize>)>) -> Begun {
    let hurts_in = hurts(&b.look);
    let drawn = blows.get(&b.look.id).filter(|d| d.0 == b.look.now);
    let hidden = drawn.map_or(&[][..], |d| &d.1);
    Begun {
        hurts: hurts_in.is_some(),
        hurts_in,
        made_up: hidden.iter().copied().take_while(|h| *h > 0.01).collect(),
        told_in: drawn.and_then(|d| d.2),
        ..b
    }
}

fn link_of(name: &str) -> (Weather, Carrier) {
    match name {
        "good" => (CALM, Carrier::Wifi),
        "blue" => (RADIO, Carrier::Bluetooth),
        "bad" => (ROUGH, Carrier::Wifi),
        "poor" => (Weather { loss: 0.0, ..POOR }, Carrier::Bluetooth),
        _ => panic!("good, blue, bad or poor"),
    }
}

/// One game of 80 s. `one`: the piece and the ticks to tell of.
fn play(link: &str, seed: u64, one: Option<(PieceId, u32, u32)>) -> Count {
    let (weather, carrier) = link_of(link);
    HOST.take();
    BY_THE_FALLEN.take();
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            skip_to: 100,
            each_tick: Some(each_tick),
            ..Default::default()
        }
    });
    let place = [Place::Fair, Place::Bath][seed as usize % 2];
    let scenario = [Scenario::Run, Scenario::Night][seed as usize / 2 % 2];
    let wanted = RunConfig {
        seed,
        place,
        ..config(scenario)
    };
    let mut duo = Duo::new(seed, weather, carrier, wanted);
    duo.play();
    let mut thumbs = Thumbs::new(link, seed);
    let mut count = Count::default();
    let (mut waits, mut begun) = (VecDeque::<Look>::new(), VecDeque::<Begun>::new());
    let mut before: BTreeMap<PieceId, (bool, Vec2, f32)> = BTreeMap::new();
    // Of every blow drawn: when it began, what was hidden in each picture of it, and in which there was word of a hurt by it.
    let mut blows: BTreeMap<PieceId, (f64, Vec<f32>, Option<usize>)> = BTreeMap::new();
    let mut words: Vec<PieceId> = Vec::new();
    let mut falls: BTreeMap<PieceId, Fallen> = BTreeMap::new();
    let (mut last, mut told, mut heard) = (f64::MIN, 0, 0);
    for ms in 0..80_000u64 {
        duo.pass(0.001);
        if !duo.both(|p| *p == Phase::Playing) {
            break;
        }
        let now = ms as f64 / 1000.0;
        let moves = thumbs.input(ms, &duo);
        for ((mv, tap), phone) in moves.into_iter().zip([&mut duo.host, &mut duo.guest]) {
            phone.thumb.hold = Some(mv);
            phone.thumb.tap = phone.thumb.tap.or(tap);
        }
        for e in std::mem::take(&mut duo.guest.events) {
            if let Event::Hurt {
                player: 1, piece, ..
            }
            | Event::Tripped { player: 1, piece } = e
            {
                words.push(piece);
            }
        }
        let tick = HOST.with_borrow(|h| h.last_key_value().map_or(0, |l| *l.0));
        let g = duo.guest.session.guest_for_tests();
        let world = duo.guest.world();
        let me = world.players[1].pos;
        if let Some((id, from, to)) = one {
            if tick != told && (from..=to).contains(&tick) {
                HOST.with_borrow(|h| {
                    let h = &h[&tick];
                    let s: Vec<String> = h
                        .samurai
                        .iter()
                        .map(|s| format!("{:.2} {:?}", s.pos, s.stance))
                        .collect();
                    if let Some(p) = h.pieces.get(&id) {
                        println!(
                            "{now:.3} HOST {tick} {:.2} {:.2?} | {}",
                            p.at,
                            p.mind,
                            s.join(" , ")
                        );
                    }
                    h.what.iter().for_each(|w| println!("    {w}"));
                });
            }
            told = tick;
            let newest = g.replica.tracks.get(&id).and_then(|t| t.samples.back());
            if let Some((n, p)) = newest.filter(|(n, _)| *n != heard) {
                heard = *n;
                if (from..=to).contains(n) {
                    println!("{now:.3} WORD of {n}: {:.2} {:.2?}", p.pos, p.mind);
                }
            }
        }
        if g.replica.at() == last {
            continue;
        }
        last = g.replica.at();
        let Some(own) = g.replica.own else { continue };
        for p in &world.pieces {
            if !matches!(p.shape, Shape::Whole | Shape::Upper | Shape::Legs) {
                continue;
            }
            let (share, hid) = g.predictor.share(p.id);
            let strikes = does(&p.mind) == Does::Strikes;
            let hides = g.replica.ahead.hides(p.id) * (1.0 - share) + hid * share;
            let was = before.insert(p.id, (strikes, p.pos, hides));
            if strikes && was.is_some_and(|w| !w.0) {
                blows.insert(p.id, (now, Vec::new(), None));
            }
            if let Some(b) = blows.get_mut(&p.id).filter(|_| strikes) {
                b.1.push(hides);
                if words.contains(&p.id) {
                    b.2.get_or_insert(b.1.len());
                }
            }
            if let Some((_, from, to)) = one.filter(|o| o.0 == p.id) {
                if (from as f64..=to as f64).contains(&own) {
                    let shown = g.replica.ahead.moment(p.id);
                    println!("{now:.3} GUEST own {own:.2} at {last:.2} drawn {:.2} {:.2?} me {me:.2}, shown {shown:.2?}, share {share:.2}, hid {hid:.2}", p.pos, p.mind);
                }
            }
            if p.pos.distance(me) > 6.0 || matches!(p.mind, Mind::Arrive { .. }) {
                continue;
            }
            let from = match p.mind {
                Mind::Strike { t, attack, .. } if attack != AttackKind::Slam => p.pos - p.vel * t,
                _ => p.pos,
            };
            waits.push_back(Look {
                seed,
                now,
                id: p.id,
                mind: p.mind,
                shape: p.shape,
                at: p.pos,
                me,
                shown: g.replica.ahead.moment(p.id).unwrap_or(last),
                own,
                share,
                hid,
                hides: [hides, was.map_or(0.0, |w| w.2)],
                begins: strikes && was.is_some_and(|w| !w.0),
                newest: g.replica.newest,
                step: was.map_or(0.0, |w| w.1.distance(p.pos)),
                touches: strikes && gap(p, from, me) <= 0.0,
            });
        }
        words.clear();
        let is_past = |t: f64| t.ceil() as u32 + 1 < tick;
        while let Some(w) = waits.pop_front_if(|w| is_past(w.own.max(w.shown))) {
            let there = (host_at(w.shown, w.id), host_at(w.own, w.id));
            if does(&w.mind) == Does::Strikes {
                // One that is not there any more has become part of somebody.
                if there.0.is_none_or(|t| is_down(&t.mind)) {
                    let f = falls.entry(w.id).or_insert_with(|| Fallen {
                        look: w.clone(),
                        begins: w.begins,
                        touches: false,
                        pictures: 0,
                    });
                    f.touches |= w.touches;
                    f.pictures += 1;
                }
            } else {
                count.fallen.extend(falls.remove(&w.id));
            }
            let (Some(a), Some(b)) = there else { continue };
            let host = There {
                at: a.at.lerp(b.at, w.share),
                ..a
            };
            let by = host.at.distance(w.at);
            count.offs.push(Off {
                by,
                step: w.step,
                does: does(&w.mind),
                hides: w.hides.iter().any(|h| *h > 0.01),
                struck: [&w.mind, &a.mind, &b.mind].iter().any(|m| is_down(m)),
            });
            if w.begins {
                let why = if by > 0.15 { why(&w) } else { String::new() };
                begun.push_back(Begun {
                    look: w,
                    by,
                    host,
                    hurts: false,
                    hurts_in: None,
                    made_up: Vec::new(),
                    told_in: None,
                    why,
                });
            }
        }
        while let Some(b) = begun.pop_front_if(|b| is_past(b.look.shown + 110.0)) {
            count.begun.push(end_of(b, &blows));
        }
    }
    count
        .begun
        .extend(begun.into_iter().map(|b| end_of(b, &blows)));
    count.fallen.extend(falls.into_values());
    count.by_the_fallen = BY_THE_FALLEN
        .take()
        .into_iter()
        .map(|l| format!("game {seed}, {l}"))
        .collect();
    thumbs.keep();
    count
}

fn table(name: &str, mut by: Vec<f32>) {
    by.sort_by(f32::total_cmp);
    let q = |x: f64| {
        by.get(((by.len().max(1) - 1) as f64 * x) as usize)
            .copied()
            .unwrap_or(0.0)
    };
    let over = |m: f32| by.iter().filter(|b| **b > m).count();
    println!(
        "TABLE {name} | {} | middle {:.3} | 99 of 100 {:.3} | worst {:.2} | over 0.15: {} | over 0.3: {}",
        by.len(), q(0.5), q(0.99), q(1.0), over(0.15), over(0.3)
    );
}

#[test]
fn where_both_phones_have_everybody() {
    let Ok(link) = std::env::var("LINK") else {
        return;
    };
    let nums = |k: &str| -> Option<Vec<u64>> {
        let all = std::env::var(k).ok()?;
        Some(all.split(',').map(|n| n.parse().unwrap()).collect())
    };
    if let Some(one) = nums("ONE") {
        play(
            &link,
            one[0],
            Some((one[1] as u32, one[2] as u32, one[3] as u32)),
        );
        return;
    }
    let range = nums("SEEDS").expect("SEEDS=from,to");
    let next = std::sync::atomic::AtomicU64::new(range[0]);
    let threads = nums("THREADS").map_or(1, |n| n[0]);
    let mut all = Count::default();
    std::thread::scope(|s| {
        let work = || {
            let mut mine = Count::default();
            loop {
                let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if seed >= range[1] {
                    return mine;
                }
                mine.add(play(&link, seed, None));
            }
        };
        let those: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        those.into_iter().for_each(|t| all.add(t.join().unwrap()));
    });
    let offs = |f: &dyn Fn(&Off) -> bool| {
        all.offs
            .iter()
            .filter(|o| f(o))
            .map(|o| o.by)
            .collect::<Vec<_>>()
    };
    let kinds = [Does::WindsUp, Does::Strikes, Does::IsDown, Does::Else];
    table("all", offs(&|_| true));
    kinds
        .iter()
        .for_each(|k| table(&format!("{k:?}"), offs(&|o| o.does == *k)));
    table("not just struck: all", offs(&|o| !o.struck));
    kinds.iter().filter(|k| **k != Does::IsDown).for_each(|k| {
        table(
            &format!("not just struck: {k:?}"),
            offs(&|o| !o.struck && o.does == *k),
        )
    });
    table("just struck", offs(&|o| o.struck));
    let steps = |f: &dyn Fn(&Off) -> bool| {
        all.offs
            .iter()
            .filter(|o| f(o))
            .map(|o| o.step)
            .collect::<Vec<_>>()
    };
    table("furthest in one picture: all", steps(&|_| true));
    table(
        "furthest in one picture: WindsUp, not just struck",
        steps(&|o| !o.struck && o.does == Does::WindsUp),
    );
    table(
        "furthest in one picture: Strikes, not just struck",
        steps(&|o| !o.struck && o.does == Does::Strikes),
    );
    for k in [Does::WindsUp, Does::Strikes, Does::Else] {
        table(
            &format!("furthest in one picture: {k:?}, a correction hidden, not just struck"),
            steps(&|o| !o.struck && o.hides && o.does == k),
        );
    }
    let runs = |b: &Begun| matches!(b.look.mind, Mind::Strike { attack, .. } if is_charge(attack));
    let lies = |b: &Begun| is_down(&b.host.mind);
    for (name, f) in [
        ("all", &(|_: &Begun| true) as &dyn Fn(&Begun) -> bool),
        ("runs", &|b| runs(b)),
        ("no runs", &|b| !runs(b)),
        ("not down on the host", &|b| !lies(b)),
    ] {
        let those: Vec<&Begun> = all.begun.iter().filter(|b| f(b)).collect();
        table(
            &format!("as the blow begins: {name}"),
            those.iter().map(|b| b.by).collect(),
        );
        let hurt = |m: f32| those.iter().filter(|b| b.by > m && b.hurts).count();
        println!(
            "    of those hurt whoever joined: {}, over 0.15 m off {}, over 0.3 m {}",
            hurt(-1.0),
            hurt(0.15),
            hurt(0.3)
        );
    }
    let early = |b: &&Begun| b.hurts_in.is_some_and(|t| t < 3);
    println!(
        "HURTS of whoever joined by blows drawn beginning: {}, in the first three ticks of the blow on the host {}; word of it in the first three pictures of the blow {}",
        all.begun.iter().filter(|b| b.hurts).count(),
        all.begun.iter().filter(early).count(),
        all.begun.iter().filter(|b| b.told_in.is_some_and(|t| t <= 3)).count(),
    );
    let made: Vec<&Begun> = all.begun.iter().filter(|b| !b.made_up.is_empty()).collect();
    println!(
        "MADE UP in the blow: {} blows, in {} pictures at the most, over three {}; of those hurt whoever joined {}, in the first three ticks {}; word of it while it was made up {}",
        made.len(),
        made.iter().map(|b| b.made_up.len()).max().unwrap_or(0),
        made.iter().filter(|b| b.made_up.len() > 3).count(),
        made.iter().filter(|b| b.hurts).count(),
        made.iter().copied().filter(|b| early(b)).count(),
        made.iter().filter(|b| b.told_in.is_some_and(|t| t <= b.made_up.len())).count(),
    );
    for b in &made {
        println!(
            "    game {} {:.2} s id {} {:?}: hidden {:.2?}, {:.2} m off, hurts in tick {:?}, word of it in picture {:?}",
            b.look.seed, b.look.now, b.look.id, b.look.mind, b.made_up, b.by, b.hurts_in, b.told_in
        );
    }
    let far = |f: &&Fallen, begins: bool| f.begins == begins;
    let n = |begins: bool| all.fallen.iter().filter(|f| far(f, begins)).count();
    println!(
        "FALLEN on the host by the moment that is drawn: a blow drawn beginning {}, drawn going on {}; touching the samurai as drawn {}; hurts on the host by somebody who was down {}",
        n(true), n(false), all.fallen.iter().filter(|f| f.touches).count(), all.by_the_fallen.len()
    );
    all.by_the_fallen
        .iter()
        .for_each(|l| println!("BY THE FALLEN {l}"));
    all.begun.sort_by_key(|b| (b.look.seed, b.look.own as u64));
    for b in all.begun.iter().filter(|b| b.by > 0.15) {
        let l = &b.look;
        println!(
            "BEGINS {link} {} {:.2} s id {} {:?} {:?}: {:.2} m, hurts {}, drawn {:.2} host {:.2} {:?}, own {:.1}, share {:.2} hid {:.2}, me {:.2}, step {:.2}; {}",
            l.seed, l.now, l.id, l.shape, l.mind, b.by, b.hurts, l.at, b.host.at, does(&b.host.mind), l.own, l.share, l.hid, l.me, l.step, b.why
        );
    }
    for f in all.fallen.iter().filter(|f| f.touches) {
        let l = &f.look;
        println!(
            "FELL {link} {} {:.2} s id {} {:?} {:?}: drawn for {} pictures, begins {}",
            l.seed, l.now, l.id, l.shape, l.mind, f.pictures, f.begins
        );
    }
}

// ------------------------------------------------------------------------------------------------------------------- one blow, and a partner in the way

/// Where somebody winds up, in the middle of the fair.
const SPOT: Vec2 = vec2(0.0, 6.0);
/// As good as the same place, in metres.
const SAME: f32 = 0.05;

/// The partner stands on the spot where a blow was announced, and has pushed whoever winds up there aside.
#[derive(Clone, Copy)]
struct Scene {
    /// How many ticks into the wind-up they step on to it.
    comes: u32,
    /// How many ticks before the blow they are off it again.
    leaves: u32,
    /// They do not go away but have left the game for good.
    is_gone: bool,
    /// Where the samurai of whoever joined stands all the while.
    me: Vec2,
    /// In which tick it may begin.
    from: u32,
}

/// The tick since when the partner has been off the spot.
#[derive(Default)]
struct Went(Option<u32>);

thread_local! {
    static SCENE: RefCell<Option<Scene>> = RefCell::default();
    static WENT: RefCell<Went> = RefCell::default();
}

fn stage(sim: &mut Sim) {
    let scene = SCENE.with_borrow(|s| s.expect("there is a scene"));
    let tick = sim.world().tick;
    if sim.world().pieces.len() != 1 || sim.world().pieces[0].kind != ZombieKind::Shuffler {
        sim.world_mut().pieces.clear();
        sim.spawn_zombie(ZombieKind::Shuffler, SPOT, 0.0);
    }
    let w = sim.world_mut();
    let beside = SPOT + vec2(0.0, 1.1);
    let mut partner = Samurai::at(beside);
    let p = &mut w.pieces[0];
    match p.mind {
        Mind::WindUp { t, total, .. } => {
            let (gone, left) = ((t / DT).round() as u32, ((total - t) / DT).round() as u32);
            if (scene.comes..).contains(&gone) && left > scene.leaves {
                partner.pos = SPOT + vec2(0.0, 0.1);
            } else if left <= scene.leaves {
                WENT.with_borrow_mut(|w| *w.0.get_or_insert(tick));
                if scene.is_gone {
                    partner.pos = SPOT + vec2(0.0, 0.1);
                    partner.stance = Stance::Away { t: AWAY_TIME + 1.0 };
                } else {
                    partner.pos = beside + vec2(0.0, 2.0);
                }
            }
        }
        Mind::Strike { .. } => partner.pos = w.players[0].pos,
        _ => {
            (p.pos, p.vel) = (SPOT, Vec2::ZERO);
            p.mind = match tick < scene.from {
                true => Mind::Recover { t: 0.0, total: 9.0 },
                false => Mind::Roam,
            };
        }
    }
    let mut me = Samurai::at(scene.me);
    (me.shield, partner.shield) = (1.0, 1.0);
    for (now, was) in [&mut partner, &mut me].into_iter().zip(&w.players) {
        (now.last_action_num, now.connected) = (was.last_action_num, was.connected);
    }
    w.players = vec![partner, me];
}

struct Seen {
    /// How far from where the host strikes the blow is drawn as it begins.
    off: f32,
    /// How far from the spot the host strikes.
    host: f32,
    /// How many ticks before the blow was drawn there was word that the partner was off the spot.
    knew: Option<f64>,
    /// How far off it is drawn in the third picture of the blow.
    third: f32,
    /// The furthest it goes in a picture, from that word on.
    step: f32,
}

fn see(scene: Scene) -> Seen {
    HOST.take();
    WENT.take();
    SCENE.set(Some(scene));
    script(|s| {
        *s = Script {
            stage: Some(stage),
            each_tick: Some(each_tick),
            ..Default::default()
        }
    });
    let mut duo = Duo::new(5, RADIO, Carrier::Bluetooth, config(Scenario::Quiet));
    duo.play();
    let mut knew = None;
    let (mut last, mut was, mut step) = (f64::MIN, None::<Vec2>, 0.0f32);
    let mut blow: Vec<(Vec2, f64, f64)> = Vec::new();
    for _ in 0..12_000 {
        duo.pass(0.001);
        let g = duo.guest.session.guest_for_tests();
        let Some(own) = g.replica.own else { continue };
        let went = WENT.with_borrow(|w| w.0);
        if went.is_some_and(|w| g.replica.newest > w) {
            knew.get_or_insert(own);
        }
        let Some(p) = duo.guest.world().pieces.first() else {
            continue;
        };
        if g.replica.at() == last {
            continue;
        }
        last = g.replica.at();
        if let Some(was) = was.replace(p.pos).filter(|_| knew.is_some()) {
            step = step.max(was.distance(p.pos));
        }
        if !matches!(p.mind, Mind::Strike { .. }) {
            continue;
        }
        let shown = g.replica.ahead.moment(p.id).expect("it is announced");
        blow.push((p.pos, shown, own));
        if blow.len() == 6 {
            let id = p.id;
            duo.pass(0.5);
            let host = |n: usize| host_at(blow[n].1, id).expect("it is there").at;
            return Seen {
                off: blow[0].0.distance(host(0)),
                host: host(0).distance(SPOT),
                knew: knew.map(|k| blow[0].2 - k),
                third: blow[2].0.distance(host(2)),
                step,
            };
        }
    }
    panic!("it never strikes");
}

/// The same from near by, where it is drawn as it is reckoned with the own samurai, and from further off, where it is drawn as announced; and with the
/// host's words of any tick after it began.
fn from_near_and_far(scene: Scene) -> Vec<(&'static str, Seen)> {
    let places = [("near by", vec2(1.0, -0.4)), ("far off", vec2(4.5, -0.4))];
    let mut all = Vec::new();
    for (name, by) in places {
        for k in 0..3 {
            let from = 150 + k;
            let seen = see(Scene {
                me: SPOT + by,
                from,
                ..scene
            });
            println!(
                "{name}, from tick {from}: {:.3} m off, in the third picture {:.3}, {:.3} m in a picture at the most; the host {:.3} m from the spot; word of the partner {:.1?} ticks before",
                seen.off, seen.third, seen.step, seen.host, seen.knew
            );
            all.push((name, seen));
        }
    }
    all
}

const SCENE_OF: Scene = Scene {
    comes: 5,
    leaves: 0,
    is_gone: false,
    me: SPOT,
    from: 0,
};

/// The host does not have anybody step back through a samurai, whoever's it is. The phone that joined has to know the same of its partner's.
#[test]
fn a_partner_in_the_way_is_in_the_way_on_both_phones() {
    for (name, seen) in from_near_and_far(SCENE_OF) {
        assert!(seen.host > 0.5, "{name}: nobody was in the way");
        assert!(seen.off < SAME, "{name}: {} m off", seen.off);
    }
}

/// Whoever has left for good is not in the way: neither on the host nor on the phone that joined.
#[test]
fn whoever_has_left_for_good_is_in_nobodys_way() {
    let scene = Scene {
        leaves: 24,
        is_gone: true,
        ..SCENE_OF
    };
    for (name, seen) in from_near_and_far(scene) {
        assert!(
            seen.host < SAME,
            "{name}: the host has it {} m from the spot",
            seen.host
        );
        assert!(seen.off < SAME, "{name}: {} m off", seen.off);
    }
}

/// Whoever is pushed aside in the first ticks of the wind-up is off the spot in the first picture already that shows it winding up.
#[test]
fn whoever_is_pushed_at_once_is_known_to_go_back_to_where_they_announced_it() {
    let scene = Scene {
        comes: 0,
        leaves: 24,
        ..SCENE_OF
    };
    for (name, seen) in from_near_and_far(scene) {
        assert!(
            seen.host < SAME,
            "{name}: the host has it {} m from the spot",
            seen.host
        );
        assert!(seen.off < SAME, "{name}: {} m off", seen.off);
    }
}

/// A host may say what it likes of where a blow was announced: nobody is sent across the place for it, nor off it.
#[test]
fn a_place_far_away_moves_nobody() {
    let mut sim = Sim::new(config(Scenario::Quiet));
    sim.world_mut().pieces.clear();
    sim.spawn_zombie(ZombieKind::Shuffler, SPOT, 0.0);
    let mut world = sim.world().clone();
    world.tick = 500;
    world.pieces[0].mind = Mind::WindUp {
        attack: AttackKind::Swat,
        t: 0.0,
        total: 0.5,
    };
    for (off, goes) in [(0.5, 0.5), (2.5, 2.0), (3.5, 0.0), (40.0, 0.0), (1e9, 0.0)] {
        world.places = vec![(world.pieces[0].id, SPOT + vec2(off, 0.0))];
        let replica = phone_with(&world);
        let track = replica.tracks.values().next().expect("somebody is there");
        let (_, place) = foretold(track, 520.0, world.ground()).expect("they are known");
        let goes_to = place.map_or(0.0, |p| p.distance(SPOT));
        assert!(goes_to <= 3.0, "{off} m off: sent {goes_to} m");
        assert!(
            (goes == 0.0) == (goes_to == 0.0),
            "{off} m off: {goes_to} m"
        );
    }
}

/// The partner goes out of the way so late that there is word of it only a few ticks before the blow, or in it. What that puts right is over as the blow
/// begins if there is time; if not, in its third picture. Never is it a jump.
#[test]
fn a_correction_is_over_as_the_blow_begins_and_is_no_jump() {
    let (mut late, mut longest) = (0, 0.0f32);
    for leaves in 6..=16 {
        for (name, seen) in from_near_and_far(Scene { leaves, ..SCENE_OF }) {
            let what = format!(
                "{name}, off the spot {leaves} ticks before, known {:.1?} before",
                seen.knew
            );
            longest = longest.max(seen.step);
            assert!(seen.step < 0.225, "{what}: {} m in a picture", seen.step);
            // Without a word in time nobody can know.
            let Some(knew) = seen.knew.filter(|k| *k > 0.0) else {
                continue;
            };
            late += (knew < 3.0) as u32;
            let most = if knew >= 4.0 { SAME } else { 0.65 };
            assert!(seen.off < most, "{what}: {} m off", seen.off);
            assert!(
                seen.third < SAME,
                "{what}: {} m off in the third picture",
                seen.third
            );
        }
    }
    println!("{late} times late; {longest:.3} m in a picture at the most");
    assert!(late > 4, "only {late} times was the word late");
}

// ------------------------------------------------------------------------------------------------------------------------ a host that means harm

/// The most ticks that are worked out again at one word, and the most who are reckoned with.
const AGAIN: usize = 120;
const MOST_NEAR: usize = 32;

/// A thousand and twenty-four who run at the samurai without having said where, and inputs that are never confirmed.
#[test]
fn a_thousand_who_run_without_a_way_do_not_hold_up_a_frame() {
    let mut world = busy_world(1024);
    world.tick = 500;
    let me = Samurai::at(SPOT);
    let count = world.pieces.len();
    for (i, p) in world.pieces.iter_mut().enumerate() {
        (p.parts, p.shape) = (Parts::ALL, shape_of(Parts::ALL));
        p.origin = p.id;
        p.pos = me.pos + Vec2::from_angle(i as f32 * 2.4) * (1.0 + 2.0 * i as f32 / count as f32);
        p.mind = Mind::Strike {
            attack: AttackKind::LegCharge,
            t: 0.0,
            total: 4.0,
        };
    }
    let replica = phone_with(&world);
    assert_eq!(replica.tracks.len(), 1024);
    let word = Word {
        tracks: Some(&replica.tracks),
        lag: replica.lag,
        ..Default::default()
    };
    let mut p = Predictor::new(1, me.clone());
    p.place(me, Default::default(), (500.0 - replica.lag) as u32);
    p.start(1);
    for _ in 0..AGAIN {
        p.update(DT, PlayerInput::default(), &REAL, word, &mut Vec::new());
    }
    let mut costs = Vec::new();
    FORETOLD.set(0);
    for _ in 0..20 {
        let start = worked();
        p.again(&REAL, word);
        costs.push(worked() - start);
    }
    let each = FORETOLD.get() / 20;
    let (usual, high) = usual_and_high(costs);
    println!(
        "{} ticks again among 1,024 without a way: {each} times somebody is foretold, {:.2} ms, 99 of 100 under {:.2}",
        p.replays.1 / p.replays.0,
        usual * 1000.0,
        high * 1000.0
    );
    // Everybody near in every tick, and once in eight ticks whoever may be.
    let most = MOST_NEAR * (AGAIN + AGAIN / 8 + 1);
    assert!(each <= most, "{each} times, {most} at the most");
}

/// Five hundred who wind up nearly three metres off their place: how they step back is worked out a tick at a time, from the same word in every frame.
#[test]
fn whoever_is_said_to_be_far_off_their_place_does_not_hold_up_a_frame() {
    let mut world = busy_world(512);
    world.tick = 500;
    world.places.clear();
    for (i, p) in world.pieces.iter_mut().enumerate() {
        (p.parts, p.shape) = (Parts::ALL, shape_of(Parts::ALL));
        p.origin = p.id;
        p.pos = SPOT + Vec2::from_angle(i as f32 * 2.4) * 2.0;
        p.mind = Mind::WindUp {
            attack: AttackKind::Swat,
            t: 0.0,
            total: 1.0,
        };
        let off = Vec2::from_angle(i as f32) * 2.9;
        world.places.push((p.id, p.pos + off));
    }
    (world.ways, world.circles) = Default::default();
    let mut replica = phone_with(&world);
    let mut view = world.clone();
    let (mut costs, mut went) = (Vec::new(), 0.0f32);
    for frame in 0..200 {
        // Up to the tick in which they strike, by when all of the way back is worked out.
        replica.own = Some(552.0 + frame as f64 / 25.1);
        let start = worked();
        replica.advance(0.0001, 0.0, 2, false);
        replica.show(&mut view);
        if frame >= 160 {
            costs.push(worked() - start);
        }
        for p in &view.pieces {
            let was = world.pieces.iter().find(|w| w.id == p.id);
            went = went.max(was.map_or(0.0, |w| w.pos.distance(p.pos)));
        }
    }
    let shown = view.pieces.iter().filter(|p| replica.ahead.is_shown(p.id));
    assert_eq!(shown.count(), 32);
    let (usual, high) = usual_and_high(costs);
    println!(
        "32 of 512 step back up to {went:.2} m: {:.2} ms a frame, 99 of 100 under {:.2}",
        usual * 1000.0,
        high * 1000.0
    );
    assert!(went > 2.0 && usual < GUEST_FRAME, "{went} m, {usual} s");
}

/// Several pictures in a frame, each with a word behind it that cannot get lost: the own samurai is put right once.
#[test]
fn however_many_pictures_come_a_frame_puts_right_once() {
    let (mut duo, _, small, base) = a_full_place_and_a_small_part(true);
    let seats = duo.guest.session.view().seats.clone();
    let seats = seats.into_iter().map(|s| SeatInfo {
        guest: s.guest,
        ready: true,
        again: false,
        connected: true,
        gone: false,
    });
    let room = control(&ToGuest::Room {
        seats: seats.collect(),
        you: 1,
        config: duo.guest.session.view().config,
    });
    let host = duo.host.session.host_mut_for_tests();
    for n in 0..600u32 {
        host.says_for_tests(&snapshot_message(
            false,
            &put_to(&small, base, base + 1 + n % 9, 511 + n),
        ));
        host.says_for_tests(&room);
    }
    duo.guest.cost = Some(Vec::new());
    let mut before = duo.guest.session.guest_for_tests().predictor.replays;
    let (mut most, mut parts, mut frames) = ((0, 0), 0, 0);
    for _ in 0..1500 {
        duo.pass(0.001);
        let count = duo.guest.cost.as_ref().map_or(0, Vec::len);
        if std::mem::replace(&mut frames, count) == count {
            continue;
        }
        let g = duo.guest.session.guest_for_tests();
        let now = g.predictor.replays;
        most = (most.0.max(now.0 - before.0), most.1.max(now.1 - before.1));
        parts = parts.max(g.parts_read);
        before = now;
    }
    assert!(
        duo.guest.session.guest_for_tests().parts_read <= 12 && parts > 3,
        "{parts} parts"
    );
    let (usual, high) = usual_and_high(duo.guest.cost.take().unwrap());
    println!(
        "up to {parts} pictures a frame: put right up to {} times, {} ticks; {:.2} ms, 99 of 100 under {:.2}",
        most.0,
        most.1,
        usual * 1000.0,
        high * 1000.0
    );
    assert_eq!(duo.guest.phase(), Phase::Playing);
    assert_eq!(most.0, 1, "put right {} times in one frame", most.0);
}
