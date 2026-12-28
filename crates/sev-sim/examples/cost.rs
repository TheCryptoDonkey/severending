//! What a step costs: in a full scene, in the fullest there can be, and in crowded nights. To compare two versions, build both,
//! keep both programs, run them in turns a dozen times and compare the least of each: nothing else on the machine can make it quicker.
//! `cargo run --release -p sev-sim --example cost`.

use glam::{vec2, Vec2};
use sev_sim::bot::Bot;
use sev_sim::rng::Rng;
use sev_sim::*;
use std::time::{Duration, Instant};

/// Sixteen on their feet and the rest in halves, late in a night, with both samurai in the midst of them or far off.
fn full(seed: u64, far: bool, pieces: usize) -> Duration {
    let mut s = Sim::new(RunConfig { seed, players: 2, scenario: Scenario::Night, ..RunConfig::default() });
    let mut rng = Rng::new(seed + 1);
    let mut spot = || loop {
        let p = vec2(rng.range(-14.0, 14.0), rng.range(-10.0, 10.0));
        if geom::is_free(arena::Arena::fair(), p, 0.5) {
            break p;
        }
    };
    for i in 0..(pieces + 16) / 2 {
        let kind = [ZombieKind::Shuffler, ZombieKind::Sprinter, ZombieKind::Boxer][i % 3];
        let id = s.spawn_zombie(kind, spot(), 0.0);
        if i >= 16 {
            let body = s.world_mut().pieces.last_mut().unwrap();
            (body.parts, body.shape) = (Parts::ALL.without(Parts::LEGS), Shape::Upper);
            s.spawn_zombie(kind, spot(), 0.0);
            let legs = s.world_mut().pieces.last_mut().unwrap();
            (legs.parts, legs.shape, legs.origin) = (Parts::LEGS, Shape::Legs, id);
        }
    }
    assert_eq!(s.world().pieces.len(), pieces);
    s.world_mut().score.ticks = 270 * TICK_HZ;
    let at: [Vec2; 2] = if far { [vec2(-21.0, -13.0), vec2(-20.0, -13.0)] } else { [vec2(-1.0, 2.0), vec2(1.0, 2.0)] };
    let mut spent = Duration::ZERO;
    for _ in 0..10 * TICK_HZ {
        for (p, at) in s.world_mut().players.iter_mut().zip(at) {
            (p.pos, p.balance, p.shield) = (at, 3, 1.0);
        }
        let from = Instant::now();
        s.step(&[]);
        spent += from.elapsed();
    }
    spent / (10 * TICK_HZ)
}

fn nights() -> (Duration, u32) {
    let (mut spent, mut steps) = (Duration::ZERO, 0u32);
    for seed in 0..3 {
        let mut s = Sim::new(RunConfig { seed, players: 2, scenario: Scenario::Night, ..RunConfig::default() });
        let mut bots: Vec<_> = (0..2).map(|k| Bot::new(k, seed * 2 + k as u64, 20)).collect();
        while s.world().over.is_none() {
            let inputs: Vec<PlayerInput> = bots.iter_mut().map(|b| b.input(s.world())).collect();
            for p in &mut s.world_mut().players {
                p.balance = 3;
            }
            let busy = s.world().pieces.len() >= 60;
            let from = Instant::now();
            s.step(&inputs);
            if busy {
                spent += from.elapsed();
                steps += 1;
            }
        }
    }
    (spent / steps.max(1), steps)
}

fn main() {
    let scenes = |far: bool, pieces: usize| (0..12).map(|seed| full(seed, far, pieces)).sum::<Duration>().as_secs_f64() / 12.0 * 1e6;
    for pieces in [96, 112, 180] {
        println!(
            "{:.1} µs a step with {pieces} pieces and the samurai in their midst, {:.1} with them far off",
            scenes(false, pieces),
            scenes(true, pieces)
        );
    }
    let (night, steps) = nights();
    println!("{:.1} µs a step in nights with 60 pieces or more ({steps} steps)", night.as_secs_f64() * 1e6);
}
