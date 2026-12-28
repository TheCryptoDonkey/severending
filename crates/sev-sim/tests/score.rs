mod common;
use common::*;
use glam::{vec2, Vec2};
use sev_sim::arena::Axis;
use sev_sim::*;

#[test]
fn the_brief_s_worked_comparison() {
    for (secs, passages, total) in [(100, 0, 1000), (95, 2, 1030), (70, 3, 820)] {
        let score = Score { ticks: secs * TICK_HZ + 59, passages };
        assert_eq!(score.total(true), total);
        assert_eq!(score.total(false), 10 * secs);
    }
}

/// Keeps both samurai unhurt.
fn step_safe(s: &mut Sim, inputs: &[PlayerInput]) {
    for p in &mut s.world_mut().players {
        p.shield = 5.0;
        p.balance = 3;
    }
    s.step(inputs);
}

fn until_offer(seed: u64) -> (Sim, PassageOffer) {
    let mut s = sim(2, Scenario::Run, seed);
    for _ in 0..TICK_HZ * 200 {
        step_safe(&mut s, &[]);
        if let Some(o) = s.world().offer.clone() {
            assert_eq!(s.world().tick % (20 * TICK_HZ), 0);
            return (s, o);
        }
    }
    panic!("no offer");
}

/// Walks the listed players from one end of the offered passage to beyond the other.
fn walk(s: &mut Sim, offer: &PassageOffer, players: &[usize], from_marked: bool) -> Vec<Event> {
    let arena = Arena::fair();
    let p = &arena.passages[offer.passage as usize];
    let from_max = offer.from_max == from_marked;
    let mid = (p.min + p.max) * 0.5;
    let axis = if p.axis == Axis::X { Vec2::X } else { Vec2::Y };
    let (lo, hi) = (p.min.dot(axis), p.max.dot(axis));
    let side = mid - axis * mid.dot(axis);
    let sign = if from_max { -1.0 } else { 1.0 };
    let start = side + axis * if from_max { hi + 1.0 } else { lo - 1.0 };
    for &k in players {
        let pl = &mut s.world_mut().players[k];
        pl.pos = start;
        pl.vel = Vec2::ZERO;
        pl.stance = Stance::Free;
    }
    let mut events = Vec::new();
    let mut num = 100 + s.world().tick;
    for _ in 0..300 {
        if s.world().offer.is_none() {
            break;
        }
        let mut inputs = [PlayerInput::default(); 2];
        for &k in players {
            let pos = s.world().players[k].pos;
            let done = if from_max { pos.dot(axis) < lo - 0.8 } else { pos.dot(axis) > hi + 0.8 };
            if done {
                continue;
            }
            inputs[k].mv = axis * sign;
            // Jump the bridge rail.
            let rail = arena.barriers.iter().any(|b| {
                let c = (b.min + b.max) * 0.5;
                let ahead = (c - pos).dot(axis * sign);
                ahead > 0.0 && ahead < 1.4 && (c - pos).dot(vec2(axis.y, axis.x)).abs() < 2.0
            });
            if rail && s.world().players[k].stance == Stance::Free {
                num += 1;
                inputs[k].action = Some(Action::Jump);
                inputs[k].action_num = num;
            }
        }
        step_safe(s, &inputs);
        events.extend_from_slice(s.events());
    }
    events
}

#[test]
fn a_passage_needs_both_players_the_right_way_once() {
    for seed in 1..6 {
        let (mut s, offer) = until_offer(seed);
        let events = walk(&mut s, &offer, &[0, 1], false);
        assert_eq!(s.world().score.passages, 0, "wrong way counted, seed {seed}");
        assert!(!events.iter().any(|e| matches!(e, Event::OfferCross { .. })));

        let (mut s, offer) = until_offer(seed);
        walk(&mut s, &offer, &[0], true);
        assert_eq!(s.world().score.passages, 0, "one player was enough, seed {seed}");

        let (mut s, offer) = until_offer(seed);
        let events = walk(&mut s, &offer, &[0, 1], true);
        assert_eq!(s.world().score.passages, 1, "seed {seed} passage {}", offer.passage);
        assert_eq!(events.iter().filter(|e| matches!(e, Event::OfferDone { .. })).count(), 1);
        walk(&mut s, &offer, &[0, 1], false);
        walk(&mut s, &offer, &[0, 1], true);
        assert_eq!(s.world().score.passages, 1, "counted twice");
    }
}
