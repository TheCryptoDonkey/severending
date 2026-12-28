//! The Bluetooth radio as the screens see it. The host advertises a room and accepts links; joiners scan and
//! connect. Implemented on Android (`bt_android`); absent elsewhere.
//!
//! The advert carries eight bytes: version, L2CAP PSM, the two words of the host's name, the crest and a
//! random room number.

use crate::settings::{guest_name, name_indices, CRESTS};
use sev_net::link::Listener;
use sev_net::{Carrier, Guest, Room};
use std::collections::VecDeque;
use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const ADVERT_VERSION: u8 = 1;
pub const ADVERT_LEN: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RadioState {
    Unsupported,
    Off,
    NeedsPermission,
    Denied,
    Ready,
}

pub trait Radio {
    fn state(&mut self) -> RadioState;
    fn request_permission(&mut self);
    fn request_enable(&mut self);
    fn open_settings(&mut self);
    fn start_host(&mut self, host: &Guest, room: u16) -> Result<Box<dyn Listener>, String>;
    fn stop_host(&mut self);
    fn host_error(&mut self) -> Option<String>;
    fn start_scan(&mut self) -> Result<(), String>;
    fn stop_scan(&mut self);
    fn scan_error(&mut self) -> Option<String>;
    fn rooms(&mut self) -> Vec<Room>;
    fn connector(&mut self, room_id: &str) -> crate::net_glue::Connector;
}

/// Why nearby play over Bluetooth can't go ahead, in words for the player.
pub fn explain(state: RadioState) -> Option<&'static str> {
    match state {
        RadioState::Ready => None,
        RadioState::Unsupported => Some("This device can't play over Bluetooth. Try Wi-Fi."),
        RadioState::Off => Some("Bluetooth is switched off. Switch it on and try again."),
        RadioState::NeedsPermission => {
            Some("Allow the game to find nearby devices, then try again.")
        }
        RadioState::Denied => {
            Some("Bluetooth permission was refused. Allow “Nearby devices” in the app's settings.")
        }
    }
}

/// The advert with the PSM still to be filled in by whoever listens.
pub fn advert(host: &Guest, room: u16) -> [u8; ADVERT_LEN] {
    let (a, b) = name_indices(&host.name).unwrap_or((0, 0));
    [
        ADVERT_VERSION,
        0,
        0,
        a,
        b,
        host.crest % CRESTS,
        (room >> 8) as u8,
        room as u8,
    ]
}

/// Every byte comes from any radio in range, so this is the gate. Returns the PSM, the host's room number and the room.
pub fn read_advert(bytes: &[u8], device: &str) -> Option<(u16, u16, Room)> {
    if bytes.len() < ADVERT_LEN || bytes[0] != ADVERT_VERSION || bytes[5] >= CRESTS {
        return None;
    }
    let psm = u16::from_be_bytes([bytes[1], bytes[2]]);
    if !(0x80..=0xff).contains(&psm) {
        return None;
    }
    let room = Room {
        id: device.to_string(),
        host: Guest {
            name: guest_name(bytes[3], bytes[4]),
            crest: bytes[5],
        },
        players: 1,
        max_players: 2,
        playing: false,
        carrier: Carrier::Bluetooth,
    };
    Some((psm, u16::from_be_bytes([bytes[6], bytes[7]]), room))
}

/// Which phone a joiner's link comes from. `BtBridge` hands over no more than the last two bytes of its address, as "BLE …5E:6F", or "BLE" if
/// it does not know. One phone in 65,536 has the same two, and Android gives a phone another address every quarter of an hour or so.
pub fn device_of(label: &str) -> String {
    let tail = label.strip_prefix("BLE …").unwrap_or_default();
    tail.to_string()
}

/// Packets waiting on either side of a Bluetooth link. Deep queues let a phone on a slow link fall seconds behind.
pub const LINK_QUEUE: usize = 8;

/// A packet with a payload that may be lost: the session layer's header says so.
fn is_lossy(packet: &[u8]) -> bool {
    packet.len() >= 16 && packet[0] == 0x5e && packet[15] & 0x80 != 0
}

#[derive(Default)]
struct Queue {
    packets: VecDeque<Vec<u8>>,
    /// One of the two ends has gone.
    closed: bool,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    more: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn close(&self) {
        self.lock().closed = true;
        self.more.notify_all();
    }
}

/// The sending end of [`packet_queue`].
pub struct PacketTx(Arc<Shared>);
/// The receiving end of [`packet_queue`].
pub struct PacketRx(Arc<Shared>);

/// A channel of [`LINK_QUEUE`] packets that never blocks the sender: when it is full, the oldest lossy packet makes room, or failing
/// that the oldest of all, which the session sends again if it mattered.
pub fn packet_queue() -> (PacketTx, PacketRx) {
    let shared = Arc::new(Shared::default());
    (PacketTx(shared.clone()), PacketRx(shared))
}

impl PacketTx {
    /// False if nobody will ever read it.
    pub fn send(&self, packet: Vec<u8>) -> bool {
        let mut queue = self.0.lock();
        if queue.closed {
            return false;
        }
        if queue.packets.len() >= LINK_QUEUE {
            let oldest_lossy = queue.packets.iter().position(|p| is_lossy(p));
            queue.packets.remove(oldest_lossy.unwrap_or(0));
        }
        queue.packets.push_back(packet);
        self.0.more.notify_one();
        true
    }
}

impl PacketRx {
    pub fn try_recv(&self) -> Result<Vec<u8>, TryRecvError> {
        let mut queue = self.0.lock();
        match queue.packets.pop_front() {
            Some(packet) => Ok(packet),
            None if queue.closed => Err(TryRecvError::Disconnected),
            None => Err(TryRecvError::Empty),
        }
    }

    /// Wait for the next packet. What was queued before the sender went is still handed over; then `None`.
    pub fn recv(&self) -> Option<Vec<u8>> {
        let mut queue = self.0.lock();
        loop {
            if let Some(packet) = queue.packets.pop_front() {
                return Some(packet);
            }
            if queue.closed {
                return None;
            }
            queue = self.0.more.wait(queue).unwrap_or_else(|e| e.into_inner());
        }
    }
}

impl Drop for PacketTx {
    fn drop(&mut self) {
        self.0.close();
    }
}

impl Drop for PacketRx {
    fn drop(&mut self) {
        self.0.close();
    }
}

/// How long a reconnect looks for the host's advert before trying the address it last had.
const SCAN_GRACE: Duration = Duration::from_secs(3);
/// Android stops answering an app that starts more than five scans in half a minute.
const SCAN_APART: Duration = Duration::from_secs(7);

#[derive(Debug, PartialEq, Eq)]
pub enum Dial {
    /// Nothing to connect to yet: ask again shortly.
    Wait,
    /// Start looking for adverts, then ask again.
    Scan,
    Connect(String, u16),
}

/// Where a joiner dials next. Android changes a phone's advertising address every quarter of an hour or so, so a reconnect looks for the
/// host's room number again, and uses the old address only while it finds nothing.
pub struct Rejoin {
    address: String,
    psm: u16,
    joined: bool,
    scanning: Option<Instant>,
    scanned: Option<Instant>,
}

impl Rejoin {
    pub fn new(address: String, psm: u16) -> Rejoin {
        Rejoin {
            address,
            psm,
            joined: false,
            scanning: None,
            scanned: None,
        }
    }

    /// When the scan under way began: only adverts heard since then say where the host is now.
    pub fn scanning_since(&self) -> Option<Instant> {
        self.scanning
    }

    /// `found` is the address and PSM of an advert with the host's room number, heard during this scan.
    pub fn next(&mut self, now: Instant, found: Option<(String, u16)>) -> Dial {
        if !std::mem::replace(&mut self.joined, true) {
            return Dial::Connect(self.address.clone(), self.psm);
        }
        match self.scanning {
            None if self.scanned.is_none_or(|t| now - t >= SCAN_APART) => {
                (self.scanning, self.scanned) = (Some(now), Some(now));
                return Dial::Scan;
            }
            Some(since) => match found {
                Some((address, psm)) => (self.address, self.psm) = (address, psm),
                None if now - since < SCAN_GRACE => return Dial::Wait,
                None => {}
            },
            None => {}
        }
        self.scanning = None;
        Dial::Connect(self.address.clone(), self.psm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advert_carries_name_and_crest_and_rejects_rubbish() {
        let g = Guest {
            name: guest_name(3, 9),
            crest: 5,
        };
        let mut a = advert(&g, 0xbeef);
        assert!(read_advert(&a, "x").is_none(), "no PSM yet");
        a[2] = 0x85;
        let (psm, number, room) = read_advert(&a, "aa:bb").unwrap();
        assert_eq!(number, 0xbeef);
        assert_eq!((psm, room.host, room.id.as_str()), (0x85, g, "aa:bb"));
        assert!(read_advert(&a[..7], "x").is_none());
        a[5] = CRESTS;
        assert!(read_advert(&a, "x").is_none());
        // Flags and one 128-bit service data field fit a legacy advert.
        const _: () = assert!(3 + 2 + 16 + ADVERT_LEN <= 31);
    }

    #[test]
    fn a_link_is_known_by_what_the_bridge_says_of_the_address() {
        assert_eq!(device_of("BLE …5E:6F"), "5E:6F");
        // Nobody may be taken for somebody else because neither is known.
        assert_eq!(device_of("BLE"), "");
        assert_eq!(device_of(""), "");
    }

    fn packet(n: u8, lossy: bool) -> Vec<u8> {
        let mut p = vec![0; 17];
        (p[0], p[15], p[16]) = (0x5e, if lossy { 0x80 } else { 0 }, n);
        p
    }

    #[test]
    fn a_full_queue_drops_the_oldest_lossy_packet() {
        let (tx, rx) = packet_queue();
        for n in 0..8 {
            assert!(tx.send(packet(n, n == 2 || n == 5)));
        }
        // Three more: the two lossy ones go first, then the oldest of all.
        for n in 8..11 {
            assert!(tx.send(packet(n, false)));
        }
        drop(tx);
        let got: Vec<u8> = std::iter::from_fn(|| rx.recv()).map(|p| p[16]).collect();
        assert_eq!(got, [1, 3, 4, 6, 7, 8, 9, 10]);
        assert_eq!(rx.try_recv(), Err(TryRecvError::Disconnected));
    }

    #[test]
    fn a_queue_without_a_reader_says_so() {
        let (tx, rx) = packet_queue();
        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
        drop(rx);
        assert!(!tx.send(packet(0, false)));
    }

    #[test]
    fn a_reconnect_looks_for_the_room_before_the_old_address() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let old = Dial::Connect("old".into(), 0x81);
        let mut rejoin = Rejoin::new("old".into(), 0x81);
        assert_eq!(rejoin.next(at(0), None), old, "the first join");
        assert_eq!(rejoin.next(at(60_000), None), Dial::Scan);
        assert_eq!(rejoin.next(at(60_250), None), Dial::Wait);
        let new = Dial::Connect("new".into(), 0x83);
        assert_eq!(rejoin.next(at(60_500), Some(("new".into(), 0x83))), new);
        // Too soon for another scan: the last address it was found at.
        assert_eq!(rejoin.next(at(63_000), None), new);
        assert_eq!(rejoin.next(at(70_000), None), Dial::Scan);
        assert_eq!(rejoin.next(at(72_900), None), Dial::Wait);
        assert_eq!(rejoin.next(at(73_000), None), new, "nothing found");
    }
}
