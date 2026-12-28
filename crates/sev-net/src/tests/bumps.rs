//! What the phone of whoever joined tells of the bumps of its own samurai: at once, as they are drawn, once each, and never again when the host's word
//! of them comes. And how somebody is drawn whom the host has moved far to make room.

use super::felt::Rusher;
use super::net::*;
use crate::moved::GOES;
use crate::{Carrier, Phase};
use glam::Vec2;
use sev_sim::cut::radius_of;
use sev_sim::tune::{BUMP_REST, SAMURAI_RADIUS};
use sev_sim::{Event, PieceId, Place, RunConfig, Scenario, Shape, World};
use std::cell::RefCell;

const SECONDS: f64 = 40.0;

fn is_big(shape: Shape) -> bool {
    matches!(shape, Shape::Whole | Shape::Upper | Shape::Legs)
}

fn shape(world: &World, piece: PieceId) -> Option<Shape> {
    let p = world.pieces.iter().find(|p| p.id == piece)?;
    Some(p.shape)
}

thread_local! {
    /// Those of the samurai of whoever joined, as the host has them since somebody last looked: whether into somebody rather than something small.
    static HOST: RefCell<Vec<bool>> = RefCell::default();
}

fn each_tick(world: &World, events: &[Event]) {
    for e in events {
        if let Event::Bumped {
            player: 1, piece, ..
        } = *e
        {
            let big = shape(world, piece).is_none_or(is_big);
            HOST.with_borrow_mut(|h| h.push(big));
        }
    }
}

/// When the host had each, and when this phone told each and how far apart the two were drawn then.
#[derive(Default)]
struct Told {
    host: Vec<f64>,
    host_small: usize,
    own: Vec<(f64, f32)>,
    small: usize,
}

fn play(weather: Weather, carrier: Carrier, seed: u64, litter: bool) -> Told {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            shielded: true,
            skip_to: 100,
            each_tick: Some(each_tick),
            litter,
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
    duo.guest.events.clear();
    HOST.take();
    let mut players = [Rusher::new(0, seed * 16), Rusher::new(1, seed * 16 + 1)];
    let mut told = Told::default();
    for ms in 0..(SECONDS * 1000.0) as u64 {
        duo.pass(0.001);
        let now = ms as f64 / 1000.0;
        for (player, phone) in players.iter_mut().zip([&mut duo.host, &mut duo.guest]) {
            let (mv, tap) = player.input(phone.world());
            phone.thumb.hold = Some(mv);
            phone.thumb.tap = phone.thumb.tap.or(tap);
        }
        for big in HOST.take() {
            if big {
                told.host.push(now);
            } else {
                told.host_small += 1;
            }
        }
        let events = std::mem::take(&mut duo.guest.events);
        for e in events {
            let Event::Bumped {
                player: 1, piece, ..
            } = e
            else {
                continue;
            };
            let world = duo.guest.world();
            let Some(p) = world.pieces.iter().find(|p| p.id == piece) else {
                continue;
            };
            if is_big(p.shape) {
                let touching = radius_of(p.shape) + SAMURAI_RADIUS;
                told.own
                    .push((now, p.pos.distance(world.players[1].pos) - touching));
            } else {
                told.small += 1;
            }
        }
    }
    told
}

#[test]
fn whoever_joined_hears_of_their_own_bumps_at_once_and_only_once() {
    let links = [
        ("good Wi-Fi", CALM, Carrier::Wifi),
        ("Bluetooth, 30 ms", RADIO, Carrier::Bluetooth),
        ("bad Wi-Fi", ROUGH, Carrier::Wifi),
    ];
    let mut red = Vec::new();
    // Without anything small lying about, and with hands and arms everywhere to be kicked aside.
    for (litter, (name, weather, carrier)) in [false, true]
        .into_iter()
        .flat_map(|litter| links.map(|l| (litter, l)))
    {
        let name = format!("{name}{}", if litter { ", much lying about" } else { "" });
        let all: Vec<Told> = seeds(1)
            .map(|seed| play(weather, carrier, seed, litter))
            .collect();
        let host: usize = all.iter().map(|t| t.host.len()).sum();
        let own: usize = all.iter().map(|t| t.own.len()).sum();
        let mut gaps: Vec<f32> = all.iter().flat_map(|t| t.own.iter().map(|o| o.1)).collect();
        gaps.sort_by(f32::total_cmp);
        let mut waits: Vec<f64> = Vec::new();
        let mut alone = 0;
        for t in &all {
            waits.extend(t.own.windows(2).map(|w| w[1].0 - w[0].0));
            alone += t
                .own
                .iter()
                .filter(|o| t.host.iter().all(|h| (h - o.0).abs() > 0.5))
                .count();
        }
        let shortest = waits.iter().copied().fold(f64::MAX, f64::min);
        let missed: usize = all
            .iter()
            .map(|t| {
                t.host
                    .iter()
                    .filter(|h| t.own.iter().all(|o| (*h - o.0).abs() > 0.5))
                    .count()
            })
            .sum();
        let (small, host_small): (usize, usize) = all
            .iter()
            .fold((0, 0), |n, t| (n.0 + t.small, n.1 + t.host_small));
        println!(
            "{name}: {own} own bumps told, the host had {host}; {alone} of them and {missed} of the host's with none of the other within 0.5 s; as they are told the two are drawn {:.3} m apart in the middle, 95th {:.3}, most {:.3}; the shortest time between two {shortest:.3} s; {small} kicks of the host's {host_small}",
            gaps[gaps.len() / 2],
            gaps[gaps.len() * 95 / 100],
            gaps[gaps.len() - 1],
        );
        let mut ask = |ok: bool, what: &str| {
            if !ok {
                red.push(format!("{name}: {what}"));
            }
        };
        ask(
            own > 20 && (host_small > 3 || !litter),
            "too little to go by",
        );
        // What is kicked aside is told by the host alone.
        ask(
            small as f64 >= 0.7 * host_small as f64 && small <= host_small,
            "kicks",
        );
        // Each once: two that the rules had apart may be two frames nearer to each other.
        ask(shortest > BUMP_REST as f64 - 0.035, "told twice");
        // As they are drawn to touch, and not later.
        ask(gaps[gaps.len() * 95 / 100] < 0.15, "drawn apart");
        ask(
            own as f64 > 0.7 * host as f64 && (own as f64) < 1.3 * host as f64,
            "more or fewer than the host has",
        );
    }
    assert!(red.is_empty(), "{red:#?}");
}

/// On both screens, everybody: no jump, and no longer on the way than it takes.
#[test]
fn whoever_is_moved_far_is_drawn_going_there() {
    let by = Vec2::new(1.2, 0.0);
    for (weather, carrier) in [(CALM, Carrier::Wifi), (RADIO, Carrier::Bluetooth)] {
        script(|s| {
            *s = Script {
                harmless: true,
                moved: Some((150, by)),
                ..Default::default()
            }
        });
        let mut duo = Duo::new(5, weather, carrier, config(Scenario::Quiet));
        (duo.host.thumb.idle, duo.guest.thumb.idle) = (true, true);
        duo.play();
        let mut seen: [[Vec<(f64, f32)>; 2]; 2] = Default::default();
        for ms in 0..4000u64 {
            duo.pass(0.001);
            for (phone, seen) in [&duo.host, &duo.guest].into_iter().zip(&mut seen) {
                for (s, seen) in phone.world().players.iter().zip(seen) {
                    if seen.last().is_none_or(|l| l.1 != s.pos.x) {
                        seen.push((ms as f64 / 1000.0, s.pos.x));
                    }
                }
            }
        }
        for (phone, players) in ["host", "guest"].into_iter().zip(&seen) {
            for (k, at) in players.iter().enumerate() {
                let steps = at.windows(2).map(|w| (w[1].1 - w[0].1).abs());
                let longest = steps.fold(0.0, f32::max);
                let (from, to) = (at[0].1, at[at.len() - 1].1);
                let sets_out = at
                    .iter()
                    .find(|a| (a.1 - from).abs() > 0.01)
                    .map_or(0.0, |a| a.0);
                let there = at
                    .iter()
                    .find(|a| (a.1 - to).abs() < 0.05)
                    .map_or(0.0, |a| a.0);
                println!("{carrier:?}, {phone}, samurai {k}: {longest:.2} m in a frame at the most, {:.3} s", there - sets_out);
                assert!((to - from - by.x).abs() < 0.02, "{from} to {to}");
                // At the pace of a frame of 17 ms, and one that comes late.
                assert!(longest < by.x * 0.36, "{phone}, samurai {k}: {longest} m");
                assert!(
                    there - sets_out < GOES as f64 + 0.035,
                    "{phone}, samurai {k}: {} s",
                    there - sets_out
                );
            }
        }
    }
}

/// Whoever was moved far in one run is not drawn as moved once more when the next run comes to the same tick.
#[test]
fn nothing_of_a_move_is_left_in_the_next_run() {
    script(|s| {
        *s = Script {
            harmless: true,
            moved: Some((150, Vec2::new(1.2, 0.0))),
            end_at: Some(240),
            ..Default::default()
        }
    });
    let mut duo = Duo::new(5, CALM, Carrier::Wifi, config(Scenario::Quiet));
    (duo.host.thumb.idle, duo.guest.thumb.idle) = (true, true);
    duo.play();
    assert!(duo.pass_until(9.0, |d| d.both(|p| *p == Phase::Results)));
    script(|s| (s.moved, s.end_at) = (None, None));
    duo.pass(4.0);
    duo.host.session.play_again();
    duo.guest.session.play_again();
    if !duo.pass_until(8.0, |d| d.both(|p| *p == Phase::Playing)) {
        duo.host.session.set_ready(true);
        duo.guest.session.set_ready(true);
        assert!(duo.pass_until(8.0, |d| d.both(|p| *p == Phase::Playing)));
    }
    let mut last = [[None::<Vec2>; 2]; 2];
    let mut most = [0.0f32; 2];
    for _ in 0..5000 {
        duo.pass(0.001);
        for (n, phone) in [&duo.host, &duo.guest].into_iter().enumerate() {
            for (k, s) in phone.world().players.iter().take(2).enumerate() {
                let was = last[n][k].replace(s.pos).unwrap_or(s.pos);
                most[n] = most[n].max(was.distance(s.pos));
            }
        }
    }
    assert!(duo.host.world().tick > 160, "it never got there");
    println!("in the second run nobody moves a thumb, and is drawn moving by so much in a frame, on the host's screen and the other: {most:.3?} m");
    assert!(most[0] < 0.01 && most[1] < 0.01, "{most:?}");
}
