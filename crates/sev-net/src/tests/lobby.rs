//! Coming, going, starting, pausing, playing again.

use super::net::*;
use crate::link::{Link, Listener};
use crate::session::Session;
use crate::wire::PROTOCOL;
use crate::{Carrier, Closed, Phase};
use sev_sim::{PlayerInput, RunConfig, Scenario};

fn joiner(wire: &Wire) -> Phone {
    Phone::new(
        Session::join_with(
            guest("Third", 1),
            guest("Heron", 3),
            wire.dialler(),
            Carrier::Wifi,
            WATCHED,
        ),
        9,
        1.0 / 60.0,
    )
}

/// Run a third phone alongside the two.
fn pass_with(duo: &mut Duo, third: &mut Phone, seconds: f64) {
    for _ in 0..(seconds * 60.0) as u32 {
        duo.pass(1.0 / 60.0);
        third.session.update(1.0 / 60.0, PlayerInput::default());
    }
}

#[test]
fn both_phones_see_each_other_get_ready_and_count_down_together() {
    let mut duo = Duo::new(1, ROUGH, Carrier::Wifi, config(Scenario::Run));
    assert_eq!(duo.guest.phase(), Phase::Connecting);
    assert!(duo.pass_until(3.0, |d| d.guest.phase() == Phase::Lobby));
    duo.pass(0.5);
    for (me, phone) in [&duo.host, &duo.guest].into_iter().enumerate() {
        let view = phone.session.view();
        assert_eq!(view.me as usize, me);
        assert_eq!(
            view.seats
                .iter()
                .map(|s| (s.guest.name.as_str(), s.guest.crest))
                .collect::<Vec<_>>(),
            [("Heron", 3), ("Otter", 5)]
        );
        assert!(view.seats.iter().all(|s| s.connected && !s.ready));
    }
    duo.host.session.set_ready(true);
    duo.pass(1.0);
    assert!(duo.both(|p| *p == Phase::Lobby) && duo.guest.session.view().seats[0].ready);
    duo.guest.session.set_ready(true);
    duo.pass(1.0);
    let (Phase::Countdown(a), Phase::Countdown(b)) = (duo.host.phase(), duo.guest.phase()) else {
        panic!("no countdown")
    };
    assert!((a - b).abs() < 0.1, "{a} {b}");
    // Second thoughts.
    duo.guest.session.set_ready(false);
    duo.pass(0.5);
    assert!(duo.both(|p| *p == Phase::Lobby));
    duo.guest.session.set_ready(true);
    assert!(duo.pass_until(4.0, |d| d.both(|p| *p == Phase::Playing)));
    assert_eq!(
        duo.guest.session.view().config,
        duo.host.session.view().config
    );
}

#[test]
fn the_host_chooses_the_settings() {
    let mut duo = Duo::new(2, CALM, Carrier::Wifi, config(Scenario::Run));
    duo.pass(1.0);
    let wanted = RunConfig {
        seed: 5,
        players: 1,
        scenario: Scenario::Quiet,
        passages: false,
        ..Default::default()
    };
    duo.host.session.set_config(wanted);
    duo.guest.session.set_config(RunConfig::default());
    duo.pass(0.5);
    assert_eq!(
        duo.guest.session.view().config,
        RunConfig {
            players: 2,
            ..wanted
        }
    );
    duo.play();
    duo.host.session.set_config(RunConfig::default());
    assert_eq!(
        duo.host.session.view().config.scenario,
        Scenario::Quiet,
        "not during a run"
    );
}

/// The try-out is for one player: no room opens for it, and none that is open changes to it. Alone it plays.
#[test]
fn no_room_opens_for_the_try_out() {
    let wanted = config(Scenario::Tryout);
    assert!(Session::host_wifi_on(guest("Heron", 3), wanted, 0).is_err());
    let mut duo = Duo::new(4, CALM, Carrier::Bluetooth, wanted);
    duo.pass(2.0);
    assert_eq!(duo.host.phase(), Phase::Closed(Closed::Left));
    assert_eq!(duo.guest.phase(), Phase::Connecting);
    let mut duo = Duo::new(5, CALM, Carrier::Wifi, config(Scenario::Run));
    duo.pass(1.0);
    duo.host.session.set_config(wanted);
    duo.pass(0.5);
    assert!([&duo.host, &duo.guest]
        .iter()
        .all(|p| p.session.view().config.scenario == Scenario::Run));
    let mut alone = Session::practice(guest("Heron", 3), wanted);
    alone.start_now();
    (0..300).for_each(|_| alone.update(1.0 / 60.0, PlayerInput::default()));
    let view = alone.view();
    assert_eq!((view.phase, view.world.players.len()), (Phase::Playing, 1));
    assert_eq!(view.config.scenario, Scenario::Tryout);
}

/// A Bluetooth room holds two. For a full Wi-Fi room see `party.rs`.
#[test]
fn a_third_phone_is_told_the_room_is_full() {
    let mut duo = Duo::new(3, ROUGH, Carrier::Bluetooth, config(Scenario::Run));
    duo.pass(1.5);
    let mut third = joiner(&duo.wire);
    pass_with(&mut duo, &mut third, 2.0);
    assert_eq!(third.phase(), Phase::Closed(Closed::RoomFull));
    duo.play();
    let mut fourth = joiner(&duo.wire);
    pass_with(&mut duo, &mut fourth, 2.0);
    assert_eq!(fourth.phase(), Phase::Closed(Closed::RoomFull));
    assert!(
        duo.both(|p| *p == Phase::Playing),
        "and nobody else noticed"
    );
}

/// Makes its phone look like it runs another version of the game.
struct OtherVersion(Box<dyn Link>);

impl Link for OtherVersion {
    fn send(&mut self, packet: &[u8]) {
        let mut packet = packet.to_vec();
        packet[1] = PROTOCOL + 1;
        self.0.send(&packet);
    }
    fn recv(&mut self) -> Option<Vec<u8>> {
        self.0.recv()
    }
    fn is_open(&self) -> bool {
        self.0.is_open()
    }
}

#[test]
fn another_version_is_told_so() {
    let mut duo = Duo::new(4, ROUGH, Carrier::Wifi, config(Scenario::Run));
    let wire = duo.wire.clone();
    let connect = Box::new(move || {
        wire.dial()
            .map(|l| Box::new(OtherVersion(l)) as Box<dyn Link>)
    });
    duo.guest = Phone::new(
        Session::join_with(
            guest("Old", 1),
            guest("Heron", 3),
            connect,
            Carrier::Wifi,
            WATCHED,
        ),
        9,
        1.0 / 60.0,
    );
    duo.pass(2.0);
    assert_eq!(duo.guest.phase(), Phase::Closed(Closed::WrongVersion));
    assert_eq!(duo.host.session.view().seats.len(), 1);
}

/// The link of a phone with the version before this one, 9 as in 0.2.0: whatever it sends says so, and it takes in nothing of this one's but what no
/// version changes. The answers of 0.2.0 are the same as here.
struct Older(Box<dyn Link>);

fn turned(mut packet: Vec<u8>) -> Vec<u8> {
    packet[1] = match packet[1] {
        PROTOCOL => PROTOCOL - 1,
        version if version == PROTOCOL - 1 => PROTOCOL,
        version => version,
    };
    packet
}

impl Link for Older {
    fn send(&mut self, packet: &[u8]) {
        self.0.send(&turned(packet.to_vec()));
    }
    fn recv(&mut self) -> Option<Vec<u8>> {
        self.0.recv().map(turned)
    }
    fn is_open(&self) -> bool {
        self.0.is_open()
    }
    fn device(&self) -> String {
        self.0.device()
    }
}

struct OlderDoor(Box<dyn Listener>);

impl Listener for OlderDoor {
    fn accept(&mut self) -> Option<Box<dyn Link>> {
        let link = self.0.accept()?;
        Some(Box::new(Older(link)))
    }
}

/// 0.2.0 and this version, either of them hosting, over Wi-Fi and Bluetooth, on good links and bad: whoever wants to join is told why not within seconds,
/// no game begins, the host never notices, and with somebody of its own version it plays as ever.
#[test]
fn two_versions_never_play_and_never_hang() {
    for (carrier, weather) in [
        (Carrier::Wifi, CALM),
        (Carrier::Wifi, ROUGH),
        (Carrier::Bluetooth, RADIO),
        (Carrier::Bluetooth, POOR),
    ] {
        for old_host in [true, false] {
            let who = format!("{carrier:?}, the older one hosts: {old_host}");
            let session = |wire: &Wire, older: bool| {
                let wire = wire.clone();
                let connect = Box::new(move || {
                    let link = wire.dial()?;
                    Some(match older {
                        true => Box::new(Older(link)) as Box<dyn Link>,
                        false => link,
                    })
                });
                let (me, host) = (guest("Otter", 5), guest("Heron", 3));
                let session = Session::join_with(me, host, connect, carrier, WATCHED);
                Phone::new(session, 9, 1.0 / 60.0)
            };
            let mut duo = Duo::new(40, weather, carrier, config(Scenario::Run));
            if old_host {
                let door = Box::new(OlderDoor(duo.wire.listener()));
                let (me, rules) = (guest("Heron", 3), config(Scenario::Run));
                let host = Session::host_with(me, rules, Some(door), carrier, WATCHED);
                duo.host = Phone::new(host, 41, 1.0 / 60.0);
            }
            duo.guest = session(&duo.wire, !old_host);
            duo.host.session.set_ready(true);
            let no = Phase::Closed(Closed::WrongVersion);
            assert!(duo.pass_until(4.0, |d| d.guest.phase() == no), "{who}");
            duo.pass(10.0);
            assert_eq!((duo.guest.phase(), duo.host.phase()), (no, Phase::Lobby));
            assert_eq!(duo.guest.phases, [Phase::Connecting, no], "{who}");
            assert_eq!(duo.host.phases, [Phase::Lobby], "{who}");
            assert_eq!(duo.host.session.view().seats.len(), 1, "{who}");
            // Somebody with the host's own version is not kept out by it.
            duo.guest = session(&duo.wire, old_host);
            duo.play();
        }
    }
}

#[test]
fn nobody_there() {
    let duo = Duo::new(5, CALM, Carrier::Wifi, config(Scenario::Run));
    duo.wire.set_up(false);
    let mut lonely = joiner(&duo.wire);
    for _ in 0..60 * 9 {
        lonely.session.update(1.0 / 60.0, PlayerInput::default());
    }
    assert_eq!(lonely.phase(), Phase::Closed(Closed::Unreachable));
}

#[test]
fn leaving_is_heard_at_once() {
    // The host, from the lobby.
    let mut duo = Duo::new(6, ROUGH, Carrier::Wifi, config(Scenario::Run));
    duo.pass(1.5);
    duo.host.session.leave();
    assert_eq!(duo.host.phase(), Phase::Closed(Closed::Left));
    duo.pass(0.4);
    assert_eq!(duo.guest.phase(), Phase::Closed(Closed::HostLeft));

    // The host, in the middle of a run, by simply being dropped.
    let mut duo = Duo::new(7, CALM, Carrier::Bluetooth, config(Scenario::Run));
    duo.play();
    duo.pass(2.0);
    let elsewhere = Session::practice(guest("Heron", 3), RunConfig::default());
    drop(std::mem::replace(&mut duo.host.session, elsewhere));
    duo.pass(0.2);
    assert_eq!(duo.guest.phase(), Phase::Closed(Closed::HostLeft));
    assert!(
        duo.guest.world().score.ticks > 60,
        "the last score stays on screen"
    );

    // The guest, in the middle of a run; then a new one takes the seat.
    let mut duo = Duo::new(8, ROUGH, Carrier::Wifi, config(Scenario::Run));
    duo.play();
    duo.pass(2.0);
    duo.guest.session.leave();
    duo.pass(0.4);
    assert_eq!(duo.guest.phase(), Phase::Closed(Closed::Left));
    assert_eq!(duo.host.phase(), Phase::Interrupted);
    assert!(duo.host.session.view().partner_left, "it said goodbye");
    assert!(!duo.host.session.view().seats[1].connected);
    duo.host.session.play_again();
    duo.pass(0.1);
    assert_eq!(
        (duo.host.phase(), duo.host.session.view().seats.len()),
        (Phase::Lobby, 1)
    );
    duo.guest = joiner(&duo.wire);
    duo.play();
    assert_eq!(duo.host.session.view().seats[1].guest.name, "Third");
}

#[test]
fn either_phone_can_pause_and_either_can_resume() {
    script(|s| s.no_knockdowns = true);
    let mut duo = Duo::new(11, ROUGH, Carrier::Wifi, config(Scenario::Run));
    duo.play();
    for by in [1u8, 0] {
        duo.pass(3.0);
        if by == 0 {
            &mut duo.host
        } else {
            &mut duo.guest
        }
        .session
        .pause();
        duo.pass(1.0);
        assert_eq!(
            (duo.host.phase(), duo.guest.phase()),
            (Phase::Paused { by }, Phase::Paused { by })
        );
        let stopped = script(|s| s.ticks);
        duo.pass(5.0);
        assert_eq!(script(|s| s.ticks), stopped, "time stands still");
        let (host, guest) = (duo.host.world(), duo.guest.world());
        assert_eq!((host.tick, host.score), (guest.tick, guest.score));
        for (a, b) in host.players.iter().zip(&guest.players) {
            assert!(a.pos.distance(b.pos) < 0.12, "{} {}", a.pos, b.pos);
        }
        // Whoever did not ask for it ends it.
        if by == 0 {
            &mut duo.guest
        } else {
            &mut duo.host
        }
        .session
        .resume();
        duo.pass(1.0);
        let (Phase::Resuming(a), Phase::Resuming(b)) = (duo.host.phase(), duo.guest.phase()) else {
            panic!("not resuming")
        };
        assert!((a - b).abs() < 0.1 && a > 1.5, "{a} {b}");
        assert!(duo.pass_until(3.0, |d| d.both(|p| *p == Phase::Playing)));
    }
}

#[test]
fn playing_again_keeps_the_company_and_changes_the_run() {
    for scenario in [Scenario::Run, Scenario::Night] {
        plays_again(scenario);
    }
}

fn plays_again(scenario: Scenario) {
    script(|s| (s.no_knockdowns, s.end_at) = (true, Some(300)));
    let mut duo = Duo::new(12, ROUGH, Carrier::Wifi, config(scenario));
    let mut seeds = Vec::new();
    for round in 0..3 {
        if round == 0 {
            duo.play();
        } else {
            // The guest asks first in one round and the host in the other.
            let (first, second) = if round == 1 {
                (&mut duo.guest, &mut duo.host)
            } else {
                (&mut duo.host, &mut duo.guest)
            };
            first.session.play_again();
            assert_eq!(second.phase(), Phase::Results);
            duo.pass(1.0);
            let (first, second) = if round == 1 {
                (&duo.guest, &duo.host)
            } else {
                (&duo.host, &duo.guest)
            };
            assert_eq!(
                (first.phase(), second.phase()),
                (Phase::Lobby, Phase::Results)
            );
            assert!(second.session.view().seats[1 - second.session.view().me as usize].ready);
            if round == 1 {
                &mut duo.host
            } else {
                &mut duo.guest
            }
            .session
            .play_again();
            assert!(
                duo.pass_until(1.7, |d| d.both(|p| *p == Phase::Playing)),
                "playing again is quick"
            );
            assert!(duo.guest.world().tick < 60, "a fresh run");
        }
        seeds.push(duo.guest.session.view().config.seed);
        assert_eq!(duo.host.session.view().config.seed, seeds[round]);
        assert!(duo.pass_until(8.0, |d| d.both(|p| *p == Phase::Results)));
        assert_eq!(duo.guest.world().score, duo.host.world().score);
        assert_eq!(duo.guest.world().tick, 300);
    }
    assert!(seeds[0] != seeds[1] && seeds[1] != seeds[2]);
    assert_eq!(duo.wire.links_made(), 1, "all over the same link");
    assert_eq!(duo.guest.session.view().seats.len(), 2);
}

#[test]
fn practice_is_a_room_of_one() {
    script(|s| s.end_at = Some(120));
    let session = Session::host_with(
        guest("Solo", 2),
        RunConfig::default(),
        None,
        Carrier::Wifi,
        WATCHED,
    );
    let mut solo = Phone::new(session, 5, 1.0 / 60.0);
    let frames = |solo: &mut Phone, n: u32| {
        (0..n).for_each(|_| {
            solo.session.update(
                1.0 / 60.0,
                PlayerInput {
                    mv: glam::Vec2::X,
                    ..Default::default()
                },
            );
            solo.events.extend(solo.session.drain_events());
        })
    };
    assert_eq!(
        (
            solo.phase(),
            solo.session.view().seats.len(),
            solo.world().players.len()
        ),
        (Phase::Lobby, 1, 1)
    );
    for _ in 0..2 {
        assert_eq!(solo.phase(), Phase::Lobby);
        solo.session.start_now();
        // Three seconds the first time, one when playing again.
        for (counting, rest) in [(60, 125), (50, 15)] {
            assert!(matches!(solo.phase(), Phase::Lobby | Phase::Countdown(_)));
            frames(&mut solo, counting);
            assert!(matches!(solo.phase(), Phase::Countdown(_)));
            frames(&mut solo, rest);
            assert_eq!(solo.phase(), Phase::Playing);
            solo.session.pause();
            frames(&mut solo, 5);
            assert_eq!(solo.phase(), Phase::Paused { by: 0 });
            solo.session.resume();
            frames(&mut solo, 185);
            assert_eq!(solo.phase(), Phase::Playing);
            frames(&mut solo, 120);
            assert_eq!(solo.phase(), Phase::Results);
            assert_eq!(solo.session.view().rtt_ms, None);
            solo.session.play_again();
        }
        frames(&mut solo, 1);
        solo.session.set_ready(false);
        frames(&mut solo, 1);
    }
}

/// The message that starts a run carries the place, and both phones' worlds say where they are.
#[test]
fn the_guest_learns_the_place_from_the_host() {
    let config = sev_sim::RunConfig {
        place: sev_sim::Place::Snow,
        ..config(Scenario::Night)
    };
    let mut duo = Duo::new(31, CALM, Carrier::Wifi, config);
    duo.play();
    duo.pass(2.0);
    for view in [duo.host.session.view(), duo.guest.session.view()] {
        assert_eq!(
            (view.config.place, view.world.place),
            (sev_sim::Place::Snow, sev_sim::Place::Snow)
        );
        assert_eq!(view.world.bell, sev_sim::Bell::default());
    }
}
