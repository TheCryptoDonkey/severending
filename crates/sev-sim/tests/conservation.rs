mod common;
use common::*;
use sev_sim::rng::Rng;
use sev_sim::*;

/// Twenty seeds of a minute each. Balance is topped up so that no run ends early.
#[test]
fn random_play_never_loses_a_part() {
    let mut cuts = 0;
    let mut most = 0;
    for seed in 0..20u64 {
        let scenario = if seed % 4 == 3 { Scenario::Stress } else { Scenario::Run };
        let mut s = sim(2, scenario, seed);
        let mut rng = Rng::new(seed ^ 0xabcd);
        let mut inputs = [PlayerInput::default(); 2];
        for tick in 0..3600u32 {
            for i in &mut inputs {
                random_input(&mut rng, i);
            }
            // Head for the nearest piece now and then, so there is something to cut.
            if tick % 90 == 0 {
                for (k, input) in inputs.iter_mut().enumerate() {
                    let pos = s.world().players[k].pos;
                    if let Some(p) = s.world().pieces.iter().min_by(|a, b| a.pos.distance(pos).total_cmp(&b.pos.distance(pos))) {
                        input.mv = (p.pos - pos).normalize_or_zero();
                    }
                }
            }
            for p in &mut s.world_mut().players {
                p.balance = 3;
            }
            s.step(&inputs);
            cuts += s.events().iter().filter(|e| matches!(e, Event::Cut { .. })).count();
            check_world(&s);
        }
        most = most.max(s.world().pieces.len());
    }
    println!("cuts {cuts}, most pieces {most}");
    assert!(cuts > 200, "the bot hardly cut anything: {cuts}");
}

/// Every place with one to four: huggers at work, pieces in the water, samurai going missing and coming back.
#[test]
fn random_play_in_every_place_never_loses_a_part() {
    let (mut picked, mut joined, mut wet) = (0, 0, 0);
    for place in Place::ALL {
        for seed in 0..4u64 {
            let players = seed as u8 + 1;
            let mut s = sim_in(place, players, Scenario::Night, seed);
            let mut rng = Rng::new(seed ^ 0x5eed);
            let mut inputs = [PlayerInput::default(); 4];
            for k in 0..2 {
                let at = s.world().players[0].pos + glam::vec2(k as f32 * 3.0 - 1.5, 3.0);
                s.spawn_zombie(ZombieKind::Hugger, at, 0.0);
            }
            for _ in 0..30 {
                s.spawn_zombie(
                    ZombieKind::Shuffler,
                    s.world().players[0].pos + glam::vec2(rng.range(-8.0, 8.0), rng.range(-6.0, 4.0)),
                    0.0,
                );
                if up(&s) >= MOST[players as usize - 1].0 {
                    break;
                }
            }
            for tick in 0..90 * TICK_HZ {
                for i in &mut inputs {
                    random_input(&mut rng, i);
                }
                if tick % 90 == 0 {
                    for (k, input) in inputs.iter_mut().enumerate().take(players as usize) {
                        let pos = s.world().players[k].pos;
                        let near = s.world().pieces.iter().min_by(|a, b| a.pos.distance(pos).total_cmp(&b.pos.distance(pos)));
                        if let Some(p) = near {
                            input.mv = (p.pos - pos).normalize_or_zero();
                        }
                    }
                }
                if players >= 3 && tick % 600 == 300 {
                    s.set_here(1, tick % 1200 != 300);
                }
                for p in &mut s.world_mut().players {
                    p.balance = 3;
                }
                s.step(&inputs);
                for e in s.events() {
                    picked += matches!(e, Event::Picked { .. }) as usize;
                    joined += matches!(e, Event::Joined { .. }) as usize;
                }
                wet += s.world().pieces.iter().filter(|p| matches!(p.mind, Mind::Away { t, .. } if t == 0.0)).count();
                check_world(&s);
            }
        }
    }
    println!("picked {picked}, joined {joined}, splashed {wet}");
    assert!(picked > 5 && joined > 5 && wet > 5);
}
