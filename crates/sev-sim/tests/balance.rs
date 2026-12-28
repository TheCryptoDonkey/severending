//! Whole nights played by bots, in the fair and the Bathhouse with one to four. How many are lasted, and what hurts, is told and not judged: that is
//! balanced later, all at once. Judged is that somebody comes while there is room, and that there are never too many.
//! `--test balance -- --test-threads 1 --nocapture` prints the numbers, SEV_NIGHTS=300 for good ones.

mod common;
use common::*;
use sev_sim::bot::Bot;
use sev_sim::tune::*;
use sev_sim::*;

#[derive(Default)]
struct Night {
    lasted: bool,
    secs: f32,
    /// From act 1 on: the longest wait for anybody to come in while there is room.
    wait: f32,
    /// The longest wait of all, room or not.
    dry: f32,
    /// Mark 8: nobody new on their feet, and nobody at all there.
    waits: Waits,
    pieces: usize,
    crumbled: usize,
}

fn night(place: Place, players: u8, seed: u64) -> Night {
    let mut s = Sim::new(RunConfig { seed, players, scenario: Scenario::Night, place, ..RunConfig::default() });
    let mut bots: Vec<Bot> = (0..players as usize).map(|k| Bot::new(k, seed * 2 + k as u64, 20)).collect();
    let mut n = Night::default();
    let (mut came, mut full, mut waiting) = (0.0f32, 0.0f32, Waiting::default());
    while s.world().over.is_none() {
        let inputs: Vec<PlayerInput> = bots.iter_mut().map(|b| b.input(s.world())).collect();
        s.step(&inputs);
        check_world(&s);
        let now = s.world().score.ticks as f32 * DT;
        if s.events().iter().any(|e| matches!(e, Event::Arrive { .. })) {
            came = now;
        }
        n.crumbled += s.events().iter().filter(|e| matches!(e, Event::Crumbled { .. })).count();
        let waits = waiting.see(&s);
        if waits.full {
            full = now;
        }
        if now >= ACTS[1] {
            n.wait = n.wait.max(now - came.max(full));
            n.dry = n.dry.max(now - came);
            n.waits.most(waits);
        }
        n.pieces = n.pieces.max(s.world().pieces.len());
    }
    (n.lasted, n.secs) = (s.world().over == Some(End::Bell), s.world().score.ticks as f32 * DT);
    n
}

/// The same forty nights for every test that asks about them.
fn nights(place: Place, players: u8) -> &'static [Night] {
    static PLAYED: [std::sync::OnceLock<Vec<Night>>; 8] = [const { std::sync::OnceLock::new() }; 8];
    PLAYED[(place == Place::Bath) as usize * 4 + players as usize - 1].get_or_init(|| play_nights(place, players))
}

fn play_nights(place: Place, players: u8) -> Vec<Night> {
    let many: u64 = std::env::var("SEV_NIGHTS").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
    let seeds: Vec<u64> = (0..many).collect();
    side_by_side(&seeds, |seed| night(place, players, seed))
}

fn case(place: Place, players: u8) {
    let runs = nights(place, players);
    let lasted = runs.iter().filter(|r| r.lasted).count();
    let most = |of: fn(&Night) -> f32| runs.iter().map(of).fold(0.0, f32::max);
    let (wait, dry) = (most(|r| r.wait), most(|r| r.dry));
    let mut waits = Waits::default();
    runs.iter().for_each(|r| waits.most(r.waits));
    let crumbled = runs.iter().map(|r| r.crumbled).sum::<usize>() as f32;
    let secs = runs.iter().map(|r| r.secs).sum::<f32>();
    println!(
        "{place:?} {players}: {lasted} of {} lasted, {:.0} s on average; longest wait {wait:.1} s ({dry:.1} with no room), {} pieces, {:.2} crumbled a minute; {waits:.1?}",
        runs.len(),
        secs / runs.len() as f32,
        most(|r| r.pieces as f32),
        crumbled * 60.0 / secs
    );
    assert!(wait <= 15.0, "{place:?} with {players}: a wait of {wait} s with room for more");
    // Mark 8 of `home.md`.
    assert!(waits.new <= 20.0, "{place:?} with {players}: nobody new on their feet for {} s", waits.new);
    assert!(waits.bare <= 5.0, "{place:?} with {players}: nobody on their feet for {} s", waits.bare);
}

/// Mark 10 of `foundation.md`: under one a minute goes to dust for each samurai there is.
fn hardly_anything_crumbles(with: &[(Place, u8)]) {
    let mut many = Vec::new();
    for &(place, players) in with {
        let runs = nights(place, players);
        let (crumbled, secs) = runs.iter().fold((0, 0.0), |a, r| (a.0 + r.crumbled, a.1 + r.secs));
        let each = crumbled as f32 * 60.0 / secs / players as f32;
        println!("{place:?} {players}: {each:.2} a minute for each");
        if each >= 1.0 {
            many.push(format!("{place:?} with {players}: {each:.2} a minute for each"));
        }
    }
    assert!(many.is_empty(), "{many:?}");
}

#[test]
fn hardly_anything_crumbles_with_any_number() {
    let with: Vec<_> = [Place::Fair, Place::Bath].into_iter().flat_map(|place| (1..=4u8).map(move |players| (place, players))).collect();
    hardly_anything_crumbles(&with);
}

#[test]
fn fair_1() {
    case(Place::Fair, 1);
}
#[test]
fn fair_2() {
    case(Place::Fair, 2);
}
#[test]
fn fair_3() {
    case(Place::Fair, 3);
}
#[test]
fn fair_4() {
    case(Place::Fair, 4);
}
#[test]
fn bath_1() {
    case(Place::Bath, 1);
}
#[test]
fn bath_2() {
    case(Place::Bath, 2);
}
#[test]
fn bath_3() {
    case(Place::Bath, 3);
}
#[test]
fn bath_4() {
    case(Place::Bath, 4);
}
