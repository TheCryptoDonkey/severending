//! What a step of the Try-out costs against one of endless: the scripted player alone at the fair, who cannot fall, five minutes of each seed, the
//! two in turns, and of all rounds the quickest. `cargo run --release -p sev-sim --example tryout_cost`.

use sev_sim::bot::Bot;
use sev_sim::*;
use std::time::{Duration, Instant};

/// How long every step took, and the pieces there were, all steps together.
fn play(scenario: Scenario, seed: u64) -> (Vec<Duration>, usize) {
    let mut s = Sim::new(RunConfig { seed, scenario, ..RunConfig::default() });
    let mut bot = Bot::new(0, seed * 2, 20);
    let (mut spent, mut pieces) = (Vec::new(), 0);
    while s.world().tick < 300 * TICK_HZ {
        s.world_mut().players[0].balance = 3;
        let input = bot.input(s.world());
        let from = Instant::now();
        s.step(&[input]);
        spent.push(from.elapsed());
        pieces += s.world().pieces.len();
    }
    (spent, pieces)
}

fn main() {
    const SEEDS: u64 = 4;
    const ROUNDS: usize = 7;
    let both = [Scenario::Run, Scenario::Tryout];
    // For every tick of every seed the quickest of all rounds: nothing else on the machine can make it quicker.
    let mut least = [vec![Vec::new(); SEEDS as usize], vec![Vec::new(); SEEDS as usize]];
    let mut pieces = [0usize; 2];
    for round in 0..ROUNDS {
        for seed in 0..SEEDS {
            for (k, scenario) in both.into_iter().enumerate() {
                let (spent, n) = play(scenario, seed);
                let slot: &mut Vec<Duration> = &mut least[k][seed as usize];
                if round == 0 {
                    *slot = spent;
                    pieces[k] += n;
                } else {
                    slot.iter_mut().zip(spent).for_each(|(a, b)| *a = (*a).min(b));
                }
            }
        }
    }
    for (k, scenario) in both.into_iter().enumerate() {
        let mut all: Vec<Duration> = least[k].concat();
        all.sort();
        let n = all.len();
        let mean = all.iter().sum::<Duration>() / n as u32;
        println!(
            "{scenario:?}: mean {:.1} us, 99 % within {:.1}, 99.9 % within {:.1}, longest {:.1}; {:.0} pieces on average",
            mean.as_secs_f64() * 1e6,
            all[n * 99 / 100].as_secs_f64() * 1e6,
            all[n * 999 / 1000].as_secs_f64() * 1e6,
            all[n - 1].as_secs_f64() * 1e6,
            pieces[k] as f32 / n as f32
        );
    }
}
