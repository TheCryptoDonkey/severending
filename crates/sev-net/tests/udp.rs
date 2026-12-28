//! The real thing, briefly: two programs on this computer find each other by beacon and play over UDP. Nothing here depends on how fast the
//! computer is; the long limits only stop a broken build from hanging.

use sev_net::{Carrier, Guest, Phase, Room, Session, WifiBrowser};
use sev_sim::{PlayerInput, RunConfig, Scenario};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const PORT: &str = "SEV_NET_TEST_PORT";
const LIMIT: Duration = Duration::from_secs(50);

fn guest(name: &str) -> Guest {
    Guest {
        name: name.into(),
        crest: 4,
    }
}

/// Real frames, but a run on a busy computer may take as long as it likes.
fn frame(session: &mut Session, last: &mut Instant) {
    std::thread::sleep(Duration::from_millis(5));
    let dt = last.elapsed().as_secs_f32();
    *last = Instant::now();
    session.update(
        dt,
        PlayerInput {
            mv: glam::Vec2::X,
            ..Default::default()
        },
    );
}

/// The other program: this same test binary, started again by the test below. Does nothing when run as an ordinary test.
#[test]
fn host_program() {
    let Some(port) = std::env::var(PORT).ok().and_then(|p| p.parse().ok()) else {
        return;
    };
    let config = RunConfig {
        scenario: Scenario::Quiet,
        ..Default::default()
    };
    let mut session = Session::host_wifi_on(guest("Heron"), config, port).unwrap();
    let mut browser = WifiBrowser::on_port(port).unwrap();
    session.set_ready(true);
    let (start, mut last) = (Instant::now(), Instant::now());
    while start.elapsed() < LIMIT + Duration::from_secs(5)
        && session.view().phase != Phase::Interrupted
    {
        frame(&mut session, &mut last);
        assert_eq!(browser.poll(), [], "a host does not list its own room");
    }
    session.leave();
}

#[test]
fn two_programs_find_each_other_and_play() {
    let port = 30_000 + (std::process::id() % 20_000) as u16;
    let mut browser = WifiBrowser::on_port(port).unwrap();
    let mut host = Command::new(std::env::current_exe().unwrap())
        .args(["host_program", "--exact"])
        .env(PORT, port.to_string())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();

    let start = Instant::now();
    let mut found: Vec<Room> = Vec::new();
    while found.is_empty() && start.elapsed() < LIMIT {
        std::thread::sleep(Duration::from_millis(5));
        found = browser.poll();
    }
    assert_eq!(
        found.len(),
        1,
        "one room, however many interfaces it was heard on"
    );
    let room = &found[0];
    assert_eq!(
        (
            room.host.clone(),
            room.players,
            room.max_players,
            room.carrier
        ),
        (guest("Heron"), 1, 4, Carrier::Wifi)
    );

    let mut session = Session::join_wifi(guest("Otter"), room);
    session.set_ready(true);
    let mut last = Instant::now();
    let mut asked = false;
    // Far enough into the run for snapshots, inputs and corrections to have flowed both ways.
    while start.elapsed() < LIMIT && session.view().world.tick < 60 {
        frame(&mut session, &mut last);
        if session.view().phase == Phase::Lobby && !asked {
            session.set_ready(true);
            asked = true;
        }
        assert!(
            !matches!(session.view().phase, Phase::Closed(_) | Phase::Interrupted),
            "{:?}",
            session.view().phase
        );
    }
    let view = session.view();
    assert!(
        view.world.tick >= 60,
        "{:?} at tick {}",
        view.phase,
        view.world.tick
    );
    assert_eq!(view.seats[0].guest, guest("Heron"));
    assert!(view.rtt_ms.is_some() && !view.world.pieces.is_empty());
    session.leave();
    // The goodbye ends the run over there, and with it the other program.
    while host.try_wait().unwrap().is_none() && start.elapsed() < LIMIT + Duration::from_secs(10) {
        frame(&mut session, &mut last);
    }
    assert!(host.wait().unwrap().success());
}
