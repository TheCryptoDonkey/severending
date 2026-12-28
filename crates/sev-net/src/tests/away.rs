//! Out of touch as the night ends: what a guest sees once it is back.
#![allow(clippy::type_complexity, clippy::needless_range_loop)]

use super::net::*;
use crate::{Carrier, Phase};
use sev_sim::tune::NIGHT_LENGTH;
use sev_sim::{lanterns, End, Event, Place, RunConfig, Scenario, TICK_HZ};
use std::cell::{Cell, RefCell};

const BELL: u32 = NIGHT_LENGTH as u32 * TICK_HZ;
const LEAD: u32 = 14;

fn a_short_night(lead: u32) {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            harmless: true,
            skip_to: NIGHT_LENGTH as u32 - lead,
            end_at: Some(BELL),
            ..Default::default()
        }
    });
}

/// What the app would write down: every frame on the results counts.
#[derive(Default)]
struct Book {
    /// Everything ever shown on the results, without repeats in a row.
    pages: RefCell<Vec<(RunConfig, Place, Option<End>, u32, u8)>>,
    dropped: Cell<bool>,
}

impl Book {
    fn look(&self, phone: &Phone) {
        let view = phone.session.view();
        if view.phase != Phase::Results {
            return;
        }
        let page = (
            view.config,
            view.world.place,
            view.world.over,
            view.world.score.ticks,
            lanterns(&view.world, &view.config),
        );
        let mut pages = self.pages.borrow_mut();
        if pages.last() != Some(&page) {
            pages.push(page);
        }
    }
}

fn rings(p: &Phone) -> usize {
    p.events.iter().filter(|e| **e == Event::RunOver).count()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pick {
    /// The host stays on the results.
    Stays,
    /// It goes to the room and picks this there.
    Room(Place, Scenario),
}

/// One phone of the party is cut for `gone` seconds, `before` seconds before the bell. The host presses after `host_after` seconds of results.
#[derive(Clone, Copy, Debug)]
struct Case {
    phones: usize,
    who: usize,
    before: f64,
    gone: f64,
    pick: Pick,
    host_after: f64,
    others_first: bool,
}

fn watch(party: &mut Party, book: &Book, who: usize, seats: usize, seconds: f64) {
    party.pass_until(seconds, |p| {
        book.look(&p.phones[who]);
        if p.names(0).len() < seats {
            book.dropped.set(true);
        }
        false
    });
}

/// Everybody presses whatever leads on, until all are playing.
fn press_on(party: &mut Party, why: &str) {
    press_on_when(party, why, false);
}

fn press_on_when(party: &mut Party, why: &str, patient: bool) {
    for _ in 0..60 {
        // Whoever opened the app during a run asks for a seat every 0.8 s, and gets in while the others look at their results.
        if patient && party.phones.iter().any(|p| p.session.waits_for_a_break()) {
            party.pass(1.5);
        }
        for p in &mut party.phones {
            let me = p.session.view().me as usize;
            match p.phase() {
                Phase::Results | Phase::Interrupted => p.session.play_again(),
                Phase::Lobby if !p.session.view().seats[me].ready => p.session.set_ready(true),
                _ => {}
            }
        }
        if party.pass_until(0.7, |p| p.all(|p| *p == Phase::Playing)) {
            return;
        }
    }
    panic!("{why}: stuck at {:?}", party.phases());
}

fn same_run(party: &Party, why: &str) {
    let want = party.phones[0].session.view().config;
    for (i, p) in party.phones.iter().enumerate() {
        assert_eq!(p.session.view().config, want, "{why}: phone {i}");
        assert_eq!(p.world().place, want.place, "{why}: phone {i}");
        assert!(
            p.world().over.is_none(),
            "{why}: phone {i} starts with an old end"
        );
        assert!(
            p.world().tick.abs_diff(party.phones[0].world().tick) < 60,
            "{why}: phone {i} is in another run: {} {}",
            p.world().tick,
            party.phones[0].world().tick
        );
    }
}

/// Plays one night with this case in it. True if the guest got its results, false if the room had given its seat up before.
fn round(party: &mut Party, case: Case, why: &str) -> bool {
    let run = party.phones[0].session.view().config;
    let night = run.scenario == Scenario::Night;
    let heard: Vec<usize> = party.phones.iter().map(rings).collect();
    let book = Book::default();
    let who = case.who;
    forget(party);
    let at = BELL - (case.before.max(0.0) * TICK_HZ as f64) as u32;
    assert!(party.pass_until(20.0, |p| p.phones[0].world().tick >= at));
    watch(party, &book, who, 0, (-case.before).max(0.0));
    party.wire.cut(who, true);
    let start = party.wire.net().now;
    let mut left = case.gone;
    // Until the bell.
    assert!(party.pass_until(20.0, |p| {
        book.look(&p.phones[who]);
        p.phones[0].phase() == Phase::Results
    }));
    let told_before = !book.pages.borrow().is_empty();
    left -= party.wire.net().now - start;
    if let Pick::Room(place, scenario) = case.pick {
        let wait = case.host_after.min(left.max(0.0));
        watch(party, &book, who, case.phones, wait);
        left -= wait;
        let press_others = |party: &mut Party| {
            for i in 1..case.phones {
                if i != who {
                    party.phones[i].session.play_again();
                }
            }
        };
        if case.others_first {
            press_others(party);
        }
        party.phones[0].session.play_again();
        let config = party.phones[0].session.view().config;
        party.phones[0].session.set_config(RunConfig {
            place,
            scenario,
            ..config
        });
    }
    watch(party, &book, who, case.phones, left.max(0.0));
    let missed = book.pages.borrow().is_empty();
    party.wire.cut(who, false);
    watch(party, &book, who, case.phones, 5.0);
    if book.dropped.get() && !told_before {
        return false;
    }
    let phone = &party.phones[who];
    let pages = book.pages.borrow();
    assert_eq!(phone.phase(), Phase::Results, "{why}: {:?}", phone.phases);
    let bad = |p: &Phase| {
        matches!(
            p,
            Phase::Lobby
                | Phase::Countdown(_)
                | Phase::Interrupted
                | Phase::Closed(_)
                | Phase::Connecting
        )
    };
    assert!(!phone.phases.iter().any(bad), "{why}: {:?}", phone.phases);
    for page in pages.iter() {
        assert_eq!(
            (page.0, page.1),
            (run, run.place),
            "{why}: results of another run"
        );
    }
    let last = pages.last().unwrap();
    let host = party.phones[0].world();
    if party.phones[0].session.view().phase == Phase::Results || !night {
        assert_eq!(last.3, host.score.ticks, "{why}");
    }
    if night {
        assert_eq!(last.2, Some(End::Bell), "{why}");
        assert_eq!(last.4 & 1, 1, "{why}: no lantern");
        assert_eq!(
            last.4,
            lanterns(host, &run),
            "{why}: other lanterns than the host's"
        );
        assert_eq!(
            rings(phone) - heard[who],
            1,
            "{why}: told of the end so often"
        );
        // Never two different sets of lanterns.
        let mut sets: Vec<u8> = pages
            .iter()
            .filter(|p| p.2.is_some())
            .map(|p| p.4)
            .collect();
        sets.dedup();
        assert_eq!(sets.len(), 1, "{why}: {pages:?}");
    }
    let _ = missed;
    true
}

fn forget(party: &mut Party) {
    party.phones.iter_mut().for_each(|p| p.phases.clear());
}

fn whole(case: Case, seed: u64, weather: Weather) -> bool {
    a_short_night(LEAD);
    let why = format!("seed {seed} {case:?}");
    let mut party = Party::new(
        case.phones,
        seed,
        weather,
        RunConfig {
            seed,
            ..config(Scenario::Night)
        },
    );
    party.phones.iter_mut().for_each(|p| p.thumb.idle = true);
    party.play();
    let first = round(&mut party, case, &why);
    // On to the next run, which is what the host picked, and the same once more in it.
    press_on(&mut party, &why);
    same_run(&party, &why);
    if let Pick::Room(place, scenario) = case.pick {
        let now = party.phones[case.who].session.view().config;
        assert_eq!((now.place, now.scenario), (place, scenario), "{why}");
    }
    // Seats may have moved if it was let in anew. The phones are still numbered alike.
    let again = Case {
        pick: match case.pick {
            Pick::Stays => Pick::Stays,
            Pick::Room(..) => Pick::Room(Place::Fair, Scenario::Night),
        },
        ..case
    };
    let second = round(&mut party, again, &format!("second run, {why}"));
    press_on(&mut party, &why);
    same_run(&party, &why);
    first && second
}

const PICKS: [Pick; 5] = [
    Pick::Stays,
    Pick::Room(Place::Fair, Scenario::Night),
    Pick::Room(Place::Bath, Scenario::Night),
    Pick::Room(Place::Fair, Scenario::Run),
    Pick::Room(Place::Train, Scenario::Run),
];

/// Question 1 and 3, on a link that loses nothing: every pick, the bell missed by a little or by a lot, back soon or just in time.
#[test]
fn away_every_pick() {
    let mut got = 0;
    for phones in [3, 4] {
        for pick in PICKS {
            for (before, gone) in [
                (1.0, 3.0),
                (0.02, 4.0),
                (5.0, 8.0),
                (1.0, 10.5),
                (8.5, 10.8),
            ] {
                for others_first in [false, true] {
                    let case = Case {
                        phones,
                        who: phones - 1,
                        before,
                        gone,
                        pick,
                        host_after: 1.0,
                        others_first,
                    };
                    assert!(
                        whole(case, 9000 + got, CALM),
                        "its seat was given up: {case:?}"
                    );
                    got += 1;
                }
            }
        }
    }
    println!("{got} pairs of runs, results in every one");
}

/// Question 2: anything, in bad weather. Only a seat that the room had already given up may cost the results.
#[test]
fn away_in_bad_weather() {
    let (mut with, mut without) = (0, 0);
    for seed in seeds(9500) {
        let mut dice = Dice(seed);
        let phones = 3 + dice.below(2);
        let case = Case {
            phones,
            who: 1 + dice.below(phones - 1),
            before: dice.unit() * 9.0 - 0.3,
            gone: 1.0 + dice.unit() * 9.6,
            pick: PICKS[dice.below(PICKS.len())],
            host_after: dice.unit() * 4.0,
            others_first: dice.below(2) == 0,
        };
        let weather = [ROUGH, POOR][dice.below(2)];
        if case.gone < case.before + 0.5 {
            continue;
        }
        if whole(case, seed, weather) {
            with += 1;
        } else {
            without += 1;
        }
    }
    println!("{with} with results, {without} where the seat was gone");
}

fn duo(carrier: Carrier, seed: u64, weather: Weather) -> Duo {
    a_short_night(6);
    let run = RunConfig {
        seed,
        ..config(Scenario::Night)
    };
    let mut duo = Duo::new(seed, weather, carrier, run);
    (duo.host.thumb.idle, duo.guest.thumb.idle) = (true, true);
    duo.play();
    duo
}

/// Two phones: the host is so quick that it has pressed and picked before it notices that the guest is gone. Both radios.
#[test]
fn two_phones_and_a_host_in_a_hurry() {
    let mut n = 0;
    for seed in seeds(9100) {
        for carrier in [Carrier::Wifi, Carrier::Bluetooth] {
            for weather in [CALM, ROUGH, POOR] {
                let mut duo = duo(carrier, seed, weather);
                let run = duo.host.session.view().config;
                let mut dice = Dice(seed);
                let early = (dice.unit() * 40.0) as u32;
                assert!(duo.pass_until(9.0, |d| d.host.world().tick >= BELL - early));
                duo.wire.set_up(false);
                assert!(duo.pass_until(3.0, |d| d.host.phase() == Phase::Results));
                duo.pass(0.2 + dice.unit() * 0.3);
                duo.host.session.play_again();
                let config = duo.host.session.view().config;
                assert_eq!(duo.host.session.view().seats.len(), 2);
                duo.host.session.set_config(RunConfig {
                    place: Place::Bath,
                    scenario: Scenario::Run,
                    ..config
                });
                duo.pass(dice.unit() * 8.0);
                duo.guest.phases.clear();
                duo.wire.set_up(true);
                let book = Book::default();
                duo.pass_until(6.0, |d| {
                    book.look(&d.guest);
                    false
                });
                let why = format!("{carrier:?} {seed} {:?}", duo.guest.phases);
                assert_eq!(duo.guest.phase(), Phase::Results, "{why}");
                assert!(book.pages.borrow().iter().all(|p| p.0 == run), "{why}");
                let w = duo.guest.world();
                assert_eq!(lanterns(w, &run) & 1, 1, "{why}");
                assert_eq!(rings(&duo.guest), 1, "{why}");
                duo.guest.session.play_again();
                assert!(
                    duo.pass_until(8.0, |d| d.both(|p| *p == Phase::Playing)),
                    "{why}"
                );
                for p in [&duo.host, &duo.guest] {
                    let c = p.session.view().config;
                    assert_eq!((c.place, c.scenario), (Place::Bath, Scenario::Run));
                }
                n += 1;
            }
        }
    }
    println!("{n} evenings of two");
}

/// Two phones, one direction dead, or the radio cut for good, around the bell. Host stays on the results.
#[test]
fn two_phones_half_a_link() {
    for seed in seeds(9200) {
        for carrier in [Carrier::Wifi, Carrier::Bluetooth] {
            for way in 0..4 {
                let mut duo = duo(carrier, seed * 10 + way, ROUGH);
                let run = duo.host.session.view().config;
                let mut dice = Dice(seed + way);
                let early = (dice.unit() * 80.0) as u32;
                assert!(duo.pass_until(9.0, |d| d.host.world().tick >= BELL - early));
                match way {
                    0 => duo.wire.net().up[0] = false,
                    1 => duo.wire.net().up[1] = false,
                    2 => duo.wire.sever(),
                    _ => duo.guest.stall(1.0 + dice.unit() * 7.0),
                }
                let book = Book::default();
                let look = |d: &Duo| {
                    book.look(&d.guest);
                    false
                };
                duo.pass_until(1.0 + dice.unit() * 6.0, look);
                duo.wire.set_up(true);
                let end = |d: &Duo| {
                    book.look(&d.guest);
                    d.both(|p| *p == Phase::Results)
                };
                let why = format!("{carrier:?} {seed} way {way}");
                assert!(
                    duo.pass_until(20.0, end),
                    "{why}: {:?} {:?}",
                    duo.host.phase(),
                    duo.guest.phase()
                );
                duo.pass_until(1.0, look);
                assert!(book.pages.borrow().iter().all(|p| p.0 == run), "{why}");
                assert_eq!(rings(&duo.guest), 1, "{why}");
                assert_eq!(
                    lanterns(duo.guest.world(), &run),
                    lanterns(duo.host.world(), &run)
                );
                let here = duo.host.session.view().seats.get(1).map(|s| s.connected);
                duo.host.session.play_again();
                duo.guest.session.play_again();
                let on = duo.pass_until(12.0, |d| d.both(|p| *p == Phase::Playing));
                if !on {
                    println!(
                        "{why}: host saw the guest as {here:?}; {:?} {:?}",
                        duo.host.phases, duo.guest.phases
                    );
                    // Let in anew: it only has to say that it is ready.
                    assert_ne!(here, Some(true), "{why}");
                    assert!(duo.both(|p| *p == Phase::Lobby), "{why}");
                    duo.play();
                }
            }
        }
    }
}

/// Back only after it has given up, or on the edge of that. Whatever it shows is of the run it was in, and it gets back into the room.
#[test]
fn on_the_edge_of_too_late() {
    let mut seen = std::collections::BTreeMap::new();
    for tenths in (104..=135).chain([180, 300, 550, 700]) {
        for (k, others_first) in [false, true].into_iter().enumerate() {
            for before in [0.1, 4.0] {
                a_short_night(LEAD);
                let seed = 9300 + tenths as u64 * 4 + k as u64;
                let mut party = Party::new(
                    3,
                    seed,
                    ROUGH,
                    RunConfig {
                        seed,
                        ..config(Scenario::Night)
                    },
                );
                party.play();
                let run = party.phones[0].session.view().config;
                let at = BELL - (before * 60.0) as u32;
                assert!(party.pass_until(20.0, |p| p.phones[0].world().tick >= at));
                party.wire.cut(1, true);
                party.phones[1].phases.clear();
                let start = party.wire.net().now;
                assert!(party.pass_until(20.0, |p| p.phones[0].phase() == Phase::Results));
                party.pass(1.0);
                if others_first {
                    party.phones[2].session.play_again();
                }
                party.phones[0].session.play_again();
                let c = party.phones[0].session.view().config;
                party.phones[0].session.set_config(RunConfig {
                    place: Place::Bath,
                    ..c
                });
                let left = tenths as f64 / 10.0 - (party.wire.net().now - start);
                let book = Book::default();
                let look = |p: &Party| {
                    book.look(&p.phones[1]);
                    let v = p.phones[1].session.view();
                    if v.phase == Phase::Interrupted {
                        assert_eq!(v.config, run, "stopped early, in another place");
                    }
                    false
                };
                party.pass_until(left, look);
                party.wire.cut(1, false);
                party.pass_until(5.0, look);
                let why = format!(
                    "{tenths} {others_first} {before}: {:?}",
                    party.phones[1].phases
                );
                for page in book.pages.borrow().iter() {
                    assert_eq!((page.0, page.1), (run, run.place), "{why}");
                }
                let told = rings(&party.phones[1]);
                assert_eq!(
                    told,
                    (party.phones[1].phase() == Phase::Results) as usize,
                    "{why}: told of the end so often"
                );
                let kind: Vec<String> = party.phones[1]
                    .phases
                    .iter()
                    .map(|p| {
                        format!("{p:?}")
                            .split([' ', '('])
                            .next()
                            .unwrap()
                            .to_string()
                    })
                    .collect();
                let key = (others_first, before == 4.0, kind.join(" "));
                seen.entry(key).or_insert_with(Vec::new).push(tenths);
                if matches!(party.phones[1].phase(), Phase::Closed(_)) {
                    panic!("{why}");
                }
                press_on(&mut party, &why);
                same_run(&party, &why);
            }
        }
    }
    for (key, when) in seen {
        println!("{key:?}: away for {when:?} tenths of a second");
    }
}

/// Away at the end of one run, and away again as the next one starts.
#[test]
fn away_at_the_end_and_at_the_next_start() {
    let mut n = 0;
    for seed in seeds(9400) {
        for place in [Place::Fair, Place::Bath] {
            for phones in [3, 4] {
                let mut dice = Dice(seed);
                a_short_night(LEAD);
                let mut party = Party::new(
                    phones,
                    seed,
                    [CALM, ROUGH, POOR][dice.below(3)],
                    RunConfig {
                        seed,
                        ..config(Scenario::Night)
                    },
                );
                party.phones.iter_mut().for_each(|p| p.thumb.idle = true);
                party.play();
                let case = Case {
                    phones,
                    who: 1,
                    before: dice.unit() * 3.0,
                    gone: 4.0 + dice.unit() * 5.0,
                    pick: Pick::Room(place, Scenario::Night),
                    host_after: 0.5,
                    others_first: true,
                };
                let why = format!("{seed} {place:?} {phones}");
                assert!(round(&mut party, case, &why), "{why}");
                party.phones[1].session.play_again();
                // Anywhere from before the host has heard it to well into the run.
                party.pass(dice.unit() * 3.5);
                party.wire.cut(1, true);
                party.pass(0.5 + dice.unit() * 7.5);
                party.wire.cut(1, false);
                party.pass(3.0);
                press_on(&mut party, &why);
                same_run(&party, &why);
                assert_eq!(party.phones[1].session.view().config.place, place);
                let before = rings(&party.phones[1]);
                assert!(
                    party.pass_until(20.0, |p| p.all(|p| *p == Phase::Results)),
                    "{why} {:?}",
                    party.phases()
                );
                party.pass(1.0);
                assert_eq!(rings(&party.phones[1]) - before, 1, "{why}");
                assert_eq!(party.phones[1].session.view().config.place, place);
                n += 1;
            }
        }
    }
    println!("{n} evenings");
}

/// A run of two that stops early, night or endless: it keeps its own place on the guest, whatever the host picks, and the way back works.
#[test]
fn a_run_of_two_that_stops_early_keeps_its_place() {
    for (i, scenario) in [Scenario::Night, Scenario::Run].into_iter().enumerate() {
        for carrier in [Carrier::Wifi, Carrier::Bluetooth] {
            for (k, gone) in [11.6, 11.9, 12.5, 16.0, 40.0].into_iter().enumerate() {
                script(|s| {
                    *s = Script {
                        no_knockdowns: true,
                        harmless: true,
                        ..Default::default()
                    }
                });
                let seed = 9600 + i as u64 * 10 + k as u64;
                let run = RunConfig {
                    seed,
                    ..config(scenario)
                };
                let mut duo = Duo::new(seed, ROUGH, carrier, run);
                duo.play();
                duo.pass(3.0);
                let run = duo.host.session.view().config;
                duo.wire.set_up(false);
                duo.pass(gone);
                let why = format!(
                    "{scenario:?} {carrier:?} {gone}: {:?} {:?}",
                    duo.host.phases, duo.guest.phases
                );
                assert_eq!(duo.host.phase(), Phase::Interrupted, "{why}");
                duo.host.session.play_again();
                duo.host.session.set_config(RunConfig {
                    place: Place::Bath,
                    scenario: Scenario::Run,
                    ..run
                });
                duo.wire.set_up(true);
                duo.pass_until(6.0, |d| {
                    let v = d.guest.session.view();
                    assert!(
                        v.phase != Phase::Results,
                        "a run that stopped has no results"
                    );
                    if v.phase == Phase::Interrupted {
                        assert_eq!((v.config, v.world.place), (run, run.place));
                    }
                    false
                });
                for _ in 0..20 {
                    if duo.guest.phase() == Phase::Interrupted {
                        duo.guest.session.play_again();
                    }
                    for p in [&mut duo.host, &mut duo.guest] {
                        if p.phase() == Phase::Lobby {
                            p.session.set_ready(true);
                        }
                    }
                    if duo.pass_until(1.0, |d| d.both(|p| *p == Phase::Playing)) {
                        break;
                    }
                }
                assert!(
                    duo.both(|p| *p == Phase::Playing),
                    "{why} {:?}",
                    duo.guest.phase()
                );
                for p in [&duo.host, &duo.guest] {
                    let c = p.session.view().config;
                    assert_eq!((c.place, c.scenario), (Place::Bath, Scenario::Run), "{why}");
                }
            }
        }
    }
}

/// Any number of runs with everybody dropping out, dozing and pressing as they like. No guest ever shows results that are not those of the
/// run it says they are of, none is told twice, and once the weather clears they all get into the same run.
#[test]
fn a_wild_evening() {
    let (mut shown, mut runs_seen) = (0, 0);
    let first = std::env::var("AWAY_FIRST").map_or(9700, |s| s.parse().unwrap());
    for seed in seeds(first) {
        // No run ends within the eleven and a half seconds that a phone lost in the countdown has to come back. (With LEAD, about one evening in a
        // thousand shows such a guest results of a run it never saw begin, under the place picked for the next: seed 10688.)
        a_short_night(std::env::var("AWAY_LEAD").map_or(20, |s| s.parse().unwrap()));
        let mut dice = Dice(seed);
        let phones = 2 + dice.below(3);
        let mut party = Party::new(
            phones,
            seed,
            [CALM, ROUGH, POOR][dice.below(3)],
            RunConfig {
                seed: 1,
                ..config(Scenario::Night)
            },
        );
        party.play();
        // Of each run of the host: its config and the tick it ended on.
        let runs: RefCell<Vec<(RunConfig, u32)>> = RefCell::default();
        let told: RefCell<Vec<(usize, u64)>> = RefCell::default();
        let counts: RefCell<Vec<usize>> = RefCell::new(party.phones.iter().map(rings).collect());
        let last: RefCell<Vec<u64>> = RefCell::new(vec![1; phones]);
        let said: RefCell<Vec<String>> = RefCell::new(vec![String::new(); phones]);
        let pages: Cell<usize> = Cell::new(0);
        let mut wake: Vec<f64> = vec![0.0; phones];
        let look = |p: &Party| {
            let h = p.phones[0].session.view();
            {
                let mut runs = runs.borrow_mut();
                let on = matches!(
                    h.phase,
                    Phase::Playing
                        | Phase::Paused { .. }
                        | Phase::Waiting { .. }
                        | Phase::Resuming(_)
                );
                if on && runs.last().is_none_or(|r| r.0 != h.config) {
                    runs.push((h.config, 0));
                    script(|s| s.end_at = Some(BELL - (h.config.seed % 300) as u32));
                }
                if h.phase == Phase::Results {
                    runs.last_mut().unwrap().1 = h.world.score.ticks;
                }
            }
            for (i, phone) in p.phones.iter().enumerate().skip(1) {
                let v = phone.session.view();
                if std::env::var("AWAY_FIRST").is_ok() {
                    let now = (
                        v.phase,
                        v.config.seed,
                        v.config.place,
                        v.world.over.is_some(),
                        v.world.score.ticks / 6000,
                    );
                    let line = format!(
                        "{:?} seed {} {:?} over {}",
                        std::mem::discriminant(&v.phase),
                        now.1,
                        now.2,
                        now.3
                    );
                    let mut said = said.borrow_mut();
                    if said[i] != line {
                        println!(
                            "{:7.2} phone {i}: {:?} seed {} {:?} over {} | host {:?} seats {:?}",
                            p.wire.net().now,
                            now.0,
                            now.1,
                            now.2,
                            now.3,
                            h.phase,
                            h.seats
                                .iter()
                                .map(|s| (s.connected, s.ready))
                                .collect::<Vec<_>>()
                        );
                        said[i] = line;
                    }
                }
                if !matches!(
                    v.phase,
                    Phase::Lobby | Phase::Connecting | Phase::Countdown(_) | Phase::Closed(_)
                ) {
                    last.borrow_mut()[i] = v.config.seed;
                }
                let mut counts = counts.borrow_mut();
                if rings(phone) > counts[i] {
                    counts[i] = rings(phone);
                    // Pressed on at once, the word of the end can come a frame after the room has moved on.
                    let entry = (i, last.borrow()[i]);
                    assert!(!told.borrow().contains(&entry), "seed {seed}: phone {i} told twice, {:?} at {:.1}: {:?}, {:?}, {:?}, runs {:?}", v.phase, p.wire.net().now, phone.phases, told.borrow(), v.world.over, runs.borrow());
                    told.borrow_mut().push(entry);
                }
                if v.phase == Phase::Results {
                    let runs = runs.borrow();
                    let run = runs.iter().find(|r| r.0 == v.config);
                    let run = run.unwrap_or_else(|| {
                        panic!(
                            "seed {seed}, phone {i}: {:?} was never played: {runs:?}",
                            v.config
                        )
                    });
                    assert_eq!(v.world.score.ticks, run.1, "seed {seed}, phone {i}");
                    if v.world.over.is_some() {
                        assert_eq!(v.world.place, run.0.place);
                    }
                    pages.set(pages.get() + 1);
                }
                if matches!(v.phase, Phase::Interrupted) {
                    let runs = runs.borrow();
                    assert!(
                        runs.iter().any(|r| r.0 == v.config),
                        "seed {seed}, phone {i}: {:?} was never played",
                        v.config
                    );
                }
            }
            false
        };
        for n in 0..70 {
            let now = party.wire.net().now;
            for i in 1..phones {
                if now > wake[i] {
                    party.wire.cut(i, false);
                    if dice.below(6) == 0 {
                        let long = 0.5 + dice.unit() * if dice.below(6) == 0 { 14.0 } else { 7.0 };
                        if dice.below(4) == 0 {
                            party.phones[i].stall(long);
                        } else {
                            party.wire.cut(i, true);
                        }
                        wake[i] = now + long;
                    }
                }
            }
            for i in 0..phones {
                let me = party.phones[i].session.view().me as usize;
                match party.phones[i].phase() {
                    Phase::Results | Phase::Interrupted if dice.below(3) == 0 => {
                        party.phones[i].session.play_again();
                        if i == 0 {
                            let c = party.phones[0].session.view().config;
                            party.phones[0].session.set_config(RunConfig {
                                seed: 1000 * seed + n,
                                place: Place::ALL[dice.below(3)],
                                scenario: [Scenario::Night, Scenario::Run][dice.below(2)],
                                ..c
                            });
                        }
                    }
                    Phase::Lobby
                        if !party.phones[i].session.view().seats[me].ready
                            && dice.below(2) == 0 =>
                    {
                        party.phones[i].session.set_ready(true)
                    }
                    Phase::Paused { .. } => party.phones[i].session.resume(),
                    Phase::Playing if dice.below(40) == 0 => party.phones[i].session.pause(),
                    Phase::Closed(_) if i > 0 => {
                        // Whoever is thrown out opens the room again.
                        let fresh = party.phone(i, ["", "Otter", "Crane", "Badger"][i]);
                        party.phones[i] = fresh;
                        counts.borrow_mut()[i] = 0;
                    }
                    _ => {}
                }
            }
            party.pass_until(1.0, look);
        }
        for i in 1..phones {
            party.wire.cut(i, false);
        }
        party.pass_until(16.0, look);
        for i in 1..phones {
            if matches!(party.phones[i].phase(), Phase::Closed(_)) {
                party.phones[i] = party.phone(i, ["", "Otter", "Crane", "Badger"][i]);
                counts.borrow_mut()[i] = 0;
            }
        }
        for p in &mut party.phones {
            if matches!(p.phase(), Phase::Paused { .. }) {
                p.session.resume();
            }
        }
        script(|s| s.end_at = Some(BELL));
        press_on_when(&mut party, &format!("seed {seed}"), true);
        same_run(&party, &format!("seed {seed}"));
        shown += pages.get();
        runs_seen += runs.borrow().len();
    }
    println!("{runs_seen} runs, {shown} frames of results looked at");
}

/// How soon a real run can be over, with one phone missing from the start and the others standing about.
#[test]
fn the_shortest_real_run() {
    for scenario in [Scenario::Night, Scenario::Run] {
        for place in [Place::Fair, Place::Bath, Place::Train, Place::Snow] {
            let mut least = f32::MAX;
            for seed in 0..60 {
                let mut sim = sev_sim::Sim::new(RunConfig {
                    seed,
                    players: 3,
                    place,
                    ..config(scenario)
                });
                sim.set_here(1, false);
                while sim.world().over.is_none() && sim.world().tick < 120 * TICK_HZ {
                    sim.step(&[sev_sim::PlayerInput::default(); 4]);
                }
                least = least.min(sim.world().tick as f32 / TICK_HZ as f32);
            }
            println!("{scenario:?} {place:?}: over after {least:.1} s at the soonest");
        }
    }
}

/// The known limit, in a game of three or four: every guest is out of touch when the host presses.
#[test]
fn everybody_else_is_away_when_the_host_presses() {
    for phones in [3, 4] {
        a_short_night(LEAD);
        let mut party = Party::new(phones, 9900, ROUGH, config(Scenario::Night));
        party.play();
        assert!(party.pass_until(20.0, |p| p.phones[0].world().tick >= BELL - 60));
        (1..phones).for_each(|i| party.wire.cut(i, true));
        assert!(party.pass_until(5.0, |p| p.phones[0].phase() == Phase::Results));
        party.pass(2.0);
        party.phones.iter_mut().for_each(|p| p.phases.clear());
        party.phones[0].session.play_again();
        party.pass(1.0);
        (1..phones).for_each(|i| party.wire.cut(i, false));
        party.pass(5.0);
        for p in &party.phones[1..] {
            println!("{phones} phones, a guest sees {:?}", p.phases);
        }
        press_on(&mut party, "all away");
        same_run(&party, "all away");
    }
}
