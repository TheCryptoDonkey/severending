//! Packets over a byte stream. A Bluetooth socket carries bytes, not packets: wrap each packet with [`frame`] and feed what arrives to
//! [`Deframer`].

use crate::link::MAX_PACKET;

const MARK: u8 = 0xc5;

/// A packet ready to write to the stream.
pub fn frame(packet: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(packet.len() + 3);
    out.push(MARK);
    out.extend_from_slice(&(packet.len() as u16).to_le_bytes());
    out.extend_from_slice(packet);
    out
}

/// Turns bytes back into packets, however they were chopped up. Skips anything that cannot be a frame.
#[derive(Default)]
pub struct Deframer {
    bytes: Vec<u8>,
}

impl Deframer {
    pub fn push(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    /// Next whole packet. Call until it gives `None` after every [`Deframer::push`].
    pub fn next_packet(&mut self) -> Option<Vec<u8>> {
        let mut at = 0;
        let mut found = None;
        while let Some(skip) = self.bytes[at..].iter().position(|&b| b == MARK) {
            at += skip;
            let Some(len) = self.bytes.get(at + 1..at + 3) else {
                break;
            };
            let len = u16::from_le_bytes([len[0], len[1]]) as usize;
            if len == 0 || len > MAX_PACKET {
                at += 1;
                continue;
            }
            let Some(packet) = self.bytes.get(at + 3..at + 3 + len) else {
                break;
            };
            found = Some(packet.to_vec());
            at += 3 + len;
            break;
        }
        if found.is_none() && !self.bytes[at..].contains(&MARK) {
            at = self.bytes.len();
        }
        self.bytes.drain(..at);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_survive_any_chopping_and_junk() {
        let packets: Vec<Vec<u8>> = (1..60)
            .map(|n| (0..n * 18).map(|b| b as u8).collect())
            .collect();
        let mut stream = vec![0, 1, 2, MARK, 0xff, 0xff, 9];
        packets.iter().for_each(|p| stream.extend(frame(p)));
        for step in [1, 7, 900, 100_000] {
            let (mut d, mut got) = (Deframer::default(), Vec::new());
            for chunk in stream.chunks(step) {
                d.push(chunk);
                got.extend(std::iter::from_fn(|| d.next_packet()));
            }
            assert_eq!(got, packets);
            assert!(d.bytes.is_empty());
        }
    }
}
