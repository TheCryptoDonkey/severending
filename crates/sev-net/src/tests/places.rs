//! The guest works out its own samurai by itself, with the same rules as the host. On a link that loses nothing the two must never differ, in
//! any place: not on a wet floor, not in the snow, not on a moving train. That is so while nobody is close by: how somebody walks and when they stop
//! is for the host to say, and whoever bumps into them there is put right by as much as [`super::felt`] measures.

use super::net::*;
use crate::Phase;
use glam::Vec2;
use sev_sim::{Action, Place, RunConfig, Scenario, Stance, World};

/// Nobody has been so near, on the host or on their own phone, in metres and for so long, in seconds: a word of it takes that long to come back.
const CLOSE: f32 = 1.5;
const LATELY: f64 = 0.25;

const PLACES: [Place; 4] = [Place::Fair, Place::Bath, Place::Train, Place::Snow];

/// How far somebody was put right while nobody was close by, and while somebody was.
#[derive(Clone, Default)]
struct Alone {
    now: f64,
    close_at: Option<f64>,
    sum: f32,
    seen: u32,
    checks: [u32; 2],
    worst: [f32; 2],
}

impl Alone {
    fn look(&mut self, me: usize, host: &World, phone: &Phone) {
        self.now += 0.015;
        let close = |w: &World| {
            let at = w.players[me].pos;
            w.pieces.iter().any(|p| p.pos.distance(at) < CLOSE)
        };
        if close(host) || close(phone.world()) {
            self.close_at = Some(self.now);
        }
        let drift = phone.session.drift().unwrap();
        let metres = drift.sum - std::mem::replace(&mut self.sum, drift.sum);
        let checks = drift.checks - std::mem::replace(&mut self.seen, drift.checks);
        let close = self.close_at.is_some_and(|at| self.now - at < LATELY) as usize;
        self.checks[close] += checks;
        self.worst[close] = self.worst[close].max(metres);
    }
}

/// Runs, rolls and jumps all over one place with nobody to hit it. No slashes: those can set things going that hit back.
fn runs_about(place: Place, seed: u64, phones: usize) {
    script(|s| {
        *s = Script {
            harmless: true,
            no_knockdowns: true,
            ..Default::default()
        }
    });
    let wanted = RunConfig {
        seed,
        place,
        ..config(Scenario::Quiet)
    };
    let mut party = Party::new(phones, seed, CALM, wanted);
    party.phones.iter_mut().for_each(|p| p.thumb.idle = true);
    party.play();
    let mut dice = Dice(seed);
    let mut walked = vec![0.0; phones];
    let mut last: Vec<Vec2> = vec![Vec2::ZERO; phones];
    let (mut rolls, mut jumps) = (0, 0);
    let mut span = (Vec2::MAX, Vec2::MIN);
    // For each of them: when somebody was close by, and the checks and the worst of them while nobody was and while somebody was.
    let mut alone = vec![Alone::default(); phones];
    while party.phones[0].world().score.seconds() < 27 {
        for (i, phone) in party.phones.iter_mut().enumerate() {
            let angle = dice.unit() as f32 * std::f32::consts::TAU;
            let push = [0.4, 1.0, 1.0][dice.below(3)];
            phone.thumb.hold = Some(Vec2::from_angle(angle) * push);
            phone.thumb.tap = [None, Some(Action::Roll), Some(Action::Jump)][dice.below(3)];
            rolls += (i > 0 && phone.thumb.tap == Some(Action::Roll)) as u32;
            jumps += (i > 0 && phone.thumb.tap == Some(Action::Jump)) as u32;
        }
        // Long enough to cross the place, or short enough to turn around in a slide.
        let mut left = [0.15, 0.4, 0.9, 1.5][dice.below(4)];
        while left > 0.0 {
            party.pass(0.015);
            left -= 0.015;
            for (i, alone) in alone.iter_mut().enumerate().skip(1) {
                alone.look(i, party.phones[0].world(), &party.phones[i]);
            }
        }
        for i in 1..phones {
            let me = &party.phones[i].world().players[i];
            walked[i] += me.pos.distance(last[i]);
            last[i] = me.pos;
            span = (span.0.min(me.pos), span.1.max(me.pos));
        }
        assert!(party.all(|p| *p == Phase::Playing));
    }
    let host = party.phones[0].world();
    assert!(host
        .players
        .iter()
        .all(|p| p.balance > 0 && !matches!(p.stance, Stance::Down { .. })));
    for (i, walked) in walked.into_iter().enumerate().skip(1) {
        let drift = party.phones[i].session.drift().unwrap();
        let [clear, close] = alone[i].checks;
        let [worst, bumped] = alone[i].worst;
        println!(
            "{place:?}, seat {i}: at worst {:.3} mm off in {clear} checks, over {walked:.0} m; {:.0} mm in {close} with somebody close by",
            worst * 1000.0,
            bumped * 1000.0
        );
        assert!(drift.checks > 700 && walked > 60.0);
        assert!(
            clear > 600,
            "{place:?}, seat {i}: hardly ever alone, {clear} checks"
        );
        assert!(worst <= 0.001, "{place:?}, seat {i}: {worst} m off");
    }
    println!(
        "{place:?}: {rolls} rolls, {jumps} jumps, over {}",
        span.1 - span.0
    );
}

#[test]
fn a_guest_is_never_a_millimetre_off_in_any_place() {
    for (i, place) in PLACES.into_iter().enumerate() {
        seeds(700 + 10 * i as u64).for_each(|seed| runs_about(place, seed, 2));
        runs_about(place, 750 + i as u64, 4);
    }
}
