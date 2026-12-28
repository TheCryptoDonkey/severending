//! Bodies that push against each other, on the phone of whoever joined: how far its own samurai is put right after a bump, how deep it is drawn in
//! somebody, and how far somebody near it jumps from one frame to the next. By players who run and roll into zombies on purpose.
//!
//! Everything is taken from what is drawn and from the host's ticks, so that the same can be asked of a version whose rules know no bodies.
//! `SEV_NET_SEEDS=12 cargo test --release -p sev-net felt -- --nocapture` prints the figures.

use super::net::*;
use super::warning::drawn_gap;
use crate::Carrier;
use glam::Vec2;
use sev_sim::bot::Bot;
use sev_sim::cut::radius_of;
use sev_sim::tune::{SAMURAI_RADIUS, STUMBLE_TIME};
use sev_sim::{
    Action, AttackKind, Event, Mind, Piece, PieceId, Place, RunConfig, Samurai, Scenario, Shape,
    Stance, World, DT,
};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// Seconds of a game.
const SECONDS: f64 = 60.0;
/// Mark 20: a bump may put the own samurai right by so much, in metres, in so many of a hundred.
const PUT_RIGHT: f32 = 0.15;
const OF_100: f64 = 95.0;
/// Nearer than this to touching is a bump, and it is over once that has not been so for this long.
const NEARLY: f32 = 0.03;
const OVER: f64 = 0.5;
/// Moved this much further in a tick than its own step takes it: that was the search for room, as far as can be seen from outside.
const SEARCHED: f32 = 0.15;
/// So near the own samurai somebody is looked at closely.
const CLOSE: f32 = 1.5;

/// Seconds after a blow in which it is the host that decides.
fn reeling() -> f64 {
    STUMBLE_TIME as f64 + 0.5
}

// -------------------------------------------------------------------------------------------------------------------------------- the player

#[derive(Clone, Copy, PartialEq, Debug)]
enum Does {
    Run,
    Roll,
    Past,
    Stand,
    Play,
}

/// Runs and rolls into zombies on purpose, whatever they are about to do, and plays like the usual one between whiles.
pub struct Rusher {
    me: usize,
    bot: Bot,
    dice: Dice,
    does: Does,
    until: u32,
    rolls_at: u32,
    side: f32,
}

impl Rusher {
    pub fn new(me: usize, seed: u64) -> Rusher {
        Rusher {
            me,
            bot: Bot::new(me, seed, 8),
            dice: Dice(seed ^ 0xb0d1e5),
            does: Does::Play,
            until: 0,
            rolls_at: 0,
            side: 1.0,
        }
    }

    pub fn input(&mut self, world: &World) -> (Vec2, Option<Action>) {
        let usual = self.bot.input(world);
        let me = &world.players[self.me];
        if world.tick >= self.until || self.until > world.tick + 600 {
            self.does = [
                Does::Run,
                Does::Run,
                Does::Run,
                Does::Roll,
                Does::Roll,
                Does::Roll,
                Does::Past,
                Does::Stand,
                Does::Play,
                Does::Play,
            ][self.dice.below(10)];
            self.until = world.tick + 40 + self.dice.below(110) as u32;
            self.side = [-1.0, 1.0][self.dice.below(2)];
        }
        let far = |p: &&Piece| p.pos.distance(me.pos);
        let whole = world.pieces.iter().filter(|p| p.shape == Shape::Whole);
        let near = whole.min_by(|a, b| far(a).total_cmp(&far(b)));
        let near = near.map(|p| p.pos - me.pos).filter(|d| d.length() < 10.0);
        let Some(to) = near.filter(|_| self.does != Does::Play) else {
            return (usual.mv, usual.action);
        };
        let way = to.normalize_or_zero();
        match self.does {
            Does::Stand => (Vec2::ZERO, None),
            Does::Past => (
                (to + way.perp() * self.side * 0.6).normalize_or_zero(),
                None,
            ),
            Does::Roll => {
                let rolls = to.length() < 2.0
                    && world.tick >= self.rolls_at
                    && matches!(me.stance, Stance::Free);
                if rolls {
                    self.rolls_at = world.tick + 50;
                }
                (way, rolls.then_some(Action::Roll))
            }
            _ => (way, None),
        }
    }
}

// ----------------------------------------------------------------------------------------------------------------------------- the host's ticks

/// What became of each samurai in the ticks since somebody last looked.
#[derive(Default)]
struct Ticks {
    before: Vec<Samurai>,
    touches: [bool; 4],
    hit: [bool; 4],
    searched: [f32; 4],
    /// Where whoever winds up began to, and in which tick there was last word of it.
    winds: BTreeMap<PieceId, (Vec2, u32)>,
    /// Who struck, where they stood as they did, and how far that is from where they began to wind up.
    strikes: Vec<(PieceId, Vec2, f32)>,
    /// Who hurt whom.
    hurts: Vec<(PieceId, u8, Option<AttackKind>)>,
}

thread_local! {
    static TICKS: RefCell<Ticks> = RefCell::default();
}

/// Whoever can hold a samurai up, and how deep the two are in each other.
fn deep(p: &Piece, at: Vec2) -> Option<f32> {
    let is_one = matches!(p.shape, Shape::Whole | Shape::Upper | Shape::Legs);
    let there = is_one && !matches!(p.mind, Mind::Held { .. });
    there.then(|| radius_of(p.shape) + SAMURAI_RADIUS - p.pos.distance(at))
}

fn touches(world: &World, at: Vec2) -> bool {
    let deepest = world.pieces.iter().filter_map(|p| deep(p, at));
    deepest.fold(f32::MIN, f32::max) > -NEARLY
}

fn each_tick(world: &World, events: &[Event]) {
    TICKS.with_borrow_mut(|t| {
        for (k, s) in world.players.iter().enumerate() {
            t.touches[k] |= touches(world, s.pos);
            if let Some(was) = t.before.get(k) {
                let own = was.vel.length().max(s.vel.length()) * DT;
                t.searched[k] = t.searched[k].max(s.pos.distance(was.pos) - own);
            }
        }
        for p in world.pieces.iter().filter(|p| deep(p, p.pos).is_some()) {
            if matches!(p.mind, Mind::WindUp { .. }) {
                let there = t.winds.entry(p.id).or_insert((p.pos, world.tick));
                let is_new = there.1 + 1 < world.tick;
                *there = (if is_new { p.pos } else { there.0 }, world.tick);
            }
        }
        for e in events {
            if let Event::Strike { piece, .. } = *e {
                let there = world.pieces.iter().find(|p| p.id == piece);
                let began = t.winds.get(&piece).filter(|w| w.1 + 1 == world.tick);
                if let (Some(p), Some(began)) = (there, began) {
                    t.strikes.push((piece, p.pos, p.pos.distance(began.0)));
                }
            }
            if let Event::Hurt { player, piece, .. } = *e {
                let who = world.pieces.iter().find(|p| p.id == piece);
                let with = who.and_then(|p| match p.mind {
                    Mind::Strike { attack, .. } => Some(attack),
                    _ => None,
                });
                t.hurts.push((piece, player, with));
            }
            if let Event::Hurt { player, .. }
            | Event::Tripped { player, .. }
            | Event::Shoved { player, .. } = *e
            {
                t.hit[player as usize] = true;
            }
        }
        t.before.clone_from(&world.players);
    });
}

// --------------------------------------------------------------------------------------------------------------------------- what is written down

/// How deep somebody is drawn in the own samurai.
#[derive(Clone, Copy, Default)]
struct Screen {
    frames: usize,
    over: [usize; 3],
    deepest: f32,
}

impl Screen {
    fn look(&mut self, world: &World, me: usize) {
        let at = world.players[me].pos;
        let big = world.pieces.iter().filter(|p| p.shape != Shape::Legs);
        let deepest = big.filter_map(|p| deep(p, at)).fold(0.0, f32::max);
        if deepest > 0.0 {
            self.frames += 1;
            for (n, most) in [0.05, 0.1, 0.2].into_iter().enumerate() {
                self.over[n] += (deepest > most) as usize;
            }
            self.deepest = self.deepest.max(deepest);
        }
    }
    fn say(&self) -> String {
        let of = |n: usize| 100.0 * self.over[n] as f64 / self.frames.max(1) as f64;
        format!(
            "{:.1} / {:.1} / {:.1} of 100 over 0.05 / 0.10 / 0.20 m, deepest {:.2} m, {} frames",
            of(0),
            of(1),
            of(2),
            self.deepest,
            self.frames
        )
    }
}

#[derive(Clone, Debug)]
struct Bump {
    begun: f64,
    last: f64,
    most: f32,
    sum: f32,
    checks: Vec<f32>,
    hit: bool,
    searched: bool,
    rolled: bool,
    /// Where to look for the worst of it.
    place: String,
}

/// One phone's side of a game.
#[derive(Default)]
struct Seen {
    frames: usize,
    screen: Screen,
    bump: Option<Bump>,
    bumps: Vec<Bump>,
    /// Corrections with nobody near and no blow.
    odd: Vec<(f32, String)>,
    hit_at: f64,
    searched_at: f64,
    drift: f32,
    /// Everybody close by, where they were drawn, and by how much they moved then.
    drawn: BTreeMap<PieceId, (Vec2, Option<Vec2>)>,
    /// How far they moved in a frame: on their feet, and as they strike or tumble.
    steps: [Vec<f32>; 2],
    /// By how much that changed from one frame to the next.
    shakes: Vec<f32>,
    worst_step: (f32, String),
    /// Blows as this phone drew them.
    blows: Vec<Blow>,
    /// Blows as the host struck them, for those near this samurai: when, who, from where, and how far from where they began to wind up.
    struck: Vec<(f64, PieceId, Vec2, f32)>,
    hurts: Vec<(f64, PieceId, Option<AttackKind>)>,
    /// So many of the host's blows and hurts have been looked at.
    read: (usize, usize),
}

/// A blow on the screen of who joined.
struct Blow {
    piece: PieceId,
    attack: AttackKind,
    began: f64,
    last: f64,
    from: Vec2,
    /// How near it came to the own samurai: nought is touching.
    nearest: f32,
}

impl Seen {
    /// Which of the blows drawn is this one of the host's, if any.
    fn drawn_as(&self, at: f64, piece: PieceId) -> Option<&Blow> {
        let those = self.blows.iter().filter(|b| b.piece == piece);
        let near = those.min_by(|a, b| (a.began - at).abs().total_cmp(&(b.began - at).abs()));
        near.filter(|b| (b.began - at).abs() < 0.6)
    }

    /// Which of the blows drawn is the one that the host has them hurt by at this moment: the same attack of the same one, that is on its way then, or was or
    /// will be within 0.6 s. A run lasts longer than that by itself, and hurts at its end as well.
    fn hurt_by(&self, at: f64, piece: PieceId, attack: Option<AttackKind>) -> Option<&Blow> {
        let off = |b: &Blow| (b.began - at).max(at - b.last).max(0.0);
        let those = self.blows.iter();
        let those = those.filter(|b| b.piece == piece && Some(b.attack) == attack && off(b) < 0.6);
        those.min_by(|a, b| off(a).total_cmp(&off(b)))
    }

    fn look_at_blows(&mut self, now: f64, me: usize, phone: &Phone) {
        let world = phone.world();
        let at = world.players[me].pos;
        TICKS.with_borrow(|t| {
            let near = |s: &&(PieceId, Vec2, f32)| s.1.distance(at) < 4.0;
            let those = t.strikes[self.read.0..].iter().filter(near);
            self.struck.extend(those.map(|s| (now, s.0, s.1, s.2)));
            let mine = t.hurts[self.read.1..].iter().filter(|h| h.1 as usize == me);
            self.hurts.extend(mine.map(|h| (now, h.0, h.2)));
            self.read = (t.strikes.len(), t.hurts.len());
        });
        for p in &world.pieces {
            let Mind::Strike { attack, t, .. } = p.mind else {
                continue;
            };
            let mut same = self.blows.iter_mut().rev().take(64);
            let same = same.find(|b| b.piece == p.id && b.attack == attack && now - b.last < 0.1);
            if let Some(blow) = same {
                (blow.nearest, blow.last) = (blow.nearest.min(drawn_gap(p, at)), now);
            } else {
                let from = p.pos - p.vel * t;
                self.blows.push(Blow {
                    piece: p.id,
                    attack,
                    began: now,
                    last: now,
                    from,
                    nearest: drawn_gap(p, at),
                });
            }
        }
    }

    fn look(&mut self, now: f64, seed: u64, me: usize, phone: &Phone) {
        self.frames += 1;
        self.look_at_blows(now, me, phone);
        let world = phone.world();
        let samurai = &world.players[me];
        let at = samurai.pos;
        self.screen.look(world, me);
        let (touched, hit, searched) = TICKS.with_borrow_mut(|t| {
            (
                std::mem::take(&mut t.touches[me]),
                std::mem::take(&mut t.hit[me]),
                std::mem::take(&mut t.searched[me]),
            )
        });
        if hit {
            self.hit_at = now;
        }
        if searched > SEARCHED {
            self.searched_at = now;
        }
        let touched = touched || touches(world, at);
        if self.bump.as_ref().is_some_and(|b| now - b.last > OVER) {
            self.bumps.extend(self.bump.take());
        }
        if touched {
            let bump = self.bump.get_or_insert(Bump {
                begun: now,
                last: now,
                most: 0.0,
                sum: 0.0,
                checks: Vec::new(),
                hit: false,
                searched: false,
                rolled: false,
                place: String::new(),
            });
            bump.last = now;
        }
        let drift = phone.session.drift().unwrap();
        let metres = drift.sum - std::mem::replace(&mut self.drift, drift.sum);
        let checked = drift.checks > 0 && metres > 0.0;
        let hit = now - self.hit_at < reeling();
        let place = || format!("game {seed}, seat {me}, tick {}", world.tick);
        if let Some(bump) = &mut self.bump {
            bump.hit |= hit;
            bump.searched |= now - self.searched_at < OVER;
            bump.rolled |= matches!(samurai.stance, Stance::Roll { .. });
            bump.sum += metres;
            bump.checks.push(metres);
            if metres > bump.most {
                (bump.most, bump.place) = (metres, place());
            }
        } else if checked && metres > 0.001 && !hit {
            self.odd.push((metres, place()));
        }
        let mut drawn = BTreeMap::new();
        for p in &world.pieces {
            let big = matches!(p.shape, Shape::Whole | Shape::Upper);
            if !big || matches!(p.mind, Mind::Held { .. }) || p.pos.distance(at) > CLOSE {
                continue;
            }
            let was = self.drawn.get(&p.id);
            let step = was.map(|w| p.pos - w.0);
            if let (Some(step), Some(was)) = (step, was) {
                let fast = matches!(p.mind, Mind::Strike { .. } | Mind::Tumble { .. });
                self.steps[fast as usize].push(step.length());
                if !fast {
                    if step.length() > self.worst_step.0 {
                        self.worst_step = (
                            step.length(),
                            format!("{}, piece {} {:?}", place(), p.id, p.mind),
                        );
                    }
                    self.shakes
                        .extend(was.1.map(|before| before.distance(step)));
                }
            }
            drawn.insert(p.id, (p.pos, step));
        }
        self.drawn = drawn;
    }
}

fn sorted(all: impl Iterator<Item = f32>) -> Vec<f32> {
    let mut all: Vec<f32> = all.collect();
    all.sort_by(f32::total_cmp);
    all
}

fn at(all: &[f32], of_1000: usize) -> f32 {
    let last = all.len().saturating_sub(1);
    all.get(last * of_1000 / 1000).copied().unwrap_or(0.0)
}

fn within(all: &[f32], most: f32) -> f64 {
    100.0 * all.iter().filter(|m| **m <= most).count() as f64 / all.len().max(1) as f64
}

// --------------------------------------------------------------------------------------------------------------------------------- the games

/// Two phones over any link, or up to four over Wi-Fi.
enum Room {
    Two(Box<Duo>),
    More(Party),
}

impl Room {
    fn phones(&mut self) -> Vec<&mut Phone> {
        match self {
            Room::Two(duo) => vec![&mut duo.host, &mut duo.guest],
            Room::More(party) => party.phones.iter_mut().collect(),
        }
    }
    fn pass(&mut self, seconds: f64) {
        match self {
            Room::Two(duo) => duo.pass(seconds),
            Room::More(party) => party.pass(seconds),
        }
    }
}

struct Link {
    name: &'static str,
    weather: Weather,
    carrier: Carrier,
    marked: bool,
}

const LINKS: [Link; 3] = [
    Link {
        name: "good Wi-Fi",
        weather: CALM,
        carrier: Carrier::Wifi,
        marked: true,
    },
    Link {
        name: "Bluetooth, 30 ms",
        weather: RADIO,
        carrier: Carrier::Bluetooth,
        marked: true,
    },
    Link {
        name: "bad Wi-Fi",
        weather: ROUGH,
        carrier: Carrier::Wifi,
        marked: false,
    },
];

/// One game: what every phone that joined saw, and how deep the host's own samurai was in somebody on the host's screen.
fn play(link: &Link, phones: usize, seed: u64) -> (Vec<Seen>, Screen) {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            // In every other game nothing hurts, or most bumps would have a blow in them as well.
            shielded: seed % 2 == 1,
            skip_to: 100,
            each_tick: Some(each_tick),
            ..Default::default()
        }
    });
    TICKS.set(Ticks::default());
    let wanted = RunConfig {
        seed,
        place: [Place::Fair, Place::Bath][seed as usize / 2 % 2],
        ..config(Scenario::Run)
    };
    let mut room = if link.carrier == Carrier::Bluetooth {
        let mut duo = Duo::new(seed, link.weather, link.carrier, wanted);
        duo.play();
        Room::Two(Box::new(duo))
    } else {
        let mut party = Party::new(phones, seed, link.weather, wanted);
        party.play();
        Room::More(party)
    };
    let mut players: Vec<Rusher> = (0..phones)
        .map(|k| Rusher::new(k, seed * 16 + k as u64))
        .collect();
    let mut seen: Vec<Seen> = (1..phones).map(|_| Seen::default()).collect();
    seen.iter_mut().for_each(|s| s.hit_at = f64::MIN);
    seen.iter_mut().for_each(|s| s.searched_at = f64::MIN);
    let mut screen = Screen::default();
    room.phones()
        .into_iter()
        .for_each(|p| p.cost = Some(Vec::new()));
    let mut counts = vec![0; phones];
    for ms in 0..(SECONDS * 1000.0) as u64 {
        room.pass(0.001);
        for (k, phone) in room.phones().into_iter().enumerate() {
            let count = phone.cost.as_ref().map_or(0, Vec::len);
            if std::mem::replace(&mut counts[k], count) == count {
                continue;
            }
            let (mv, tap) = players[k].input(phone.world());
            phone.thumb.hold = Some(mv);
            phone.thumb.tap = phone.thumb.tap.or(tap);
            match k {
                0 => screen.look(phone.world(), 0),
                _ => seen[k - 1].look(ms as f64 / 1000.0, seed, k, phone),
            }
        }
    }
    (seen, screen)
}

/// The figures of one link with so many phones. Gives back how many of a hundred bumps are within mark 20.
fn tell(link: &Link, phones: usize) -> f64 {
    let mut all: Vec<Seen> = Vec::new();
    let mut host = Screen::default();
    for seed in seeds(1) {
        let (seen, screen) = play(link, phones, seed);
        all.extend(seen);
        host.frames += screen.frames;
        (0..3).for_each(|n| host.over[n] += screen.over[n]);
        host.deepest = host.deepest.max(screen.deepest);
    }
    println!(
        "\n## {}, {phones} phones, {} games of {SECONDS} s",
        link.name,
        seeds(1).count()
    );
    let bumps: Vec<&Bump> = all.iter().flat_map(|s| &s.bumps).collect();
    type Is = fn(&Bump) -> bool;
    let kinds: [(&str, Is); 5] = [
        ("**bumps**", |b| !b.hit && !b.searched),
        ("- of them with a roll", |b| {
            !b.hit && !b.searched && b.rolled
        }),
        ("- without", |b| !b.hit && !b.searched && !b.rolled),
        ("in which the host's search moved them", |b| {
            !b.hit && b.searched
        }),
        ("with a blow, a trip or something flung", |b| b.hit),
    ];
    let mut share = 0.0;
    for (n, (name, is_one)) in kinds.into_iter().enumerate() {
        let those = || bumps.iter().filter(|b| is_one(b));
        let most = sorted(those().map(|b| b.most));
        let sums = sorted(those().map(|b| b.sum));
        let checks = sorted(those().flat_map(|b| b.checks.iter().copied()));
        let long: f64 = those().map(|b| b.last - b.begun).sum();
        println!(
            "{name}: {}, {:.1} s long; put right at once by at most {PUT_RIGHT} m in {:.1} of 100, middle {:.3}, 95th {:.3}, most {:.2} m; all of it together: middle {:.2}, 95th {:.2}; of all frames in them {:.2} of 100 within",
            most.len(),
            long / most.len().max(1) as f64,
            within(&most, PUT_RIGHT),
            at(&most, 500),
            at(&most, 950),
            at(&most, 1000),
            at(&sums, 500),
            at(&sums, 950),
            within(&checks, PUT_RIGHT),
        );
        if n == 0 {
            share = within(&most, PUT_RIGHT);
            let mut worst: Vec<&&Bump> = those().collect();
            worst.sort_by(|a, b| b.most.total_cmp(&a.most));
            for b in worst.iter().take(6) {
                println!("  {:.2} m: {}", b.most, b.place);
            }
        }
    }
    let odd = sorted(all.iter().flat_map(|s| s.odd.iter().map(|o| o.0)));
    println!(
        "with nobody near and no blow: {} of over 1 mm, middle {:.3}, 95th {:.3}, most {:.2} m",
        odd.len(),
        at(&odd, 500),
        at(&odd, 950),
        at(&odd, 1000)
    );
    let mut mine = Screen::default();
    for s in &all {
        mine.frames += s.screen.frames;
        (0..3).for_each(|n| mine.over[n] += s.screen.over[n]);
        mine.deepest = mine.deepest.max(s.screen.deepest);
    }
    println!("in somebody on the screen of who joined: {}", mine.say());
    println!("on the host's own screen: {}", host.say());
    for (n, name) in ["on their feet", "striking or tumbling"].iter().enumerate() {
        let steps = sorted(all.iter().flat_map(|s| s.steps[n].iter().copied()));
        println!(
            "somebody near, {name}: moves in a frame {:.3} m in the middle, 99th {:.3}, 999th {:.3}, most {:.2} m",
            at(&steps, 500),
            at(&steps, 990),
            at(&steps, 999),
            at(&steps, 1000)
        );
    }
    let worst = all
        .iter()
        .max_by(|a, b| a.worst_step.0.total_cmp(&b.worst_step.0));
    println!("  {:?}", worst.map(|s| &s.worst_step));
    let shakes = sorted(all.iter().flat_map(|s| s.shakes.iter().copied()));
    let mean = shakes.iter().sum::<f32>() / shakes.len().max(1) as f32;
    println!(
        "that changes from frame to frame by {:.1} mm on average, 99th {:.1} mm",
        mean * 1000.0,
        at(&shakes, 990) * 1000.0
    );
    let struck = || {
        all.iter()
            .flat_map(|s| s.struck.iter().map(move |b| (s, b)))
    };
    let elsewhere = sorted(struck().map(|(_, b)| b.3));
    let drawn = struck().filter_map(|(s, b)| Some(s.drawn_as(b.0, b.1)?.from.distance(b.2)));
    let drawn = sorted(drawn);
    println!(
        "{} blows near them: struck from where they began to wind up, within 0.05 m, in {:.1} of 100, 95th {:.2}, most {:.2} m off; drawn striking within 0.15 m of where the host has them in {:.1} of 100, 95th {:.2}, most {:.2} m, {} never drawn",
        elsewhere.len(),
        within(&elsewhere, 0.05),
        at(&elsewhere, 950),
        at(&elsewhere, 1000),
        within(&drawn, 0.15),
        at(&drawn, 950),
        at(&drawn, 1000),
        elsewhere.len() - drawn.len()
    );
    let hurts = || all.iter().flat_map(|s| s.hurts.iter().map(move |h| (s, h)));
    let known = hurts().filter_map(|(s, h)| Some(s.hurt_by(h.0, h.1, h.2)?.nearest));
    let known = sorted(known);
    let old = hurts().filter(|(s, h)| s.drawn_as(h.0, h.1).is_none());
    let old = old.count();
    println!(
        "{} hurts: by a blow drawn further off than 0.15 m in {:.1} of 100, 95th {:.2}, most {:.2} m; {} by something else or by no blow drawn, {old} as it was counted until 27 December 2026, by when the blow began",
        hurts().count(),
        100.0 - within(&known, 0.15),
        at(&known, 950),
        at(&known, 1000),
        hurts().count() - known.len()
    );
    share
}

fn mark_20(link: &Link) {
    let most = if link.carrier == Carrier::Bluetooth {
        2
    } else {
        4
    };
    let shares: Vec<f64> = (2..=most).map(|phones| tell(link, phones)).collect();
    let low = shares.iter().any(|s| *s < OF_100);
    assert!(
        !link.marked || !low,
        "{}: {shares:.1?} of 100 bumps put right by at most {PUT_RIGHT} m",
        link.name
    );
}

#[test]
fn a_bump_hardly_puts_anybody_right_over_good_wifi() {
    mark_20(&LINKS[0]);
}

#[test]
fn a_bump_hardly_puts_anybody_right_over_bluetooth() {
    mark_20(&LINKS[1]);
}

/// Told, not held to anything.
#[test]
fn what_a_bump_does_over_bad_wifi() {
    mark_20(&LINKS[2]);
}
