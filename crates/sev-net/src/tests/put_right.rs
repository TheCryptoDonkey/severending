//! What puts the own samurai of whoever joined right, and by how much. The phone works it out by itself with the rules' own movement, so nothing may
//! but what the host alone decides: a blow, a trip, or something flung that pushes. And a bump into somebody: whether they walk on, stop or begin to
//! wind up, and then stand firm, is not known here until there is word of it. That has a limit of its own.
//!
//! On two phones over Bluetooth, 52 ms there and back, it was put right once by 0.99 m in 71 s (26 December 2026, version 5).

use super::net::*;
use crate::Carrier;
use sev_sim::bot::Bot;
use sev_sim::cut::radius_of;
use sev_sim::tune::{ROLL_SPEED, SAMURAI_RADIUS, STUMBLE_TIME};
use sev_sim::{Event, Piece, RunConfig, Scenario, Shape, World, TICK_HZ};

/// As long as they played, and the way as they had it.
const SECONDS: u32 = 71;
const PHONES: Weather = Weather {
    latency: 0.026,
    ..RADIO
};
/// What is hardly to be seen, in metres: a twentieth of a step.
const LITTLE: f32 = 0.05;

/// After a bump at most this, in metres, in so many of 100 bumps.
const BUMPED: (f32, f64) = (0.15, 95.0);
/// A bump is over once nobody has been this near to touching for so many ticks.
const TOUCHING: f32 = 0.03;
const OVER: u32 = 30;
/// The phone reckons ahead of the host: it knows from the word of a cut that whoever was cut is about to be thrown at the samurai, and is put right by
/// that before they touch. If they then do, within so many ticks, it was that.
const AHEAD: u32 = 15;

/// Whether somebody stands so near that they hold this samurai up.
fn touches(world: &World, me: usize) -> bool {
    let at = world.players[me].pos;
    let is_one = |p: &&Piece| matches!(p.shape, Shape::Whole | Shape::Upper | Shape::Legs);
    let mut those = world.pieces.iter().filter(is_one);
    those.any(|p| p.pos.distance(at) < radius_of(p.shape) + SAMURAI_RADIUS + TOUCHING)
}

/// One correction: in which game and tick of the host's, by how much, and how many ticks after what.
struct Correction {
    seed: u64,
    tick: u32,
    metres: f32,
    after: Option<(&'static str, u32)>,
}

fn play(seed: u64, weather: Weather, all: &mut Vec<Correction>, bumps: &mut Vec<f32>) -> u32 {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            ..Default::default()
        }
    });
    let config = RunConfig {
        seed,
        ..config(Scenario::Run)
    };
    let mut duo = Duo::new(seed, weather, Carrier::Bluetooth, config);
    // Whoever joined overlooks every other attack: they are to be hit often.
    let mut bots = [Bot::new(0, seed, 20), Bot::new(1, seed + 50, 2)];
    duo.play();
    let (mut told, mut last, mut hurts) = (0, None, 0);
    // The bump there is: the tick of its last touch, and the most it put them right by.
    let mut bump: Option<(u32, f32)> = None;
    let mut before = duo.guest.session.drift().unwrap();
    for _ in 0..SECONDS * TICK_HZ {
        for (phone, bot) in [&mut duo.host, &mut duo.guest].into_iter().zip(&mut bots) {
            let input = bot.input(phone.world());
            phone.thumb.hold = Some(input.mv);
            phone.thumb.tap = phone.thumb.tap.or(input.action);
        }
        duo.pass(1.0 / 60.0);
        let tick = duo.host.world().tick;
        for event in &duo.host.events[told..] {
            let what = match event {
                Event::Hurt { player: 1, .. } => "a blow",
                Event::Tripped { player: 1, .. } => "a trip",
                Event::Shoved { player: 1, .. } => "a push",
                _ => continue,
            };
            last = Some((what, tick));
            hurts += (what != "a push") as u32;
        }
        told = duo.host.events.len();
        let drift = duo.guest.session.drift().unwrap();
        let metres = drift.sum - before.sum;
        before = drift;
        if touches(duo.host.world(), 1) || touches(duo.guest.world(), 1) {
            let mut most = bump.map_or(0.0, |b: (u32, f32)| b.1);
            let lately = |c: &&mut Correction| c.seed == seed && tick - c.tick <= AHEAD;
            for c in all.iter_mut().rev().take_while(lately) {
                if c.after.is_none() {
                    c.after = Some(("a bump", 0));
                    most = most.max(c.metres);
                }
            }
            bump = Some((tick, most));
        } else if let Some((_, most)) = bump.take_if(|b| tick - b.0 >= OVER) {
            bumps.push(most);
        }
        // Whoever is hit stumbles for a while, and what they do meanwhile is not what their phone thought.
        let long = (STUMBLE_TIME * TICK_HZ as f32) as u32 + 30;
        let after = last
            .map(|(what, at)| (what, tick - at))
            .filter(|a| a.1 < long);
        if let (Some((_, most)), None) = (&mut bump, after) {
            *most = most.max(metres);
        }
        if metres > LITTLE {
            let after = after.or(bump.map(|b| ("a bump", tick - b.0)));
            all.push(Correction {
                seed,
                tick,
                metres,
                after,
            });
        }
    }
    hurts
}

#[test]
fn only_what_the_host_decides_puts_the_own_samurai_right() {
    let mut red = Red::default();
    for (weather, name) in [(PHONES, "as on the phones"), (RADIO, "Bluetooth")] {
        let (mut all, mut bumps, mut hurts) = (Vec::new(), Vec::new(), 0);
        let games = seeds(1).count();
        for seed in seeds(1) {
            hurts += play(seed, weather, &mut all, &mut bumps);
        }
        println!("{name}: {games} games of {SECONDS} s, hit {hurts} times");
        for what in ["a blow", "a trip", "a push", "a bump"] {
            let those = all.iter().filter(|c| c.after.is_some_and(|a| a.0 == what));
            let mut metres: Vec<f32> = those.map(|c| c.metres).collect();
            metres.sort_by(f32::total_cmp);
            let at = |of: usize| metres.get(metres.len() * of / 100).copied();
            println!(
                "  after {what}: {} times by more than {LITTLE} m, {:.2?} in the middle, {:.2?} at the most",
                metres.len(),
                at(50),
                metres.last()
            );
        }
        let say = |c: &Correction| format!("{:.2} m, game {}, tick {}", c.metres, c.seed, c.tick);
        let odd = all.iter().filter(|c| c.after.is_none());
        let odd: Vec<String> = odd.map(say).collect();
        println!("  after nothing of the kind: {odd:?}");
        let little = bumps.iter().filter(|m| **m <= BUMPED.0).count();
        let share = 100.0 * little as f64 / bumps.len().max(1) as f64;
        println!(
            "  {} bumps, {share:.1} of 100 by at most {} m",
            bumps.len(),
            BUMPED.0
        );
        red.ask(hurts > 0, format!("{name}: nobody was hit"));
        red.ask(odd.is_empty(), format!("{name}: {odd:?}"));
        // It goes on for as long as the blow takes to get to it, at the fastest there is, and was thrown the other way meanwhile.
        let most = ROLL_SPEED * 0.2;
        let far = all.iter().filter(|c| c.metres > most);
        let far: Vec<String> = far.map(say).collect();
        red.ask(
            far.is_empty(),
            format!("{name}: more than {most} m: {far:?}"),
        );
        red.ask(
            share >= BUMPED.1,
            format!("{name}: {share:.1} of 100 bumps"),
        );
    }
    red.tell();
}
