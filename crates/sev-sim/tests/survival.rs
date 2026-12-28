mod common;
use common::*;
use glam::{vec2, Vec2};
use sev_sim::mind::footprint_hits;
use sev_sim::*;

const LOOP: [Vec2; 8] = [
    vec2(-22.6, -11.0),
    vec2(-19.0, -13.6),
    vec2(19.0, -13.6),
    vec2(22.6, -11.0),
    vec2(22.6, 11.0),
    vec2(19.0, 13.6),
    vec2(-19.0, 13.6),
    vec2(-22.6, 11.0),
];

/// Runs the promenade, jumping and rolling on telegraphs and side-stepping what it cannot dodge that way.
struct Runner {
    at: usize,
    num: u32,
}

impl Runner {
    fn input(&mut self, w: &World) -> PlayerInput {
        let me = &w.players[0];
        if me.pos.distance(LOOP[self.at]) < 1.5 {
            self.at = (self.at + 1) % LOOP.len();
        }
        let mut mv = (LOOP[self.at] - me.pos).normalize_or_zero();
        let mut action = None;
        for p in &w.pieces {
            let (attack, left, origin) = match p.mind {
                Mind::WindUp { attack, t, total } => (attack, total - t, p.pos),
                Mind::Strike { attack, .. } => (attack, 0.0, mind::struck_from(p, vec2(p.timer, p.timer2))),
                _ => continue,
            };
            let (band, shape) = attack_shape(attack, p.kind);
            if !footprint_hits(shape, origin, p.aim, me.pos + me.vel * left.min(0.2), f32::MAX) {
                continue;
            }
            match band {
                Band::Low if left < 0.2 => action = Some(Action::Jump),
                Band::High if left < 0.2 => action = Some(Action::Roll),
                Band::All => {
                    let across = vec2(p.aim.cos(), -p.aim.sin());
                    let side = if (me.pos - origin).dot(across) >= 0.0 { 1.0 } else { -1.0 };
                    mv = (across * side + mv * 0.3).normalize_or_zero();
                }
                _ => {}
            }
        }
        // Hop low rails in the way.
        for b in &Arena::fair().barriers {
            let ahead = me.pos + mv * 1.0;
            if ahead.cmpge(b.min - 0.3).all() && ahead.cmple(b.max + 0.3).all() {
                action = Some(Action::Jump);
            }
        }
        if action.is_some() && me.stance == Stance::Free {
            self.num += 1;
        } else {
            action = None;
        }
        PlayerInput { mv, action, action_num: self.num }
    }
}

/// Seconds survived, capped a little past six minutes.
fn survive(seed: u64, runner: bool) -> (f32, Option<End>) {
    let mut s = sim(1, Scenario::Run, seed);
    let mut bot = Runner { at: 0, num: 0 };
    while s.world().over.is_none() && s.world().tick < 370 * TICK_HZ {
        let input = if runner { bot.input(s.world()) } else { PlayerInput::default() };
        s.step(&[input]);
    }
    (s.world().tick as f32 * DT, s.world().over)
}

#[test]
fn standing_still_is_fatal() {
    let times: Vec<f32> = (0..20).map(|seed| survive(seed, false).0).collect();
    println!("still: {times:.0?}");
    assert!(times.iter().all(|&t| t < 60.0), "{times:?}");
}

#[test]
fn a_competent_runner_lasts() {
    let results: Vec<_> = (0..20).map(|seed| survive(seed, true)).collect();
    let times: Vec<f32> = results.iter().map(|r| r.0).collect();
    println!("runner: {times:.0?}");
    for r in &results {
        if let Some(End::Fell(b)) = r.1 {
            println!("  {:.0}s {:?} {:?} {:?}", r.0, b.kind, b.shape, b.attack);
        }
    }
    let fair = times.iter().filter(|&&t| (45.0..=360.0).contains(&t)).count();
    assert!(fair >= 14, "{fair} of 20 between 45 s and 6 min: {times:?}");
}
