//! The layer between a [`Link`](crate::link::Link) and a session: numbers packets, confirms them, and resends reliable messages in order until
//! they are confirmed. The same code runs over Wi-Fi, Bluetooth and the in-memory link of the tests. It has no clock: callers pass `now`.
//!
//! Packets are not signed: whoever can read them in the air can speak for either end, a goodbye included. Accepted for a game among friends.
//! The worst that comes of it is a run that ends. What such a packet puts into a guest's picture is noticed by the checksum of a snapshot's base and
//! told anew, in half a second. That is there for phones that have drifted apart, for whatever reason: whoever works out the checksum gets past it.

use crate::link::MAX_PACKET;
use crate::wire::{Header, HEADER, MAX_MESSAGES};
use std::collections::{BTreeMap, VecDeque};

/// Largest reliable message: it must fit in one packet with its header and frame.
pub const MAX_MESSAGE: usize = MAX_PACKET - HEADER - FRAME;
/// Bytes around each reliable message.
const FRAME: usize = 4;
/// How far past the next expected message a receiver keeps early arrivals.
const WINDOW: u32 = 256;
/// Unconfirmed messages in flight at once: safely inside the receiver's window.
const IN_FLIGHT: usize = 128;
/// A peer that lets this many messages pile up is gone in all but name.
const MAX_QUEUE: usize = 4000;
const SENT: usize = 256;
/// With this many messages not yet looked at, nothing more is taken in: the partner sends them again.
const MAX_READY: usize = 64;

struct Outgoing {
    id: u32,
    bytes: Vec<u8>,
    sent_at: f64,
    sends: u32,
    /// Goes out twice straight away whatever the link.
    twice: bool,
}

#[derive(Clone, Default)]
struct Sent {
    seq: u32,
    at: f64,
    messages: Vec<u32>,
    tag: Option<u32>,
    open: bool,
    /// Bytes sent on this channel up to the end of this packet.
    upto: u64,
    /// Only a header. It crosses faster than anything worth sending, and says nothing about what the link can carry.
    bare: bool,
}

/// How much may be on its way at once: more while the round trip stays near the shortest seen lately, less as a queue builds up.
struct Room {
    least: f64,
    most: f64,
    bytes: f64,
    /// Shortest round trips of this stretch and the one before.
    shortest: [f64; 2],
    since: f64,
}

impl Room {
    /// Seconds in a queue that are worth having it never run dry.
    const QUEUE: f64 = 0.06;
    /// How long a shortest round trip is believed: conditions change as phones move.
    const STRETCH: f64 = 10.0;

    fn heard(&mut self, now: f64, rtt: f64, landed: f64) {
        if now - self.since > Self::STRETCH {
            self.shortest = [rtt, self.shortest[0]];
            self.since = now;
        }
        self.shortest[0] = self.shortest[0].min(rtt);
        let queued = rtt - self.shortest[0].min(self.shortest[1]);
        let change = (1.0 - queued / Self::QUEUE).max(-1.0) * landed;
        self.bytes = (self.bytes + change).clamp(self.least, self.most);
    }
}

pub struct Channel {
    pub session: u32,
    is_host: bool,
    /// The link resends by itself (Bluetooth): what is missing is late, not lost.
    dependable: bool,
    /// Only for a link with a deep queue below us.
    room: Option<Room>,
    /// The next packets take everything along, whether there is room for it or not.
    hurried: bool,
    /// The payload of the next packet leaves room for what is due: see [`Channel::room_beside_messages`].
    shared: bool,
    next_seq: u32,
    sent: Vec<Sent>,
    sent_bytes: u64,
    /// `upto` of the newest packet the partner has confirmed.
    landed: u64,
    out: VecDeque<Outgoing>,
    next_id: u32,
    newest: Option<u32>,
    /// Bit `n` set: packet `newest - n` was heard.
    heard: u64,
    newest_at: f64,
    expect: u32,
    early: BTreeMap<u32, Vec<u8>>,
    ready: VecDeque<Vec<u8>>,
    rtt: Option<f64>,
    rtt_dev: f64,
    /// When anything valid last arrived. Starts at creation.
    pub last_heard: f64,
    pub last_sent: f64,
    /// Highest tag among confirmed lossy payloads.
    pub confirmed_tag: Option<u32>,
}

/// Sequence numbers travel as 16 bits; find the full number nearest to one we know.
fn extend(near: u32, low: u16) -> Option<u32> {
    let diff = low.wrapping_sub(near as u16) as i16;
    near.checked_add_signed(diff as i32)
}

impl Channel {
    pub fn new(session: u32, is_host: bool, now: f64) -> Channel {
        Channel {
            session,
            is_host,
            dependable: false,
            room: None,
            hurried: false,
            shared: false,
            next_seq: 0,
            sent: vec![Sent::default(); SENT],
            sent_bytes: 0,
            landed: 0,
            out: VecDeque::new(),
            next_id: 0,
            newest: None,
            heard: 0,
            newest_at: now,
            expect: 0,
            early: BTreeMap::new(),
            ready: VecDeque::new(),
            rtt: None,
            rtt_dev: 0.0,
            last_heard: now,
            last_sent: f64::NEG_INFINITY,
            confirmed_tag: None,
        }
    }

    /// For a link that resends by itself and queues without telling us, as Android's Bluetooth sockets do: they take in about 100 kB before
    /// they push back, which is seconds of play, all of it old by the time it arrives. Repeating early only adds to that queue, and
    /// [`Channel::is_full`] keeps it short. `least` and `most` are bytes on their way.
    pub fn over_deep_queue(mut self, least: u32, most: u32) -> Channel {
        self.dependable = true;
        self.room = Some(Room {
            least: least as f64,
            most: most as f64,
            bytes: least as f64,
            shortest: [f64::INFINITY; 2],
            since: self.last_heard,
        });
        self
    }

    pub fn rtt(&self) -> Option<f64> {
        self.rtt
    }

    /// Wait before sending: too much of what the link was given has yet to arrive. The newest state goes out once there is room. Until then a
    /// [`Channel::bare`] packet now and then is all it can take.
    pub fn is_full(&self) -> bool {
        // Whatever was sent after the newest packet the partner has confirmed is on its way, or waiting in a queue below us.
        let in_flight = (self.sent_bytes - self.landed) as f64;
        self.room.as_ref().is_some_and(|r| in_flight > r.bytes)
    }

    /// Queue a reliable message.
    pub fn push(&mut self, bytes: Vec<u8>) {
        self.queue(bytes, false);
    }

    /// Queue a reliable message that goes with the next two packets, over a link that resends by itself as well: whoever is hurt has to hear of it while
    /// the blow is still to be seen, and packets are dropped above such a link when they pile up.
    pub fn push_twice(&mut self, bytes: Vec<u8>) {
        self.queue(bytes, true);
    }

    fn queue(&mut self, bytes: Vec<u8>, twice: bool) {
        debug_assert!(bytes.len() <= MAX_MESSAGE);
        if bytes.is_empty() || bytes.len() > MAX_MESSAGE || self.is_clogged() {
            return;
        }
        self.out.push_back(Outgoing {
            id: self.next_id,
            bytes,
            sent_at: f64::NEG_INFINITY,
            sends: 0,
            twice,
        });
        self.next_id += 1;
    }

    /// The first reliable message queued on this channel has been confirmed.
    pub fn first_delivered(&self) -> bool {
        self.next_id > 0 && self.out.front().is_none_or(|m| m.id > 0)
    }

    /// Every reliable message has been confirmed.
    pub fn is_settled(&self) -> bool {
        self.out.is_empty()
    }

    /// The number the next reliable message will have: for [`Channel::has_confirmed`].
    pub fn next_message(&self) -> u32 {
        self.next_id
    }

    /// Every reliable message before `number` has been confirmed.
    pub fn has_confirmed(&self, number: u32) -> bool {
        self.out.front().is_none_or(|m| m.id >= number)
    }

    pub fn is_clogged(&self) -> bool {
        self.out.len() >= MAX_QUEUE
    }

    /// Take in a packet. Returns its lossy payload (perhaps empty) if the packet is new and well formed; reliable messages then wait in
    /// [`Channel::pop`]. Anything else changes nothing.
    pub fn receive<'a>(&mut self, now: f64, packet: &'a [u8]) -> Option<&'a [u8]> {
        if packet.len() > MAX_PACKET {
            return None;
        }
        let (header, mut rest) = Header::read(packet)?;
        if header.session != self.session || header.from_host == self.is_host {
            return None;
        }
        if self.ready.len() >= MAX_READY {
            return None;
        }
        // The whole packet must make sense before any of it counts.
        let mut messages = [(0u16, &[][..]); MAX_MESSAGES];
        for slot in messages.iter_mut().take(header.messages as usize) {
            let (frame, after) = rest.split_first_chunk::<FRAME>()?;
            let len = u16::from_le_bytes([frame[2], frame[3]]) as usize;
            let (bytes, after) = after.split_at_checked(len)?;
            *slot = (u16::from_le_bytes([frame[0], frame[1]]), bytes);
            rest = after;
        }
        if !header.lossy && !rest.is_empty() {
            return None;
        }

        let seq = match self.newest {
            None => header.seq as u32 + 0x1_0000,
            Some(newest) => extend(newest, header.seq)?,
        };
        match self.newest {
            Some(newest) if seq <= newest => {
                let age = newest - seq;
                if age >= 64 || self.heard >> age & 1 == 1 {
                    return None;
                }
                self.heard |= 1 << age;
            }
            newest => {
                let ahead = newest.map_or(64, |n| seq - n);
                self.heard = if ahead >= 64 {
                    1
                } else {
                    self.heard << ahead | 1
                };
                self.newest = Some(seq);
                self.newest_at = now;
            }
        }
        self.last_heard = now;
        if let Some((ack, bits)) = header.ack {
            self.confirm(now, ack, bits, header.ack_delay);
        }

        for (id, bytes) in messages.iter().take(header.messages as usize) {
            let Some(id) = extend(self.expect, *id) else {
                continue;
            };
            if id >= self.expect && id - self.expect < WINDOW && !bytes.is_empty() {
                self.early.entry(id).or_insert_with(|| bytes.to_vec());
            }
        }
        while let Some(bytes) = self.early.remove(&self.expect) {
            self.expect += 1;
            self.ready.push_back(bytes);
        }
        Some(rest)
    }

    /// There is a reliable message to be looked at.
    pub fn has_message(&self) -> bool {
        !self.ready.is_empty()
    }

    /// Next reliable message, in the order it was sent.
    pub fn pop(&mut self) -> Option<Vec<u8>> {
        self.ready.pop_front()
    }

    fn confirm(&mut self, now: f64, ack: u16, bits: u32, delay: u8) {
        let Some(last) = self.next_seq.checked_sub(1) else {
            return;
        };
        let Some(ack) = extend(last, ack).filter(|&a| a <= last) else {
            return;
        };
        for back in 0..=32u32 {
            if back > 0 && bits >> (back - 1) & 1 == 0 {
                continue;
            }
            let Some(seq) = ack.checked_sub(back) else {
                break;
            };
            let sent = &mut self.sent[seq as usize % SENT];
            if !sent.open || sent.seq != seq {
                continue;
            }
            sent.open = false;
            let landed = sent.upto.saturating_sub(self.landed);
            self.landed += landed;
            if back == 0 {
                let sample = (now - sent.at - delay as f64 / 1000.0).max(0.0);
                if let Some(room) = self.room.as_mut().filter(|_| !sent.bare) {
                    room.heard(now, sample, landed as f64);
                }
                match self.rtt {
                    None => (self.rtt, self.rtt_dev) = (Some(sample), sample / 2.0),
                    Some(rtt) => {
                        self.rtt_dev += ((sample - rtt).abs() - self.rtt_dev) * 0.1;
                        self.rtt = Some(rtt + (sample - rtt) * 0.1);
                    }
                }
            }
            self.confirmed_tag = self.confirmed_tag.max(sent.tag);
            let messages = std::mem::take(&mut sent.messages);
            for id in messages {
                if let Ok(i) = self.out.binary_search_by_key(&id, |m| m.id) {
                    self.out.remove(i);
                }
            }
        }
    }

    /// What is still on its way has the tags of something that is over: whether it arrives says nothing any more.
    pub fn forget_tags(&mut self) {
        self.confirmed_tag = None;
        self.sent.iter_mut().for_each(|s| s.tag = None);
    }

    fn resend_after(&self) -> f64 {
        let (first, least, most) = if self.dependable {
            (0.5, 0.2, 2.0)
        } else {
            (0.2, 0.06, 0.5)
        };
        self.rtt.map_or(first, |rtt| {
            (rtt + 3.0 * self.rtt_dev + 0.03).clamp(least, most)
        })
    }

    /// Those of the messages that go now, by their place in the queue.
    fn due(&self, now: f64) -> impl Iterator<Item = usize> + '_ {
        let wait = self.resend_after();
        // Counted from the oldest one unconfirmed, however many after it have been confirmed: the partner forgets what is further ahead.
        let end = self.out.front().map_or(0, |m| m.id + WINDOW);
        let near = self.out.iter().take(IN_FLIGHT);
        let near = near.take_while(move |m| m.id < end).enumerate();
        near.filter(move |(_, m)| self.is_due(m, now, wait))
            .map(|(i, _)| i)
    }

    fn is_due(&self, message: &Outgoing, now: f64, wait: f64) -> bool {
        // Small messages go out twice straight away: at 5% loss that turns a visible hiccup into a rarity for a few bytes.
        let small = !self.dependable && message.bytes.len() <= 200;
        let eager = message.sends == 1 && (small || message.twice);
        message.sends == 0 || eager || now - message.sent_at >= wait
    }

    /// How long the payload of the next packet may be if the messages that are due go with it, as many of them as leave it `least`. Nought: the first is
    /// so long that it needs a packet to itself. For a way so narrow that a packet more for them would keep everything waiting.
    pub fn room_beside_messages(&mut self, now: f64, least: usize) -> usize {
        self.shared = true;
        let room = MAX_PACKET - HEADER;
        let mut taken = 0;
        for i in self.due(now).take(MAX_MESSAGES) {
            let more = taken + FRAME + self.out[i].bytes.len();
            if more + least > room {
                return if taken == 0 { 0 } else { room - taken };
            }
            taken = more;
        }
        room - taken
    }

    /// Build the packets to send now: one per lossy payload (with an optional tag, reported back by `confirmed_tag`), with due reliable
    /// messages riding along, plus a few more if those do not fit. `always` makes at least one packet even if there is nothing to say.
    pub fn packets(
        &mut self,
        now: f64,
        lossy: Vec<(Vec<u8>, Option<u32>)>,
        always: bool,
    ) -> Vec<Vec<u8>> {
        let due: Vec<usize> = self.due(now).collect();
        let mut due = due.into_iter().peekable();
        let mut lossy = lossy.into_iter();
        let mut packets = Vec::new();
        let mut extra = 0;
        loop {
            let payload = lossy.next();
            if payload.is_none() {
                // What has no room below us yet would only wait there, and all that comes after it with it. A goodbye cannot wait. One packet goes
                // all the same if the payloads were made without a thought for messages: these would never get past them.
                let fits = packets.is_empty()
                    || self.hurried
                    || extra == 0 && !self.shared
                    || !self.is_full();
                let wanted =
                    due.peek().is_some() && extra < 6 && fits || always && packets.is_empty();
                if !wanted {
                    (self.hurried, self.shared) = (false, false);
                    return packets;
                }
                extra += 1;
            }
            let (payload, tag) = payload.unwrap_or_default();
            if payload.len() > MAX_PACKET - HEADER {
                debug_assert!(
                    false,
                    "a lossy payload of {} bytes cannot be sent",
                    payload.len()
                );
                continue;
            }
            let mut body = Vec::with_capacity(MAX_PACKET);
            let mut ids = Vec::new();
            while let Some(&i) = due.peek() {
                let message = &mut self.out[i];
                if ids.len() == MAX_MESSAGES
                    || HEADER + body.len() + FRAME + message.bytes.len() + payload.len()
                        > MAX_PACKET
                {
                    break;
                }
                body.extend_from_slice(&(message.id as u16).to_le_bytes());
                body.extend_from_slice(&(message.bytes.len() as u16).to_le_bytes());
                body.extend_from_slice(&message.bytes);
                message.sent_at = now;
                message.sends += 1;
                ids.push(message.id);
                due.next();
            }
            let header = Header {
                session: self.session,
                seq: self.next_seq as u16,
                ack: self.newest.map(|n| (n as u16, (self.heard >> 1) as u32)),
                ack_delay: ((now - self.newest_at) * 1000.0).clamp(0.0, 255.0) as u8,
                from_host: self.is_host,
                messages: ids.len() as u8,
                lossy: !payload.is_empty(),
            };
            let mut packet = Vec::with_capacity(HEADER + body.len() + payload.len());
            header.write(&mut packet);
            packet.extend_from_slice(&body);
            packet.extend_from_slice(&payload);
            self.sent_bytes += packet.len() as u64;
            self.sent[self.next_seq as usize % SENT] = Sent {
                seq: self.next_seq,
                at: now,
                messages: ids,
                tag,
                open: true,
                upto: self.sent_bytes,
                bare: packet.len() == HEADER,
            };
            self.next_seq += 1;
            self.last_sent = now;
            packets.push(packet);
        }
    }

    /// Nothing but a header: it confirms what the partner sent, so that our holding back does not make it hold back too, and its own
    /// confirmation shows what became of everything before it.
    pub fn bare(&mut self, now: f64) -> Vec<u8> {
        let waiting = std::mem::take(&mut self.out);
        let mut packets = self.packets(now, Vec::new(), true);
        self.out = waiting;
        packets.remove(0)
    }

    /// Forget when messages were last sent, so the next [`Channel::packets`] repeats them. For a goodbye that has no time to wait.
    pub fn hurry(&mut self) {
        self.hurried = true;
        for message in &mut self.out {
            message.sent_at = f64::NEG_INFINITY;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> (Channel, Channel) {
        (Channel::new(9, true, 0.0), Channel::new(9, false, 0.0))
    }

    /// Many messages at once do not go into the queue below us all together: they would be seconds of play there, and the newest state behind them.
    #[test]
    fn messages_wait_for_room_but_a_goodbye_does_not() {
        let full = || {
            let mut a = Channel::new(9, true, 0.0).over_deep_queue(1100, 4000);
            (0..12).for_each(|n| a.push(vec![n; 500]));
            a
        };
        let sum = |packets: &[Vec<u8>]| packets.iter().map(Vec::len).sum::<usize>();
        let mut a = full();
        let mut b = Channel::new(9, false, 0.0).over_deep_queue(1100, 4000);
        let first = a.packets(0.0, Vec::new(), false);
        assert!(sum(&first) <= 1100 + MAX_PACKET, "{}", sum(&first));
        let mut waiting = first;
        let mut got = Vec::new();
        for n in 1..100 {
            let now = n as f64 * 0.1;
            for packet in waiting.drain(..) {
                b.receive(now, &packet);
            }
            got.extend(std::iter::from_fn(|| b.pop()));
            for packet in b.packets(now, Vec::new(), true) {
                a.receive(now, &packet);
            }
            if !a.is_full() {
                waiting = a.packets(now, Vec::new(), false);
            }
        }
        assert_eq!(
            got.iter().map(|m| m[0]).collect::<Vec<u8>>(),
            Vec::from_iter(0..12)
        );
        let mut a = full();
        a.hurry();
        assert!(sum(&a.packets(0.0, Vec::new(), true)) > 12 * 500);
    }

    /// However full the way is, messages get past payloads that go on and on: beside them where they were left room, in one packet more where they were
    /// not. Never in more than that.
    #[test]
    fn messages_get_past_payloads_that_fill_the_way() {
        let full = |lens: &[usize]| {
            let mut a = Channel::new(9, true, 0.0).over_deep_queue(1100, 4000);
            a.packets(0.0, vec![(vec![1; 1000], None); 3], false);
            assert!(a.is_full());
            lens.iter().for_each(|n| a.push(vec![7; *n]));
            a
        };
        let all = MAX_PACKET - HEADER;
        let with = |packets: &[Vec<u8>]| {
            let heads = packets.iter().map(|p| Header::read(p).unwrap().0.messages);
            heads.collect::<Vec<u8>>()
        };
        // Beside a payload that was made for it: both, or as many as leave it what it has at least.
        for (lens, room, go) in [
            (&[][..], all, 0),
            (&[100, 200], all - 308, 2),
            (&[100, 200, 400], all - 308, 2),
            (&[600, 10], all - 604 - 14, 2),
        ] {
            let mut a = full(lens);
            assert_eq!(a.room_beside_messages(0.0, 450), room, "{lens:?}");
            let packets = a.packets(0.0, vec![(vec![2; room], None)], false);
            assert_eq!(with(&packets), [go], "{lens:?}");
            assert!(packets[0].len() <= MAX_PACKET);
        }
        // One that is too long for that has the next packet to itself.
        let mut a = full(&[700]);
        assert_eq!(a.room_beside_messages(0.0, 450), 0);
        assert_eq!(with(&a.packets(0.0, Vec::new(), false)), [1]);
        // No room is kept for those that have to wait, as too many before them are still on their way.
        for behind in [30, 700] {
            let mut a = full(&[6; 128]);
            a.hurry();
            a.packets(0.0, Vec::new(), true);
            a.push(vec![7; behind]);
            assert_eq!(a.room_beside_messages(0.01, 450), all);
            assert_eq!(
                with(&a.packets(0.01, vec![(vec![2; all], None)], false)),
                [0]
            );
        }
        // Nobody has thought of them: one packet more, not six.
        let mut a = full(&[500; 12]);
        let packets = a.packets(0.0, vec![(vec![2; 900], None); 2], false);
        assert_eq!(with(&packets), [0, 0, 2]);
    }

    #[test]
    fn messages_arrive_once_and_in_order_through_heavy_loss() {
        let (mut a, mut b) = pair();
        let (mut got, mut dice, mut now) = (Vec::new(), 12345u32, 0.0);
        let mut held: Vec<Vec<u8>> = Vec::new();
        for round in 0..4000u32 {
            now += 1.0 / 60.0;
            if round < 2000 {
                a.push(round.to_le_bytes().repeat(1 + round as usize % 40));
            }
            for p in a.packets(now, vec![(vec![1; 300], Some(round))], false) {
                assert!(p.len() <= MAX_PACKET);
                dice = dice.wrapping_mul(1664525).wrapping_add(1013904223);
                match dice >> 28 {
                    0..=3 => {}
                    4..=6 => held.push(p),
                    7 => {
                        b.receive(now, &p);
                        assert_eq!(b.receive(now, &p), None, "a repeated packet is ignored");
                    }
                    _ => {
                        b.receive(now, &p);
                    }
                }
            }
            if round % 5 == 0 {
                for p in held.drain(..).rev() {
                    b.receive(now, &p);
                }
            }
            while let Some(m) = b.pop() {
                got.push(u32::from_le_bytes([m[0], m[1], m[2], m[3]]));
            }
            if dice >> 24 & 3 != 0 {
                for p in b.packets(now, Vec::new(), true) {
                    a.receive(now, &p);
                }
            }
        }
        assert_eq!(got, (0..2000).collect::<Vec<_>>());
        assert!(a.is_settled());
        assert!(a.confirmed_tag.unwrap() > 3900);
    }

    /// Over a link that resends by itself a message goes once and then waits to be missed, but the word of a hurt goes with the next packet as well.
    #[test]
    fn a_hurt_is_said_twice_over_a_deep_queue() {
        for (hurt, len, sends) in [
            (true, 20, [1, 1, 0]),
            (true, 400, [1, 1, 0]),
            (false, 20, [1, 0, 0]),
        ] {
            let mut a = Channel::new(9, true, 0.0).over_deep_queue(1100, 4000);
            let message = vec![7; len];
            if hurt {
                a.push_twice(message);
            } else {
                a.push(message);
            }
            let with = |n: usize| {
                let packets = a.packets(0.05 * n as f64, vec![(vec![1; 300], None)], false);
                Header::read(&packets[0]).unwrap().0.messages
            };
            assert_eq!([0, 1, 2].map(with), sends, "{hurt}, {len} bytes");
        }
        // The first is lost: the second is heard, once, and nothing is left to say.
        let mut a = Channel::new(9, true, 0.0).over_deep_queue(1100, 4000);
        let mut b = Channel::new(9, false, 0.0).over_deep_queue(1100, 4000);
        a.push_twice(vec![7]);
        a.packets(0.0, Vec::new(), false);
        for now in [0.05, 0.1] {
            for p in a.packets(now, vec![(vec![1], None)], false) {
                b.receive(now, &p);
            }
        }
        assert_eq!((b.pop(), b.pop()), (Some(vec![7]), None));
        for p in b.packets(0.1, Vec::new(), true) {
            a.receive(0.1, &p);
        }
        assert!(a.is_settled());
    }

    /// A tag that is to be forgotten does not come back with a confirmation that was still on its way.
    #[test]
    fn a_forgotten_tag_stays_forgotten() {
        let (mut a, mut b) = pair();
        for (tag, forget) in [(900, true), (3, false)] {
            for p in a.packets(0.0, vec![(vec![1], Some(tag))], false) {
                b.receive(0.0, &p);
            }
            if forget {
                a.forget_tags();
            }
            for p in b.packets(0.0, Vec::new(), true) {
                a.receive(0.0, &p);
            }
            assert_eq!(a.confirmed_tag, (!forget).then_some(tag));
        }
    }

    /// A partner that says more than anybody listens to is held up, not remembered without end, and nothing it said is lost.
    #[test]
    fn unread_messages_do_not_pile_up() {
        let (mut a, mut b) = pair();
        let mut most = 0;
        for i in 0..2000u32 {
            a.push(i.to_le_bytes().to_vec());
        }
        let mut got = Vec::new();
        for round in 0..6000u32 {
            let now = round as f64 / 60.0;
            for p in a.packets(now, Vec::new(), true) {
                b.receive(now, &p);
            }
            most = most.max(b.ready.len() + b.early.len());
            got.extend(
                b.pop()
                    .map(|m| u32::from_le_bytes([m[0], m[1], m[2], m[3]])),
            );
            for p in b.packets(now, Vec::new(), true) {
                a.receive(now, &p);
            }
        }
        assert_eq!(got.len(), 2000);
        assert!(got.windows(2).all(|w| w[1] == w[0] + 1));
        assert!(most <= MAX_READY + WINDOW as usize, "{most}");
    }

    /// The oldest message is lost again and again while hundreds after it get through: none of those may fall out of the partner's window.
    #[test]
    fn one_unlucky_message_does_not_lose_others() {
        let (mut a, mut b) = pair();
        (0..1000u32).for_each(|i| a.push(i.to_le_bytes().repeat(8)));
        let mut got = Vec::new();
        for round in 0..3000u32 {
            let now = round as f64 / 60.0;
            for p in a.packets(now, Vec::new(), false) {
                let (header, rest) = Header::read(&p).unwrap();
                let first = header.messages > 0 && rest[..2] == [0, 0];
                if !first || round > 400 {
                    b.receive(now, &p);
                }
            }
            while let Some(m) = b.pop() {
                got.push(u32::from_le_bytes([m[0], m[1], m[2], m[3]]));
            }
            for p in b.packets(now, Vec::new(), true) {
                a.receive(now, &p);
            }
        }
        assert_eq!(got.len(), 1000);
        assert!(a.is_settled() && got.windows(2).all(|w| w[1] == w[0] + 1));
    }

    #[test]
    fn numbers_survive_wrapping() {
        let (mut a, mut b) = pair();
        for round in 0..140_000u32 {
            if round % 2 == 0 {
                a.push(vec![(round / 2) as u8]);
            }
            for p in a.packets(round as f64, Vec::new(), true) {
                assert!(b.receive(round as f64, &p).is_some());
            }
            while let Some(m) = b.pop() {
                assert_eq!(m, [(round / 2) as u8]);
            }
            for p in b.packets(round as f64, Vec::new(), true) {
                assert!(a.receive(round as f64, &p).is_some());
            }
        }
        assert!(a.is_settled());
    }

    #[test]
    fn a_false_confirmation_does_no_harm() {
        let (mut a, _) = pair();
        a.push(vec![1, 2, 3]);
        a.packets(0.0, Vec::new(), false);
        let mut lie = Vec::new();
        let ack = Some((900, u32::MAX));
        Header {
            session: 9,
            seq: 0,
            ack,
            ack_delay: 0,
            from_host: false,
            messages: 0,
            lossy: false,
        }
        .write(&mut lie);
        assert!(a.receive(0.1, &lie).is_some());
        assert!(!a.is_settled());
        // Its own packets reflected back at it are not taken for the partner's.
        for p in a.packets(1.0, Vec::new(), true) {
            assert_eq!(a.receive(1.0, &p), None);
        }
    }

    #[test]
    fn round_trip_time_leaves_out_the_partners_delay() {
        let (mut a, mut b) = pair();
        for i in 0..200 {
            let t = i as f64 * 0.1;
            for p in a.packets(t, Vec::new(), true) {
                b.receive(t + 0.03, &p);
            }
            for p in b.packets(t + 0.05, Vec::new(), true) {
                a.receive(t + 0.08, &p);
            }
        }
        assert!((a.rtt().unwrap() - 0.06).abs() < 0.002, "{:?}", a.rtt());
    }
}
