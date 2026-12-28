//! The front page's cast: a few residents of the fair going about their business, whole and otherwise.

use crate::math::*;
use glam::{vec2, Vec2};
use sev_sim::*;
use std::f32::consts::{PI, TAU};

pub struct Cast {
    pub world: World,
    time: f32,
    rounds: [Round; 7],
}

/// Somebody's round: a loop to walk.
struct Round {
    kind: ZombieKind,
    parts: Parts,
    origin: u32,
    centre: Vec2,
    size: Vec2,
    /// Metres a second, negative for the other way round.
    speed: f32,
    start: f32,
}

const BODY: Parts = Parts(Parts::ALL.0 & !Parts::LEGS.0);

/// The Try-out shows what is new in it, and nobody who does not come.
fn rounds(tryout: bool) -> [Round; 7] {
    use ZombieKind::*;
    let r = |kind, parts, origin, x: f32, z: f32, w: f32, h: f32, speed, start| Round {
        kind,
        parts,
        origin,
        centre: vec2(x, z),
        size: vec2(w, h),
        speed,
        start,
    };
    let mut all = [
        r(Shuffler, Parts::ALL, 1, -1.0, -1.5, 4.5, 2.0, 1.5, 0.5),
        r(Sprinter, Parts::ALL, 2, 0.0, -0.5, 6.0, 4.6, 2.4, 2.4),
        r(Boxer, Parts::ALL, 3, 4.2, -3.4, 0.05, 0.05, 0.0, 0.0),
        // A pair of legs out for a stroll, and the rest of him trying to catch up.
        r(Shuffler, Parts::LEGS, 4, 0.5, 1.0, 5.0, 3.0, -1.6, 1.2),
        r(Shuffler, BODY, 4, 0.5, 1.0, 5.0, 3.0, -0.6, 2.3),
        r(Boxer, Parts::PALM_R.with(Parts::FINGERS_R), 5, -4.0, 1.8, 1.2, 0.8, 0.9, 0.0),
        r(Sprinter, Parts::PALM_L.with(Parts::FINGERS_L), 6, 2.4, 2.6, 2.2, 0.8, -1.3, 0.0),
    ];
    if tryout {
        all[2] = r(Sprinter, Parts::LEG_L, 3, 4.4, -2.6, 0.9, 0.6, 0.9, 0.0);
        all[5] = r(Shuffler, Parts::LEG_R, 5, -4.0, 1.8, 1.2, 0.8, 0.8, 0.0);
    }
    all
}

impl Cast {
    pub fn new(tryout: bool) -> Cast {
        let rounds = rounds(tryout);
        let mut world = World {
            tick: 0,
            players: Vec::new(),
            pieces: Vec::new(),
            offer: None,
            score: Score::default(),
            stalls: Default::default(),
            rescues: 0,
            over: None,
            place: Default::default(),
            bell: Default::default(),
            ways: Vec::new(),
            circles: Vec::new(),
            places: Vec::new(),
        };
        // The Try-out is for one.
        let players: &[(f32, f32)] = if tryout { &[(0.0, 0.2)] } else { &[(-1.5, 0.35), (1.5, -0.35)] };
        for &(x, yaw) in players {
            world.players.push(Samurai { yaw, ..Samurai::at(vec2(x, -5.2)) });
        }
        for (i, r) in rounds.iter().enumerate() {
            world.pieces.push(Piece {
                id: 900_000 + i as u32,
                origin: 900_000 + r.origin,
                kind: r.kind,
                legs: r.kind,
                shape: cut::shape_of(r.parts),
                parts: r.parts,
                pos: r.centre,
                y: 0.0,
                vel: Vec2::ZERO,
                vy: 0.0,
                yaw: 0.0,
                mind: Mind::Roam,
                aim: 0.0,
                target: (i % players.len()) as u8,
                phase: hash(i as u32 + 5),
                born_swing: 0,
                timer: r.start,
                timer2: 0.0,
                homeward: false,
            });
        }
        Cast { world, time: 0.0, rounds }
    }

    pub fn step(&mut self, dt: f32) {
        self.time += dt;
        self.world.tick = (self.time * TICK_HZ as f32) as u32;
        for (p, r) in self.world.pieces.iter_mut().zip(&self.rounds) {
            if r.speed == 0.0 {
                shadow_box(p, self.time);
                continue;
            }
            let at = |a: f32| r.centre + r.size * vec2(a.cos(), a.sin());
            let rim = (r.size.x + r.size.y) * 0.5;
            p.timer = (p.timer + r.speed * dt / rim).rem_euclid(TAU);
            let was = p.pos;
            p.pos = at(p.timer);
            if dt > 0.0 {
                p.vel = (p.pos - was) / dt;
                if p.vel.length() > 20.0 {
                    p.vel = Vec2::ZERO;
                }
            }
            if p.vel.length() > 0.05 {
                p.yaw = p.vel.x.atan2(p.vel.y);
                p.aim = p.yaw;
            }
        }
    }
}

/// The boxer works on his jab. Nobody is watching.
fn shadow_box(p: &mut Piece, time: f32) {
    let t = time % 5.2;
    p.yaw = -2.4 + 0.5 * (time * 0.4).sin();
    p.aim = p.yaw;
    let attack = AttackKind::Jab;
    p.mind = if t < 3.0 {
        Mind::Roam
    } else if t < 3.8 {
        Mind::WindUp { attack, t: t - 3.0, total: 0.8 }
    } else if t < 4.0 {
        Mind::Strike { attack, t: t - 3.8, total: 0.2 }
    } else if t < 4.55 {
        Mind::Recover { t: t - 4.0, total: 0.55 }
    } else {
        Mind::Roam
    };
    p.yaw = p.yaw.rem_euclid(TAU) - PI;
}
