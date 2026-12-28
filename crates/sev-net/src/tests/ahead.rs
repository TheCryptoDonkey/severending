//! Announced attacks as they are seen on the phone that joined: at once, by its own clock, without a jump, and gone as soon as the host says so.

use super::hostile::{circle_is_sane, way_is_sane};
use super::late::LINKS;
use super::made::Crowd;
use super::net::*;
use crate::rules::{Rules, Run, REAL};
use crate::session::Session;
use crate::Carrier;
use glam::Vec2;
use sev_sim::geom::yaw_of;
use sev_sim::{
    AttackKind, Circle, Event, Mind, Piece, PieceId, PlayerInput, RunConfig, Scenario, Sim, Way,
    World, DT,
};
use std::cell::Cell;

/// Ticks from one attack to the next, of the wind-up, and of what it takes to get over it.
const ROUND: u32 = 300;
const WIND: u32 = 54;
const OVER: u32 = 54;

/// What is played over and over: one after the other, all by hand, so that it is known to the tick what has to be seen.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    /// Five points and three bounces, twelve metres in 72 ticks.
    Crooked,
    /// Fists that come down in a circle.
    Slam,
    /// Charges off, and is stopped on the way.
    Stopped,
    /// Winds up, and is cut before it strikes.
    Cut,
}

thread_local! {
    static ACT: Cell<Act> = const { Cell::new(Act::Crooked) };
    static LATE: Cell<u8> = const { Cell::new(0) };
}

fn way(piece: PieceId, from: u32) -> Way {
    let points = [
        (-6.0, 0.0),
        (-2.0, 3.0),
        (1.0, 0.0),
        (3.0, 1.5),
        (4.0, -1.0),
    ];
    Way {
        piece,
        points: points.map(Vec2::from),
        count: 5,
        half: 0.6,
        from,
        ticks: 72,
    }
}

/// Where it is on this way after so many ticks of it, walked in steps of a millimetre: worked out here once more, to have something to compare with.
fn walked(way: &Way, ticks: f64) -> Vec2 {
    let points = &way.points[..way.count as usize];
    let length: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = (length as f64 * (ticks / way.ticks as f64).clamp(0.0, 1.0) * 1000.0) as u32;
    let (mut at, mut to) = (points[0], 1);
    while left > 0 && to < points.len() {
        let step = (points[to] - at).clamp_length_max(0.001);
        at += step;
        left -= 1;
        to += (at.distance(points[to]) < 0.0005) as usize;
    }
    at
}

struct Staged {
    sim: Sim,
    world: World,
    events: Vec<Event>,
    late: u32,
}

/// The attacker in this tick, with what it has announced.
fn staged(
    act: Act,
    tick: u32,
    late: u32,
    p: &mut Piece,
    world: (&mut Vec<Way>, &mut Vec<Circle>),
) -> Vec<Event> {
    let (n, begins) = (tick % ROUND, tick - tick % ROUND);
    let (strikes, wind) = (begins + WIND + late, WIND + late);
    let line = way(p.id, strikes);
    let attack = if act == Act::Slam {
        AttackKind::Slam
    } else {
        AttackKind::LegCharge
    };
    let active = if act == Act::Slam { 12 } else { 72 };
    let secs = |ticks: u32| ticks as f32 * DT;
    let start = line.points[0];
    let aim = yaw_of(line.points[1] - start);
    (p.pos, p.vel, p.aim) = (start, Vec2::ZERO, aim);
    let stops = match act {
        Act::Stopped => wind + 20,
        Act::Cut => 30,
        _ => u32::MAX,
    };
    if n >= stops {
        // Where it was stopped, on its back.
        p.pos = walked(&line, stops.saturating_sub(wind) as f64);
        let t = secs(n - stops);
        p.mind = if t < 1.0 {
            Mind::Tumble { t, total: 1.0 }
        } else {
            Mind::Roam
        };
        return Vec::new();
    }
    if n < wind + active && act != Act::Slam {
        world.0.push(line);
    }
    if n <= wind && act == Act::Slam {
        world.1.push(Circle {
            piece: p.id,
            at: start,
            radius: 2.5,
            lands: strikes,
        });
    }
    if n < wind {
        p.yaw = aim + 0.4 * (1.0 - n as f32 / 10.0).max(0.0);
        p.mind = Mind::WindUp {
            attack,
            t: secs(n),
            total: secs(wind) - 1e-3,
        };
    } else if n < wind + active {
        let ran = (n - wind) as f64;
        if act != Act::Slam {
            p.pos = walked(&line, ran);
            p.vel = (walked(&line, ran + 1.0) - p.pos) / DT;
            p.yaw = yaw_of(p.vel);
        }
        p.mind = Mind::Strike {
            attack,
            t: secs(n - wind),
            total: secs(active) - 1e-3,
        };
    } else {
        if act != Act::Slam {
            p.pos = walked(&line, active as f64);
        }
        let t = n - wind - active;
        p.mind = if t < OVER {
            Mind::Recover {
                t: secs(t),
                total: secs(OVER),
            }
        } else {
            // It walks back to where it began.
            let back = (t - OVER) as f32 / (ROUND - wind - active - OVER) as f32;
            p.vel = (start - p.pos) / secs(ROUND - wind - active - OVER);
            p.pos = p.pos.lerp(start, back);
            Mind::Roam
        };
    }
    match n {
        0 => vec![Event::WindUp {
            piece: p.id,
            attack,
        }],
        _ if n == wind => {
            let mut told = vec![Event::Strike {
                piece: p.id,
                attack,
            }];
            if act == Act::Slam {
                told.push(Event::Slammed {
                    piece: p.id,
                    pos: start,
                });
            }
            told
        }
        _ => Vec::new(),
    }
}

impl Run for Staged {
    fn step(&mut self, inputs: &[PlayerInput]) {
        // Whoever is in there really does nothing.
        let real = &mut self.sim.world_mut().pieces;
        real.iter_mut()
            .for_each(|p| p.mind = Mind::Arrive { t: 0.0 });
        self.sim.step(inputs);
        self.world.clone_from(self.sim.world());
        let World {
            tick,
            pieces,
            ways,
            circles,
            ..
        } = &mut self.world;
        // The number that it was told as the wind-up began.
        if *tick % ROUND == 0 {
            LATE.set(self.late as u8);
        }
        let late = LATE.get() as u32;
        self.events = staged(ACT.get(), *tick, late, &mut pieces[0], (ways, circles));
    }
    fn world(&self) -> &World {
        &self.world
    }
    fn events(&self) -> &[Event] {
        &self.events
    }
    fn set_here(&mut self, player: u8, here: bool) {
        self.sim.set_here(player, here);
    }
    fn set_late(&mut self, _: u8, ticks: u8) {
        self.late = ticks as u32;
    }
}

const BY_HAND: Rules = Rules {
    new_run: |config: RunConfig| {
        let sim = Sim::new(config);
        Box::new(Staged {
            world: sim.world().clone(),
            sim,
            events: Vec::new(),
            late: 0,
        })
    },
    ..REAL
};

/// One frame of the joined phone.
struct Frame {
    now: f64,
    /// The host's tick in this moment, this phone's own clock, and that of the picture of the others.
    host: u32,
    own: f64,
    picture: f64,
    newest: u32,
    /// Ticks that this wind-up takes longer.
    late: u32,
    piece: Piece,
    ways: Vec<Way>,
    circles: Vec<Circle>,
    tick: u32,
    events: Vec<Event>,
}

/// Plays one act for a while, and films what the joined phone shows of it.
fn film(act: Act, carrier: Carrier, weather: Weather, seconds: f64) -> Vec<Frame> {
    ACT.set(act);
    let wire = Wire::new(7, weather);
    let run = config(Scenario::Quiet);
    let host = Session::host_with(
        guest("Heron", 3),
        run,
        Some(wire.listener()),
        carrier,
        BY_HAND,
    );
    let join = Session::join_with(
        guest("Otter", 5),
        guest("Heron", 3),
        wire.dialler(),
        carrier,
        BY_HAND,
    );
    let mut duo = Duo {
        wire,
        host: Phone::new(host, 1, 1.0 / 60.0),
        guest: Phone::new(join, 2, 1.0 / 61.7),
        check: |_| {},
    };
    (duo.host.thumb.idle, duo.guest.thumb.idle) = (true, true);
    duo.guest.cost = Some(Vec::new());
    duo.play();
    duo.pass(3.0);
    let mut frames = Vec::new();
    let (mut seen, mut heard) = (
        duo.guest.cost.as_ref().unwrap().len(),
        duo.guest.events.len(),
    );
    let until = duo.wire.net().now + seconds;
    while duo.wire.net().now < until {
        duo.pass(0.001);
        let count = duo.guest.cost.as_ref().unwrap().len();
        if count == seen {
            continue;
        }
        seen = count;
        let events = duo.guest.events[heard..].to_vec();
        heard = duo.guest.events.len();
        let (host, now) = (duo.host.world().tick, duo.wire.net().now);
        let joined = duo.guest.session.guest_for_tests();
        let world = duo.guest.world();
        assert!(world.ways.iter().all(way_is_sane) && world.circles.iter().all(circle_is_sane));
        frames.push(Frame {
            now,
            host,
            own: joined.predictor.clock().expect("it is running"),
            picture: joined.replica.at(),
            newest: joined.replica.newest,
            late: LATE.get() as u32,
            piece: world.pieces[0].clone(),
            ways: world.ways.clone(),
            circles: world.circles.clone(),
            tick: world.tick,
            events,
        });
    }
    frames
}

fn winds(p: &Piece) -> bool {
    matches!(p.mind, Mind::WindUp { .. })
}

fn strikes(p: &Piece) -> bool {
    matches!(p.mind, Mind::Strike { .. })
}

/// The line is there with the first word of it, true to 5 cm in every bend, runs out with the run, and what is left of it is right by the own clock. The
/// body runs down it by that clock: in 95 of 100 frames within 0.15 m of where the host will have it.
#[test]
fn a_crooked_charge_runs_down_its_line_on_the_own_clock() {
    for (carrier, weather, name) in LINKS {
        let frames = film(Act::Crooked, carrier, weather, 42.0);
        let (mut off, mut lines, mut first) = (Vec::new(), 0, Vec::new());
        for pair in frames.windows(2) {
            let (before, f) = (&pair[0], &pair[1]);
            let (begins, late) = (f.newest - f.newest % ROUND, f.late);
            // As soon as there is word of it.
            if f.newest % ROUND < 40 && before.newest < begins && f.newest >= begins {
                assert!(winds(&f.piece) && f.ways.len() == 1, "{name}: {}", f.newest);
                first.push(f.host - begins);
            }
            for w in &f.ways {
                let strikes = begins + WIND + late;
                let true_one = way(w.piece, strikes);
                assert_eq!((w.count, w.ticks), (true_one.count, true_one.ticks));
                let far = |(a, b): (&Vec2, &Vec2)| a.distance(*b);
                let worst = w.points.iter().zip(&true_one.points).map(far);
                assert!(worst.fold(0.0, f32::max) < 0.05);
                let left = w.from as f64 - f.tick as f64;
                assert!(
                    (left - (strikes as f64 - f.own)).abs() <= 1.0,
                    "{name}: {left}"
                );
                lines += 1;
            }
            let round = (f.own - (WIND + late) as f64).rem_euclid(ROUND as f64);
            if round < 72.0 {
                let begun = f.own - round;
                let place = walked(&way(1, 0), round);
                assert!(
                    round < 2.0 || strikes(&f.piece),
                    "{name}: {round} {:?}",
                    f.piece.mind
                );
                off.push(f.piece.pos.distance(place));
                assert!(begun > 0.0);
            } else if (80.0..140.0).contains(&round) {
                assert!(
                    f.ways.is_empty(),
                    "{name}: the line is still there at {round}"
                );
            }
        }
        off.sort_by(f32::total_cmp);
        let near = off.iter().filter(|d| **d <= 0.15).count() * 100 / off.len();
        println!("{name}: {} ticks longer; the body within {:.2} m, nine in ten {:.2}, worst {:.2}, {near} of 100 within 0.15; word after {first:?} ticks", LATE.get(), off[off.len() / 2], off[off.len() * 9 / 10], off[off.len() - 1]);
        assert!(
            lines > 300 && off.len() > 400 && near >= 95,
            "{name}: {near} of 100"
        );
    }
}

/// Nothing ever jumps: in one frame it moves no further than it runs in that time and what is hidden over a tenth of a second.
#[test]
fn it_goes_ahead_and_comes_back_without_a_jump() {
    for act in [Act::Crooked, Act::Slam] {
        for (carrier, weather, name) in LINKS {
            let frames = film(act, carrier, weather, 30.0);
            let (mut most, mut back) = (0.0f32, 0);
            for pair in frames.windows(2) {
                let moved = pair[0].piece.pos.distance(pair[1].piece.pos);
                most = most.max(moved);
                let t = |f: &Frame| match f.piece.mind {
                    Mind::WindUp { t, .. } => Some((0, t)),
                    Mind::Strike { t, .. } => Some((1, t)),
                    Mind::Recover { t, .. } => Some((2, t)),
                    _ => None,
                };
                // Nor does any of it run backwards.
                if let (Some(a), Some(b)) = (t(&pair[0]), t(&pair[1])) {
                    back += (b < a && a.0 != 2) as u32;
                }
            }
            println!("{act:?}, {name}: at most {most:.3} m in a frame, {back} times backwards");
            assert!(most < 0.45, "{act:?}, {name}: {most} m in one frame");
            assert_eq!(back, 0, "{act:?}, {name}");
        }
    }
}

/// The host says that it came to nothing: a tenth of a second later the picture is what the host said, and the line is gone at once.
#[test]
fn the_picture_gives_way_to_the_host() {
    for act in [Act::Stopped, Act::Cut] {
        for (carrier, weather, name) in LINKS {
            let frames = film(act, carrier, weather, 30.0);
            let (mut heard, mut count) = (None, 0);
            for pair in frames.windows(2) {
                let f = &pair[1];
                let late = f.late;
                let stops = if act == Act::Cut {
                    30
                } else {
                    WIND + late + 20
                };
                let is_over = |n: u32| n % ROUND >= stops && n % ROUND < stops + 40;
                if is_over(f.newest) && !is_over(pair[0].newest) {
                    heard = Some(f.now);
                    count += 1;
                }
                let Some(since) = heard.filter(|_| is_over(f.newest)) else {
                    continue;
                };
                assert!(
                    f.ways.is_empty(),
                    "{act:?}, {name}: the line is still there"
                );
                if f.now - since >= 0.1 {
                    let place = walked(&way(1, 0), if act == Act::Cut { 0.0 } else { 20.0 });
                    let off = f.piece.pos.distance(place);
                    assert!(
                        !winds(&f.piece) && !strikes(&f.piece),
                        "{act:?}, {name}: {:?}",
                        f.piece.mind
                    );
                    assert!(
                        off < 0.05,
                        "{act:?}, {name}: {off} m off after {:.3} s",
                        f.now - since
                    );
                }
            }
            assert!(count >= 4, "{act:?}, {name}: {count}");
        }
    }
}

/// Each blow is heard once, in the frame in which the own clock gets to it, and each wind-up once, as soon as there is word of it. The picture of the
/// others is not waited for.
#[test]
fn blows_are_heard_once_and_by_the_own_clock() {
    for (carrier, weather, name) in LINKS {
        let frames = film(Act::Slam, carrier, weather, 42.0);
        let (mut wound, mut struck, mut slammed) = (0u32, 0, 0);
        for f in &frames {
            for e in &f.events {
                match e {
                    Event::WindUp { .. } => {
                        wound += 1;
                        assert!(winds(&f.piece), "{name}: heard and not seen");
                    }
                    Event::Strike { .. } => {
                        struck += 1;
                        let at = (f.own - (WIND + f.late) as f64).rem_euclid(ROUND as f64);
                        assert!(at < 3.0, "{name}: {at} ticks after it");
                        assert!(f.own > f.picture + 3.0);
                    }
                    Event::Slammed { pos, .. } => {
                        slammed += 1;
                        assert!(pos.distance(way(1, 0).points[0]) < 0.05);
                        // The circle lasts to the tick in which it lands.
                        assert!(f.circles.len() <= 1);
                    }
                    _ => {}
                }
            }
        }
        println!("{name}: {wound} wind-ups, {struck} blows, {slammed} slams");
        assert!(wound >= 7 && struck >= 7 && struck == slammed && wound.abs_diff(struck) <= 1);
    }
}

/// Whatever the crowd does, with every attack in it shown ahead: nobody is there twice, nobody is lost, and nothing is out of its range.
#[test]
fn a_whole_crowd_goes_ahead_and_comes_back() {
    script(|s| {
        *s = Script {
            harmless: true,
            crowd: Some(Crowd::Worst),
            ..Default::default()
        }
    });
    let mut duo = Duo::new(3, ROUGH, Carrier::Wifi, config(Scenario::Quiet));
    duo.play();
    for _ in 0..600 {
        duo.pass(1.0 / 60.0);
        let world = duo.guest.world();
        assert!(world.pieces.windows(2).all(|w| w[0].id < w[1].id));
        assert!(world.pieces.iter().all(super::hostile::piece_is_sane));
        assert!(world
            .pieces
            .iter()
            .all(|p| p.pos.abs().max_element() < 40.0));
    }
}
