//! What whoever joined sees of what hurts their own samurai, on their own screen: a blow of the one it was that gets to them, only somebody going by, or
//! nothing. And how long after that there is word of the hurt.
//!
//! `SEV_NET_SEEDS=30 cargo test --release -p sev-net hurts -- --nocapture` prints every one of them that is not as it should be. With `KEEP=folder` both
//! thumbs are written down there, or played back if they are there already: so two builds are compared over the very same games. `ONLY=good,blue` plays
//! those links alone.

use super::as_the_host::Thumbs;
use super::felt::Rusher;
use super::net::*;
use super::touch::{self, Hit, Touches};
use super::warning::drawn_gap;
use crate::Carrier;
use glam::Vec2;
use sev_sim::cut::radius_of;
use sev_sim::tune::SAMURAI_RADIUS;
use sev_sim::{
    is_charge, AttackKind, Event, Mind, Piece, PieceId, Place, RunConfig, Scenario, Shape, Stance,
    World, ZombieKind,
};
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};

/// Seconds of a game.
const SECONDS: f64 = 60.0;
/// So far back a blow is looked for: a dash lasts 1.2 s and hurts at its end as well.
const BACK: f64 = 1.5;
/// So long after the word of a hurt a blow may still be drawn that belongs to it.
const AFTER: f64 = 0.5;
/// Drawn no further than this from what it hits, a blow is seen to hit it, in metres.
const TOUCH: f32 = 0.15;
/// By so much the own samurai is put right in one picture at the most, in metres.
const STEP: f32 = 0.25;
/// Later than this many ticks after the touch is late.
const LATE: f64 = 24.0;

thread_local! {
    /// Who has hurt the samurai of whoever joined on the host since somebody last looked, and with what.
    static TOUCHES: RefCell<Touches> = RefCell::default();
    static HOST: RefCell<Vec<(PieceId, Option<AttackKind>, String, u32)>> = RefCell::default();
    /// Where everybody was in every tick of the host's.
    static PLACES: RefCell<BTreeMap<u32, BTreeMap<PieceId, Vec2>>> = RefCell::default();
}

/// The samurai of whoever joined in one tick of the host's.
#[derive(Clone, Debug)]
struct Tick {
    tick: u32,
    pos: Vec2,
    vel: Vec2,
    stance: Stance,
    /// What happened to them in it, and how much further they got than they go by themselves.
    what: String,
    moved: f32,
    /// Everybody nearer than a metre and a half.
    near: String,
}

thread_local! {
    static TICKS: RefCell<Vec<Tick>> = RefCell::default();
}

fn write_down(world: &World, events: &[Event]) {
    let s = &world.players[1];
    let is_mine = |e: &&Event| {
        matches!(
            **e,
            Event::Hurt { player: 1, .. }
                | Event::Tripped { player: 1, .. }
                | Event::Shoved { player: 1, .. }
                | Event::Bumped { player: 1, .. }
                | Event::Roll { player: 1 }
                | Event::Jump { player: 1 }
        )
    };
    let what: Vec<String> = events
        .iter()
        .filter(is_mine)
        .map(|e| format!("{e:?}"))
        .collect();
    let near = world.pieces.iter().filter(|p| p.pos.distance(s.pos) < 1.5);
    let near: Vec<String> = near
        .map(|p| {
            format!(
                "{} {:?} {:?} {:?} {:.2}",
                p.id, p.kind, p.shape, p.mind, p.pos
            )
        })
        .collect();
    TICKS.with_borrow_mut(|t| {
        let was = t.last().map(|t| (t.pos, t.vel));
        let moved = was.map_or(0.0, |w| {
            w.0.distance(s.pos) - w.1.length().max(s.vel.length()) / 60.0
        });
        let (what, near) = (what.join(", "), near.join("; "));
        t.push(Tick {
            tick: world.tick,
            pos: s.pos,
            vel: s.vel,
            stance: s.stance,
            what,
            moved,
            near,
        });
    });
}

fn each_tick(world: &World, events: &[Event]) {
    write_down(world, events);
    let places = world.pieces.iter().map(|p| (p.id, p.pos)).collect();
    PLACES.with_borrow_mut(|p| p.insert(world.tick, places));
    TOUCHES.with_borrow_mut(|t| t.tick(world, events));
    for e in events {
        if let Event::Hurt {
            player: 1, piece, ..
        }
        | Event::Tripped { player: 1, piece } = *e
        {
            let who = world.pieces.iter().find(|p| p.id == piece);
            let attack = who.and_then(|p| match p.mind {
                Mind::Strike { attack, .. } | Mind::WindUp { attack, .. } => Some(attack),
                _ => None,
            });
            let me = &world.players[1];
            let how = who.map_or(String::new(), |p| {
                let far = touch::misses_by(p, world, touch::drawn_from(p), me.pos);
                let hit = TOUCHES.with_borrow(|t| t.hits.last().cloned());
                let hit = hit.map(|h| {
                    let (wound, moved, seen) = (h.wound, h.moved, (h.warned, h.seen));
                    format!("announced {wound} ticks before, pushed {:?} by {moved:.2} m since, seen to come there: {seen:?}", h.pushed)
                });
                let hit = hit.unwrap_or_default();
                format!("on the host, tick {}: {hit}; {far:.2} m from hitting, {:?} at {:.2} heading {:.2}, the samurai at {:.2} {:?}", world.tick, p.mind, p.pos, p.aim, me.pos, me.stance)
            });
            HOST.with_borrow_mut(|h| h.push((piece, attack, how, world.tick)));
        }
    }
}

/// Somebody in one frame.
#[derive(Clone, Copy, Debug)]
struct Look {
    now: f64,
    kind: ZombieKind,
    shape: Shape,
    /// The blow it is drawn striking, when that began to be drawn, and how far it is from hitting.
    blow: Option<(AttackKind, f64, f32)>,
    /// From body to body.
    apart: f32,
    pos: Vec2,
    aim: f32,
    me: Vec2,
    /// The area of the blow would take them in from where the body is drawn, and from where it was drawn 0.3 s before.
    warned: bool,
    /// It is drawn winding up for this, and so many seconds into it.
    winds: Option<(AttackKind, f32)>,
    /// When this phone was last told that it winds up, which is when it is heard.
    heard: Option<f64>,
    /// So many others stand between it and the samurai.
    between: usize,
    drawn: Drawn,
}

/// By what somebody is drawn in one frame.
#[derive(Clone, Copy, Debug)]
struct Drawn {
    /// How much of what a word has put right is still hidden, in metres: so far it is drawn from where this phone has it.
    left: f32,
    /// The host's ticks that are drawn: of an attacker, and of the own samurai. And how much of it is drawn by the second, because it is near.
    shown: f64,
    own: f64,
    share: f32,
    /// What the own samurai is doing as it is drawn.
    stance: Stance,
    /// How far that is drawn from where this phone has it.
    hid: f32,
}

/// The own samurai still being put right as it is hurt: how far beside its place it was drawn, in metres.
struct Righting {
    /// In the picture in which the blow first touches, in the one with the word of it, and the most from the touch to the last one before the word.
    touch: Option<f32>,
    word: f32,
    most: f32,
    /// For so many ticks before the touch whoever struck was drawn on the path on which it came to them in the end.
    path: Option<f64>,
    striker: Striker,
}

/// Whoever struck, still being put right as the word comes.
struct Striker {
    /// How much of that is left, and the most of it that is made up in one picture.
    left: f32,
    step: f32,
    /// In so many pictures it is all made up.
    pictures: usize,
    is_striking: bool,
}

/// The blow that hurt, in one picture.
struct Picture {
    /// Ticks before the word of the hurt.
    before: f64,
    /// How far the blow is drawn from hitting the samurai as drawn in the same picture. Nothing if no blow is drawn.
    short: Option<f32>,
    left: f32,
    /// How far its body is drawn from where the host had it at the moment that is drawn.
    off: Option<f32>,
}

impl Picture {
    fn of(h: &Hurt, l: &Look) -> Picture {
        let d = l.drawn;
        let host = |moment: f64| {
            PLACES.with_borrow(|p| {
                let at = |tick: f64| p.get(&(tick as u32))?.get(&h.piece).copied();
                Some(at(moment.floor())?.lerp(at(moment.ceil())?, moment.fract() as f32))
            })
        };
        let off = host(d.shown).zip(host(d.own));
        Picture {
            before: (h.at - l.now) * 60.0,
            short: l.blow.map(|b| b.2),
            left: d.left,
            off: off.map(|(a, b)| a.lerp(b, d.share).distance(l.pos)),
        }
    }
}

impl std::fmt::Display for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (short, off) = (self.short, self.off);
        write!(f, "{:.1} ticks before the word: ", self.before)?;
        match short {
            Some(short) => write!(f, "the blow {short:.2} m from hitting")?,
            None => write!(f, "no blow")?,
        }
        write!(f, ", {:.3} m left to put right, {off:.3?} m off", self.left)
    }
}

/// The pictures of a hurt: what is asked is whether the place of whoever struck was still being put right in them.
struct Pictures {
    /// In which there is word of it.
    word: Option<Picture>,
    /// In which the own clock is at the tick that the host had it in.
    then: Option<Picture>,
    /// In which the blow is first drawn touching.
    touch: Option<Picture>,
    /// In which it is drawn nearest, of all until the word.
    nearest: Option<Picture>,
    /// The most that was left in any picture of that blow until the word.
    most: f32,
    /// If asked for with `SEV_TRACE`: every picture of whoever struck until the word.
    all: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Saw {
    Blow,
    BlowAfterTheWord,
    /// Its body was drawn touching, and no blow of it at all.
    GoingBy,
    /// Also a blow that was drawn falling short.
    Nothing,
}

struct Hurt {
    at: f64,
    piece: PieceId,
    /// What the host had it strike with, and when the host had it.
    attack: Option<AttackKind>,
    on_host: f64,
    /// The host's tick.
    tick: u32,
    place: String,
    how: String,
}

struct Told {
    saw: Saw,
    /// Whether the blow that touched them could be seen 0.3 s before to come there.
    warned: Option<bool>,
    /// If not, everything about it.
    unseen: Option<String>,
    /// Ticks from the touch to the word.
    after: Option<f64>,
    /// No blow was found by the count of `felt.rs`: one that began to be drawn within 0.6 s of the host's hurt.
    old_none: bool,
    /// How long before the host's hurt the blow that was seen began to be drawn, in seconds.
    began: Option<f64>,
    who: Option<(ZombieKind, Shape)>,
    line: String,
    pictures: Pictures,
    righting: Righting,
}

/// For how many ticks before the touch the blow was already drawn coming to where they are touched: the same attack, the same way, from a place from which
/// it reaches there.
fn final_path(l: &Look, all: &[&Look]) -> f64 {
    let Some((attack, ..)) = l.blow else {
        return 0.0;
    };
    let shape = |b: &Look| sev_sim::attack_shape(attack, b.kind).1;
    let round = |k: i32| sev_sim::geom::dir(k as f32 * std::f32::consts::FRAC_PI_4) * TOUCH;
    let comes = |b: &&&Look| {
        let same = b.blow.map(|b| b.0).or(b.winds.map(|w| w.0)) == Some(attack);
        let turned = sev_sim::geom::wrap(b.aim - l.aim).abs();
        let beside = (l.pos - b.pos).perp_dot(sev_sim::geom::dir(b.aim)).abs();
        let hits = |to| sev_sim::mind::footprint_hits(shape(b), b.pos, b.aim, to, f32::MAX);
        let there = match is_charge(attack) {
            true => turned < 0.02 && beside < TOUCH,
            false => (0..8).any(|k| hits(l.me + round(k))),
        };
        same && there
    };
    let first = all.iter().rev().take_while(comes).last();
    first.map_or(0.0, |b| (l.now - b.now) * 60.0)
}

fn judge(h: &Hurt, looks: &VecDeque<Look>) -> Told {
    let until = |to: f64| {
        let all = looks.iter().filter(move |l| l.now >= h.at - BACK);
        all.filter(move |l| l.now <= to)
    };
    let hits = |l: &&Look| l.blow.is_some_and(|b| b.2 <= TOUCH);
    let before = until(h.at).rfind(hits);
    let after = until(h.at + AFTER).find(|l| l.now > h.at && hits(l));
    let near = until(h.at).find(|l| l.apart <= TOUCH);
    let (saw, touch) = if let Some(last) = before {
        // Of that one blow, when it first got to them: touching if it does, or as near as counts.
        let began = last.blow.map(|b| b.1);
        let of_it = |l: &&Look| l.blow.map(|b| b.1) == began;
        let first = until(h.at)
            .filter(of_it)
            .find(|l| l.blow.is_some_and(|b| b.2 <= 0.0));
        let first = first.or(until(h.at).filter(of_it).find(hits));
        (Saw::Blow, first)
    } else if near.is_some() && until(h.at + AFTER).all(|l| l.blow.is_none()) {
        (Saw::GoingBy, near)
    } else if after.is_some() {
        (Saw::BlowAfterTheWord, near)
    } else {
        (Saw::Nothing, None)
    };
    let mut starts: Vec<f64> = until(f64::MAX)
        .filter_map(|l| l.blow.map(|b| b.1))
        .collect();
    starts.dedup();
    let of = before.or(after).and_then(|l| l.blow);
    let nearest = |f: fn(&Look) -> Option<f32>| {
        let all = until(h.at + AFTER).filter_map(f);
        all.fold(f32::MAX, f32::min)
    };
    let last = looks.back();
    let best = until(h.at + AFTER).filter(|l| l.blow.is_some());
    let best = best.min_by(|a, b| a.blow.unwrap().2.total_cmp(&b.blow.unwrap().2));
    let best = best.map(|l| {
        let ticks = (h.at - l.now) * 60.0;
        format!(
            "the nearest, {ticks:.1} ticks before the word, at {:.2} heading {:.2}, the samurai at {:.2}",
            l.pos, l.aim, l.me
        )
    });
    let ticks = |t: f64| t * 60.0;
    let unseen = touch.filter(|l| saw == Saw::Blow && !l.warned).map(|l| {
        // From when on it was drawn winding up for this blow.
        let ago = |t: f64| ticks(l.now - t);
        let attack = l.blow.map(|b| b.0);
        let winds: Vec<&Look> = until(l.now).filter(|w| w.winds.map(|w| w.0) == attack).collect();
        let back = until(l.now).rfind(|b| l.now - b.now >= 0.3);
        let near: Vec<&Look> = until(l.now).filter(|b| l.now - b.now < 0.35).collect();
        let step = near.windows(2).map(|w| w[0].pos.distance(w[1].pos)).fold(0.0, f32::max);
        let own = near.windows(2).map(|w| w[0].me.distance(w[1].me)).fold(0.0, f32::max);
        // For how long it could be seen that it would come here: the blow from where the body is drawn in each frame, and the samurai where they end.
        let there = |b: &&&Look, me: Vec2| {
            let shape = sev_sim::attack_shape(attack.unwrap_or(AttackKind::Swat), b.kind).1;
            (0..8).any(|k| sev_sim::mind::footprint_hits(shape, b.pos, l.aim, me + sev_sim::geom::dir(k as f32 * std::f32::consts::FRAC_PI_4) * TOUCH, f32::MAX))
        };
        let all: Vec<&Look> = until(l.now).collect();
        let since = |f: &dyn Fn(&&&Look) -> bool| all.iter().rev().take_while(f).last().map(|b| ago(b.now));
        let seen = [since(&|b| there(b, l.me)), since(&|b| there(b, b.me))];
        format!(
            "seen to come here for {seen:.1?} ticks (where they end, where they were); {}: {:?} by {:?} {:?}, piece {}: first drawn winding up {:.1?} ticks before the touch ({:.2?} s into it then), heard {:.1?} before; drawn at {:.2} heading {:.2}, 0.3 s before at {:.2?}, the samurai at {:.2}, before at {:.2?}; {:?} others between; the longest step in a frame {step:.2} and {own:.2} m; {}",
            h.place, attack, l.kind, l.shape, h.piece,
            winds.first().map(|w| ago(w.now)),
            winds.first().and_then(|w| w.winds).map(|w| w.1),
            l.heard.map(ago), l.pos, l.aim, back.map(|b| b.pos), l.me, back.map(|b| b.me), back.map(|b| b.between), h.how,
        )
    });
    let righting = {
        let from = touch.map_or(h.at, |l| l.now);
        // In the picture with the word it is put right by the hurt itself.
        let all = until(h.at).filter(|l| l.now >= from && l.now < h.at);
        let all = all.map(|l| l.drawn.hid);
        let word = until(h.at).next_back();
        let rest = looks.iter().filter(|l| l.now > h.at);
        let lefts: Vec<f32> = word.into_iter().chain(rest).map(|l| l.drawn.left).collect();
        let gone = lefts.iter().position(|l| *l < AS_GOOD);
        let lefts = &lefts[..gone.map_or(lefts.len(), |i| i + 1)];
        let striker = Striker {
            left: lefts.first().copied().unwrap_or(0.0),
            step: lefts.windows(2).map(|w| w[0] - w[1]).fold(0.0, f32::max),
            pictures: lefts.len().max(1) - 1,
            is_striking: word.is_some_and(|l| l.blow.is_some()),
        };
        let earlier: Vec<&Look> = touch.map_or(vec![], |t| until(t.now).collect());
        Righting {
            striker,
            touch: touch.map(|l| l.drawn.hid),
            word: until(h.at).next_back().map_or(0.0, |l| l.drawn.hid),
            most: all.fold(0.0, f32::max),
            path: touch
                .filter(|_| saw == Saw::Blow)
                .map(|l| final_path(l, &earlier)),
        }
    };
    let picture = |l: Option<&Look>| l.map(|l| Picture::of(h, l));
    let blow = before.and_then(|l| l.blow).map(|b| b.1);
    let of_it = until(h.at).filter(|l| l.blow.is_some_and(|b| Some(b.1) == blow));
    let gap = |l: &&Look| l.blow.map_or(f32::MAX, |b| b.2);
    let trace = std::env::var("SEV_TRACE").unwrap_or_default();
    let is_asked = trace.split(',').nth(1) == Some(&h.tick.to_string());
    let all = until(h.at).filter(|_| is_asked).map(|l| {
        format!(
            "LOOK {} tick {} by {}: {}; drawn at {:.2} heading {:.2}, winds up {:.2?}, strikes {:.2?}, {} others between; the samurai at {:.2}, {:.2} m from body to body, {:?}; own clock {:.1}",
            h.place, h.tick, h.piece, Picture::of(h, l), l.pos, l.aim, l.winds, l.blow, l.between, l.me, l.apart, l.drawn.stance, l.drawn.own
        )
    });
    let pictures = Pictures {
        all: all.collect(),
        word: picture(until(h.at).next_back()),
        then: picture(until(h.at).find(|l| l.drawn.own >= h.tick as f64)),
        touch: picture(touch),
        nearest: picture(
            until(h.at)
                .filter(|l| l.blow.is_some())
                .min_by(|a, b| gap(a).total_cmp(&gap(b))),
        ),
        most: of_it.map(|l| l.drawn.left).fold(0.0, f32::max),
    };
    Told {
        righting,
        pictures,
        unseen,
        saw,
        warned: touch.filter(|_| saw == Saw::Blow).map(|l| l.warned),
        after: touch.map(|l| ticks(h.at - l.now)),
        old_none: !starts.iter().any(|s| (s - h.on_host).abs() < 0.6),
        began: of.map(|b| h.on_host - b.1),
        who: last.map(|l| (l.kind, l.shape)),
        line: format!(
            "{}: {:?} by {:?} {:?}, piece {}: {saw:?}, told {:.1} ticks after the host had it; a blow of it drawn no nearer than {:.2} m, its body than {:.2} m; blows began to be drawn so many ticks before the word: {:.1?}; seen in {} frames, the last {:.1} ticks before the word; {}; {}",
            h.place,
            h.attack,
            last.map(|l| l.kind),
            last.map(|l| l.shape),
            h.piece,
            ticks(h.at - h.on_host),
            nearest(|l| l.blow.map(|b| b.2)),
            nearest(|l| Some(l.apart)),
            starts.iter().map(|s| ticks(h.at - s)).collect::<Vec<_>>(),
            until(h.at).count(),
            until(h.at).next_back().map_or(f64::NAN, |l| ticks(h.at - l.now)),
            best.unwrap_or_default(),
            h.how,
        ),
    }
}

fn play(link: &str, seed: u64, weather: Weather, carrier: Carrier) -> (Vec<Told>, Apart, Touches) {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            skip_to: 100,
            each_tick: Some(each_tick),
            ..Default::default()
        }
    });
    let wanted = RunConfig {
        seed,
        place: [Place::Fair, Place::Bath][seed as usize % 2],
        ..config(Scenario::Run)
    };
    let mut duo = Duo::new(seed, weather, carrier, wanted);
    duo.play();
    HOST.take();
    PLACES.take();
    TICKS.take();
    TOUCHES.take();
    duo.host.session.host_mut_for_tests().used.clear();
    // Where the own samurai is drawn, by the input that it is drawn with.
    let mut own: Vec<(f64, Vec2)> = Vec::new();
    let mut lands: Vec<u32> = Vec::new();
    let (mut rights, mut right, mut seen) = (Vec::new(), Vec2::ZERO, Vec2::ZERO);
    let trace = std::env::var("SEV_TRACE").unwrap_or_default();
    let trace: Vec<f64> = trace.split(',').filter_map(|n| n.parse().ok()).collect();
    let mut thumbs = Thumbs::new(link, seed);
    duo.guest.cost = Some(Vec::new());
    duo.guest.events.clear();
    let mut looks: BTreeMap<PieceId, VecDeque<Look>> = BTreeMap::new();
    let mut heard: BTreeMap<PieceId, f64> = BTreeMap::new();
    let (mut on_host, mut waiting, mut told) = (VecDeque::new(), VecDeque::<Hurt>::new(), vec![]);
    let mut frames = 0;
    for ms in 0..(SECONDS * 1000.0) as u64 {
        duo.pass(0.001);
        let now = ms as f64 / 1000.0;
        let hurts = HOST.take();
        if !hurts.is_empty() {
            lands.extend(TICKS.with_borrow(|t| t.last().map(|t| t.tick)));
        }
        on_host.extend(hurts.into_iter().map(|h| (now, h)));
        let count = duo.guest.cost.as_ref().map_or(0, Vec::len);
        if std::mem::replace(&mut frames, count) == count {
            continue;
        }
        let moves = thumbs.input(ms, &duo);
        for ((mv, tap), phone) in moves.into_iter().zip([&mut duo.host, &mut duo.guest]) {
            phone.thumb.hold = Some(mv);
            phone.thumb.tap = phone.thumb.tap.or(tap);
        }
        let events = std::mem::take(&mut duo.guest.events);
        for e in &events {
            if let Event::WindUp { piece, .. } = *e {
                heard.insert(piece, now);
            }
        }
        let world = duo.guest.world();
        let me = world.players[1].pos;
        own.extend(
            duo.guest
                .session
                .guest_for_tests()
                .own_input()
                .map(|input| (input, me)),
        );
        let guest = duo.guest.session.guest_for_tests();
        let (at, clock) = (guest.replica.at(), guest.replica.own);
        let by = guest.predictor.put_right - right;
        right = guest.predictor.put_right;
        let place = if by.length() > 0.2 || me.distance(seen) > 0.4 {
            format!(
                "game {seed}, own clock {:.0}, {:?}",
                clock.unwrap_or(0.0),
                world.players[1].stance
            )
        } else {
            String::new()
        };
        rights.push(Moved {
            by: by.length(),
            hides: guest.predictor.hides(),
            drawn: if seen == Vec2::ZERO {
                0.0
            } else {
                me.distance(seen)
            },
            place,
        });
        // The pictures round one hurt, whoever is near the samurai in them, and what is put right.
        let is_asked = trace.len() == 2 && trace[0] == seed as f64;
        if is_asked && clock.is_some_and(|c| (-12.0..60.0).contains(&(c - trace[1]))) {
            let near = world.pieces.iter().filter(|p| p.pos.distance(me) < 1.7);
            let near: Vec<String> = near
                .map(|p| {
                    format!(
                        "{} {:?} {:?} {:.2?} at {:.2}, {:.2} m",
                        p.id,
                        p.kind,
                        p.shape,
                        p.mind,
                        p.pos,
                        p.pos.distance(me) - radius_of(p.shape) - SAMURAI_RADIUS
                    )
                })
                .collect();
            let told = events.iter().any(|e| {
                matches!(
                    e,
                    Event::Hurt { player: 1, .. } | Event::Tripped { player: 1, .. }
                )
            });
            println!(
                "PHONE own clock {:.1}, the samurai at {me:.3} {:.2?}, moved {:.3} m in this picture, by what is put right {:.3}, still hidden {:.3}{}; {}",
                clock.unwrap_or(0.0), world.players[1].stance, me.distance(seen), by.length(), guest.predictor.hides(), if told { ", WORD of the hurt" } else { "" }, near.join("; ")
            );
        }
        seen = me;
        for p in world.pieces.iter().filter(|p| p.pos.distance(me) < 8.0) {
            let (share, near) = guest.predictor.share(p.id);
            // Whoever runs is drawn on its line, whatever is near.
            let runs = matches!(p.mind, Mind::Strike { attack, .. } if is_charge(attack));
            let near = if runs { 0.0 } else { near * share };
            let far = guest.replica.ahead.hides(p.id) * if runs { 1.0 } else { 1.0 - share };
            let drawn = Drawn {
                left: near + far,
                shown: guest.replica.ahead.moment(p.id).unwrap_or(at),
                own: clock.unwrap_or(at),
                share: if runs { 0.0 } else { share },
                stance: world.players[1].stance,
                hid: guest.predictor.hides(),
            };
            let those = looks.entry(p.id).or_default();
            let blow = match p.mind {
                Mind::Strike { attack, .. } => {
                    let last = those.back().filter(|l| now - l.now < 0.1);
                    let same = last.and_then(|l| l.blow).filter(|b| b.0 == attack);
                    Some((attack, same.map_or(now, |b| b.1), drawn_gap(p, me)))
                }
                _ => None,
            };
            let before = those.iter().rev().find(|l| now - l.now >= 0.3);
            let warned = before.is_some_and(|l| {
                let is_on_its_line = is_charge(blow.map_or(AttackKind::Swat, |b| b.0));
                is_on_its_line
                    || (0..8).any(|k| {
                        touch::touches_from(
                            p,
                            l.pos,
                            me + sev_sim::geom::dir(k as f32 * std::f32::consts::FRAC_PI_4) * TOUCH,
                        )
                    })
            });
            let is_between = |q: &&Piece| {
                let (way, off) = (me - p.pos, q.pos - p.pos);
                let along = off.dot(way) / way.length_squared().max(1e-6);
                (0.1..0.9).contains(&along) && off.distance(way * along) < 0.5
            };
            those.push_back(Look {
                drawn,
                warned,
                between: world
                    .pieces
                    .iter()
                    .filter(|q| q.id != p.id)
                    .filter(is_between)
                    .count(),
                winds: match p.mind {
                    Mind::WindUp { attack, t, .. } => Some((attack, t)),
                    _ => None,
                },
                heard: heard.get(&p.id).copied(),
                now,
                kind: p.kind,
                shape: p.shape,
                blow,
                apart: p.pos.distance(me) - radius_of(p.shape) - SAMURAI_RADIUS,
                pos: p.pos,
                aim: p.aim,
                me,
            });
            while those.front().is_some_and(|l| now - l.now > BACK + AFTER) {
                those.pop_front();
            }
        }
        for e in events {
            if let Event::Hurt {
                player: 1, piece, ..
            }
            | Event::Tripped { player: 1, piece } = e
            {
                // Every one of them comes, and in its order.
                let i = on_host
                    .iter()
                    .position(|h: &(f64, (PieceId, _, _, _))| h.1 .0 == piece);
                let (then, (_, attack, how, tick)) = i
                    .and_then(|i| on_host.remove(i))
                    .unwrap_or((now, (piece, None, String::new(), 0)));
                waiting.push_back(Hurt {
                    at: now,
                    piece,
                    attack,
                    on_host: then,
                    tick,
                    place: format!("game {seed}, tick {}", world.tick),
                    how,
                });
            }
        }
        while let Some(h) = waiting.pop_front_if(|h| now - h.at > AFTER) {
            told.push(judge(&h, looks.get(&h.piece).unwrap_or(&VecDeque::new())));
        }
    }
    thumbs.keep();
    let used = std::mem::take(&mut duo.host.session.host_mut_for_tests().used);
    let apart = TICKS.with_borrow(|ticks| compare(seed, ticks, &used, &own, &lands));
    (told, Apart { rights, ..apart }, TOUCHES.take())
}

/// How far apart the two phones have the own samurai of whoever joined, in metres: where it is drawn there with an input, and where the host has it
/// once it has used that very input.
#[derive(Default)]
struct Apart {
    /// In every tick.
    always: Vec<f32>,
    /// As a blow lands, with what had happened to them since they were last together, and where that is.
    blows: Vec<(f32, String, String)>,
    rights: Vec<Moved>,
}

/// The own samurai in one picture.
struct Moved {
    /// How far it was moved by what was put right, and how much of that is still hidden.
    by: f32,
    hides: f32,
    /// How far it is drawn from the last picture, its own way and all.
    drawn: f32,
    place: String,
}

/// How far the own samurai is moved in one picture by what the host's word puts right, its own way taken off.
fn own_put_right(rights: &mut [Moved]) {
    let in_order: Vec<f32> = rights.iter().map(|r| r.hides).collect();
    rights.sort_by(|a, b| a.by.total_cmp(&b.by));
    let moved = &rights[rights.partition_point(|r| r.by < 1e-3)..];
    let at = |of: usize| moved.get((moved.len() * of / 100).min(moved.len().max(1) - 1));
    let at = |of: usize| at(of).map_or(0.0, |r| r.by);
    let over = |least: f32| moved.iter().filter(|r| r.by > least).count();
    println!(
        "the own samurai is put right in {} of {} pictures, its own way taken off: middle {:.3}, 99 of 100 {:.3}, worst {:.3} m in one picture; over 0.1 / 0.2 / 0.22 / 0.3 m in {} / {} / {} / {}; the most hidden at once {:.2} m",
        moved.len(), rights.len(), at(50), at(99), at(100), over(0.1), over(0.2), over(0.22), over(0.3), rights.iter().map(|r| r.hides).fold(0.0, f32::max)
    );
    let far: Vec<String> = rights
        .iter()
        .rev()
        .take(12)
        .filter(|r| r.by > 0.2)
        .map(|r| format!("{:.2} m, {}", r.by, r.place))
        .collect();
    println!("  the furthest: {far:?}");
    let off = |least: f32| rights.iter().filter(|r| r.hides > least).count();
    let (mut longest, mut now) = (0, 0);
    for r in &in_order {
        now = if *r > 0.3 { now + 1 } else { 0 };
        longest = longest.max(now);
    }
    rights.iter().filter(|r| r.drawn > 0.4).for_each(|r| {
        println!(
            "  WAY {:.3} m in a picture, {:.3} of it put right, {:.3} still hidden, {}",
            r.drawn, r.by, r.hides, r.place
        )
    });
    println!(
        "  drawn beside its place by over 0.05 / 0.3 / 1 m in {} / {} / {} pictures, over 0.3 m in {longest} at a stretch; the longest way in a picture, its own and all, {:.3} m",
        off(0.05), off(0.3), off(1.0), rights.iter().map(|r| r.drawn).fold(0.0, f32::max)
    );
}

/// Hurts that fall into the time in which the own samurai is still being put right.
fn hurt_as_put_right(name: &str, all: &[Told]) {
    let those: Vec<&Told> = all.iter().filter(|t| t.righting.most > 0.05).collect();
    let count = |f: &dyn Fn(&Told) -> bool| those.iter().filter(|t| f(t)).count();
    let short = |t: &Told| t.righting.path.is_some_and(|p| p < 18.0);
    println!(
        "hurt while the own samurai was drawn over 0.05 / 0.3 m beside its place, between the touch and the word: {} / {} of {}, {:.2} m at the most; a matching blow in {}, nothing in {}; the path final for less than 0.3 s before the touch in {}, and in {} of all",
        those.len(),
        count(&|t| t.righting.most > 0.3),
        all.len(),
        those.iter().map(|t| t.righting.most).fold(0.0, f32::max),
        count(&|t| t.saw == Saw::Blow),
        count(&|t| t.saw == Saw::Nothing),
        count(&short),
        all.iter().filter(|t| short(t)).count(),
    );
    for t in all.iter().filter(|t| t.righting.striker.left > AS_GOOD) {
        let s = &t.righting.striker;
        println!(
            "STRIKER {name}: {:.2} m left to put right at the word, {:.3} m of it in one picture at the most, gone in {} pictures, its blow {}; {}",
            s.left,
            s.step,
            s.pictures,
            if s.is_striking { "still drawn" } else { "over" },
            t.line
        );
    }
    let trace = std::env::var("SEV_TRACE").unwrap_or_default();
    let is_host = |t: &Told| {
        let of = trace.split_once(',').unwrap_or(("-", "-"));
        t.line.contains(&format!("game {},", of.0))
            && t.line.contains(&format!("the host, tick {}:", of.1))
    };
    for t in all.iter().filter(|t| t.righting.most > 0.05 || is_host(t)) {
        let r = &t.righting;
        println!(
            "RIGHTING {name}: {:.2?} m beside its place at the touch, {:.2} at the word, {:.2} at the most; path final for {:.1?} ticks; {}",
            r.touch, r.word, r.most, r.path, t.line
        );
    }
}

fn compare(
    seed: u64,
    ticks: &[Tick],
    used: &[(u32, u32, bool)],
    own: &[(f64, Vec2)],
    lands: &[u32],
) -> Apart {
    let used: BTreeMap<u32, (u32, bool)> = used.iter().map(|u| (u.0, (u.1, u.2))).collect();
    let drawn: Vec<Option<Vec2>> = ticks
        .iter()
        .map(|t| {
            let input = used.get(&t.tick)?.0 as f64;
            let at = own.partition_point(|o| o.0 < input);
            let (a, b) = (own.get(at.checked_sub(1)?)?, own.get(at)?);
            let share = ((input - a.0) / (b.0 - a.0).max(1e-9)).clamp(0.0, 1.0);
            Some(a.1.lerp(b.1, share as f32))
        })
        .collect();
    let far = |i: usize| drawn[i].map(|at| at.distance(ticks[i].pos));
    let mut apart = Apart {
        always: (0..ticks.len()).filter_map(far).collect(),
        ..Default::default()
    };
    let trace = std::env::var("SEV_TRACE").unwrap_or_default();
    let trace: Vec<u32> = trace.split(',').filter_map(|n| n.parse().ok()).collect();
    for land in lands {
        let Some(i) = ticks.iter().position(|t| t.tick == *land) else {
            continue;
        };
        let Some(metres) = far(i) else { continue };
        let together = |k: &usize| far(*k).is_none_or(|f| f < 0.03);
        let from = (i.saturating_sub(90)..i).rev().find(together).unwrap_or(i);
        let since = &ticks[from..i];
        let mut why: Vec<&str> = Vec::new();
        for (word, name) in [
            ("Hurt", "a blow"),
            ("Tripped", "a trip"),
            ("Shoved", "something flung"),
            ("rolled: true", "a roll into somebody"),
            ("rolled: false", "a bump"),
        ] {
            if since.iter().any(|t| t.what.contains(word)) {
                why.push(name);
            }
        }
        if since.iter().any(|t| t.moved > 0.02) {
            why.push("moved further than they went");
        }
        if since
            .iter()
            .any(|t| used.get(&t.tick).is_some_and(|u| !u.1))
        {
            why.push("an input missing");
        }
        apart
            .blows
            .push((metres, why.join(" + "), format!("game {seed}, tick {land}")));
        if trace[..] == [seed as u32, *land] {
            for k in i.saturating_sub(70)..(i + 3).min(ticks.len()) {
                let t = &ticks[k];
                println!(
                    "TRACE {} input {:?} host {:.2} vel {:.2} {:?} moved {:.3}; drawn {:.2?} off {:.3?}; {}; {}",
                    t.tick, used.get(&t.tick), t.pos, t.vel, t.stance, t.moved, drawn[k], far(k), t.what, t.near
                );
            }
        }
    }
    apart
}

/// Less than this is as good as put right, in metres.
const AS_GOOD: f32 = 0.01;

/// Of how many hurts the place of whoever struck was still being put right in the pictures that matter, how much of it was left, and how far off it was
/// drawn then. `SEV_EVERY=1` prints every hurt.
fn still_put_right(name: &str, all: &[Told]) {
    type Which = (&'static str, fn(&Pictures) -> &Option<Picture>);
    let which: [Which; 4] = [
        ("in the picture of the host's tick", |p| &p.then),
        ("in the one with the word of it", |p| &p.word),
        ("in the first that touches", |p| &p.touch),
        ("in the nearest", |p| &p.nearest),
    ];
    for (when, of) in which {
        let those: Vec<&Picture> = all
            .iter()
            .filter_map(|t| of(&t.pictures).as_ref())
            .collect();
        let left = those.iter().filter(|p| p.left > AS_GOOD);
        let most = |f: &dyn Fn(&Picture) -> f32| those.iter().map(|p| f(p)).fold(0.0, f32::max);
        let mut off: Vec<f32> = those.iter().filter_map(|p| p.off).collect();
        off.sort_by(f32::total_cmp);
        let at = |of: usize| off.get((off.len() * of / 100).min(off.len().max(1) - 1));
        println!(
            "the place of whoever struck, {when}, {} hurts: still being put right {}, at most {:.3} m left; off the host by {:.3?} m in the middle, 99 of 100 {:.3?}, worst {:.3?}, over 0.15 m {}; of those still being put right {:.3} m at most; the blow drawn further off than {TOUCH} m {}, no blow drawn {}",
            those.len(),
            left.clone().count(),
            most(&|p| p.left),
            at(50),
            at(99),
            off.last(),
            off.iter().filter(|o| **o > 0.15).count(),
            left.filter_map(|p| p.off).fold(0.0, f32::max),
            those.iter().filter(|p| p.short.is_some_and(|s| s > TOUCH)).count(),
            those.iter().filter(|p| p.short.is_none()).count(),
        );
    }
    let ever = all.iter().filter(|t| t.pictures.most > AS_GOOD);
    println!(
        "still being put right in any picture of that blow until the word: {} of {}, at most {:.3} m",
        ever.count(),
        all.len(),
        all.iter().map(|t| t.pictures.most).fold(0.0, f32::max)
    );
    let every = std::env::var("SEV_EVERY").is_ok();
    for t in all.iter().filter(|t| every || t.pictures.most > AS_GOOD) {
        let tell = |w: &Which| {
            let picture = (w.1)(&t.pictures).as_ref();
            format!(
                "{}: {}",
                w.0,
                picture.map_or("none".into(), |p| p.to_string())
            )
        };
        t.pictures.all.iter().for_each(|l| println!("{l}"));
        println!(
            "PICTURES {name}: {}; {}",
            which.iter().map(tell).collect::<Vec<_>>().join("; "),
            t.line
        );
    }
}

/// `SEV_NET_FIRST=5001` plays other games than usual.
fn first_seed() -> u64 {
    let first = std::env::var("SEV_NET_FIRST").ok();
    first.and_then(|n| n.parse().ok()).unwrap_or(1)
}

/// What the host's word changes of where the own samurai is, by bodies that push it elsewhere there or by a roll that goes round somebody on the other
/// side, is drawn as a way and not as a jump: in the games on Bluetooth in which it jumped furthest.
#[test]
fn the_own_samurai_goes_where_the_host_has_it_and_does_not_jump() {
    let mut red = Vec::new();
    for seed in [35, 1, 21] {
        let (_, apart, _) = play("blue", seed, RADIO, Carrier::Bluetooth);
        let most = |f: fn(&Moved) -> f32| {
            let all = apart.rights.iter();
            all.max_by(|a, b| f(a).total_cmp(&f(b))).expect("pictures")
        };
        let (by, drawn) = (most(|r| r.by), most(|r| r.drawn));
        println!(
            "game {seed}: put right by {:.2} m in a picture at the most, {}; drawn {:.2} m on with its own way",
            by.by, by.place, drawn.drawn
        );
        // Its own way is nothing to go by here: somebody who pushes it does so on this phone as well.
        if by.by > STEP + 1e-3 {
            red.push(format!("game {seed}: {:.2} m, {}", by.by, by.place));
        }
    }
    assert!(red.is_empty(), "{red:#?}");
}

#[test]
fn whoever_is_hurt_has_seen_by_whom() {
    let (mut red, mut every, mut every_hit) = (Vec::new(), Vec::new(), Vec::new());
    let lossy = Weather {
        loss: 0.08,
        ..RADIO
    };
    let only = std::env::var("ONLY").unwrap_or_default();
    for (link, name, weather, carrier) in [
        ("good", "good Wi-Fi", CALM, Carrier::Wifi),
        ("blue", "Bluetooth, 30 ms", RADIO, Carrier::Bluetooth),
        ("bad", "bad Wi-Fi", ROUGH, Carrier::Wifi),
        (
            "lossy",
            "Bluetooth, 30 ms, 8 of 100 lost",
            lossy,
            Carrier::Bluetooth,
        ),
        (
            "poor",
            "poor Bluetooth, 8 of 100 lost",
            POOR,
            Carrier::Bluetooth,
        ),
    ] {
        if !only.is_empty() && !only.split(',').any(|o| o == link) {
            continue;
        }
        let (mut all, mut apart) = (Vec::new(), Apart::default());
        let (mut hits, mut shouldered): (Vec<Hit>, usize) = Default::default();
        let (mut pressed, mut alone) = ([0; sev_sim::MAX_PLAYERS], 0);
        let (mut aside, mut blows, mut attacks) = (0, Vec::new(), Vec::new());
        for seed in seeds(first_seed()) {
            let (told, one, touches) = play(link, seed, weather, carrier);
            let now = touches.pressed();
            pressed
                .iter_mut()
                .zip(now)
                .for_each(|(all, more)| *all += more);
            alone += touches.alone;
            for h in touches
                .hits
                .iter()
                .filter(|h| !h.touched || !h.warned || h.seen[0] < touch::WARNED)
            {
                println!("HOST {name}: game {seed}: {h:?}");
            }
            hits.extend(touches.hits);
            shouldered += touches.shouldered;
            aside += touches.aside;
            blows.extend(touches.blows);
            attacks.push((format!("{name} {seed}"), touches.attacks));
            all.extend(told);
            apart.always.extend(one.always);
            apart.blows.extend(one.blows);
            apart.rights.extend(one.rights);
        }
        let of = |n: usize| 100.0 * n as f64 / all.len().max(1) as f64;
        println!(
            "\n## {name}, {} games of {SECONDS} s, {} hurts and trips",
            seeds(first_seed()).count(),
            all.len()
        );
        println!("on the host's screen, both samurai, {shouldered} strikers pushed aside as they struck; {}", touch::told(&hits));
        println!("on the host, {}; so many ticks of the games they had just been pushed so far: {pressed:?}; ticks moved like that with nobody near: {alone}", touch::after_a_push(&hits));
        println!(
            "on the screen of whoever joined, touched but not to be seen 0.3 s before: {}",
            all.iter().filter(|t| t.warned == Some(false)).count()
        );
        println!(
            "{aside} of them by more than 0.35 m, in {} games of a minute",
            seeds(first_seed()).count()
        );
        println!(
            "{}",
            touch::moved_blows(&blows, seeds(first_seed()).count())
        );
        every.extend(attacks);
        every_hit.extend(hits.iter().cloned());
        for unseen in all.iter().filter_map(|t| t.unseen.as_ref()) {
            println!("UNSEEN {name}: {unseen}");
        }
        for late in [false, true] {
            let those: Vec<&Told> = all
                .iter()
                .filter(|t| !late || t.after.is_some_and(|a| a > LATE))
                .collect();
            let count = |saw: Saw| those.iter().filter(|t| t.saw == saw).count();
            println!(
                "{}: {}; a matching blow {}, one drawn only after the word {}, only going by {}, nothing {}",
                if late { "late, over 24 ticks after the touch" } else { "all" },
                those.len(),
                count(Saw::Blow),
                count(Saw::BlowAfterTheWord),
                count(Saw::GoingBy),
                count(Saw::Nothing)
            );
        }
        let mut after: Vec<f64> = all.iter().filter_map(|t| t.after).collect();
        after.sort_by(f64::total_cmp);
        println!(
            "ticks from the touch to the word: {:.1?} in the middle, 95th {:.1?}, the latest {:.1?}",
            after.get(after.len() / 2),
            after.get(after.len() * 95 / 100),
            after.last()
        );
        let none: Vec<&Told> = all.iter().filter(|t| t.old_none).collect();
        let long = |t: &&&Told| t.saw == Saw::Blow && t.began.is_some_and(|b| b >= 0.6);
        let long = none.iter().filter(long).count();
        println!(
            "no blow drawn, as felt.rs counts: {} ({:.1} of 100); {long} of them by one that had been drawn for 0.6 s or more by then, {} by a blow all the same, {} by one that only goes by, {} by nothing to be seen",
            none.len(),
            of(none.len()),
            none.iter().filter(|t| t.saw <= Saw::BlowAfterTheWord).count() - long,
            none.iter().filter(|t| t.saw == Saw::GoingBy).count(),
            none.iter().filter(|t| t.saw == Saw::Nothing).count()
        );
        still_put_right(name, &all);
        own_put_right(&mut apart.rights);
        hurt_as_put_right(name, &all);
        apart.always.sort_by(f32::total_cmp);
        apart.blows.sort_by(|a, b| a.0.total_cmp(&b.0));
        let ticks = apart.always.len().max(1);
        let share = |least: f32| {
            100.0 * apart.always.iter().filter(|a| **a > least).count() as f64 / ticks as f64
        };
        println!(
            "the own samurai as drawn, beside where the host has it after the same input, in {ticks} ticks: middle {:.3}, 99 of 100 {:.3}, worst {:.2} m; over 0.15 / 0.3 / 0.5 m for {:.2} / {:.2} / {:.2} of 100 of the time",
            apart.always[ticks / 2], apart.always[ticks * 99 / 100], apart.always[ticks - 1], share(0.15), share(0.3), share(0.5)
        );
        let over = |least: f32| apart.blows.iter().filter(|a| a.0 > least).count();
        let n = apart.blows.len();
        let blow = |of: usize| {
            apart
                .blows
                .get((n * of / 100).min(n.max(1) - 1))
                .map(|b| b.0)
        };
        println!(
            "the same as a blow lands, {n} times: middle {:.3?}, 99 of 100 {:.3?}, worst {:.3?} m; over 0.15 / 0.3 / 0.5 m {} / {} / {}",
            blow(50), blow(99), blow(100), over(0.15), over(0.3), over(0.5)
        );
        let mut whys: BTreeMap<&str, (usize, f32)> = BTreeMap::new();
        for a in apart.blows.iter().filter(|a| a.0 > 0.15) {
            let why = whys.entry(&a.1).or_default();
            *why = (why.0 + 1, why.1.max(a.0));
        }
        println!("  since they were last together, how often and how far at the most: {whys:.2?}");
        println!(
            "  the furthest: {:.2?}",
            &apart.blows[n.saturating_sub(6)..]
        );
        let mut kinds: BTreeMap<String, [usize; 4]> = BTreeMap::new();
        for t in &all {
            let who = t.who.map_or("not seen at all".into(), |w| format!("{w:?}"));
            kinds.entry(who).or_default()[t.saw as usize] += 1;
        }
        println!("by whom (a blow, after the word, going by, nothing): {kinds:?}");
        for t in &all {
            if t.old_none || t.saw != Saw::Blow || t.after.is_some_and(|a| a > LATE) {
                let old = if t.old_none {
                    "none by the old count, "
                } else {
                    ""
                };
                println!(
                    "HURT {name}: {old}{:.1?} ticks after the touch; {}",
                    t.after, t.line
                );
            }
        }
        let nothing = all.iter().filter(|t| t.saw == Saw::Nothing).count();
        let missed = hits.iter().filter(|h| !h.touched).count();
        if missed > 0 {
            red.push(format!(
                "{name}: {missed} of {} not touched on the host",
                hits.len()
            ));
        }
        if nothing > 0 {
            red.push(format!(
                "{name}: {nothing} of {} with nothing to be seen",
                all.len()
            ));
        }
        if all.len() < 10 {
            red.push(format!("{name}: only {} hurts", all.len()));
        }
    }
    println!("## all links together\n{}", touch::two_rules(&every));
    println!("{}", touch::after_meeting_firm(&every_hit, every.len()));
    assert!(red.is_empty(), "{red:#?}");
}

thread_local! {
    /// Every tick of the host's near the samurai of whoever joined: whoever attacks, and the samurai.
    static SIDE: RefCell<Vec<(World, Vec<Event>)>> = RefCell::default();
}

/// `SEV_HURT=5067,57.58,blue` plays the game of the second reading in which that hurt was drawn short, and prints whoever hurts then on both phones side by
/// side: its body at the same moment of its wind-up and its blow, and the samurai after the same input. Nothing without it.
#[test]
fn one_hurt_on_both_phones() {
    let Ok(what) = std::env::var("SEV_HURT") else {
        return;
    };
    let w: Vec<&str> = what.split(',').collect();
    let (seed, when): (u64, f64) = (w[0].parse().unwrap(), w[1].parse().unwrap());
    let (weather, carrier) = match w[2] {
        "good" => (CALM, Carrier::Wifi),
        "bad" => (ROUGH, Carrier::Wifi),
        "blue" => (RADIO, Carrier::Bluetooth),
        _ => (Weather { loss: 0.0, ..POOR }, Carrier::Bluetooth),
    };
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            skip_to: 100,
            each_tick: Some(|w, e| SIDE.with_borrow_mut(|s| s.push((w.clone(), e.to_vec())))),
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
    duo.guest.events.clear();
    duo.host.session.host_mut_for_tests().used.clear();
    let mut players = [Rusher::new(0, seed * 16), Rusher::new(1, seed * 16 + 1)];
    let (mut drawn, mut own) = (Vec::new(), Vec::new());
    let mut hurts = Vec::new();
    for ms in 0..((when + 0.6) * 1000.0) as u64 {
        duo.pass(0.001);
        let now = ms as f64 / 1000.0;
        for (player, phone) in players.iter_mut().zip([&mut duo.host, &mut duo.guest]) {
            let (mv, tap) = player.input(phone.world());
            phone.thumb.hold = Some(mv);
            phone.thumb.tap = phone.thumb.tap.or(tap);
        }
        for e in std::mem::take(&mut duo.guest.events) {
            if let Event::Hurt {
                player: 1, piece, ..
            } = e
            {
                hurts.push((now, piece));
            }
        }
        if now > when - 1.3 {
            let world = duo.guest.world();
            let me = world.players[1].pos;
            let input = duo.guest.session.guest_for_tests().own_input();
            own.extend(input.map(|i| (i, me)));
            let those = world.pieces.iter();
            let those = those
                .filter(|p| matches!(p.mind, Mind::WindUp { .. } | Mind::Strike { .. }))
                .filter(|p| p.pos.distance(me) < 5.0);
            drawn.extend(those.map(|p| (now, p.clone(), me, input)));
        }
    }
    let used = std::mem::take(&mut duo.host.session.host_mut_for_tests().used);
    let used: BTreeMap<u32, u32> = used.iter().map(|u| (u.1, u.0)).collect();
    let near = |h: &&(f64, PieceId)| (h.0 - when).abs() < 0.05;
    println!(
        "hurts told to whoever joined, the last of them: {:.3?}",
        &hurts[hurts.len().saturating_sub(5)..]
    );
    let Some((told, id)) = hurts.iter().find(near).copied() else {
        println!("no hurt is told then any more");
        return;
    };
    SIDE.with_borrow(|side| {
        let find = |w: &World| w.pieces.iter().find(|p| p.id == id).cloned();
        let last = side.iter().rev().find(|(_, e)| {
            e.iter().any(|e| matches!(e, Event::Hurt { player: 1, piece, .. } if *piece == id))
        });
        let Some((then, _)) = last else { return };
        println!("told at {told:.3} by piece {id}; the host had it in tick {}: {:?}", then.tick, find(then).map(|p| (p.kind, p.shape, p.mind, p.pos, p.timer, p.timer2)));
        let mut shown = 0.0;
        let mut least = f32::MAX;
        for (now, p, me, input) in drawn.iter().filter(|d| d.1.id == id && d.0 <= told) {
            if let Mind::Strike { .. } = p.mind {
                least = least.min(drawn_gap(p, *me));
            }
            if now - shown < 0.03 {
                continue;
            }
            shown = *now;
            // The same moment of the same wind-up or blow, and the tick in which the host used the same input.
            let same = |q: &Piece| match (p.mind, q.mind) {
                (Mind::WindUp { t: a, .. }, Mind::WindUp { t: b, .. })
                | (Mind::Strike { t: a, .. }, Mind::Strike { t: b, .. }) => (a - b).abs() < 0.009,
                _ => false,
            };
            let there = side.iter().rev().filter(|(w, _)| w.tick <= then.tick);
            let there = there.take(120).find_map(|(w, _)| find(w).filter(same).map(|q| (w.tick, q.pos)));
            let tick = input.and_then(|i| used.get(&(i.round() as u32)));
            let samurai = tick.and_then(|t| side.iter().find(|(w, _)| w.tick == *t));
            let samurai = samurai.map(|(w, _)| w.players[1].pos);
            println!(
                "{now:.3} {:?}: drawn at {:.2}, on the host {:.2?}, {:.2?} m apart; the samurai drawn at {me:.2}, on the host {samurai:.2?}, {:.2?} m apart; short by {:.2}",
                p.mind, p.pos, there, there.map(|t| t.1.distance(p.pos)), samurai.map(|s| s.distance(*me)), drawn_gap(p, *me)
            );
        }
        println!("drawn striking no nearer than {least:.2} m from hitting; on the host it struck {:.2} m from hitting", find(then).map_or(f32::NAN, |p| drawn_gap(&p, then.players[1].pos)));
    });
}
