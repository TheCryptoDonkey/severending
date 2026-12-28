//! Fuller places than the rules bring about in a short test: a crowd as it really occurs, written down from three games, and the worst that anybody
//! could make by hand. They are only looked at. Nobody in them hurts anybody.

use super::net::Dice;
use glam::Vec2;
use sev_sim::bot::Bot;
use sev_sim::cut::shape_of;
use sev_sim::geom::{dir, wrap, yaw_of};
use sev_sim::tune::TOKENS_MAX;
use sev_sim::{
    AttackKind, Circle, Event, Mind, Parts, Piece, PieceId, RunConfig, Scenario, Sim, Way, World,
    ZombieKind, DT,
};
use std::collections::BTreeSet;
use std::f32::consts::PI;
use std::sync::OnceLock;

/// As many pieces as there ever are.
pub const FULL: usize = 180;
/// Their numbers begin here, well above those of whoever is really there.
pub const FIRST: PieceId = 10_000;

/// What a tick of it looks like, and what is told of it. The ticks in the last two are those of the film.
pub type Moment = (Vec<Piece>, Vec<Event>, Vec<Way>, Vec<Circle>);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Crowd {
    /// Three games of the new cutting, each played by a samurai who cuts whatever comes, seen at once.
    Real,
    /// Everything runs, turns and tumbles all the time, and every third one attacks or is in the air.
    Worst,
    /// The same, and as many as the rules let attack two samurai at once have announced it: lines with three bends and circles in turn.
    Marked,
}

impl Crowd {
    fn film(self) -> &'static [Moment] {
        static REAL: OnceLock<Vec<Moment>> = OnceLock::new();
        static WORST: OnceLock<Vec<Moment>> = OnceLock::new();
        static MARKED: OnceLock<Vec<Moment>> = OnceLock::new();
        match self {
            Crowd::Real => REAL.get_or_init(played),
            Crowd::Worst => WORST.get_or_init(by_hand),
            Crowd::Marked => MARKED.get_or_init(marked),
        }
    }

    /// The crowd at this tick. The film is long enough for every test, and is played backwards after its end.
    pub fn at(self, tick: u32) -> &'static Moment {
        &self.film()[self.frame(tick)]
    }

    fn frame(self, tick: u32) -> usize {
        let round = 2 * self.film().len() - 2;
        let i = tick as usize % round;
        i.min(round - i)
    }

    /// Put into a world, beside whoever is there.
    pub fn join(self, world: &mut World) {
        let (tick, pieces) = (world.tick, &mut world.pieces);
        let (film, _, ways, circles) = self.at(tick);
        // The one that is really there has a place of its own: or one of the film would be left out for a few ticks at its fullest.
        let room = (FULL + 1).saturating_sub(pieces.len());
        pieces.extend(film.iter().take(room).cloned());
        // Whoever found no room has announced nothing.
        let last = pieces.last().map_or(0, |p| p.id);
        let then = |n: u32| (tick + n).saturating_sub(self.frame(tick) as u32);
        let ways = ways.iter().filter(|w| w.piece <= last);
        world.ways.extend(ways.map(|w| Way {
            from: then(w.from),
            ..*w
        }));
        let circles = circles.iter().filter(|c| c.piece <= last);
        world.circles.extend(circles.map(|c| Circle {
            lands: then(c.lands),
            ..*c
        }));
    }
}

pub const TICKS: usize = 1500;

/// Three games, from the moment on when each of them is at its fullest.
fn played() -> Vec<Moment> {
    let game = |seed: u64| {
        let mut sim = Sim::new(RunConfig {
            seed,
            players: 1,
            scenario: Scenario::Tryout,
            ..Default::default()
        });
        let mut bot = Bot::new(0, seed, 20);
        let mut film: Vec<(u32, Moment)> = Vec::new();
        for _ in 0..60 * 60 * 5 {
            let input = bot.input(sim.world());
            let s = &mut sim.world_mut().players[0];
            s.balance = s.balance.max(2);
            sim.step(&[input]);
            let (world, events) = (sim.world().clone(), sim.events().to_vec());
            film.push((
                world.tick,
                (world.pieces, events, world.ways, world.circles),
            ));
        }
        let count = |from: usize| -> usize {
            let ticks = film[from..from + TICKS].iter();
            ticks.map(|m| m.1 .0.len()).sum()
        };
        let from = (0..film.len() - TICKS)
            .step_by(30)
            .max_by_key(|n| count(*n));
        let from = from.expect("it is long enough");
        let film = film[from..from + TICKS].iter().enumerate();
        // By the ticks of the film, and not by those of the game.
        let then = |n: usize, tick: u32, at: u32| (at + n as u32).saturating_sub(tick);
        film.map(|(n, (tick, m))| {
            let mut m = m.clone();
            m.2.iter_mut().for_each(|w| w.from = then(n, *tick, w.from));
            m.3.iter_mut()
                .for_each(|c| c.lands = then(n, *tick, c.lands));
            m
        })
        .collect::<Vec<Moment>>()
    };
    let games = [game(3), game(4), game(5)];
    // All of the first, and so many zombies of the others that there are never more than fit.
    let mut counts: Vec<usize> = games[0].iter().map(|m| m.0.len()).collect();
    let mut kept: BTreeSet<(usize, PieceId)> = BTreeSet::new();
    for (g, game) in games.iter().enumerate() {
        let zombies: BTreeSet<PieceId> = game
            .iter()
            .flat_map(|m| m.0.iter().map(|p| p.origin))
            .collect();
        for z in zombies {
            let more = |m: &Moment| m.0.iter().filter(|p| p.origin == z).count();
            let with = game.iter().zip(&counts).map(|(m, n)| n + more(m));
            let with: Vec<usize> = with.collect();
            if g == 0 {
                kept.insert((g, z));
            } else if with.iter().all(|n| *n <= FULL) {
                kept.insert((g, z));
                counts = with;
            }
        }
    }
    let number = |game: usize, id: PieceId| FIRST + id * 3 + game as u32;
    let seen = |game: usize, p: &Piece| {
        let mut p = p.clone();
        p.id = number(game, p.id);
        p.origin = number(game, p.origin);
        // The second is seen from the other side, so that nobody stands in anybody.
        if game == 1 {
            (p.pos, p.vel) = (-p.pos, -p.vel);
            p.yaw = wrap(p.yaw + PI);
            p.aim = wrap(p.aim + PI);
        }
        p
    };
    let mut film = Vec::new();
    for n in 0..TICKS {
        let mut all: Vec<Piece> = Vec::new();
        for (g, game) in games.iter().enumerate() {
            let here = game[n].0.iter();
            let here = here.filter(|p| kept.contains(&(g, p.origin)));
            all.extend(here.map(|p| seen(g, p)));
        }
        all.sort_by_key(|p| p.id);
        let is_there = |id: &PieceId| all.binary_search_by_key(id, |p| p.id).is_ok();
        let (mut ways, mut circles) = (Vec::new(), Vec::new());
        for (g, game) in games.iter().enumerate() {
            let side = if g == 1 { -1.0 } else { 1.0 };
            ways.extend(game[n].2.iter().map(|w| Way {
                piece: number(g, w.piece),
                points: w.points.map(|p| p * side),
                ..*w
            }));
            circles.extend(game[n].3.iter().map(|c| Circle {
                piece: number(g, c.piece),
                at: c.at * side,
                ..*c
            }));
        }
        ways.retain(|w| is_there(&w.piece));
        circles.retain(|c| is_there(&c.piece));
        ways.sort_by_key(|w| w.piece);
        circles.sort_by_key(|c| c.piece);
        // Enough to carry their weight: who they name is not looked up.
        let told = games.iter().flat_map(|g| g[n].1.iter());
        let told = told.filter(|e| !matches!(e, Event::Hurt { .. } | Event::Down { .. }));
        film.push((all, told.copied().collect(), ways, circles));
    }
    film
}

fn by_hand() -> Vec<Moment> {
    let mut dice = Dice(41);
    let mut roll = move |a: f32, b: f32| a + (b - a) * dice.unit() as f32;
    let hand = |palm: Parts, fingers: Parts| palm.with(fingers);
    let six = [
        Parts::HEAD_TORSO,
        Parts::LEGS,
        Parts::ARM_L,
        Parts::ARM_R,
        hand(Parts::PALM_L, Parts::FINGERS_L),
        hand(Parts::PALM_R, Parts::FINGERS_R),
    ];
    let template = Sim::new(RunConfig {
        scenario: Scenario::Quiet,
        ..Default::default()
    })
    .world()
    .pieces[0]
        .clone();
    let mut pieces: Vec<Piece> = (0..FULL)
        .map(|n| {
            let parts = six[n % 6];
            Piece {
                id: FIRST + n as u32 * 7,
                origin: FIRST + (n / 6 * 6) as u32 * 7,
                kind: [ZombieKind::Shuffler, ZombieKind::Sprinter][n / 6 % 2],
                legs: [ZombieKind::Shuffler, ZombieKind::Sprinter][n / 6 % 2],
                parts,
                shape: shape_of(parts),
                pos: Vec2::new(roll(-22.0, 22.0), roll(-15.0, 15.0)),
                phase: roll(0.0, 1.0),
                ..template.clone()
            }
        })
        .collect();
    let mut film = Vec::new();
    for tick in 0..TICKS {
        for (n, p) in pieces.iter_mut().enumerate() {
            let age = (tick + n * 13) % 60;
            let t = age as f32 * DT;
            if age == 0 {
                p.vel = dir(roll(-3.1, 3.1)) * roll(2.0, 10.0);
                p.mind = match n % 6 {
                    0 => Mind::WindUp {
                        attack: AttackKind::Dash,
                        t: 0.0,
                        total: 0.9,
                    },
                    1 => Mind::Tumble { t, total: 0.75 },
                    _ => Mind::Roam,
                };
                (p.y, p.vy) = if n % 3 == 1 { (0.0, 6.0) } else { (0.0, 0.0) };
                p.aim = yaw_of(p.vel);
            }
            p.vel += Vec2::new(roll(-0.6, 0.6), roll(-0.6, 0.6));
            p.vel = p.vel.clamp_length_max(11.0);
            if p.pos.x.abs() > 22.0 {
                p.vel.x = -p.vel.x.abs() * p.pos.x.signum();
            }
            if p.pos.y.abs() > 15.0 {
                p.vel.y = -p.vel.y.abs() * p.pos.y.signum();
            }
            p.pos += p.vel * DT;
            p.yaw = yaw_of(p.vel);
            if p.y > 0.0 || p.vy > 0.0 {
                p.vy -= 16.0 * DT;
                p.y = (p.y + p.vy * DT).max(0.0);
            }
            match &mut p.mind {
                Mind::WindUp { t, .. } | Mind::Tumble { t, .. } => *t += DT,
                _ => {}
            }
        }
        film.push((pieces.clone(), Vec::new(), Vec::new(), Vec::new()));
    }
    film
}

fn marked() -> Vec<Moment> {
    let mut film = by_hand();
    let mut dice = Dice(43);
    let mut place = || {
        Vec2::new(
            dice.unit() as f32 * 44.0 - 22.0,
            dice.unit() as f32 * 30.0 - 15.0,
        )
    };
    // By who announced it: what it was, until it is over.
    let mut lines: Vec<Option<Way>> = vec![None; 2 * TOKENS_MAX as usize];
    for (n, m) in film.iter_mut().enumerate() {
        let attackers = m.0.iter().step_by(6).take(lines.len());
        for (k, (p, line)) in attackers.zip(&mut lines).enumerate() {
            let Mind::WindUp { t, total, .. } = p.mind else {
                continue;
            };
            let from = n as u32 + ((total - t) / DT).round() as u32;
            // Everybody's own first tick is one in already.
            if line.is_none() || t < DT * 1.5 {
                *line = Some(Way {
                    piece: p.id,
                    points: [p.pos, place(), place(), place(), place()],
                    count: 5,
                    half: 0.6,
                    from,
                    ticks: 72,
                });
            }
            let way = line.expect("it has just been drawn");
            if k % 2 == 0 {
                m.2.push(way);
            } else {
                m.3.push(Circle {
                    piece: p.id,
                    at: way.points[0],
                    radius: 2.5,
                    lands: way.from,
                });
            }
        }
    }
    film
}

/// How a crowd's pieces are made up, and how many of them move: what the figures of the traffic stand for.
#[test]
fn the_crowds_are_what_they_are_said_to_be() {
    for crowd in [Crowd::Real, Crowd::Worst, Crowd::Marked] {
        let (mut all, mut still, mut attack, mut air) = (0, 0, 0, 0);
        let (mut least, mut most) = (usize::MAX, 0);
        let (mut lines, mut busiest, mut new) = (0, 0, 0);
        for tick in 3..TICKS as u32 {
            let (now, before) = (&crowd.at(tick).0, &crowd.at(tick - 3).0);
            (least, most) = (least.min(now.len()), most.max(now.len()));
            let announced = crowd.at(tick).2.len() + crowd.at(tick).3.len();
            let had = &crowd.at(tick - 1).2;
            new += crowd.at(tick).2.iter().filter(|w| !had.contains(w)).count();
            (lines, busiest) = (lines + announced, busiest.max(announced));
            for p in now {
                let was = before.iter().find(|q| q.id == p.id);
                all += 1;
                still += was.is_some_and(|q| q.pos.distance(p.pos) < 0.004 && q.y == p.y) as usize;
                attack += matches!(p.mind, Mind::WindUp { .. } | Mind::Strike { .. }) as usize;
                air += (p.y > 0.01) as usize;
            }
        }
        let share = |n: usize| 100.0 * n as f64 / all as f64;
        println!(
            "{crowd:?}: {least} to {most} pieces, {:.1} lines and circles, {busiest} at most, {new} new lines in all; of 100 {:.0} are where they were three ticks before, {:.1} attack, {:.1} are in the air",
            lines as f64 / (TICKS - 3) as f64,
            share(still),
            share(attack),
            share(air)
        );
        assert!(
            (FULL - 5..=FULL).contains(&most) && least >= FULL - 60,
            "{least} to {most}"
        );
        // Lines that only lie there would cost nothing.
        assert!(
            matches!(crowd, Crowd::Worst) || new > 20,
            "{crowd:?}: {new}"
        );
    }
}
