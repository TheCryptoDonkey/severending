//! The app's view of a session. The screens go through [`Run`], so a posed session (`demo`) can stand in for
//! a real one.

use sev_net::{Carrier, Drift, Guest, Room, Session, Stats, View};
use sev_sim::{Event, PieceId, PlayerInput, RunConfig};

pub use sev_net::{set_socket_binder, Connect as Connector, WifiBrowser};

pub trait Run {
    fn update(&mut self, dt: f32, input: PlayerInput);
    fn view(&self) -> &View;
    fn drain_events(&mut self) -> Vec<Event>;
    fn set_ready(&mut self, ready: bool);
    fn start_now(&mut self);
    /// The host's choice in the lobby.
    fn set_config(&mut self, _config: RunConfig) {}
    fn pause(&mut self);
    fn resume(&mut self);
    fn play_again(&mut self);
    fn leave(&mut self);
    /// Whether the host can take somebody's place away. Nothing shows it while this says no.
    fn can_remove(&self) -> bool {
        false
    }
    /// Only for the host, in the room and on the results.
    fn remove(&mut self, _seat: u8) {}
    /// While knocking: whether the host has said that we get in at the next break. A posed run does not say.
    fn waits_for_a_break(&self) -> Option<bool> {
        None
    }
    /// Who runs home, from the rules themselves. A session does not say.
    fn homeward(&self) -> Option<Vec<PieceId>> {
        None
    }
    /// Traffic so far and, for a guest, how far its own samurai has been from the host's.
    fn traffic(&self) -> Option<(Stats, Option<Drift>)> {
        None
    }
    /// What the connection goes over.
    fn carrier(&self) -> Option<Carrier> {
        None
    }
}

impl Run for Session {
    fn waits_for_a_break(&self) -> Option<bool> {
        Some(Session::waits_for_a_break(self))
    }
    fn update(&mut self, dt: f32, input: PlayerInput) {
        Session::update(self, dt, input)
    }
    fn view(&self) -> &View {
        Session::view(self)
    }
    fn drain_events(&mut self) -> Vec<Event> {
        Session::drain_events(self)
    }
    fn set_ready(&mut self, ready: bool) {
        Session::set_ready(self, ready)
    }
    fn start_now(&mut self) {
        Session::start_now(self)
    }
    fn set_config(&mut self, config: RunConfig) {
        Session::set_config(self, config)
    }
    fn pause(&mut self) {
        Session::pause(self)
    }
    fn resume(&mut self) {
        Session::resume(self)
    }
    fn play_again(&mut self) {
        Session::play_again(self)
    }
    fn leave(&mut self) {
        Session::leave(self)
    }
    fn can_remove(&self) -> bool {
        true
    }
    fn remove(&mut self, seat: u8) {
        Session::remove(self, seat)
    }
    fn traffic(&self) -> Option<(Stats, Option<Drift>)> {
        Some((self.stats(), self.drift()))
    }
    fn carrier(&self) -> Option<Carrier> {
        Some(Session::carrier(self))
    }
}

/// What `--log-perf` says of the connection, once a second. Bytes and packets are counted from the start of the room: what goes over the radio in a
/// second is the difference between two lines, and what it can carry is that while the round trip grows.
pub const LOG: &str = "seconds,phase,tick,score_ticks,passages,pieces,rtt_ms,bytes_out,bytes_in,packets_out,packets_in,largest,drift_last,drift_worst,drift_sum,drift_checks,carrier";

/// One line of it. `None` if the game has no connection.
pub fn log_row(seconds: f32, run: &dyn Run) -> Option<String> {
    let (s, drift) = run.traffic()?;
    let v = run.view();
    let phase = format!("{:?}", v.phase);
    let d = drift.unwrap_or_default();
    Some(format!(
        "{seconds:.1},{},{},{},{},{},{},{},{},{},{},{},{:.4},{:.4},{:.4},{},{}",
        phase.split([' ', '(', '{']).next().unwrap_or(""),
        v.world.tick,
        v.world.score.ticks,
        v.world.score.passages,
        v.world.pieces.len(),
        v.rtt_ms.map_or(String::new(), |r| r.to_string()),
        s.bytes_out,
        s.bytes_in,
        s.packets_out,
        s.packets_in,
        s.largest_packet,
        d.last,
        d.worst,
        d.sum,
        d.checks,
        run.carrier().map_or(String::new(), |c| format!("{c:?}"))
    ))
}

pub fn practice(guest: Guest, config: RunConfig) -> Box<dyn Run> {
    Box::new(Session::practice(guest, config))
}

pub fn host_wifi(guest: Guest, config: RunConfig) -> std::io::Result<Box<dyn Run>> {
    Ok(Box::new(Session::host_wifi(guest, config)?))
}

pub fn join_wifi(guest: Guest, room: &Room) -> Box<dyn Run> {
    Box::new(Session::join_wifi(guest, room))
}

pub fn host_link(
    guest: Guest,
    config: RunConfig,
    listener: Box<dyn sev_net::link::Listener>,
) -> Box<dyn Run> {
    Box::new(Session::host_link(guest, config, listener))
}

pub fn join_link(guest: Guest, connect: Connector) -> Box<dyn Run> {
    Box::new(Session::join_link(guest, connect))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sev_net::link::{Link, Listener};

    struct Nobody;

    impl Listener for Nobody {
        fn accept(&mut self) -> Option<Box<dyn Link>> {
            None
        }
    }

    /// From the log of a game it can be read off how many bytes a second went over which radio, and how long they took.
    #[test]
    fn every_line_of_the_log_has_all_its_columns() {
        let guest = Guest {
            name: "Heron".into(),
            crest: 3,
        };
        let config = RunConfig::default();
        for (run, carrier) in [
            (
                host_link(guest.clone(), config, Box::new(Nobody)),
                "Bluetooth",
            ),
            (practice(guest, config), "Wifi"),
        ] {
            let row = log_row(12.34, &*run).expect("it has a connection");
            let row: Vec<&str> = row.split(',').collect();
            let names: Vec<&str> = LOG.split(',').collect();
            assert_eq!(row.len(), names.len(), "{row:?}");
            let of = |name: &str| row[names.iter().position(|n| *n == name).expect(name)];
            assert_eq!((of("seconds"), of("carrier")), ("12.3", carrier));
            assert_eq!(
                (of("bytes_out"), of("bytes_in"), of("rtt_ms")),
                ("0", "0", "")
            );
        }
    }
}
