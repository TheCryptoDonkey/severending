//! An attack that waits for whoever sees it late: only as long as they need, and only until they have seen it. See `docs/network-fairness-need.md`.

use glam::{vec2, Vec2};
use sev_sim::tune::{Pace, LATE_MOST, NEED, NEED_MOST};
use sev_sim::*;

mod common;

const HAND: Parts = Parts(Parts::PALM_L.0 | Parts::FINGERS_L.0);

/// What a wind-up did: tick by tick, how long it was going to be in all, and when it struck.
struct Wind {
    totals: Vec<u32>,
    took: u32,
}

/// An attack on the first samurai. `sees(tick, began)` is what each of them is known to have seen, before that tick.
fn wind(
    kind: ZombieKind,
    parts: Parts,
    dist: f32,
    people: &[Vec2],
    pace: Pace,
    sees: impl Fn(usize, u32, Option<u32>) -> Option<Sight>,
) -> Wind {
    let mut s = Sim::new(RunConfig { seed: 4, players: people.len() as u8, scenario: Scenario::Quiet, ..RunConfig::default() });
    s.set_pace(pace);
    let i = common::put(&mut s, kind, parts, people[0] - vec2(0.0, dist));
    s.world_mut().pieces[i].mind = Mind::Roam;
    let (mut began, mut totals) = (None, Vec::new());
    for _ in 0..5 * TICK_HZ {
        for (p, at) in s.world_mut().players.iter_mut().zip(people) {
            (p.pos, p.vel, p.balance, p.shield) = (*at, Vec2::ZERO, 3, 1.0);
        }
        let next = s.world().tick + 1;
        for k in 0..people.len() {
            let sight = sees(k, next, began);
            s.set_sight(k, sight.map_or(0, |s| s.late), sight);
        }
        s.step(&[]);
        let now = s.world().tick;
        for e in s.events() {
            match e {
                Event::WindUp { .. } => began = Some(now),
                Event::Strike { .. } => return Wind { totals, took: now - began.unwrap() },
                _ => {}
            }
        }
        if let Mind::WindUp { t, total, .. } = s.world().pieces[i].mind {
            assert_eq!((t * TICK_HZ as f32).round() as u32, now - began.unwrap());
            totals.push((total * TICK_HZ as f32).round() as u32);
        }
    }
    panic!("a {kind:?} {parts:?} never struck")
}

const ME: Vec2 = vec2(0.0, 6.0);

/// Somebody on a steady link: `late` ticks late, always.
fn steady(late: u32) -> impl Fn(usize, u32, Option<u32>) -> Option<Sight> {
    move |_, tick, _| Some(Sight { seen: tick.saturating_sub(late), late: late as u8 })
}

fn attacks() -> [(ZombieKind, Parts, f32, u32); 6] {
    use ZombieKind::*;
    let arm = Parts::ARM_L.with(HAND);
    [
        (Sprinter, Parts::ALL, 6.0, 54),
        (Shuffler, Parts::ALL, 1.2, 42),
        (Shuffler, Parts::HEAD_TORSO, 1.0, 36),
        (Shuffler, arm, 0.9, 33),
        (Shuffler, Parts::ARM_L, 0.65, 27),
        (Shuffler, HAND, 0.65, 27),
    ]
}

/// Over a steady link everybody has the same time for a short attack, a long one is as it ever was, and nobody needs more to be proven.
#[test]
fn only_what_is_missing_is_added() {
    for (kind, parts, dist, usual) in attacks() {
        for late in 0..=30 {
            let missing = (late + NEED).saturating_sub(usual).min(NEED_MOST);
            for pace in [Pace::Missing, Pace::Proven] {
                let w = wind(kind, parts, dist, &[ME], pace, steady(late));
                assert_eq!(w.took, usual + missing, "{kind:?} {parts:?}, {late} late, {pace:?}");
            }
        }
        let flat = wind(kind, parts, dist, &[ME], Pace::Flat, steady(9));
        assert_eq!(flat.took, usual, "what is seen counts for nothing by the released rule");
    }
}

/// Somebody who is usually six ticks late sees this one only after so many: it waits until then, they have their time after it, and it never goes beyond
/// the most there is. On nobody's screen does the zombie ever go back: it takes no more than one tick on at a time.
#[test]
fn it_waits_until_it_is_seen() {
    for (kind, parts, dist, usual) in attacks() {
        for after in 6..=40 {
            let sees = |_: usize, tick: u32, began: Option<u32>| {
                let seen = began.filter(|b| tick < b + after).map_or(tick - tick.min(6), |b| b - 1);
                Some(Sight { seen, late: 6 })
            };
            let w = wind(kind, parts, dist, &[ME], Pace::Proven, sees);
            let who = format!("{kind:?} {parts:?}, seen after {after}");
            // Out of time before it is seen: it strikes.
            assert_eq!(w.took, usual + (after + NEED).saturating_sub(usual).min(NEED_MOST), "{who}");
            assert!(w.totals.windows(2).all(|t| (t[0]..=t[0] + 1).contains(&t[1])), "{who}: {:?}", w.totals);
        }
    }
}

/// Nothing waits for a phone that is out of touch, or for somebody whom it cannot reach, or for somebody down.
#[test]
fn it_waits_for_nobody_else() {
    let (kind, parts, dist, usual) = attacks()[5];
    let none = wind(kind, parts, dist, &[ME], Pace::Proven, |_, _, _| None);
    assert_eq!(none.took, usual);
    // Out of touch from the tenth tick of the wind-up on: what was added until then stays.
    let gone = wind(kind, parts, dist, &[ME], Pace::Proven, |_, tick, began| match began {
        Some(b) if tick > b + 10 => None,
        Some(b) => Some(Sight { seen: b - 1, late: 6 }),
        None => Some(Sight { seen: tick.saturating_sub(6), late: 6 }),
    });
    assert!(gone.took > usual && gone.took < usual + NEED_MOST, "{}", gone.took);
    let late = |far: Vec2| {
        let sees = |k: usize, tick: u32, _: Option<u32>| (k == 1).then(|| Sight { seen: tick.saturating_sub(15), late: 15 });
        wind(kind, parts, dist, &[ME, far], Pace::Proven, sees).took
    };
    assert_eq!(late(vec2(5.0, 6.0)), usual);
    assert_eq!(late(vec2(1.2, 6.0)), usual + 15 + NEED - usual);
}

/// The most that a phone can get by confirming late on purpose, 50 ticks late all the time: the same limit, but on a long attack as well.
#[test]
fn confirming_late_gains_no_more_than_the_limit() {
    for (kind, parts, dist, usual) in attacks() {
        let sees = |_: usize, tick: u32, _: Option<u32>| Some(Sight { seen: tick.saturating_sub(50), late: 30 });
        assert_eq!(wind(kind, parts, dist, &[ME], Pace::Proven, sees).took, usual + NEED_MOST, "{kind:?} {parts:?}");
    }
}

/// The released rule is what a run begins with.
#[test]
fn it_is_not_switched_on() {
    assert_eq!(tune::PACE, Pace::Flat);
    assert_eq!(LATE_MOST, 12);
}
