mod common;
use common::*;
use sev_sim::*;
use std::time::Instant;

#[test]
fn the_stress_scene_is_cheap() {
    let mut s = sim(2, Scenario::Stress, 5);
    assert_eq!(s.world().pieces.len(), 60);
    assert_eq!(s.world().pieces.iter().filter(|p| p.shape == Shape::Whole).count(), 20);
    assert!(s.world().offer.is_some());
    check_world(&s);
    let ticks = 3600u32;
    let start = Instant::now();
    let mut rescued = false;
    for t in 0..ticks {
        let spin = PlayerInput { action: Some(Action::Spin { clockwise: t % 2 == 0 }), action_num: t / 64 + 1, ..Default::default() };
        s.step(&[spin, spin]);
        rescued |= s.events().iter().any(|e| matches!(e, Event::Rescued { .. }));
    }
    let mean = start.elapsed().as_secs_f64() * 1000.0 / ticks as f64;
    check_world(&s);
    println!("stress mean step {mean:.4} ms, {} pieces", s.world().pieces.len());
    // All of it is asked, so that none hides behind another.
    let mut red = Vec::new();
    if !rescued {
        red.push("nobody was rescued".to_string());
    }
    if let Some(end) = s.world().over {
        red.push(format!("it is over: {end:?}"));
    }
    if !cfg!(debug_assertions) && mean >= 1.0 {
        red.push(format!("{mean} ms"));
    }
    assert!(red.is_empty(), "{red:#?}");
}
