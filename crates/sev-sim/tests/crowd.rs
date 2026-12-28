//! Three and four samurai, and what happens when one of them goes missing.

mod common;
use common::*;
use glam::{vec2, Vec2};
use sev_sim::tune::*;
use sev_sim::*;

fn three() -> Sim {
    let mut s = sim_in(Place::Fair, 3, Scenario::Quiet, 2);
    freeze(&mut s, 0);
    s.world_mut().pieces[0].pos = vec2(-15.0, -12.0);
    s
}

#[test]
fn a_missing_samurai_is_neither_hit_nor_waited_for() {
    let mut s = three();
    s.set_here(2, false);
    assert!(!s.world().players[2].connected && s.world().players[2].stance == Stance::Away { t: 0.0 });
    let at = s.world().players[2].pos;
    let balance = s.world().players[2].balance;
    let p = &mut s.world_mut().pieces[0];
    p.pos = at + vec2(0.0, -1.0);
    p.mind = Mind::Strike { attack: AttackKind::Kick, t: 0.0, total: 0.15 };
    (p.aim, p.timer, p.timer2) = (0.0, p.pos.x, p.pos.y);
    run(&mut s, 5);
    assert_eq!(s.world().players[2].balance, balance);
    assert_eq!(s.world().players[2].pos, at);
}

#[test]
fn back_inside_ten_seconds_they_get_up_and_after_it_they_are_out() {
    let mut s = three();
    s.set_here(2, false);
    let told = run(&mut s, 9 * TICK_HZ);
    assert!(!told.iter().any(|e| matches!(e, Event::PlayerLeft { .. })));
    s.set_here(2, true);
    let back = &s.world().players[2];
    assert!(back.connected && back.stance == Stance::Rising { t: 0.0 } && back.shield == RESCUE_SHIELD);

    s.set_here(2, false);
    // Told twice, the clock does not start again.
    run(&mut s, 5 * TICK_HZ);
    s.set_here(2, false);
    let told = run(&mut s, 10 * TICK_HZ);
    assert_eq!(told.iter().filter(|e| matches!(e, Event::PlayerLeft { player: 2 })).count(), 1);
    s.set_here(2, true);
    assert!(!s.world().players[2].connected);
    assert_eq!(s.world().players[2].stance, Stance::Away { t: AWAY_TIME });
}

#[test]
fn somebody_who_was_down_comes_back_down_and_their_rescue_breaks_off() {
    let mut s = three();
    let w = s.world_mut();
    (w.players[1].balance, w.players[1].stance) = (0, Stance::Down { t: 0.0 });
    w.players[1].pos = w.players[0].pos + vec2(1.0, 0.0);
    run(&mut s, 20);
    assert!(s.world().players[1].rescue > 0.0);
    s.set_here(1, false);
    s.step(&[]);
    assert!(s.events().contains(&Event::RescueBroken { fallen: 1 }));
    assert_eq!(s.world().players[1].rescue, 0.0);
    s.set_here(1, true);
    assert_eq!((s.world().players[1].balance, s.world().players[1].stance), (0, Stance::Down { t: 0.0 }));
}

#[test]
fn a_run_with_three_ends_only_when_nobody_here_stands() {
    let mut s = three();
    s.set_here(2, false);
    let fell = |s: &mut Sim, k: usize| {
        s.world_mut().players[k].balance = 1;
        s.world_mut().players[k].shield = 0.0;
        let at = s.world().players[k].pos;
        let p = &mut s.world_mut().pieces[0];
        p.pos = at + vec2(0.0, -1.0);
        p.mind = Mind::Strike { attack: AttackKind::Kick, t: 0.0, total: 0.15 };
        (p.aim, p.timer, p.timer2) = (0.0, p.pos.x, p.pos.y);
        s.step(&[PlayerInput::default(); 3]);
    };
    // Far enough apart that nobody is pulled up or caught by the same kick.
    for (k, x) in [(0, -6.0), (1, 6.0)] {
        s.world_mut().players[k].pos = vec2(x, 8.0);
    }
    fell(&mut s, 0);
    assert!(matches!(s.world().players[0].stance, Stance::Down { .. }) && s.world().over.is_none());
    run(&mut s, 1);
    freeze(&mut s, 0);
    run(&mut s, 1);
    fell(&mut s, 1);
    assert!(matches!(s.world().over, Some(End::Fell(_))), "{:?}", s.world().over);
}

#[test]
fn a_passage_needs_everybody_who_is_standing_and_here() {
    for (away, down) in [(true, false), (false, true)] {
        let mut s = sim_in(Place::Fair, 3, Scenario::Run, 4);
        while s.world().offer.is_none() {
            s.step(&[]);
        }
        if away {
            s.set_here(2, false);
        }
        if down {
            (s.world_mut().players[2].balance, s.world_mut().players[2].stance) = (0, Stance::Down { t: 0.0 });
        }
        let offer = s.world().offer.clone().unwrap();
        let p = &arena::Arena::fair().passages[offer.passage as usize];
        let (mid, half) = ((p.min + p.max) * 0.5, (p.max - p.min) * 0.5);
        let along = match p.axis {
            arena::Axis::X => Vec2::X * (half.x + 0.05),
            arena::Axis::Z => Vec2::Y * (half.y + 0.05),
        } * if offer.from_max { -1.0 } else { 1.0 };
        // Two of them run it from end to end.
        for k in 0..2 {
            s.world_mut().players[k].pos = mid - along;
        }
        for _ in 0..8 * TICK_HZ {
            let mut inputs = [PlayerInput::default(); 3];
            for (k, input) in inputs.iter_mut().enumerate().take(2) {
                input.mv = along.normalize();
                s.world_mut().players[k].shield = 1.0;
            }
            s.step(&inputs);
        }
        assert_eq!(s.world().score.passages, 1, "away {away}, down {down}");
    }
}

#[test]
fn no_more_than_ten_come_at_three_or_four() {
    for players in [3u8, 4] {
        let mut s = sim_in(Place::Fair, players, Scenario::Run, 6);
        s.world_mut().score.ticks = 200 * TICK_HZ;
        let middle = vec2(0.0, 2.0);
        for i in 0..20 {
            s.spawn_zombie(ZombieKind::Shuffler, middle + geom::dir(i as f32 * 0.31) * 3.0, 0.0);
        }
        let mut most = 0;
        for _ in 0..10 * TICK_HZ {
            for p in &mut s.world_mut().players {
                (p.balance, p.pos) = (3, middle);
            }
            s.step(&[]);
            let at = s.world().pieces.iter().filter(|p| matches!(p.mind, Mind::WindUp { .. } | Mind::Strike { .. })).count();
            most = most.max(at);
        }
        assert!(most as u32 <= MOB_ATTACKERS && most > 0, "{most}");
    }
}
