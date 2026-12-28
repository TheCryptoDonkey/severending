//! [`Session`]: the one thing the app talks to, whichever side of the link this phone is on.

use crate::guest::Joined;
use crate::host::Host;
use crate::lan::{self, Beacon, UdpListener};
use crate::link::{Link, Listener};
use crate::predict::Drift;
use crate::rules::{Rules, REAL};
use crate::{Carrier, Guest, Room, View};
use sev_sim::{Event, PlayerInput, RunConfig, Scenario};
use std::io;
use std::net::SocketAddr;

/// Makes a link to the host. Called when joining and again after a dropout. It must not block: give `None` while there is nothing to offer
/// and it is asked again shortly.
pub type Connect = Box<dyn FnMut() -> Option<Box<dyn Link>> + Send>;

/// Nothing heard for this many seconds: the other phone has dropped out.
pub const SILENCE: f64 = 1.5;
/// Seconds a phone has to come back.
pub const WINDOW: f32 = 10.0;
pub const COUNTDOWN: f32 = 3.0;
/// Play again: thumbs are already on the glass and everybody has just pressed a button.
pub const COUNTDOWN_AGAIN: f32 = 1.0;
/// Any longer and the phone was asleep or stuck.
const LONGEST_FRAME: f32 = 0.25;
/// With nothing else to say, say so this often.
pub const KEEP_ALIVE: f64 = 0.1;

/// Traffic so far, for a debug overlay and for tests. Bytes are ours alone, without UDP or Bluetooth framing.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Stats {
    pub packets_out: u64,
    pub bytes_out: u64,
    pub packets_in: u64,
    pub bytes_in: u64,
    pub largest_packet: usize,
}

impl Stats {
    pub(crate) fn sent(&mut self, packet: &[u8]) {
        self.packets_out += 1;
        self.bytes_out += packet.len() as u64;
        self.largest_packet = self.largest_packet.max(packet.len());
    }
}

enum Side {
    Host(Box<Host>),
    Guest(Box<Joined>),
}

/// A room and the runs played in it. Call [`Session::update`] once a frame and draw [`Session::view`].
pub struct Session {
    side: Side,
    addr: Option<SocketAddr>,
}

impl Session {
    /// Alone, on this phone. Starts in the lobby; [`Session::start_now`] or [`Session::set_ready`] begins.
    pub fn practice(guest: Guest, config: RunConfig) -> Session {
        Session::host_with(guest, config, None, Carrier::Wifi, REAL)
    }

    /// Open a room on the local network and announce it. Not for the try-out, which is for one player.
    pub fn host_wifi(guest: Guest, config: RunConfig) -> io::Result<Session> {
        Session::host_wifi_on(guest, config, lan::BEACON_PORT)
    }

    /// Announce on another port, so tests do not meet a real game.
    #[doc(hidden)]
    pub fn host_wifi_on(guest: Guest, config: RunConfig, beacon_port: u16) -> io::Result<Session> {
        if config.scenario == Scenario::Tryout {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "the try-out is for one player",
            ));
        }
        let (listener, addr) = UdpListener::open()?;
        let mut session =
            Session::host_with(guest, config, Some(Box::new(listener)), Carrier::Wifi, REAL);
        if let Side::Host(host) = &mut session.side {
            host.beacon = Some(Beacon::new(host.room(), addr.port(), beacon_port));
        }
        session.addr = Some(lan::best_address(addr));
        Ok(session)
    }

    /// Join a room from [`crate::WifiBrowser`] or [`Room::at`]. Always gives a session: if the host cannot be reached its phase says so.
    pub fn join_wifi(guest: Guest, room: &Room) -> Session {
        Session::join_with(
            guest,
            room.host.clone(),
            lan::dialler(room),
            Carrier::Wifi,
            REAL,
        )
    }

    /// Host over links the app accepts itself: Bluetooth. For the try-out the room is closed from the start.
    pub fn host_link(guest: Guest, config: RunConfig, listener: Box<dyn Listener>) -> Session {
        Session::host_with(guest, config, Some(listener), Carrier::Bluetooth, REAL)
    }

    /// Join over links the app makes itself: Bluetooth.
    pub fn join_link(guest: Guest, connect: Connect) -> Session {
        let host = Guest {
            name: "Host".into(),
            crest: 0,
        };
        Session::join_with(guest, host, connect, Carrier::Bluetooth, REAL)
    }

    pub(crate) fn host_with(
        guest: Guest,
        config: RunConfig,
        listener: Option<Box<dyn Listener>>,
        carrier: Carrier,
        rules: Rules,
    ) -> Session {
        Session {
            side: Side::Host(Box::new(Host::new(guest, config, listener, carrier, rules))),
            addr: None,
        }
    }

    pub(crate) fn join_with(
        guest: Guest,
        host: Guest,
        connect: Connect,
        carrier: Carrier,
        rules: Rules,
    ) -> Session {
        Session {
            side: Side::Guest(Box::new(Joined::new(guest, host, connect, carrier, rules))),
            addr: None,
        }
    }

    /// Advance by one frame. `dt` is the real time since the last call, however long: do not cap it, a long gap is dealt with here. Of `input` only `mv` and `action` count: the session numbers the actions. An action is used once, on the next
    /// tick, so pass it on one frame only.
    pub fn update(&mut self, dt: f32, input: PlayerInput) {
        // A phone that was asleep must not live through the lost time in one go.
        let slept = dt > LONGEST_FRAME;
        let dt = if dt.is_finite() {
            dt.clamp(0.0, LONGEST_FRAME)
        } else {
            0.0
        };
        match &mut self.side {
            Side::Host(host) => host.update(dt, input),
            Side::Guest(guest) => guest.update(dt, input, slept),
        }
    }

    pub fn view(&self) -> &View {
        match &self.side {
            Side::Host(host) => &host.view,
            Side::Guest(guest) => &guest.view,
        }
    }

    /// Events since the last call, each at the moment it should be seen and heard.
    pub fn drain_events(&mut self) -> Vec<Event> {
        match &mut self.side {
            Side::Host(host) => std::mem::take(&mut host.events),
            Side::Guest(guest) => std::mem::take(&mut guest.events),
        }
    }

    /// Lobby: the countdown starts when everyone is ready, and stops if someone changes their mind.
    pub fn set_ready(&mut self, ready: bool) {
        match &mut self.side {
            Side::Host(host) => host.set_ready(ready),
            Side::Guest(guest) => guest.set_ready(ready),
        }
        self.refresh_view();
    }

    /// Practice only: straight to the countdown.
    pub fn start_now(&mut self) {
        if let Side::Host(host) = &mut self.side {
            host.start_now();
        }
        self.refresh_view();
    }

    /// Host only, in the lobby.
    pub fn set_config(&mut self, config: RunConfig) {
        if let Side::Host(host) = &mut self.side {
            host.set_config(config);
        }
        self.refresh_view();
    }

    /// Stop the run for everyone.
    pub fn pause(&mut self) {
        match &mut self.side {
            Side::Host(host) => host.pause(0),
            Side::Guest(guest) => guest.pause(),
        }
        self.refresh_view();
    }

    /// End a pause, whoever asked for it, after a countdown.
    pub fn resume(&mut self) {
        match &mut self.side {
            Side::Host(host) => host.resume(),
            Side::Guest(guest) => guest.resume(),
        }
        self.refresh_view();
    }

    /// From the results: back to the lobby, already ready. The next run counts down as soon as everybody still here has asked too; until then
    /// the others still see the results, with this seat marked ready. In practice it counts down at once. A phone that is out while the others
    /// still play waits for them, `Connecting`.
    pub fn play_again(&mut self) {
        match &mut self.side {
            Side::Host(host) => host.play_again(),
            Side::Guest(guest) => guest.play_again(),
        }
        self.refresh_view();
    }

    /// Host only, in the lobby and on the results: take this seat away. That phone's phase becomes `Closed(Removed)`, and this room will not have
    /// it back, whatever it calls itself, for as long as [`Link::device`](crate::link::Link::device) knows it.
    pub fn remove(&mut self, seat: u8) {
        if let Side::Host(host) = &mut self.side {
            host.remove(seat);
        }
        self.refresh_view();
    }

    /// Say goodbye. The others hear at once instead of waiting for a dropout. Dropping the session does the same.
    pub fn leave(&mut self) {
        match &mut self.side {
            Side::Host(host) => host.leave(),
            Side::Guest(guest) => guest.leave(),
        }
    }

    /// The app may look at the view before the next frame.
    fn refresh_view(&mut self) {
        match &mut self.side {
            Side::Host(host) => host.refresh_view(),
            Side::Guest(guest) => guest.refresh_view(),
        }
    }

    /// Where a Wi-Fi host can be reached, to show or to type in elsewhere.
    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.addr
    }

    pub fn carrier(&self) -> Carrier {
        match &self.side {
            Side::Host(host) => host.carrier(),
            Side::Guest(guest) => guest.carrier(),
        }
    }

    pub fn stats(&self) -> Stats {
        match &self.side {
            Side::Host(host) => host.stats,
            Side::Guest(guest) => guest.stats,
        }
    }

    #[cfg(test)]
    pub(crate) fn host_for_tests(&self) -> &Host {
        match &self.side {
            Side::Host(host) => host,
            Side::Guest(_) => panic!("not the host"),
        }
    }

    #[cfg(test)]
    pub(crate) fn host_mut_for_tests(&mut self) -> &mut Host {
        match &mut self.side {
            Side::Host(host) => host,
            Side::Guest(_) => panic!("not the host"),
        }
    }

    #[cfg(test)]
    pub(crate) fn guest_for_tests(&self) -> &Joined {
        match &self.side {
            Side::Host(_) => panic!("not a guest"),
            Side::Guest(guest) => guest,
        }
    }

    #[cfg(test)]
    pub(crate) fn guest_mut_for_tests(&mut self) -> &mut Joined {
        match &mut self.side {
            Side::Host(_) => panic!("not a guest"),
            Side::Guest(guest) => guest,
        }
    }

    #[cfg(test)]
    pub(crate) fn secret_for_tests(&mut self) -> &mut [u8; 16] {
        match &mut self.side {
            Side::Host(host) => host.secret_for_tests(),
            Side::Guest(_) => panic!("not the host"),
        }
    }

    #[cfg(test)]
    pub(crate) fn session_id_for_tests(&self) -> u32 {
        match &self.side {
            Side::Host(_) => 0,
            Side::Guest(guest) => guest.session_id(),
        }
    }

    /// Guest only, while `Connecting`: the host has answered, and lets us in as soon as its run is over.
    pub fn waits_for_a_break(&self) -> bool {
        matches!(&self.side, Side::Guest(guest) if guest.waits_for_a_break())
    }

    /// Guest only: how far the predicted samurai has been from the host's.
    pub fn drift(&self) -> Option<Drift> {
        match &self.side {
            Side::Host(_) => None,
            Side::Guest(guest) => Some(guest.drift()),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.leave();
    }
}
