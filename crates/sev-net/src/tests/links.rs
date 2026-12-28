//! Links that are slow to open, hosts that stall while somebody joins, and what a returning phone has to prove.

use super::net::*;
use crate::link::Link;
use crate::session::{Connect, Session};
use crate::wire::{read_message, Header, Hello, Message, ToGuest, ToHost, Token};
use crate::{Carrier, Closed, Phase};
use sev_sim::Scenario;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// A link that takes a while to open, as a Bluetooth one does, or that fails after a while.
struct Slow {
    link: Box<dyn Link>,
    wire: Wire,
    ready: f64,
    fails: bool,
}

impl Link for Slow {
    fn send(&mut self, packet: &[u8]) {
        if !self.fails && self.wire.net().now >= self.ready {
            self.link.send(packet);
        }
    }
    fn recv(&mut self) -> Option<Vec<u8>> {
        self.link.recv()
    }
    fn is_open(&self) -> bool {
        if self.fails {
            self.wire.net().now < self.ready
        } else {
            self.link.is_open()
        }
    }
}

/// Every link takes `takes` seconds to open. The first `failures` give up after that instead.
fn slow(wire: &Wire, takes: f64, failures: usize) -> (Connect, Arc<AtomicUsize>) {
    let (wire, dials) = (wire.clone(), Arc::new(AtomicUsize::new(0)));
    let count = dials.clone();
    let connect = Box::new(move || {
        let link = wire.dial()?;
        let fails = count.fetch_add(1, Ordering::Relaxed) < failures;
        let ready = wire.net().now + takes;
        Some(Box::new(Slow {
            link,
            wire: wire.clone(),
            ready,
            fails,
        }) as Box<dyn Link>)
    });
    (connect, dials)
}

fn joining(seed: u64, takes: f64, failures: usize) -> (Duo, Arc<AtomicUsize>) {
    let mut duo = Duo::new(seed, CALM, Carrier::Bluetooth, config(Scenario::Run));
    let (connect, dials) = slow(&duo.wire, takes, failures);
    duo.guest = Phone::new(
        Session::join_with(
            guest("Otter", 5),
            guest("Heron", 3),
            connect,
            Carrier::Bluetooth,
            WATCHED,
        ),
        9,
        1.0 / 61.7,
    );
    (duo, dials)
}

#[test]
fn a_bluetooth_link_may_take_seconds_to_open() {
    for takes in [3.2, 7.0] {
        script(|s| s.no_knockdowns = true);
        let (mut duo, dials) = joining(21, takes, 0);
        assert!(
            duo.pass_until(takes + 1.0, |d| d.guest.phase() == Phase::Lobby),
            "{takes}: {:?}",
            duo.guest.phase()
        );
        assert_eq!(dials.load(Ordering::Relaxed), 1);
        duo.play();
        duo.pass(2.0);
        duo.wire.sever();
        assert!(
            duo.pass_until(takes + 1.0, |d| d.both(|p| matches!(p, Phase::Resuming(_)))),
            "{takes}: {:?} {:?}",
            duo.host.phase(),
            duo.guest.phase()
        );
        assert_eq!(dials.load(Ordering::Relaxed), 2);
    }
}

#[test]
fn a_failed_bluetooth_attempt_is_followed_at_once_by_another() {
    let (mut duo, dials) = joining(22, 1.0, 2);
    assert!(duo.pass_until(4.0, |d| d.guest.phase() == Phase::Lobby));
    assert_eq!(dials.load(Ordering::Relaxed), 3);
}

#[test]
fn the_first_bluetooth_join_is_given_twenty_five_seconds() {
    let (mut duo, _) = joining(23, 1000.0, 0);
    duo.pass(24.5);
    assert_eq!(duo.guest.phase(), Phase::Connecting);
    duo.pass(1.0);
    assert_eq!(duo.guest.phase(), Phase::Closed(Closed::Unreachable));
}

#[test]
fn a_host_that_stalls_while_someone_joins_still_seats_them() {
    for (asleep, carrier) in [
        (4.0, Carrier::Wifi),
        (5.0, Carrier::Wifi),
        (7.0, Carrier::Wifi),
        (12.0, Carrier::Bluetooth),
    ] {
        script(|s| s.no_knockdowns = true);
        let mut duo = Duo::new(24, CALM, carrier, config(Scenario::Run));
        // The host is not updated at all while the guest knocks.
        let stalled = duo.wire.net().now + asleep;
        while duo.wire.net().now < stalled {
            duo.wire.net().now += 0.001;
            let now = duo.wire.net().now;
            if ((now * 1000.0).round() as u64).is_multiple_of(16) {
                duo.guest.session.update(0.016, Default::default());
            }
        }
        assert!(duo.wire.links_made() > 1, "it has knocked again");
        assert!(
            duo.pass_until(2.0, |d| d.guest.phase() == Phase::Lobby),
            "asleep {asleep}: {:?}",
            duo.guest.phase()
        );
        duo.play();
        duo.pass(2.0);
        // The token it was given is the one the host now holds.
        duo.wire.sever();
        assert!(duo.pass_until(4.0, |d| d.both(|p| matches!(p, Phase::Resuming(_)))));
    }
}

/// The reliable messages a packet carries.
pub fn messages(packet: &[u8]) -> Vec<&[u8]> {
    let Some((header, mut rest)) = Header::read(packet) else {
        return Vec::new();
    };
    (0..header.messages)
        .map(|_| {
            let len = u16::from_le_bytes([rest[2], rest[3]]) as usize;
            let (bytes, after) = rest[4..].split_at(len);
            rest = after;
            bytes
        })
        .collect()
}

/// Room, token and join id as anybody listening to the first join would hear them.
fn overhear(tape: &[Vec<u8>]) -> (u64, Token, u64) {
    let (mut room, mut join) = (None, None);
    for packet in tape {
        let from_host = packet.get(15).is_some_and(|f| f & 0x20 != 0);
        for bytes in messages(packet) {
            if from_host {
                if let Some(Message::Control(ToGuest::Welcome {
                    room: id,
                    token: Some(token),
                    ..
                })) = read_message::<ToGuest>(bytes)
                {
                    room = Some((id, token));
                }
            } else if let Some(Message::Control(ToHost::Hello(hello))) =
                read_message::<ToHost>(bytes)
            {
                join = Some(hello.join);
            }
        }
    }
    let (room, token) = room.unwrap();
    (room, token, join.unwrap())
}

fn holds(packet: &[u8], token: &Token) -> bool {
    packet.windows(token.len()).any(|w| w == token)
}

#[test]
fn the_token_crosses_the_air_once() {
    script(|s| s.no_knockdowns = true);
    let mut duo = Duo::new(26, ROUGH, Carrier::Bluetooth, config(Scenario::Run));
    duo.wire.net().tape = Some(Vec::new());
    duo.play();
    duo.pass(1.0);
    let before = duo.wire.net().tape.replace(Vec::new()).unwrap();
    let (_, token, _) = overhear(&before);
    for _ in 0..2 {
        duo.wire.sever();
        assert!(duo.pass_until(5.0, |d| d.both(|p| matches!(p, Phase::Resuming(_)))));
        assert!(duo.pass_until(5.0, |d| d.both(|p| *p == Phase::Playing)));
    }
    let after = duo.wire.net().tape.take().unwrap();
    let proves = |bytes: &[u8]| {
        let message = read_message::<ToHost>(bytes);
        matches!(message, Some(Message::Control(ToHost::Hello(h))) if h.proof.is_some())
    };
    assert!(after.iter().flat_map(|p| messages(p)).any(proves));
    assert!(!after.iter().any(|p| holds(p, &token)));
}

/// A listener who has heard the room and the join id, but not the token.
#[test]
fn knowing_everything_but_the_token_gets_nobody_the_seat() {
    script(|s| s.no_knockdowns = true);
    let mut duo = Duo::new(27, CALM, Carrier::Wifi, config(Scenario::Run));
    duo.wire.net().tape = Some(Vec::new());
    duo.play();
    let tape = duo.wire.net().tape.take().unwrap();
    let (room, _, join) = overhear(&tape);
    for back in [Some(room), None] {
        let hello = Hello {
            guest: guest("Crow", 1),
            back,
            join,
            attempt: 1000,
            gave_up: true,
            echo: None,
            proof: None,
        };
        let mut crow = Crow::with(&duo.wire, 9, hello);
        crow.token = Some([0; 16]);
        crow.knock();
        for _ in 0..20 {
            duo.pass(0.02);
            crow.hears();
            assert!(duo.both(|p| *p == Phase::Playing), "nothing has changed");
        }
        assert_eq!(crow.refused, Some(Some(Closed::RoomFull)), "{back:?}");
        assert!(!crow.seated);
        assert_eq!(crow.hello.echo.is_some(), back.is_some());
    }
}
