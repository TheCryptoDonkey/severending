//! Dropouts, new links, and phones that send rubbish.

use super::hostile::{circle_is_sane, piece_is_sane, way_is_sane};
use super::net::*;
use crate::link::{Link, Listener, MAX_PACKET};
use crate::session::Session;
use crate::wire::event_is_sane;
use crate::{Carrier, Phase};
use sev_sim::{Arena, PlayerInput, Scenario, World, MAX_PLAYERS};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

fn playing(seed: u64, weather: Weather, carrier: Carrier) -> Duo {
    script(|s| s.no_knockdowns = true);
    let mut duo = Duo::new(seed, weather, carrier, config(Scenario::Run));
    duo.play();
    duo.pass(5.0);
    duo
}

/// Both are back in the run, agree, and count down together on the way.
fn comes_back(duo: &mut Duo, within: f64) {
    let (a, b) = counts_down(duo, within);
    assert!((a - b).abs() < 0.2 && a > 2.5, "{a} {b}");
}

/// The same, and what each of the two countdowns says as soon as both run.
fn counts_down(duo: &mut Duo, within: f64) -> (f32, f32) {
    assert!(
        duo.pass_until(within, |d| d.both(|p| matches!(p, Phase::Resuming(_)))),
        "{:?} {:?}",
        duo.host.phase(),
        duo.guest.phase()
    );
    let (Phase::Resuming(a), Phase::Resuming(b)) = (duo.host.phase(), duo.guest.phase()) else {
        unreachable!()
    };
    assert_eq!(
        duo.host.world().tick,
        duo.guest.world().tick,
        "the returning phone has the whole state before the countdown"
    );
    assert_eq!(
        duo.host.world().pieces.len(),
        duo.guest.world().pieces.len()
    );
    assert!(duo.pass_until(4.0, |d| d.both(|p| *p == Phase::Playing)));
    duo.pass(3.0);
    assert!(duo.both(|p| *p == Phase::Playing), "and stays there");
    assert!(duo.host.world().tick - duo.guest.world().tick < 25);
    (a, b)
}

/// Mostly the word that it goes on gets through at the first try, and both count down within a fifth of a second of each other. If it is lost, the
/// guest hears of it with the next try, and has a late countdown: 0.4 to 0.5 s after the host's.
#[test]
fn four_seconds_away_and_back() {
    let mut late = Vec::new();
    for (seed, carrier) in (1..=8).flat_map(|s| [(s, Carrier::Wifi), (s, Carrier::Bluetooth)]) {
        let mut duo = playing(seed, ROUGH, carrier);
        duo.wire.set_up(false);
        duo.pass(1.0);
        assert!(
            duo.both(|p| *p == Phase::Playing),
            "a second of silence is nothing yet"
        );
        duo.pass(1.2);
        let (Phase::Waiting { seat: a, left: x }, Phase::Waiting { seat: b, left: y }) =
            (duo.host.phase(), duo.guest.phase())
        else {
            panic!("{:?} {:?}", duo.host.phase(), duo.guest.phase())
        };
        assert_eq!((a, b), (1, 0), "each waits for the other");
        assert!(x > 9.0 && y > 9.0 && (x - y).abs() < 0.3, "{x} {y}");
        assert!(
            !duo.host.session.view().seats[1].connected
                && !duo.guest.session.view().seats[0].connected
        );
        let stopped = script(|s| s.ticks);
        duo.pass(1.8);
        assert_eq!(script(|s| s.ticks), stopped, "the simulation waits");
        duo.wire.set_up(true);
        let (host, guest) = counts_down(&mut duo, 4.0);
        let what = format!("{carrier:?}, seed {seed}: {host:.2} and {guest:.2} s left");
        println!("{what}");
        if (host - guest).abs() < 0.2 {
            assert!(host > 2.5, "{what}");
        } else {
            assert!((0.35..0.55).contains(&(guest - host)), "{what}");
            late.push((carrier, seed));
        }
    }
    println!("late countdowns: {late:?}");
    // Of the eight runs over Bluetooth it has been two or three, and never one over Wi-Fi.
    assert!(late.len() <= 3, "{late:?}");
    assert!(late.iter().all(|l| l.0 == Carrier::Bluetooth), "{late:?}");
}

#[test]
fn twelve_seconds_away_is_too_long() {
    let mut duo = playing(3, ROUGH, Carrier::Wifi);
    duo.wire.set_up(false);
    duo.pass(12.0);
    assert!(
        duo.both(|p| *p == Phase::Interrupted),
        "{:?} {:?}",
        duo.host.phase(),
        duo.guest.phase()
    );
    let (host, guest) = (duo.host.world().score, duo.guest.world().score);
    println!("agreed scores: {host:?} on the host, {guest:?} on the guest");
    // Neither can know which of the last few packets got through, but they are never more than a round trip apart.
    assert!(host.ticks.abs_diff(guest.ticks) <= 15 && host.ticks > 200);

    // Once they can talk again they agree exactly, and can play again.
    duo.wire.set_up(true);
    duo.pass(4.0);
    assert!(duo.both(|p| *p == Phase::Interrupted));
    assert_eq!(duo.host.world().score, duo.guest.world().score);
    // Both go back to the room, and that is where they stay until both say so.
    duo.guest.session.play_again();
    duo.host.session.play_again();
    duo.pass(5.0);
    assert!(duo.both(|p| *p == Phase::Lobby));
    assert!(duo
        .host
        .session
        .view()
        .seats
        .iter()
        .all(|s| !s.ready && s.connected));
    duo.host.session.set_ready(true);
    duo.pass(5.0);
    assert!(duo.both(|p| *p == Phase::Lobby));
    duo.guest.session.set_ready(true);
    assert!(duo.pass_until(5.0, |d| d.both(|p| *p == Phase::Playing)));
}

/// Only the phone that fell asleep misses the time; the one that gave up has the last word.
#[test]
fn a_host_that_slept_through_the_window_learns_that_the_run_is_over() {
    let mut duo = playing(4, CALM, Carrier::Wifi);
    let frame = std::mem::replace(&mut duo.host.frame, 13.0);
    duo.pass(0.1);
    duo.pass(12.5);
    assert_eq!(duo.guest.phase(), Phase::Interrupted);
    duo.host.frame = frame;
    duo.pass(4.0);
    assert!(
        duo.both(|p| *p == Phase::Interrupted),
        "{:?} {:?}",
        duo.host.phase(),
        duo.guest.phase()
    );
    assert_eq!(duo.host.world().score, duo.guest.world().score);
}

#[test]
fn a_host_that_nods_off_briefly_is_waited_for() {
    let mut duo = playing(5, CALM, Carrier::Wifi);
    let frame = std::mem::replace(&mut duo.host.frame, 5.0);
    duo.pass(4.0);
    assert!(
        matches!(duo.guest.phase(), Phase::Waiting { seat: 0, .. }),
        "{:?}",
        duo.guest.phase()
    );
    duo.host.frame = frame;
    comes_back(&mut duo, 4.0);
}

#[test]
fn a_new_link_takes_over_from_a_dead_one() {
    let mut duo = playing(6, ROUGH, Carrier::Bluetooth);
    let before = duo.wire.links_made();
    duo.wire.sever();
    comes_back(&mut duo, 3.0);
    assert!(duo.wire.links_made() > before);
    // Again, this time as a clean break in a pause: the pause still stands afterwards.
    duo.guest.session.pause();
    duo.pass(1.0);
    duo.wire.sever();
    assert!(duo.pass_until(1.0, |d| matches!(d.host.phase(), Phase::Waiting { .. })));
    assert!(
        duo.pass_until(3.0, |d| d.both(|p| *p == Phase::Paused { by: 1 })),
        "{:?} {:?}",
        duo.host.phase(),
        duo.guest.phase()
    );
    duo.host.session.resume();
    assert!(duo.pass_until(4.5, |d| d.both(|p| *p == Phase::Playing)));
}

/// One phone hears and the other does not: both still notice, and both recover.
#[test]
fn a_one_way_failure() {
    for direction in [0, 1] {
        let mut duo = playing(7 + direction as u64, CALM, Carrier::Wifi);
        duo.wire.net().up[direction] = false;
        duo.pass(3.0);
        assert!(
            duo.both(|p| matches!(p, Phase::Waiting { .. })),
            "{:?} {:?}",
            duo.host.phase(),
            duo.guest.phase()
        );
        duo.wire.set_up(true);
        assert!(
            duo.pass_until(8.0, |d| d.both(|p| *p == Phase::Playing)),
            "{:?} {:?}",
            duo.host.phase(),
            duo.guest.phase()
        );
        duo.pass(2.0);
        assert!(duo.both(|p| *p == Phase::Playing));
    }
}

/// The host cannot hear the guest, but the guest hears the host and would never notice by itself.
#[test]
fn a_guest_that_is_not_heard_outside_a_run_finds_its_way_back() {
    script(|s| (s.no_knockdowns, s.end_at) = (true, Some(120)));
    let mut duo = Duo::new(15, ROUGH, Carrier::Wifi, config(Scenario::Run));
    let connected = |d: &Duo| {
        d.host
            .session
            .view()
            .seats
            .get(1)
            .is_some_and(|s| s.connected)
    };
    duo.pass(2.0);
    for results in [false, true] {
        if results {
            duo.play();
            assert!(duo.pass_until(5.0, |d| d.both(|p| *p == Phase::Results)));
        }
        duo.wire.net().up[0] = false;
        duo.pass(3.0);
        assert!(!connected(&duo));
        duo.wire.set_up(true);
        assert!(duo.pass_until(4.0, connected), "results: {results}");
        duo.pass(3.0);
        assert!(connected(&duo));
    }
    duo.guest.session.play_again();
    duo.host.session.play_again();
    assert!(duo.pass_until(5.0, |d| d.both(|p| *p == Phase::Playing)));
}

#[test]
fn drops_outside_a_run() {
    // In the lobby the seat is kept for ten seconds.
    let mut duo = Duo::new(9, CALM, Carrier::Wifi, config(Scenario::Run));
    duo.pass(1.0);
    duo.host.session.set_ready(true);
    duo.wire.set_up(false);
    duo.pass(3.0);
    assert_eq!(
        (duo.host.phase(), duo.guest.phase()),
        (Phase::Lobby, Phase::Connecting)
    );
    assert!(!duo.host.session.view().seats[1].connected);
    duo.wire.set_up(true);
    assert!(duo.pass_until(4.0, |d| d.guest.phase() == Phase::Lobby));
    duo.wire.set_up(false);
    duo.pass(12.0);
    assert_eq!(duo.host.session.view().seats.len(), 1);
    assert!(matches!(
        duo.guest.phase(),
        Phase::Closed(crate::Closed::Unreachable)
    ));

    // On the results screen nobody is thrown out.
    script(|s| (s.no_knockdowns, s.end_at) = (true, Some(120)));
    let mut duo = Duo::new(10, CALM, Carrier::Bluetooth, config(Scenario::Run));
    duo.play();
    duo.pass(3.0);
    duo.wire.sever();
    duo.wire.set_up(false);
    duo.pass(20.0);
    assert!(duo.both(|p| *p == Phase::Results));
    duo.wire.set_up(true);
    duo.guest.session.play_again();
    duo.host.session.play_again();
    // The host has given up on the seat, so the phone comes in as a new guest and gets ready once more.
    duo.pass(3.0);
    if !duo.both(|p| matches!(p, Phase::Countdown(_) | Phase::Playing)) {
        assert!(
            duo.both(|p| *p == Phase::Lobby),
            "{:?} {:?}",
            duo.host.phase(),
            duo.guest.phase()
        );
        duo.play();
    }
}

#[test]
fn several_dropouts_in_one_run_still_end_in_agreement() {
    script(|s| (s.no_knockdowns, s.end_at) = (true, Some(1500)));
    let mut duo = Duo::new(11, ROUGH, Carrier::Bluetooth, config(Scenario::Run));
    duo.play();
    for round in 0..4 {
        duo.pass(3.0);
        if round % 2 == 0 {
            duo.wire.sever();
        } else {
            duo.wire.set_up(false);
            duo.pass(2.5);
            duo.wire.set_up(true);
        }
        assert!(duo.pass_until(10.0, |d| d.both(|p| *p == Phase::Playing)));
    }
    assert!(duo.pass_until(30.0, |d| d.both(|p| *p == Phase::Results)));
    let (host, guest) = (duo.host.world(), duo.guest.world());
    assert_eq!(
        (host.score, host.over, host.pieces.len()),
        (guest.score, guest.over, guest.pieces.len())
    );
    for player in 0..2u8 {
        let used: Vec<u32> = script(|s| {
            s.actions
                .iter()
                .filter(|a| a.1 == player)
                .map(|a| a.2)
                .collect()
        });
        assert!(
            used.windows(2).all(|w| w[1] > w[0]),
            "never twice, never out of order"
        );
    }
}

/// Outages of every kind at any moment, some while the last one is still being mended. Whatever happens, both phones must come to the same
/// end, and never use an action twice.
#[test]
fn chaos_ends_the_same_on_both_phones() {
    let mut ends = [0, 0];
    for seed in seeds(5000) {
        script(|s| {
            *s = Script {
                no_knockdowns: true,
                end_at: Some(1200),
                ..Default::default()
            }
        });
        let carrier = if seed % 2 == 0 {
            Carrier::Wifi
        } else {
            Carrier::Bluetooth
        };
        let mut duo = Duo::new(seed, ROUGH, carrier, config(Scenario::Run));
        duo.play();
        let mut dice = Dice(seed);
        for _ in 0..5 {
            duo.pass(0.3 + dice.unit() * 5.0);
            match dice.below(5) {
                0 => duo.wire.sever(),
                1 => duo.wire.net().up[0] = false,
                2 => duo.wire.net().up[1] = false,
                _ => duo.wire.set_up(false),
            }
            if dice.below(4) == 0 {
                if dice.below(2) == 0 {
                    &mut duo.host
                } else {
                    &mut duo.guest
                }
                .session
                .pause();
            }
            // Sometimes longer than anyone will wait.
            duo.pass(dice.unit() * 6.0 + if dice.below(8) == 0 { 9.0 } else { 0.0 });
            duo.wire.set_up(true);
        }
        let over =
            |d: &Duo| d.both(|p| *p == Phase::Results) || d.both(|p| *p == Phase::Interrupted);
        for _ in 0..60 {
            if duo.pass_until(1.0, over) {
                break;
            }
            duo.host.session.resume();
        }
        duo.pass(5.0);
        assert!(
            over(&duo),
            "seed {seed}: {:?} {:?}",
            duo.host.phase(),
            duo.guest.phase()
        );
        assert_eq!(
            duo.host.world().score,
            duo.guest.world().score,
            "seed {seed}"
        );
        ends[(duo.host.phase() == Phase::Results) as usize] += 1;
        for player in 0..2u8 {
            let used: Vec<u32> = script(|s| {
                s.actions
                    .iter()
                    .filter(|a| a.1 == player)
                    .map(|a| a.2)
                    .collect()
            });
            assert!(
                used.windows(2).all(|w| w[1] > w[0]),
                "seed {seed}, player {player}: {used:?}"
            );
        }
        // And they can go again: from a run that stopped early by way of the room, where both have to say so.
        let early = duo.host.phase() == Phase::Interrupted;
        duo.host.session.play_again();
        duo.guest.session.play_again();
        if early {
            duo.pass(4.0);
            assert!(duo.both(|p| *p == Phase::Lobby), "seed {seed}");
            duo.host.session.set_ready(true);
            duo.guest.session.set_ready(true);
        }
        assert!(
            duo.pass_until(8.0, |d| d.both(|p| *p == Phase::Playing)),
            "seed {seed}: {:?} {:?}",
            duo.host.phase(),
            duo.guest.phase()
        );
    }
    println!("chaos: {} runs interrupted, {} finished", ends[0], ends[1]);
}

/// A link from this phone that delivers whatever the test puts in it.
#[derive(Clone, Default)]
pub struct Trough(Arc<Mutex<VecDeque<Vec<u8>>>>, usize);

impl Trough {
    pub fn of(phone: usize) -> Trough {
        Trough(Arc::default(), phone)
    }
    pub fn pour(&self, packet: Vec<u8>) {
        self.0.lock().unwrap().push_back(packet);
    }
}

impl Link for Trough {
    fn send(&mut self, packet: &[u8]) {
        assert!(packet.len() <= MAX_PACKET);
    }
    fn recv(&mut self) -> Option<Vec<u8>> {
        self.0.lock().unwrap().pop_front()
    }
    fn is_open(&self) -> bool {
        true
    }
    fn device(&self) -> String {
        format!("phone {}", self.1)
    }
}

struct OneDoor(Option<Trough>);

impl Listener for OneDoor {
    fn accept(&mut self) -> Option<Box<dyn Link>> {
        self.0.take().map(|l| Box::new(l) as Box<dyn Link>)
    }
}

/// A packet that is random, damaged, cut short, too long, or real but out of place.
pub fn rubbish(dice: &mut Dice, tape: &[Vec<u8>], at: usize) -> Vec<u8> {
    let real = |dice: &mut Dice| {
        // Mostly from around the same moment, so that it is taken seriously.
        let i = if dice.below(4) == 0 {
            dice.below(tape.len())
        } else {
            at + dice.below(20)
        };
        tape[i % tape.len()].clone()
    };
    let mut packet = real(dice);
    match dice.below(10) {
        0 => (0..dice.below(1400)).map(|_| dice.next() as u8).collect(),
        1 => {
            packet.truncate(dice.below(packet.len() + 1));
            packet
        }
        2 => {
            packet.extend((0..dice.below(1200)).map(|_| dice.next() as u8));
            packet
        }
        3 => {
            // The right header with nonsense behind it.
            packet.truncate(16);
            packet.extend((0..dice.below(600)).map(|_| dice.next() as u8));
            packet
        }
        4 => packet,
        _ => {
            for _ in 0..1 + dice.below(6) {
                let i = dice.below(packet.len());
                packet[i] = match dice.below(3) {
                    0 => packet[i] ^ 1 << dice.below(8),
                    1 => [0, 0xff, 0x7f, 0x80][dice.below(4)],
                    _ => dice.next() as u8,
                };
            }
            packet
        }
    }
}

/// The app looks things up in the view without asking whether they are there.
pub fn event_and_view_are_sane(s: &mut Session) {
    assert!(s.drain_events().iter().all(event_is_sane));
    let view = s.view();
    assert!((view.me as usize) < view.world.players.len() && !view.seats.is_empty());
    assert!((view.me as usize) < view.seats.len());
    assert!(view
        .world
        .offer
        .as_ref()
        .is_none_or(|o| (o.passage as usize) < Arena::of(view.config.place).passages.len()));
    assert!(
        view.world.pieces.len() <= 1024
            && view.world.players.len() <= MAX_PLAYERS
            && view.seats.len() <= MAX_PLAYERS
    );
    let ok = |pos: glam::Vec2, yaw: f32| pos.is_finite() && yaw.is_finite();
    assert!(view.world.players.iter().all(|p| ok(p.pos, p.yaw)));
    assert!(view.world.pieces.iter().all(|p| ok(p.pos, p.yaw)));
    // What has come in from outside is held to more: it is to be drawn as it is.
    if view.me != 0 {
        let World {
            pieces,
            ways,
            circles,
            ..
        } = &view.world;
        let odd = pieces.iter().find(|p| !piece_is_sane(p));
        assert!(odd.is_none(), "{odd:?}");
        assert!(ways.len() <= pieces.len() && ways.iter().all(way_is_sane));
        assert!(circles.len() <= pieces.len() && circles.iter().all(circle_is_sane));
    }
}

#[test]
fn two_hundred_thousand_bad_packets() {
    // Record what a real run looks like, from both ends.
    script(|s| (s.no_knockdowns, s.end_at) = (true, Some(900)));
    let mut duo = Duo::new(12, CALM, Carrier::Wifi, config(Scenario::Run));
    duo.wire.net().tape = Some(Vec::new());
    duo.play();
    duo.pass(17.0);
    let tape = duo.wire.net().tape.take().unwrap();
    let secret = *duo.host.session.secret_for_tests();
    let (from_host, from_guest): (Vec<_>, Vec<_>) = tape.into_iter().partition(|p| from_host(p));
    assert!(from_host.len() > 300 && from_guest.len() > 300);

    script(|s| s.end_at = None);
    let mut dice = Dice(99);
    let mut fed = 0;
    let mut reached = [0; 2];
    while fed < 200_000 {
        // Fresh sessions now and then: a damaged packet may well close one, and that is fine.
        let (to_host, to_guest) = (Trough::of(1), Trough::default());
        let mut host = Session::host_with(
            guest("Heron", 3),
            config(Scenario::Run),
            Some(Box::new(OneDoor(Some(to_host.clone())))),
            Carrier::Wifi,
            WATCHED,
        );
        let mut line = Some(to_guest.clone());
        let connect = Box::new(move || line.take().map(|l| Box::new(l) as Box<dyn Link>));
        let mut joined = Session::join_with(
            guest("Otter", 5),
            guest("Heron", 3),
            connect,
            Carrier::Wifi,
            WATCHED,
        );
        // The recording holds the number that the first host gave.
        *host.secret_for_tests() = secret;
        joined.update(0.01, PlayerInput::default());
        host.set_ready(true);
        let honest = dice.below(150);
        for round in 0..400 {
            // The guest only listens to the connection it asked for last, so relabel the recording to match.
            let session = joined.session_id_for_tests().to_le_bytes();
            for (tape, trough, relabel) in [
                (&from_guest, &to_host, false),
                (&from_host, &to_guest, true),
            ] {
                for _ in 0..5 {
                    // Begin with a little of the real thing, to get past the door.
                    let mut packet = if round < honest {
                        tape[round % tape.len()].clone()
                    } else {
                        rubbish(&mut dice, tape, round)
                    };
                    if relabel && packet.len() >= 6 && dice.below(20) != 0 {
                        packet[2..6].copy_from_slice(&session);
                    }
                    trough.pour(packet);
                    fed += 1;
                }
            }
            if round % 50 == 0 {
                host.play_again();
                joined.play_again();
                joined.set_ready(true);
            }
            for s in [&mut host, &mut joined] {
                s.update(1.0 / 60.0, PlayerInput::default());
                event_and_view_are_sane(s);
            }
            reached[0] += (host.view().phase == Phase::Playing) as u32;
            reached[1] += (joined.view().phase == Phase::Playing) as u32;
        }
    }
    println!("{fed} bad packets; frames spent playing regardless: {reached:?}");
    assert!(
        reached.iter().all(|&r| r > 200),
        "the rubbish must get as far as a run to prove anything: {reached:?}"
    );
}

/// Anyone on the network can send to the host. Without the session id it must not matter.
#[test]
fn a_run_does_not_notice_a_stranger_shouting() {
    let mut duo = playing(13, CALM, Carrier::Wifi);
    let mut dice = Dice(5);
    duo.wire.net().tape = Some(Vec::new());
    duo.pass(1.0);
    let tape = duo.wire.net().tape.take().unwrap();
    let start = duo.host.world().tick;
    for round in 0..300 {
        let mut stranger = duo.wire.dial().unwrap();
        for _ in 0..10 {
            let mut packet = rubbish(&mut dice, &tape, round);
            packet.truncate(MAX_PACKET);
            if packet.len() >= 6 {
                packet[2] ^= 0x55;
            }
            if !packet.is_empty() {
                stranger.send(&packet);
            }
        }
        duo.pass(1.0 / 60.0);
        assert!(duo.both(|p| *p == Phase::Playing));
    }
    assert!(duo.host.world().tick - start > 290);
}

/// Copies of old packets, sent again later from the same address, change nothing.
#[test]
fn replayed_packets_change_nothing() {
    let mut duo = playing(14, CALM, Carrier::Wifi);
    let used = script(|s| s.actions.len());
    let session = duo.guest.session.session_id_for_tests();
    duo.wire.net().tape = Some(Vec::new());
    duo.pass(2.0);
    let tape = duo.wire.net().tape.take().unwrap();
    assert!(tape
        .iter()
        .all(|p: &Vec<u8>| p[2..6] == u32::to_le_bytes(session)));
    duo.wire.replay(&tape);
    duo.pass(2.0);
    duo.wire.replay(&tape);
    duo.pass(2.0);
    assert!(duo.both(|p| *p == Phase::Playing));
    let numbers: Vec<u32> = script(|s| {
        s.actions[used..]
            .iter()
            .filter(|a| a.1 == 1)
            .map(|a| a.2)
            .collect()
    });
    assert!(numbers.windows(2).all(|w| w[1] == w[0] + 1), "{numbers:?}");
    assert!(duo.guest.session.drift().unwrap().last < 0.3);
}
