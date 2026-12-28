//! How the game plays, as one number every ten seconds. Until 25 December 2026 this file held such numbers for the old roster and its rules: a cut
//! that could fail in a full place, pairs of legs that stayed whole, Boxers, and places counted by pieces. Those rules are gone on purpose, and the
//! numbers with them. They proved up to the last commit before that nothing else had changed on the way. New ones are recorded once, when everything
//! is balanced: `SEV_PRINT_BASELINE=1 … --test fair_baseline -- --nocapture` prints them. Until then only this is asked: the same run plays the same twice.

use sev_sim::bot::Bot;
use sev_sim::*;

/// FNV-1a over 32-bit words.
struct Hash(u64);

impl Hash {
    fn word(&mut self, w: u32) {
        for b in w.to_le_bytes() {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn float(&mut self, f: f32) {
        self.word(f.to_bits());
    }
    /// For `Stance`, `Mind` and `Stall`: their debug text names the variant and tells every float apart, and new variants leave it alone.
    fn text(&mut self, t: &impl std::fmt::Debug) {
        let text = format!("{t:?}");
        self.word(text.len() as u32);
        text.bytes().for_each(|b| self.word(b as u32));
    }
}

fn hash(w: &World) -> u64 {
    let mut h = Hash(0xcbf2_9ce4_8422_2325);
    h.word(w.tick);
    h.word(w.players.len() as u32);
    for s in &w.players {
        h.float(s.pos.x);
        h.float(s.pos.y);
        h.float(s.yaw);
        h.text(&s.stance);
        h.word(s.balance as u32);
    }
    h.word(w.pieces.len() as u32);
    for p in &w.pieces {
        h.word(p.id);
        h.word(p.origin);
        h.word(p.kind as u32);
        h.word(p.shape as u32);
        h.word(p.parts.0 as u32);
        h.float(p.pos.x);
        h.float(p.pos.y);
        h.float(p.yaw);
        h.text(&p.mind);
    }
    match &w.offer {
        None => h.word(0),
        Some(o) => {
            h.word(1);
            h.word(o.passage as u32);
            h.word(o.from_max as u32);
            h.float(o.left);
            o.progress.iter().take(w.players.len()).for_each(|&p| h.word(p as u32));
        }
    }
    h.word(w.score.ticks);
    h.word(w.score.passages);
    w.stalls.iter().for_each(|s| h.text(s));
    h.0
}

/// The hash every 600 ticks, and at the end: when the run is over, or after `most` ticks.
fn play(scenario: Scenario, place: Place, players: u8, seed: u64, most: u32) -> Vec<u64> {
    let mut sim = Sim::new(RunConfig { seed, players, scenario, place, ..RunConfig::default() });
    let mut bots: Vec<Bot> = (0..players as usize).map(|k| Bot::new(k, seed * 2 + k as u64, 20)).collect();
    let mut seen = Vec::new();
    for tick in 1..=most {
        let inputs: Vec<PlayerInput> = bots.iter_mut().map(|b| b.input(sim.world())).collect();
        sim.step(&inputs);
        let over = sim.world().over.is_some();
        if tick % 600 == 0 || over || tick == most {
            seen.push(hash(sim.world()));
        }
        if over {
            break;
        }
    }
    seen
}

/// Every way to play: night and endless, both places, one to four samurai.
fn runs() -> Vec<(Scenario, Place, u8)> {
    let both = [Scenario::Night, Scenario::Run].into_iter().flat_map(|s| [Place::Fair, Place::Bath].map(|p| (s, p)));
    both.flat_map(|(s, p)| (1..=4).map(move |n| (s, p, n))).collect()
}

#[test]
fn the_same_run_plays_the_same_twice() {
    let all = || -> Vec<Vec<u64>> {
        std::thread::scope(|scope| {
            let hands: Vec<_> = runs().into_iter().map(|(s, p, n)| scope.spawn(move || play(s, p, n, 1, 12_000))).collect();
            hands.into_iter().map(|h| h.join().unwrap()).collect()
        })
    };
    let (once, twice) = (all(), all());
    if std::env::var_os("SEV_PRINT_BASELINE").is_some() {
        once.iter().for_each(|r| println!("    &{r:?},"));
    }
    for ((run, a), b) in runs().iter().zip(&once).zip(&twice) {
        let first = a.iter().zip(b).position(|(a, b)| a != b);
        assert!(first.is_none() && a.len() == b.len(), "{run:?} differs at checkpoint {first:?} ({} and {})", a.len(), b.len());
    }
    // And they are not all one.
    assert!(once.iter().enumerate().all(|(i, a)| once[..i].iter().all(|b| a != b)));
}
