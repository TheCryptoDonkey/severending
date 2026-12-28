//! Who gets into a room, who does not, and who is shown out.

use super::net::*;
use super::party::{forget_phases, four_playing, never_stopped, seats_make_sense};
use crate::session::Session;
use crate::wire::{read_challenge, read_refusal, Hello, ToHost, MAGIC, PROTOCOL};
use crate::{Carrier, Closed, Phase};
use sev_sim::{RunConfig, Scenario, Stance};

const ALL: [&str; 4] = ["Heron", "Otter", "Crane", "Badger"];

fn announced(party: &Party) -> (u8, u8) {
    party.phones[0].session.host_for_tests().announced()
}

/// Everybody agrees who sits where, and each phone knows which of them it is.
fn everybody_knows_their_seat(party: &Party) {
    let names = party.names(0);
    for (i, phone) in party.phones.iter().enumerate() {
        assert_eq!(party.names(i), names, "phone {i}");
        let view = phone.session.view();
        let me = view.me as usize;
        assert_eq!(
            view.seats[me].guest.crest, phone.crest,
            "phone {i}: seat {me}"
        );
        assert!(view.world.players.len() > me);
    }
}

/// A room of four that has just played a run to its end.
fn on_the_results(phones: usize, seed: u64, weather: Weather) -> Party {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            end_at: Some(120),
            ..Default::default()
        }
    });
    let mut party = Party::new(phones, seed, weather, config(Scenario::Run));
    party.play();
    assert!(party.pass_until(6.0, |p| p.all(|p| *p == Phase::Results)));
    script(|s| s.end_at = None);
    party.pass(0.5);
    party
}

// ------------------------------------------------------------------------------------------------------------------------- getting a seat

/// Whatever somebody says who does not repeat the host's number, however often, the host says no more than they did, and nobody notices them.
#[test]
fn nobody_is_told_more_than_they_said_before_the_echo() {
    let mut party = Party::new(3, 100, CALM, config(Scenario::Run));
    let host = party.phones[0].session.host_for_tests();
    let (room, joins) = (host.room(), host.join_ids());
    party.wire.net().tape = Some(Vec::new());
    party.pass(1.0);
    let tape = party.wire.net().tape.take().unwrap();
    let mut packets: Vec<Vec<u8>> = tape;
    // Every kind of hello, and the shortest things that could get an answer.
    for join in [joins[0], joins[1], 1, 2] {
        for back in [None, Some(room), Some(1)] {
            for echo in [None, Some([5; 16])] {
                let hello = Hello {
                    guest: guest("", 7),
                    back,
                    join,
                    attempt: 5000,
                    gave_up: false,
                    echo,
                    proof: None,
                };
                packets.push(first_packet(7, hello));
            }
        }
    }
    for version in [PROTOCOL, PROTOCOL + 1] {
        packets.extend((1..20).map(|n| {
            let mut packet = vec![MAGIC, version];
            packet.resize(n.max(2), 0);
            packet
        }));
    }
    let mut answers = 0;
    for packet in &packets {
        let mut link = party.wire.dial_as(9).unwrap();
        link.send(packet);
        party.pass(0.1);
        let back: Vec<Vec<u8>> = std::iter::from_fn(|| link.recv()).collect();
        let bytes: usize = back.iter().map(Vec::len).sum();
        assert!(bytes <= packet.len(), "{bytes} for {}", packet.len());
        assert!(back
            .iter()
            .all(|p| read_challenge(p).is_some() || read_refusal(p).is_some()));
        answers += back.len();
    }
    assert!(answers > 30, "{answers}");
    assert_eq!(party.names(0), ["Heron", "Otter", "Crane"]);
    // One hello every second, and they start all the same.
    let mut crow = Crow::new(&party.wire, 9, 77);
    crow.echoes = false;
    party.all_ready();
    for _ in 0..5 {
        crow.knock();
        party.pass(1.0);
        crow.hears();
        assert!(crow.traffic[1] <= crow.traffic[0]);
    }
    assert!(party.all(|p| *p == Phase::Playing));
}

/// A number is good for the device and the phone it was given to.
#[test]
fn another_devices_number_opens_nothing() {
    let mut party = Party::new(1, 101, CALM, config(Scenario::Run));
    let mut crow = Crow::new(&party.wire, 9, 5);
    crow.echoes = false;
    crow.knock();
    party.pass(0.1);
    let packet = crow.link.recv().unwrap();
    let (_, number) = read_challenge(&packet).unwrap();
    for (phone, join, welcome) in [(8, 5, false), (9, 6, false), (9, 5, true)] {
        let mut other = Crow::new(&party.wire, phone, join);
        (other.echoes, other.hello.echo) = (false, Some(number));
        other.knock();
        other.lives(&mut party, 0.3);
        assert_eq!(other.seated, welcome, "phone {phone}, join {join}");
    }
}

/// The number is one more thing that can get lost.
#[test]
fn everybody_gets_in_at_one_packet_lost_in_four() {
    let weather = Weather {
        loss: 0.25,
        ..ROUGH
    };
    let mut slowest = 0.0f64;
    for seed in seeds(110).start..seeds(110).end.max(140) {
        let mut party = Party::new(1, seed, weather, config(Scenario::Run));
        for i in 1..4 {
            party.knock();
            let start = party.wire.net().now;
            assert!(
                party.pass_until(7.0, |p| p.phones[i].phase() == Phase::Lobby),
                "seed {seed}, phone {i}: {:?}",
                party.phones[i].phase()
            );
            slowest = slowest.max(party.wire.net().now - start);
        }
        party.pass(1.5);
        seats_make_sense(&party, &[0, 1, 2, 3], &ALL);
        everybody_knows_their_seat(&party);
    }
    println!("the slowest took {slowest:.1} s");
}

/// The review's case, with strangers that do everything right: they knock, repeat the number, and are told that the room is full. After ten
/// seconds the seat goes to one of them.
#[test]
fn a_full_room_gives_no_seat_away_before_its_time() {
    let mut party = Party::new(4, 120, CALM, config(Scenario::Run));
    party.wire.cut(2, true);
    let start = party.wire.net().now;
    let mut got_in = None;
    for i in 0..30 {
        let mut crow = Crow::new(&party.wire, 9, 500 + i);
        // Half of them say they are the one who is missing.
        if i % 2 == 0 {
            crow.hello.guest = guest("Crane", 2);
        }
        crow.knock();
        crow.lives(&mut party, 0.5);
        if crow.seated {
            got_in = Some(party.wire.net().now - start);
            break;
        }
        assert_eq!(crow.refused, Some(Some(Closed::RoomFull)));
        if party.wire.net().now - start < 9.5 {
            assert_eq!(party.names(0), ALL);
        }
    }
    let after = got_in.expect("in the end the seat is free");
    assert!((10.0..13.0).contains(&after), "{after}");
}

/// Somebody who gets as far as a seat and is never heard again does not hold it for ten seconds. One whose welcome is only slow does.
#[test]
fn a_seat_whose_phone_never_heard_its_welcome_is_soon_free() {
    let mut party = Party::new(3, 121, CALM, config(Scenario::Run));
    let mut crow = Crow::new(&party.wire, 9, 5);
    crow.knock();
    party.pass(0.05);
    crow.hears();
    assert!(crow.hello.echo.is_some());
    party.pass(0.5);
    assert_eq!(party.names(0).len(), 4);
    party.pass(1.5);
    assert_eq!(party.names(0), ["Heron", "Otter", "Crane"]);

    let slow = Weather {
        latency: 0.6,
        ..CALM
    };
    party.wire.net().special.push((3, slow));
    let last = party.knock();
    let start = party.wire.net().now;
    let mut others = 0;
    while party.phones[last].phase() == Phase::Connecting {
        party.pass(0.1);
        if party.names(0).len() == 4 {
            let mut crow = Crow::new(&party.wire, 9, 600 + others);
            crow.knock();
            crow.lives(&mut party, 0.1);
            assert!(!crow.seated);
            others += 1;
        }
        assert!(party.wire.net().now - start < 7.0);
    }
    assert!(others > 3, "{others}");
    party.pass(2.0);
    seats_make_sense(&party, &[0, 1, 2, 3], &ALL);
}

// ------------------------------------------------------------------------------------------------------------------------- between two runs

/// On the results, with a gap in the middle: a room with space seats the new one after everybody else, a full one where somebody is gone. Those
/// who are still looking at the results see it, nobody's own seat changes, and when all want more those above the gap move down.
#[test]
fn somebody_new_gets_in_on_the_results() {
    for (n, phones) in [2usize, 3, 4].into_iter().enumerate() {
        for leaves in 1..phones {
            let mut party = on_the_results(phones, 130 + n as u64, ROUGH);
            party.phones[leaves].session.leave();
            party.pass(0.5);
            let others = phones as u8 - 1;
            assert_eq!(announced(&party), (others, 4));
            party.phones.remove(leaves);
            let players = party.phones[0].world().players.len();
            // One of them has already pressed again, one has not.
            party.phones[0].session.play_again();
            party.pass(0.5);

            let mut late = party.phone(4, "Swift");
            late.crest = 4;
            party.phones.push(late);
            let new = party.phones.len() - 1;
            // With nobody else left the host is back in the lobby already.
            let seat = [0, 0, 1, 3, leaves][phones];
            assert!(party.pass_until(3.0, |p| p.phones[new].phase() == Phase::Lobby));
            party.pass(0.5);
            assert_eq!(party.phones[new].session.view().me as usize, seat);
            everybody_knows_their_seat(&party);
            assert_eq!(announced(&party), (others + 1, 4));
            for phone in &party.phones[1..new] {
                assert_eq!(phone.phase(), Phase::Results);
                assert_eq!(phone.world().players.len(), players);
                assert_eq!(phone.world().score, party.phones[0].world().score);
            }
            // It is not ready, so it is waited for.
            for phone in &mut party.phones[1..new] {
                phone.session.play_again();
            }
            party.pass(1.0);
            assert!(party.all(|p| *p == Phase::Lobby), "{:?}", party.phases());
            everybody_knows_their_seat(&party);
            assert_eq!(party.names(0).len(), new + 1, "the gap has closed");
            party.phones[new].session.set_ready(true);
            if phones == 2 {
                // Pressing again without anybody there was not a word to the new one.
                party.phones[0].session.set_ready(true);
            }
            assert!(party.pass_until(5.0, |p| p.all(|p| *p == Phase::Playing)));
            party.pass(1.0);
            everybody_knows_their_seat(&party);
            assert_eq!(party.phones[0].world().players.len(), new + 1);
        }
    }
}

/// Everybody presses again at once, and somebody new knocks in the second of the countdown. It goes on, they wait, and are let in at the end of
/// that run. Nobody has to do anything for it.
#[test]
fn somebody_new_waits_from_the_countdown_until_the_run_is_over() {
    let mut party = on_the_results(3, 140, CALM);
    party.phones.iter_mut().for_each(|p| p.session.play_again());
    let counting = |p: &Party| p.all(|p| matches!(p, Phase::Countdown(_)));
    assert!(party.pass_until(1.0, counting));
    assert_eq!(announced(&party), (4, 4), "nobody can get in");
    let new = party.knock();
    let playing = |p: &Party| p.phones[..3].iter().all(|p| p.phase() == Phase::Playing);
    assert!(party.pass_until(1.1, playing), "{:?}", party.phases());
    party.pass(15.0);
    assert!(playing(&party));
    assert_eq!(party.phones[new].phases, [Phase::Connecting]);
    assert_eq!(party.names(0).len(), 3);
    let told = |p: &Party| p.phones[new].session.waits_for_a_break();
    assert!(told(&party), "it can say why it waits");
    party.pass_until(4.0, |p| {
        assert!(told(p), "and goes on saying so");
        false
    });
    script(|s| s.end_at = Some(0));
    assert!(party.pass_until(2.0, |p| p.phones[new].phase() == Phase::Lobby));
    script(|s| s.end_at = None);
    assert!(!told(&party), "it is in");
    party.pass(1.0);
    for phone in &mut party.phones[..3] {
        phone.session.play_again();
    }
    party.pass(0.5);
    seats_make_sense(&party, &[0, 1, 2, 3], &ALL);
    party.phones[new].session.set_ready(true);
    assert!(party.pass_until(5.0, |p| p.all(|p| *p == Phase::Playing)));
    assert_eq!(party.phones[0].world().players.len(), 4);
}

/// Two strangers who say anything in any order, as many things in a packet as they like, while friends play one short run after another. As many
/// samurai as seats from the start of every countdown to the end of the run, and as long as neither of the two has one of them, nothing stops
/// the countdown or the run.
#[test]
fn nobody_without_a_samurai_has_a_say_in_a_run() {
    let (mut runs, mut runs_with_crows, mut packets) = (0, 0, 0);
    for seed in seeds(170).start..seeds(170).end.max(190) {
        script(|s| {
            *s = Script {
                no_knockdowns: true,
                end_at: Some(90),
                ..Default::default()
            }
        });
        let friends = 2 + seed as usize % 2;
        let mut party = Party::new(friends, seed, CALM, config(Scenario::Run));
        let mut dice = Dice(seed);
        let mut crows: Vec<Crow> = (0..2)
            .map(|i| Crow::new(&party.wire, 8 + i, 5 + i as u64))
            .collect();
        party.all_ready();
        // Since the countdown began: seats, and whether there is a crow in one of them.
        let mut run: Option<(usize, bool)> = None;
        let runs_begun = |p: &Party| p.phones[0].session.host_for_tests().runs_for_tests();
        let mut before = runs_begun(&party);
        for _ in 0..60 * 60 {
            for crow in &mut crows {
                crow.hears();
                if dice.below(6) > 0 {
                    continue;
                }
                let anew = !crow.seated || dice.below(4) == 0;
                if anew {
                    if dice.below(3) == 0 {
                        // Somebody else, with nothing in hand but the number it will be given.
                        *crow = Crow::new(&party.wire, 8 + dice.below(2), dice.next() % 6);
                    }
                    crow.seated = false;
                    if crow.hello.echo.is_none() {
                        crow.knock();
                        continue;
                    }
                    // Goes out in one packet with the first of these.
                    crow.starts_over();
                }
                for _ in 0..1 + dice.below(3) {
                    for _ in 0..1 + dice.below(3) {
                        crow.says(match dice.below(7) {
                            0..=2 => ToHost::Ready(true),
                            3 => ToHost::Ready(false),
                            4 => ToHost::Again,
                            5 => ToHost::Bye,
                            _ => [ToHost::Pause, ToHost::Resume][dice.below(2)].clone(),
                        });
                    }
                    crow.speak();
                    packets += 1;
                }
            }
            if dice.below(20) == 0 {
                for phone in &mut party.phones {
                    match phone.phase() {
                        Phase::Results | Phase::Interrupted => phone.session.play_again(),
                        Phase::Lobby => phone.session.set_ready(true),
                        _ => {}
                    }
                }
            }
            party.pass(1.0 / 60.0);
            let view = party.phones[0].session.view();
            let phase = view.phase;
            let starts = matches!(phase, Phase::Countdown(_));
            let on = starts
                || matches!(
                    phase,
                    Phase::Playing
                        | Phase::Paused { .. }
                        | Phase::Waiting { .. }
                        | Phase::Resuming(_)
                );
            if !on {
                if let Some((_, crows)) = run.take() {
                    assert!(crows || phase == Phase::Results, "seed {seed}: {phase:?}");
                }
                continue;
            }
            let begun = runs_begun(&party);
            if begun != before {
                before = begun;
                assert!(starts, "seed {seed}: {phase:?}");
                // From the top, perhaps in the frame in which the last one was stopped.
                assert!(run.is_none_or(|(_, crows)| crows), "seed {seed}");
                let crows = view.seats.iter().any(|s| s.guest.name == "Crow");
                run = Some((view.seats.len(), crows));
                runs += 1;
                runs_with_crows += crows as u32;
            }
            let (seats, crows) = run.expect("a run without a countdown");
            assert_eq!(view.seats.len(), seats, "seed {seed}");
            assert_eq!(view.world.players.len(), seats, "seed {seed}");
            assert!(
                crows || starts || phase == Phase::Playing,
                "seed {seed}: {phase:?}"
            );
        }
    }
    println!("{packets} packets, {runs} countdowns, {runs_with_crows} with a stranger in a seat");
    assert!(runs_with_crows > 50 && runs - runs_with_crows > 50);
}

/// It has run out of its ten seconds, asks for another run while the others still play, waits for them, and is in the next one, ready: whether
/// the others take their time or press within a second. If it does not get in before they do, it waits for the one after.
#[test]
fn whoever_asks_for_another_run_too_early_is_in_the_next_one() {
    for (n, wait) in [3.0, 1.0, 0.1].into_iter().enumerate() {
        let mut party = four_playing(141 + n as u64, CALM);
        party.wire.cut(2, true);
        party.pass(13.0);
        party.wire.cut(2, false);
        party.pass(2.0);
        forget_phases(&mut party);
        party.phones[2].session.play_again();
        // Longer than it would look for a host that says nothing.
        party.pass(25.0);
        never_stopped(&party, &[0, 1, 3]);
        assert_eq!(party.phones[2].phases, [Phase::Connecting]);
        let others = |p: &Party, phase| [0, 1, 3].iter().all(|&i| p.phones[i].phase() == phase);
        let the_end = |party: &mut Party| {
            let end = party.phones[0].world().tick + 30;
            script(|s| s.end_at = Some(end));
            assert!(party.pass_until(2.0, |p| others(p, Phase::Results)));
            script(|s| s.end_at = None);
        };
        let go_on = |party: &mut Party| {
            for i in [0, 1, 3] {
                party.phones[i].session.play_again();
            }
        };
        let missed = n == 2;
        party.wire.cut(2, missed);
        the_end(&mut party);
        party.pass(wait);
        go_on(&mut party);
        if missed {
            assert!(party.pass_until(5.0, |p| others(p, Phase::Playing)));
            party.wire.cut(2, false);
            party.pass(15.0);
            assert_eq!(party.phones[2].phase(), Phase::Connecting);
            the_end(&mut party);
            party.pass(0.1);
            go_on(&mut party);
        }
        assert!(
            party.pass_until(6.0, |p| p.all(|p| *p == Phase::Playing)),
            "{n}: {:?}",
            party.phases()
        );
        party.pass(1.0);
        everybody_knows_their_seat(&party);
        let mut names = party.names(0);
        names.sort();
        assert_eq!(names, ["Badger", "Crane", "Heron", "Otter"]);
    }
}

// ------------------------------------------------------------------------------------------------------------------------ having had one

/// Gone is gone: nothing that whoever has left still says does anything, during the run or after it.
#[test]
fn whoever_has_left_has_no_more_say() {
    let mut party = Party::new(3, 150, CALM, config(Scenario::Run));
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            ..Default::default()
        }
    });
    let mut crow = Crow::joins(&mut party, 80);
    party.all_ready();
    crow.lives(&mut party, 5.0);
    assert!(party.all(|p| *p == Phase::Playing));
    forget_phases(&mut party);
    crow.says(ToHost::Bye);
    crow.lives(&mut party, 0.3);
    let all = |crow: &mut Crow| {
        for message in [
            ToHost::Pause,
            ToHost::Ready(true),
            ToHost::Again,
            ToHost::Resume,
            ToHost::Pause,
        ] {
            crow.says(message);
        }
    };
    // Straight away, and once the rules have given up on it.
    for _ in 0..2 {
        all(&mut crow);
        crow.lives(&mut party, 11.0);
        never_stopped(&party, &[0, 1, 2]);
    }
    // Nor does it end somebody else's pause.
    party.phones[1].session.pause();
    party.pass(0.2);
    crow.says(ToHost::Resume);
    crow.lives(&mut party, 0.5);
    assert!(party.all(|p| *p == Phase::Paused { by: 1 }));
    party.phones[1].session.resume();
    let end = party.phones[0].world().tick + 60;
    script(|s| s.end_at = Some(end));
    crow.lives(&mut party, 5.0);
    assert!(party.all(|p| *p == Phase::Results));
    all(&mut crow);
    crow.lives(&mut party, 1.0);
    let seat = party.phones[1].session.view().seats[3].clone();
    assert!(seat.gone && !seat.ready && !seat.connected);
}

/// It confirms everything for a while and then nothing more, though it goes on talking. The others keep all but the last two seconds.
#[test]
fn a_guest_that_stops_confirming_does_not_hold_the_result_back() {
    let mut party = Party::new(3, 151, CALM, config(Scenario::Run));
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            ..Default::default()
        }
    });
    let mut crow = Crow::joins(&mut party, 80);
    party.all_ready();
    crow.lives(&mut party, 7.0);
    let deaf = party.phones[0].world().score.ticks;
    for _ in 0..500 {
        // It hears nothing, so what it sends confirms nothing new.
        let now = party.wire.net().now;
        for packet in crow.channel.packets(now, Vec::new(), true) {
            crow.link.send(&packet);
        }
        party.pass(0.02);
    }
    let played = party.phones[0].world().score.ticks;
    assert!(party.phones[0].session.view().seats[3].connected);
    party.phones[0].session.leave();
    party.pass(1.0);
    let scores: Vec<u32> = party.phones.iter().map(|p| p.world().score.ticks).collect();
    println!("deaf from {deaf} on, {played} played, {scores:?} kept");
    assert!(scores.iter().all(|s| *s == scores[0] && *s + 130 > played));
}

/// On its knees everywhere for as long as the pause lasts, whatever it does itself, and on its feet everywhere when it is over.
#[test]
fn a_phone_that_comes_back_during_a_pause_gets_up_when_it_is_over() {
    let mut party = four_playing(152, ROUGH);
    party.wire.cut(1, true);
    party.pass(3.0);
    party.phones[3].session.pause();
    party.pass(0.5);
    party.wire.cut(1, false);
    let kneels = |p: &Phone| matches!(p.world().players[1].stance, Stance::Away { .. });
    assert!(party.pass_until(3.0, |p| p.all(|p| *p == Phase::Paused { by: 3 })));
    for _ in 0..40 {
        party.pass(0.1);
        assert!(party.phones.iter().all(kneels));
    }
    // It is back as far as the room goes, so it may end the pause as well as anybody.
    party.phones[1].session.resume();
    assert!(party.pass_until(5.0, |p| p.all(|p| *p == Phase::Playing)));
    party.pass(1.0);
    assert!(!party.phones.iter().any(kneels), "all see it get up");
    let moves = script(|s| s.actions.len());
    party.pass(4.0);
    assert!(script(|s| s.actions[moves..].iter().any(|a| a.1 == 1)));
}

// -------------------------------------------------------------------------------------------------------------------------- shown out

/// In the lobby: told at once, by a reason of its own; those above move down; and it does not come back, by whatever name.
#[test]
fn a_phone_that_is_removed_is_told_and_stays_out() {
    for (n, weather) in [CALM, ROUGH].into_iter().enumerate() {
        let mut party = Party::new(4, 160 + n as u64, weather, config(Scenario::Run));
        party.phones[0].session.remove(1);
        assert_eq!(party.names(0), ["Heron", "Crane", "Badger"], "at once");
        party.pass(0.5);
        assert_eq!(party.phones[1].phase(), Phase::Closed(Closed::Removed));
        let mut out = party.phones.remove(1);
        everybody_knows_their_seat(&party);
        out.session.leave();
        // Again, and under another name.
        for name in ["Otter", "Raven"] {
            let again = party.phone(1, name);
            party.phones.push(again);
            party.pass(1.0);
            assert_eq!(party.phones[3].phase(), Phase::Closed(Closed::Removed));
            party.phones.pop();
        }
        assert_eq!(party.names(0), ["Heron", "Crane", "Badger"]);
        // Anybody else is as welcome as before.
        let mut fresh = party.phone(4, "Swift");
        fresh.crest = 4;
        party.phones.push(fresh);
        party.pass(1.5);
        assert_eq!(party.phones[3].phase(), Phase::Lobby);
        party.play();
        everybody_knows_their_seat(&party);
    }
}

/// Every word of it is lost at first. The phone asks why the host has gone quiet, with its token, and hears it then.
#[test]
fn a_phone_that_missed_being_removed_hears_of_it() {
    let mut party = Party::new(3, 162, CALM, config(Scenario::Run));
    party.wire.net().up[1] = false;
    party.phones[0].session.remove(2);
    party.pass(1.0);
    assert_ne!(party.phones[2].phase(), Phase::Closed(Closed::Removed));
    party.wire.set_up(true);
    assert!(party.pass_until(4.0, |p| p.phones[2].phase()
        == Phase::Closed(Closed::Removed)));
    assert_eq!(party.names(0), ["Heron", "Otter"]);
}

/// One that has dropped out can be removed as well, and is told when it comes back.
#[test]
fn a_missing_phone_can_be_removed() {
    let mut party = Party::new(3, 163, CALM, config(Scenario::Run));
    party.wire.cut(1, true);
    party.pass(2.5);
    party.phones[0].session.remove(1);
    party.pass(1.0);
    assert_eq!(party.names(2), ["Heron", "Crane"]);
    party.wire.cut(1, false);
    party.pass(3.0);
    assert_eq!(party.phones[1].phase(), Phase::Closed(Closed::Removed));
}

/// On the results its seat stays, as gone, until the next run; somebody new can have it. During a run and in seats where nobody is, removing does nothing.
#[test]
fn removing_on_the_results_and_where_it_does_nothing() {
    let mut party = on_the_results(4, 164, ROUGH);
    party.phones[0].session.remove(2);
    party.pass(0.5);
    assert_eq!(party.phones[2].phase(), Phase::Closed(Closed::Removed));
    assert!(party.phones[0].session.view().seats[2].gone);
    assert!(party.phones[3].session.view().seats[2].gone);
    assert_eq!(party.phones[3].phase(), Phase::Results);
    // It cannot even press again.
    party.phones[2].session.play_again();
    party.phones.remove(2);
    party.phones.iter_mut().for_each(|p| p.session.play_again());
    assert!(party.pass_until(4.0, |p| p.all(|p| *p == Phase::Playing)));
    everybody_knows_their_seat(&party);
    forget_phases(&mut party);
    for seat in 0..6 {
        party.phones[0].session.remove(seat);
    }
    party.pass(1.0);
    never_stopped(&party, &[0, 1, 2]);
    let end = party.phones[0].world().tick + 30;
    script(|s| s.end_at = Some(end));
    party.pass(2.0);
    for seat in [0, 3, 200] {
        party.phones[0].session.remove(seat);
        party.phones[1].session.remove(1);
    }
    party.pass(0.5);
    assert!(party.all(|p| *p == Phase::Results));
    let seats = &party.phones[2].session.view().seats;
    assert!(seats.iter().all(|s| s.connected && !s.gone));
}

/// Two guests on one device, as when one computer runs both: removing one leaves the other its seat, also after a dropout.
#[test]
fn removing_one_leaves_others_on_the_same_device_alone() {
    let mut party = Party::new(2, 165, CALM, config(Scenario::Run));
    let mut crow = Crow::new(&party.wire, 1, 5);
    crow.knock();
    crow.lives(&mut party, 0.5);
    assert!(crow.seated);
    party.phones[0].session.remove(2);
    crow.lives(&mut party, 0.5);
    assert_eq!(crow.refused, Some(Some(Closed::Removed)));
    party.wire.cut(1, true);
    party.pass(3.0);
    party.wire.cut(1, false);
    assert!(party.pass_until(3.0, |p| p.phones[1].phase() == Phase::Lobby));
    party.play();
}

/// Bluetooth does not say whose link it is. The phone is told and stays out; nobody else is taken for it.
#[test]
fn a_guest_can_be_removed_over_bluetooth() {
    let mut duo = Duo::new(166, CALM, Carrier::Bluetooth, config(Scenario::Run));
    duo.wire.net().nameless = true;
    assert!(duo.pass_until(4.0, |d| d.guest.phase() == Phase::Lobby));
    duo.host.session.remove(1);
    assert_eq!(duo.host.session.view().seats.len(), 1);
    duo.pass(3.0);
    assert_eq!(duo.guest.phase(), Phase::Closed(Closed::Removed));
    let wire = duo.wire.clone();
    let join = Session::join_with(
        guest("Crane", 2),
        guest("Heron", 3),
        wire.dialler_as(2),
        Carrier::Bluetooth,
        WATCHED,
    );
    duo.guest = Phone::new(join, 9, 1.0 / 61.7);
    duo.play();
}

/// Alone there is nobody to remove.
#[test]
fn removing_does_nothing_in_practice() {
    let config = RunConfig::default();
    let mut solo = Session::host_with(guest("Solo", 1), config, None, Carrier::Wifi, WATCHED);
    (0..4).for_each(|seat| solo.remove(seat));
    assert_eq!(
        (solo.view().phase, solo.view().seats.len()),
        (Phase::Lobby, 1)
    );
}

/// A phone that nobody answers does not claim that they are playing.
#[test]
fn a_knock_nobody_answers_is_not_told_to_wait() {
    let mut duo = Duo::new(61, CALM, Carrier::Bluetooth, config(Scenario::Run));
    duo.wire.set_up(false);
    duo.pass_until(8.0, |d| {
        assert!(!d.guest.session.waits_for_a_break());
        false
    });
}
