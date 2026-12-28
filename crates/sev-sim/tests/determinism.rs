mod common;
use common::*;
use sev_sim::rng::Rng;
use sev_sim::*;

fn play(seed: u64, scenario: Scenario) -> Vec<String> {
    let mut s = sim(2, scenario, seed);
    let mut rng = Rng::new(99);
    let mut inputs = [PlayerInput::default(); 2];
    let mut shots = Vec::new();
    for tick in 0..3600 {
        for i in &mut inputs {
            random_input(&mut rng, i);
        }
        s.step(&inputs);
        if tick % 60 == 59 {
            shots.push(serde_json::to_string(s.world()).unwrap());
        }
    }
    shots
}

#[test]
fn same_seed_same_world() {
    for scenario in [Scenario::Run, Scenario::FirstMinute, Scenario::Stress] {
        assert!(play(11, scenario) == play(11, scenario), "{scenario:?}");
    }
    assert!(play(11, Scenario::Run) != play(12, Scenario::Run));
}
