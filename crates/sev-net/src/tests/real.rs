//! Four sessions over real sockets on this computer. No beacon, so nothing leaves it. Nothing here depends on how fast the computer is: the
//! long limits only stop a broken build from hanging.

use super::net::*;
use crate::lan::{dialler, UdpListener};
use crate::rules::REAL;
use crate::session::Session;
use crate::wire::ToHost;
use crate::{Carrier, Closed, Phase, Room};
use glam::Vec2;
use sev_sim::{PlayerInput, RunConfig, Scenario};
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(50);

struct Table {
    sessions: Vec<Session>,
    at: SocketAddr,
    last: Instant,
    start: Instant,
    /// Seconds the host's updates took.
    cost: Vec<f64>,
    /// Between two frames.
    rest: Duration,
    /// A guest made by hand, in the last seat.
    crow: Option<Crow>,
}

impl Table {
    fn of(phones: usize, crow: bool) -> Table {
        let (listener, addr) = UdpListener::open().unwrap();
        let at = SocketAddr::from((Ipv4Addr::LOCALHOST, addr.port()));
        let config = RunConfig {
            scenario: Scenario::Quiet,
            ..Default::default()
        };
        let door = Some(Box::new(listener) as _);
        let host = Session::host_with(guest("Heron", 0), config, door, Carrier::Wifi, REAL);
        let mut table = Table {
            sessions: vec![host],
            at,
            last: Instant::now(),
            start: Instant::now(),
            cost: Vec::new(),
            rest: Duration::from_millis(5),
            crow: None,
        };
        for i in 1..phones {
            let room = Room::at(at);
            assert_eq!(room.max_players, 4);
            table.sessions.push(Session::join_with(
                guest(["", "Otter", "Crane", "Badger"][i], i as u8),
                room.host.clone(),
                dialler(&room),
                Carrier::Wifi,
                REAL,
            ));
            table.until("it gets in", |t| t.sessions[i].view().phase == Phase::Lobby);
        }
        if crow {
            let mut crow = Crow::new(&Wire::new(0, CALM), 9, 5);
            crow.link = dialler(&Room::at(at))().unwrap();
            crow.knock();
            table.crow = Some(crow);
            table.until("it gets in too", |t| t.crow.as_ref().unwrap().seated);
            table.crow.as_mut().unwrap().says(ToHost::Ready(true));
        }
        table.sessions.iter_mut().for_each(|s| s.set_ready(true));
        table.until("the run starts", |t| {
            t.sessions.iter().all(|s| s.view().phase == Phase::Playing)
        });
        table
    }

    fn frame(&mut self) {
        std::thread::sleep(self.rest);
        let dt = self.last.elapsed().as_secs_f32();
        self.last = Instant::now();
        for (i, session) in self.sessions.iter_mut().enumerate() {
            let input = PlayerInput {
                mv: Vec2::from_angle(i as f32 * 1.5),
                ..Default::default()
            };
            let start = worked();
            session.update(dt, input);
            if i == 0 {
                self.cost.push(worked() - start);
            }
        }
        if let Some(crow) = &mut self.crow {
            crow.wire.net().now = self.start.elapsed().as_secs_f64();
            crow.hears();
        }
    }

    fn until(&mut self, what: &str, done: impl Fn(&Table) -> bool) {
        while !done(self) {
            self.frame();
            let phases: Vec<Phase> = self.sessions.iter().map(|s| s.view().phase).collect();
            assert!(self.start.elapsed() < LIMIT, "{what}: {phases:?}");
        }
    }

    fn tick(&self, i: usize) -> u32 {
        self.sessions[i].view().world.tick
    }
}

#[test]
fn four_sessions_play_over_real_sockets() {
    let mut table = Table::of(4, false);
    table.until("everybody follows", |t| (0..4).all(|i| t.tick(i) >= 90));
    for (i, session) in table.sessions.iter().enumerate() {
        let view = session.view();
        assert_eq!((view.me as usize, view.seats.len()), (i, 4));
        assert_eq!(view.world.players.len(), 4);
        assert!(view.seats.iter().all(|s| s.connected && !s.gone));
        assert!(view.rtt_ms.is_some());
    }
    // One leaves and the rest go on, and then the host closes the room.
    table.sessions[2].leave();
    let from = table.tick(0);
    table.until("the others go on", |t| {
        let gone = |i: usize| t.sessions[i].view().seats[2].gone;
        [0, 1, 3].iter().all(|&i| gone(i) && t.tick(i) > from + 60)
    });
    for i in [0, 1, 3] {
        assert_eq!(table.sessions[i].view().phase, Phase::Playing);
    }
    table.sessions[0].leave();
    table.until("they hear it", |t| {
        [1, 3]
            .iter()
            .all(|&i| t.sessions[i].view().phase == Phase::Closed(Closed::HostLeft))
    });
    let score = |i: usize| table.sessions[i].view().world.score;
    assert!(score(0) == score(1) && score(1) == score(3));
}

/// Floods from another thread until told to stop: twenty packets of 300 bytes a millisecond, which is about what a phone can send.
fn flood(
    stop: &Arc<AtomicBool>,
    mut packet: Vec<u8>,
    mut send: impl FnMut(&[u8]) + Send + 'static,
) -> JoinHandle<u32> {
    let told = stop.clone();
    std::thread::spawn(move || {
        packet.resize(300, 0x5a);
        let mut sent = 0;
        while !told.load(Ordering::Relaxed) {
            (0..20).for_each(|_| send(&packet));
            sent += 20;
            std::thread::sleep(Duration::from_millis(1));
        }
        sent
    })
}

/// From somebody who is not even in the room, and from somebody with a seat in it. As long as the host comes round before its socket is full,
/// it reads the lot, and everybody plays on. When it is full every time, others may drop out, but its frame is no longer for it, and they are
/// back when it is over.
#[test]
fn a_flooded_socket_does_not_slow_the_host() {
    for seated in [false, true] {
        let mut table = Table::of(3, seated);
        table.until("everybody follows", |t| (0..3).all(|i| t.tick(i) >= 60));
        table.cost.clear();
        let from = table.tick(0);
        table.until("a quiet second", |t| t.tick(0) > from + 60);
        let (quiet, _) = usual_and_high(std::mem::take(&mut table.cost));
        let before = table.sessions[0].stats().packets_in;

        let stop = Arc::new(AtomicBool::new(false));
        let mut packet = vec![crate::wire::MAGIC, crate::wire::PROTOCOL];
        let flood = if let Some(mut crow) = table.crow.take() {
            packet.extend(crow.channel.session.to_le_bytes());
            let mut sent = 0;
            flood(&stop, packet, move |packet| {
                // Now and then it says it is still there.
                if sent % 200 == 0 {
                    crow.hears();
                }
                sent += 1;
                crow.link.send(packet);
            })
        } else {
            let (at, socket) = (table.at, UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap());
            flood(&stop, packet, move |packet| {
                let _ = socket.send_to(packet, at);
            })
        };
        let (from, began) = (table.tick(0), Instant::now());
        table.until("two flooded seconds", |t| t.tick(0) > from + 120);
        for session in &table.sessions {
            assert_eq!(session.view().phase, Phase::Playing);
            assert!(session.view().seats[..3].iter().all(|s| s.connected));
        }
        table.rest = Duration::from_millis(18);
        (0..100).for_each(|_| table.frame());
        table.rest = Duration::from_millis(5);
        let seconds = began.elapsed().as_secs_f64();
        stop.store(true, Ordering::Relaxed);
        let sent = flood.join().unwrap() as f64 / seconds;
        let read = (table.sessions[0].stats().packets_in - before) as f64 / seconds;
        let (usual, high) = usual_and_high(std::mem::take(&mut table.cost));
        println!(
            "seated: {seated}. {sent:.0} packets a second, {read:.0} of them read by the room: a frame takes {:.0} us instead of {:.0}, 99 of 100 under {:.0}",
            usual * 1e6,
            quiet * 1e6,
            high * 1e6
        );
        assert!(!seated || read > 1000.0, "only {read} a second got there");
        assert!(high < LONGEST_FRAME, "{high} s");
        table.until("everybody is there again", |t| {
            t.sessions.iter().all(|s| {
                let there = s.view().seats[..3].iter().all(|s| s.connected);
                there && s.view().phase == Phase::Playing
            })
        });
    }
}
