//! Every place, every number of samurai: a minute runs and nothing leaves it.

use sev_sim::bot::Bot;
use sev_sim::geom::is_free;
use sev_sim::*;

#[test]
fn a_minute_in_every_place_with_one_to_four() {
    for place in Place::ALL {
        for players in 1..=MAX_PLAYERS as u8 {
            for scenario in [Scenario::Night, Scenario::Run, Scenario::Stress, Scenario::Quiet] {
                let mut sim = Sim::new(RunConfig { seed: 9, players, scenario, place, ..RunConfig::default() });
                assert_eq!((sim.world().place, sim.world().players.len()), (place, players as usize));
                let mut bots: Vec<Bot> = (0..players as usize).map(|k| Bot::new(k, 9 + k as u64, 20)).collect();
                for _ in 0..60 * TICK_HZ {
                    let inputs: Vec<PlayerInput> = bots.iter_mut().map(|b| b.input(sim.world())).collect();
                    sim.step(&inputs);
                }
                let (w, a) = (sim.world(), arena::Arena::of(place));
                let inside = |p: glam::Vec2| p.is_finite() && p.cmpge(a.bounds.min).all() && p.cmple(a.bounds.max).all();
                let who = format!("{place:?}, {players} players, {scenario:?}");
                assert!(w.players.iter().all(|s| inside(s.pos) && is_free(a, s.pos, 0.3)), "{who}");
                assert!(w.pieces.iter().all(|p| inside(p.pos)), "{who}");
                // Neither new kind has come in yet: the hugger waits for the Bathhouse's act 1.
                assert!(!w.pieces.iter().any(|p| matches!(p.kind, ZombieKind::Hugger | ZombieKind::Drummer)), "{who}");
                assert_eq!(w.bell, Bell::default());
            }
        }
    }
}

#[test]
fn the_new_kinds_fight_like_shufflers_and_the_new_minds_stay_harmless() {
    for (kind, attack) in [(ZombieKind::Hugger, AttackKind::Hug), (ZombieKind::Drummer, AttackKind::Swat)] {
        let mut sim = Sim::new(RunConfig { scenario: Scenario::Quiet, ..RunConfig::default() });
        let at = sim.world().players[0].pos;
        sim.spawn_zombie(kind, at + glam::vec2(0.0, -1.2), 0.0);
        let mut wound = false;
        for _ in 0..3 * TICK_HZ {
            sim.step(&[]);
            wound |= sim.events().iter().any(|e| matches!(e, Event::WindUp { attack: a, .. } if *a == attack));
        }
        assert!(wound, "{kind:?}");
    }
    let mut sim = Sim::new(RunConfig { scenario: Scenario::Quiet, ..RunConfig::default() });
    let at = sim.world().players[0].pos;
    for (i, mind) in [Mind::Held { by: 1 }, Mind::Drum { t: 0.0 }, Mind::Away { t: 0.0, total: 1.0 }].into_iter().enumerate() {
        let id = sim.spawn_zombie(ZombieKind::Hugger, at + glam::vec2(4.0 * i as f32 - 4.0, -6.0), 0.0);
        sim.world_mut().pieces.iter_mut().find(|p| p.id == id).unwrap().mind = mind;
    }
    for _ in 0..3 * TICK_HZ {
        sim.step(&[]);
    }
    let minds: Vec<Mind> = sim.world().pieces.iter().skip(1).map(|p| p.mind).collect();
    // With nobody holding it, what was held has fallen.
    assert!(
        matches!(minds[..], [fell, Mind::Drum { .. }, back] if !matches!(fell, Mind::Held { .. }) && !matches!(back, Mind::Away { .. })),
        "{minds:?}"
    );
    assert!(sim.world().pieces.iter().all(|p| p.pos.is_finite() && p.vel.is_finite()));
}
