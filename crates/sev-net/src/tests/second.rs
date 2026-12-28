//! A second, independent look at who gets in, who comes back and who waits. Each test says which rule it is about.

use super::net::*;
use super::party::four_playing;
use crate::channel::Channel;
use crate::session::Session;
use crate::wire::{control, number, Hello, ToHost, PROTOCOL};
use crate::{Carrier, Phase, WifiBrowser};
use sev_sim::Scenario;
use std::net::{Ipv4Addr, UdpSocket};
use std::time::Duration;

fn peaceful() {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            ..Default::default()
        }
    });
}

fn shut(phase: Phase) -> bool {
    matches!(
        phase,
        Phase::Countdown(_)
            | Phase::Playing
            | Phase::Paused { .. }
            | Phase::Waiting { .. }
            | Phase::Resuming(_)
    )
}

// ------------------------------------------------------------------------------------------------------------------------------ rule 3

/// An app that is swiped away says no goodbye. Started again, it knocks four seconds later, while its old seat is still held.
#[test]
fn a_restarted_app_is_told_to_wait_in_a_run_of_four() {
    let mut party = four_playing(900, CALM);
    party.wire.cut(3, true);
    drop(party.phones.remove(3));
    party.pass(4.0);
    party.wire.cut(3, false);
    let again = party.phone(3, "Badger");
    party.phones.push(again);
    party.pass(1.0);
    let phone = &party.phones[3];
    let (phase, waits) = (phone.phase(), phone.session.waits_for_a_break());
    assert!(waits, "{phase:?}");
}

/// The two cases beside it that hold: once its old seat has lapsed, and in a run of two over Wi-Fi, where the room has space anyway.
#[test]
fn a_restarted_app_waits_and_gets_in_where_there_is_space() {
    for (phones, away) in [(4, 12.5), (2, 4.0)] {
        peaceful();
        let mut party = Party::new(phones, 903, CALM, config(Scenario::Run));
        party.play();
        let last = phones - 1;
        party.wire.cut(last, true);
        drop(party.phones.remove(last));
        party.pass(away);
        party.wire.cut(last, false);
        let again = party.phone(last, "Again");
        party.phones.push(again);
        party.pass(0.5);
        let phone = &party.phones[last];
        if phones == 4 {
            assert!(phone.session.waits_for_a_break(), "{:?}", phone.phase());
            script(|s| s.end_at = Some(0));
        }
        assert!(
            party.pass_until(12.0, |p| p.phones[last].phase() == Phase::Lobby),
            "{:?}",
            party.phases()
        );
    }
}

/// The same with two phones over Bluetooth: the host waits ten seconds for the old one and then there is room.
#[test]
fn a_restarted_app_gets_back_in_over_bluetooth() {
    peaceful();
    let mut duo = Duo::new(901, CALM, Carrier::Bluetooth, config(Scenario::Run));
    duo.play();
    duo.wire.set_up(false);
    let wire = duo.wire.clone();
    let join = || {
        Session::join_with(
            guest("Otter", 5),
            guest("Heron", 3),
            wire.dialler(),
            Carrier::Bluetooth,
            WATCHED,
        )
    };
    duo.guest = Phone::new(join(), 9, 1.0 / 61.7);
    duo.wire.sever();
    duo.pass(3.0);
    duo.wire.set_up(true);
    let got_in = duo.pass_until(20.0, |d| d.guest.phase() == Phase::Lobby);
    assert!(
        got_in,
        "{:?}, host {:?}",
        duo.guest.phase(),
        duo.host.phase()
    );
}

/// It was told to wait, is in, and then the host goes out of range: nobody is playing, so it must not say so.
#[test]
fn whoever_has_been_let_in_no_longer_says_that_they_are_playing() {
    peaceful();
    let mut party = Party::new(2, 902, CALM, config(Scenario::Run));
    party.play();
    let new = party.knock();
    assert!(party.pass_until(2.0, |p| p.phones[new].session.waits_for_a_break()));
    script(|s| s.end_at = Some(0));
    assert!(party.pass_until(2.0, |p| p.phones[new].phase() == Phase::Lobby));
    party.wire.cut(new, true);
    let mut wrong = 0;
    for _ in 0..300 {
        party.pass(1.0 / 60.0);
        wrong += party.phones[new].session.waits_for_a_break() as u32;
    }
    assert_eq!(wrong, 0, "frames in which it says that they are playing");
}

// ------------------------------------------------------------------------------------------------------------------------------ rule 5

/// A phone drops out again and again while somebody sends copies of everything it says, several times over: from their own address, or from its
/// own a moment later.
#[test]
fn copies_do_not_starve_a_phone_that_comes_back() {
    for (address, weather) in [(9, ROUGH), (1, CALM)] {
        for seed in seeds(910) {
            let mut party = four_playing(seed, weather);
            party.wire.net().tape = Some(Vec::new());
            for round in 0..6 {
                party.wire.cut(1, true);
                party.pass(2.5);
                party.wire.cut(1, false);
                let mut back = false;
                for _ in 0..400 {
                    party.pass(0.01);
                    let tape = std::mem::take(party.wire.net().tape.as_mut().unwrap());
                    let mut link = party.wire.dial_as(address).unwrap();
                    for packet in tape.iter().filter(|p| !from_host(p)) {
                        (0..4).for_each(|_| link.send(packet));
                    }
                    std::mem::forget(link);
                    party.wire.net().tape = Some(Vec::new());
                    if party.phones[1].phase() == Phase::Playing
                        && party.phones[0].session.view().seats[1].connected
                    {
                        back = true;
                        break;
                    }
                }
                let what = party.phases();
                assert!(back, "from {address}, seed {seed}, round {round}: {what:?}");
                // Long enough to be on its feet again.
                party.pass(1.0);
            }
        }
    }
}

/// Sixty-four strangers a frame in the lobby, who have asked for their numbers before: hello and goodbye in one packet.
#[test]
fn many_who_come_and_go_at_once_do_not_slow_the_host() {
    for (stage, phones) in [(0, 3), (1, 3), (2, 4)] {
        peaceful();
        let mut party = Party::new(phones, 920 + stage, CALM, config(Scenario::Run));
        if stage > 0 {
            script(|s| s.end_at = Some(60));
            party.play();
            assert!(party.pass_until(4.0, |p| p.all(|p| *p == Phase::Results)));
        }
        if stage == 2 {
            party.phones.pop();
            party.pass(0.5);
        }
        let secret = *party.phones[0].session.secret_for_tests();
        party.phones[0].cost = Some(Vec::new());
        for round in 0..300u32 {
            for i in 0..64 {
                let join = 5000 + i as u64;
                let hello = Hello {
                    guest: guest("Crow", 7),
                    back: None,
                    join,
                    attempt: round + 1,
                    gave_up: false,
                    echo: Some(number(&secret, "phone 9", join)),
                    proof: None,
                };
                let mut channel = Channel::new(round * 64 + i, false, 0.0);
                channel.push(control(&ToHost::Hello(hello)));
                channel.push(control(&ToHost::Bye));
                let mut link = party.wire.dial_as(9).unwrap();
                link.send(&channel.packets(0.0, Vec::new(), true)[0]);
            }
            party.pass(1.0 / 60.0);
        }
        let (usual, high) = usual_and_high(party.phones[0].cost.take().unwrap());
        println!(
            "stage {stage}: {:.0} us, 99 of 100 under {:.0} us",
            usual * 1e6,
            high * 1e6
        );
        assert!(high < LONGEST_FRAME, "{usual} s, 99 of 100 under {high}");
        let here = party.phones[0].session.view().seats[1].connected;
        assert!(here && party.phones[1].phase() != Phase::Connecting);
        if stage == 0 {
            party.play();
        }
    }
}

// ------------------------------------------------------------------------------------------------------------------------------ rule 6

fn beacon(room: u64, port: u16, name: &str, seats: (u8, u8), playing: u8) -> Vec<u8> {
    let mut out = b"SEVB".to_vec();
    out.push(PROTOCOL);
    out.extend(postcard::to_stdvec(&(room, port, guest(name, 1), seats, playing)).unwrap());
    out
}

fn port() -> u16 {
    30_000 + u16::from_le_bytes(crate::wire::random()) % 10_000
}

/// Thirty-two made-up rooms a second.
#[test]
fn made_up_rooms_do_not_hide_a_real_one() {
    let port = port();
    let mut browser = WifiBrowser::on_port(port).unwrap();
    let host = UdpSocket::bind((Ipv4Addr::new(127, 0, 0, 1), 0)).unwrap();
    let other = UdpSocket::bind((Ipv4Addr::new(127, 0, 0, 2), 0)).unwrap();
    let to = (Ipv4Addr::LOCALHOST, port);
    let mut listed = false;
    for _ in 0..6 {
        for i in 0..32 {
            other
                .send_to(&beacon(1000 + i, 9, "Aa", (1, 4), 0), to)
                .unwrap();
        }
        host.send_to(&beacon(77, 4321, "Heron", (1, 4), 0), to)
            .unwrap();
        std::thread::sleep(Duration::from_millis(1000));
        listed |= browser.poll().iter().any(|r| r.host.name == "Heron");
    }
    assert!(listed, "the room itself is never in the list");
}

/// Beacons of random and damaged bytes: no panic, and what is listed can be shown.
#[test]
fn bad_beacons_are_harmless() {
    let port = port();
    let mut browser = WifiBrowser::on_port(port).unwrap();
    let from = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut dice = Dice(3);
    let good = beacon(5, 4321, "Heron", (2, 4), 1);
    for round in 0..20_000 {
        let mut packet = good.clone();
        for _ in 0..1 + dice.below(4) {
            let at = 5 + dice.below(packet.len() - 5);
            packet[at] = dice.next() as u8;
        }
        packet.truncate(6 + dice.below(packet.len() - 5));
        from.send_to(&packet, (Ipv4Addr::LOCALHOST, port)).unwrap();
        if round % 100 == 0 {
            for room in browser.poll() {
                assert!(room.host.name.chars().count() <= 16);
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------------------------------ all rules at once

/// Friends and strangers with real phones do whatever people do: drop out, come back, leave, restart, get removed, pause, play again. In every
/// frame the host is held to the rules.
#[test]
fn a_long_evening() {
    let (mut runs, mut waited, mut returned, mut shown_out) = (0, 0, 0, 0);
    for seed in seeds(1000).start..seeds(1000).end.max(1040) {
        peaceful();
        script(|s| s.end_at = Some(500));
        let mut dice = Dice(seed);
        let weather = [CALM, ROUGH][seed as usize % 2];
        let mut party = Party::new(2 + dice.below(3), seed, weather, config(Scenario::Run));
        let names = ["Heron", "Otter", "Crane", "Badger", "Swift", "Marten"];
        // By device: when it came back into range, and whether it has been shown out.
        let mut reach = [Some(0.0f64); 6];
        let mut out = [false; 6];
        // Those who had a seat when somebody was shown out.
        let mut old: Vec<u64> = Vec::new();
        let mut run: Option<Vec<u64>> = None;
        let mut open_since: Option<f64> = None;
        let mut left_run: Vec<(usize, f64)> = Vec::new();
        for _ in 0..90 * 30 {
            party.pass(1.0 / 30.0);
            let now = party.wire.net().now;
            let host = party.phones[0].session.host_for_tests();
            let (joins, announced) = (host.join_ids(), host.announced());
            let phase = party.phones[0].phase();
            let what = format!("seed {seed} at {now:.2}, {phase:?}, {:?}", party.phases());
            // Rules 1, 2 and 6: the same seats from the countdown to the end, and the beacon says so.
            if shut(phase) {
                assert_eq!(announced.0, announced.1, "{what}");
                match &run {
                    Some(seats) if *seats != joins => {
                        // A countdown that began again in the same frame, without somebody who has gone.
                        assert!(matches!(phase, Phase::Countdown(_)), "{what}");
                        assert!(joins.iter().all(|j| seats.contains(j)), "{what}");
                        run = Some(joins.clone());
                    }
                    None => {
                        runs += 1;
                        run = Some(joins.clone());
                    }
                    _ => {}
                }
                open_since = None;
            } else {
                run = None;
                open_since = open_since.or(Some(now));
            }
            // Rule 3: whoever is in range and not in is let in at the break, and says why it waits until then.
            let open_for = open_since.map_or(0.0, |t| now - t);
            for (i, phone) in party.phones.iter().enumerate().skip(1) {
                let device = phone.crest as usize;
                let in_range = reach[device].is_some_and(|t| now - t > 6.0);
                let waits = phone.session.waits_for_a_break();
                waited += waits as u32;
                if waits && in_range {
                    assert!(open_for < 3.0, "phone {i} waits for nothing: {what}");
                }
                if in_range && open_for > 6.0 {
                    assert_ne!(phone.phase(), Phase::Connecting, "phone {i}: {what}");
                }
            }
            // Rule 4: nobody new from a device that has been shown out.
            let seats = &party.phones[0].session.view().seats[1..];
            for (seat, join) in seats.iter().zip(&joins) {
                let crest = seat.guest.crest as usize;
                assert!(!out[crest] || old.contains(join), "{what}");
            }
            // Rule 2: back in range within a few seconds, back in the run.
            left_run.retain(|&(i, since)| {
                if !shut(phase) || party.phones.len() <= i {
                    return false;
                }
                if now - since > 3.5 {
                    let p = party.phones[i].phase();
                    assert!(shut(p), "phone {i} did not get back in: {what}");
                    returned += 1;
                    return false;
                }
                true
            });

            let i = 1 + dice.below(party.phones.len().max(2) - 1);
            if i >= party.phones.len() {
                continue;
            }
            let device = party.phones[i].crest as usize;
            match dice.below(240) {
                0 | 1 if reach[device].is_some() => {
                    party.wire.cut(device, true);
                    reach[device] = None;
                    let playing = party.phones[i].phase() == Phase::Playing;
                    if playing && phase == Phase::Playing && party.phones.len() > 3 {
                        let away = 1.0 + dice.unit() * 5.0;
                        party.pass(away);
                        party.wire.cut(device, false);
                        reach[device] = Some(party.wire.net().now);
                        left_run.push((i, party.wire.net().now));
                    }
                }
                2..=6 if reach[device].is_none() => {
                    party.wire.cut(device, false);
                    reach[device] = Some(now);
                }
                7 => {
                    left_run.clear();
                    let mut gone = party.phones.remove(i);
                    if dice.below(2) == 0 {
                        gone.session.leave();
                    }
                }
                8 if !shut(phase) && !joins.is_empty() && dice.below(3) == 0 => {
                    let seat = 1 + dice.below(joins.len());
                    let shown = party.phones[0].session.view().seats[seat].clone();
                    if shown.gone {
                        // Has left by itself, or is out already: that is not a seat to take away.
                        continue;
                    }
                    let crest = shown.guest.crest as usize;
                    party.phones[0].session.remove(seat as u8);
                    out[crest] = true;
                    old.extend(&joins);
                    shown_out += 1;
                }
                9 => party.phones[i].session.pause(),
                10..=20 => party.phones[i].session.resume(),
                21..=26 => {
                    let away = (1..6).find(|d| party.phones.iter().all(|p| p.crest != *d as u8));
                    if let Some(d) = away {
                        let new = party.phone(d, names[d]);
                        party.phones.push(new);
                        reach[d] = reach[d].map(|_| now);
                    }
                }
                27..=40 => {
                    for phone in &mut party.phones {
                        match phone.phase() {
                            Phase::Results | Phase::Interrupted => phone.session.play_again(),
                            Phase::Lobby => phone.session.set_ready(true),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }
    println!("{runs} runs, {waited} frames waited, {returned} returned, {shown_out} shown out");
}
