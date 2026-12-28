//! Whose a seat is: nobody has two, nobody takes one that is somebody's, whatever they say and whenever they say it.

use super::net::*;
use crate::wire::{read_challenge, ToHost};
use crate::{Closed, Phase};
use sev_sim::Scenario;

fn peaceful() {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            ..Default::default()
        }
    });
}

/// The same phone once more, over another link, with what it knew before.
fn again(party: &Party, crow: &Crow, phone: usize, attempt: u32) -> Crow {
    let mut hello = crow.hello.clone();
    hello.attempt = attempt - 1;
    let mut next = Crow::with(&party.wire, phone, hello);
    next.token = crow.token;
    next
}

fn joins(party: &Party) -> Vec<u64> {
    party.phones[0].session.host_for_tests().join_ids()
}

/// A phone whose seat has lapsed asks twice before it hears anything, in either order: it gets one seat, is never turned away, and what it knew of the
/// old seat is worth nothing afterwards.
#[test]
fn whoever_asks_twice_has_one_seat() {
    peaceful();
    for (seed, turned) in [(901, false), (902, true)] {
        let mut party = Party::new(3, seed, CALM, config(Scenario::Run));
        let crow = Crow::joins(&mut party, 5);
        assert_eq!(joins(&party).len(), 3);
        party.pass(13.0);
        assert_eq!(joins(&party).len(), 2, "its seat has lapsed");
        let old = crow.token;
        let mut asks = [2, 3].map(|n| again(&party, &crow, 8, crow.hello.attempt + n));
        if turned {
            asks.reverse();
        }
        asks.iter_mut().for_each(Crow::knock);
        for _ in 0..40 {
            asks.iter_mut().for_each(Crow::hears);
            party.pass(0.02);
        }
        assert!(
            asks.iter().all(|c| c.refused.is_none()),
            "turned away for good"
        );
        assert_eq!(joins(&party).iter().filter(|j| **j == 5).count(), 1);
        assert!(asks.iter().any(|c| c.seated && c.token != old));
        // With the token of the old seat nobody gets in any more.
        let mut late = again(&party, &crow, 9, 50);
        late.token = old;
        late.knock();
        late.lives(&mut party, 0.5);
        assert!(!late.seated && late.refused == Some(Some(Closed::RoomFull)));
        assert_eq!(party.names(0).len(), 4);
    }
}

/// Somebody who has heard the hello of a phone on its way in, and asks from another address before that phone has confirmed its seat.
#[test]
fn whoever_overhears_a_hello_does_not_get_the_seat() {
    peaceful();
    let mut taken = Vec::new();
    for knows_the_room in [false, true] {
        let mut party = Party::new(2, 910, CALM, config(Scenario::Run));
        let slow = Weather {
            latency: 0.3,
            ..CALM
        };
        party.wire.net().special.push((2, slow));
        let victim = party.knock();
        assert!(party.pass_until(5.0, |p| p.names(0).len() == 3));
        let join = joins(&party)[1];
        let room = party.phones[0].session.host_for_tests().room();
        let mut thief = Crow::new(&party.wire, 9, join);
        thief.hello.back = knows_the_room.then_some(room);
        thief.token = knows_the_room.then_some([7; 16]);
        thief.hello.attempt = 1000;
        thief.knock();
        thief.lives(&mut party, 6.0);
        let is = party.phones[victim].phase();
        println!(
            "knows the room: {knows_the_room}; the thief sits: {}, the phone is {is:?}",
            thief.seated
        );
        if thief.seated || is != Phase::Lobby {
            taken.push(knows_the_room);
        }
    }
    assert!(taken.is_empty(), "taken: {taken:?}");
}

/// In every stage a phone whose seat is not confirmed asks again and again, with every kind of claim: one seat, nobody else's, and the others play on.
#[test]
fn an_unconfirmed_seat_is_the_same_one_in_every_stage() {
    peaceful();
    for stage in 0..5 {
        let mut party = Party::new(3, 920 + stage, CALM, config(Scenario::Run));
        // In on one packet with its number, and ready: it confirms nothing.
        let mut crow = Crow::new(&party.wire, 8, 5);
        crow.knock();
        party.pass(0.05);
        while let Some(packet) = crow.link.recv() {
            if let Some((_, number)) = read_challenge(&packet) {
                crow.hello.echo = Some(number);
            }
        }
        crow.starts_over();
        crow.says(ToHost::Ready(true));
        crow.speak();
        party.pass(0.05);
        assert_eq!(joins(&party).len(), 3);
        if stage > 0 {
            party.all_ready();
            party.pass(if stage == 1 { 0.3 } else { 0.05 });
        }
        let keep = |crow: &mut Crow, party: &mut Party, seconds: f64| {
            for _ in 0..(seconds * 20.0) as u32 {
                crow.speak();
                party.pass(0.05);
            }
        };
        if stage > 1 {
            keep(&mut crow, &mut party, 4.0);
        }
        if stage == 3 {
            party.phones[1].session.pause();
            keep(&mut crow, &mut party, 0.5);
        }
        let others = joins(&party)[..2].to_vec();
        let room = party.phones[0].session.host_for_tests().room();
        for n in 0..60u32 {
            let mut hello = crow.hello.clone();
            hello.attempt = crow.hello.attempt + n;
            hello.back = [None, Some(room), Some(9)][n as usize % 3];
            hello.gave_up = stage == 4 && n == 30;
            let mut next = Crow::with(&party.wire, 8, hello);
            next.token = (n % 2 == 0).then_some([n as u8; 16]);
            next.knock();
            party.pass(0.05);
            let now = joins(&party);
            assert!(now[..2] == others && now.len() <= 3, "{stage} {n}: {now:?}");
        }
        party.pass(3.0);
        for i in 0..3 {
            let phase = party.phones[i].phase();
            assert!(
                !matches!(phase, Phase::Closed(_) | Phase::Connecting),
                "{stage}: {i} {phase:?}"
            );
        }
        if stage == 2 {
            assert!(party.phones[..3]
                .iter()
                .all(|p| p.phase() == Phase::Playing));
        }
    }
}

/// Evenings with three honest phones that are out of range now and then, and strangers who knock, sit down, leave, start over, claim to come back, and
/// press everything, from addresses of their own and from one they share with an honest phone. Nobody honest loses a seat that is still theirs, nobody
/// has two, and in the end the three play.
/// `SEV_NET_SEEDS` for more.
#[test]
fn strangers_take_no_seat_that_is_somebodys() {
    let (mut sat, mut cuts, mut runs) = (0, 0, 0);
    for seed in seeds(9300) {
        peaceful();
        let mut dice = Dice(seed);
        let weather = [CALM, ROUGH][dice.below(2)];
        let mut party = Party::new(3, seed, weather, config(Scenario::Run));
        let honest = joins(&party);
        let room = party.phones[0].session.host_for_tests().room();
        let mut crows: Vec<Crow> = Vec::new();
        let mut next = 1000;
        let mut back_at = [0.0f64; 3];
        for step in 0..220 {
            let why = format!("seed {seed}, step {step}");
            let now = party.wire.net().now;
            match dice.below(12) {
                0..=2 => {
                    next += 1;
                    let phone = [6, 7, 8, 9, 1][dice.below(5)];
                    if phone == 1 && back_at[1] > 0.0 {
                        continue;
                    }
                    let mut crow = Crow::new(&party.wire, phone, next);
                    crow.hello.attempt = [0, 7, u32::MAX - 1000][dice.below(3)];
                    crow.hello.back = [None, Some(room), Some(next)][dice.below(3)];
                    crow.token = [None, Some([next as u8; 16])][dice.below(2)];
                    crow.echoes = dice.below(5) > 0;
                    crow.hello.gave_up = dice.below(4) == 0;
                    crow.knock();
                    crows.push(crow);
                    if crows.len() > 6 {
                        crows.remove(0);
                    }
                }
                3..=5 if !crows.is_empty() => {
                    let i = dice.below(crows.len());
                    let what = dice.below(7);
                    let crow = &mut crows[i];
                    match what {
                        0 if crow.hello.attempt < u32::MAX => crow.starts_over(),
                        1 | 2 => crow.says(ToHost::Ready(true)),
                        3 => crow.says(ToHost::Pause),
                        4 => crow.says(ToHost::Again),
                        5 => crow.says(ToHost::Bye),
                        _ => crow.says(ToHost::Resume),
                    }
                    crow.speak();
                }
                6 => {
                    let who = 1 + dice.below(2);
                    if back_at[who] == 0.0 {
                        cuts += 1;
                        party.wire.cut(who, true);
                        back_at[who] = now + 0.3 + dice.unit() * 4.5;
                    }
                }
                7 => party.all_ready(),
                8 => {
                    party.phones[0].session.resume();
                    party.phones.iter_mut().for_each(|p| p.session.play_again());
                }
                9 | 10 => {
                    let strange = joins(&party).iter().rposition(|j| !honest.contains(j));
                    if let Some(seat) = strange {
                        party.phones[0].session.remove(seat as u8 + 1);
                    }
                }
                _ => {}
            }
            for (who, at) in back_at.iter_mut().enumerate() {
                if *at > 0.0 && now >= *at {
                    party.wire.cut(who, false);
                    *at = 0.0;
                }
            }
            if dice.below(3) > 0 {
                crows.iter_mut().for_each(Crow::hears);
            }
            party.pass(0.02 + dice.unit() * 0.4);
            let all = joins(&party);
            assert!(all.len() <= 3, "{why}");
            sat += (all.len() > 2) as u32;
            for join in &honest {
                assert_eq!(
                    all.iter().filter(|j| *j == join).count(),
                    1,
                    "{why}: {all:?} of {honest:?}"
                );
            }
            for phone in &party.phones {
                let phase = phone.phase();
                assert!(!matches!(phase, Phase::Closed(_)), "{why}: {phase:?}");
            }
            runs += (party.phones[0].phase() == Phase::Playing) as u32;
        }
        [1, 2].iter().for_each(|i| party.wire.cut(*i, false));
        crows.clear();
        let mut done = false;
        for _ in 0..60 {
            party.pass(1.0);
            let host = &mut party.phones[0].session;
            host.resume();
            let strange = joins(&party).iter().rposition(|j| !honest.contains(j));
            if let Some(seat) = strange {
                party.phones[0].session.remove(seat as u8 + 1);
            }
            party.all_ready();
            party.phones.iter_mut().for_each(|p| p.session.play_again());
            done = party.all(|p| *p == Phase::Playing);
            if done {
                break;
            }
        }
        assert!(
            done,
            "seed {seed}: {:?} {:?}",
            party.phases(),
            joins(&party)
        );
    }
    println!(
        "a stranger sat there in {sat} looks, {cuts} times out of range, playing in {runs} looks"
    );
    assert!(sat > 0 && cuts > 0 && runs > 0);
}
