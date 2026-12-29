// Experimental extension to the input codec. A real sender would repeat the
// same reply until accepted or expired. A host would resolve the token
// against its own table of live warnings for this seat.
use crate::window::Slot;
pub const REPLY_BYTES: usize = 20;
pub fn encode_reply(token: u64, slot: Slot) -> Option<[u8; REPLY_BYTES]> {
    if token == 0 || !slot.valid() {
        return None;
    }
    let mut out = [0; REPLY_BYTES];
    out[..8].copy_from_slice(&token.to_le_bytes());
    out[8] = slot.epoch;
    out[9..13].copy_from_slice(&slot.seq.to_le_bytes());
    out[13..17].copy_from_slice(&slot.before.to_le_bytes());
    out[17] = slot.action.map_or(255, pack_action);
    out[18] = slot.mv[0] as u8;
    out[19] = slot.mv[1] as u8;
    Some(out)
}
pub fn decode_reply(bytes: &[u8]) -> Option<(u64, Slot)> {
    if bytes.len() != REPLY_BYTES {
        return None;
    }
    let token = u64::from_le_bytes(bytes[0..8].try_into().ok()?);
    let slot = Slot {
        epoch: bytes[8],
        seq: u32::from_le_bytes(bytes[9..13].try_into().ok()?),
        before: u32::from_le_bytes(bytes[13..17].try_into().ok()?),
        action: if bytes[17] == 255 {
            None
        } else {
            Some(unpack_action(bytes[17])?)
        },
        mv: [bytes[18] as i8, bytes[19] as i8],
    };
    (token != 0 && slot.valid()).then_some((token, slot))
}

// Prototype framing. Requires a new protocol version. An empty extension
// costs one byte. Never overrun a packet or silently truncate a decision.
const MAX_REPLIES: usize = 4;
fn consistent(input: &Inputs, s: Slot) -> bool {
    if s.epoch != input.epoch || s.seq > input.newest || input.mvs.is_empty() {
        return false;
    }
    let back = (input.newest - s.seq) as usize;
    if let Some(mv) = input.mvs.iter().rev().nth(back) {
        if *mv != s.mv {
            return false;
        }
    }
    input.actions.iter().all(|a| {
        if a.seq < s.seq {
            a.num <= s.before
        } else if a.seq == s.seq {
            Some(a.action) == s.action && a.num == s.before + 1
        } else {
            a.num > s.before + u32::from(s.action.is_some())
        }
    })
}
pub fn write_bound(input: &Inputs, replies: &[(u64, Slot)]) -> Option<Vec<u8>> {
    if replies.len() > MAX_REPLIES {
        return None;
    }
    let mut bytes = vec![replies.len() as u8];
    for (i, &(token, slot)) in replies.iter().enumerate() {
        if replies[..i].iter().any(|r| r.0 == token) || !slot.valid() || !consistent(input, slot) {
            return None;
        }
        bytes.extend_from_slice(&encode_reply(token, slot)?);
    }
    bytes.extend_from_slice(&input.write());
    Some(bytes)
}
pub fn read_bound(bytes: &[u8]) -> Option<(Inputs, Vec<(u64, Slot)>)> {
    let (&count, tail) = bytes.split_first()?;
    if count as usize > MAX_REPLIES {
        return None;
    }
    let (replies, base) = tail.split_at_checked(REPLY_BYTES * count as usize)?;
    let input = Inputs::read(base)?;
    if input.mvs.is_empty() || input.newest == 0 || input.newest > u32::MAX / 2 {
        return None;
    }
    let mut result = Vec::with_capacity(count as usize);
    for bytes in replies.chunks_exact(REPLY_BYTES) {
        let (token, slot) = decode_reply(bytes)?;
        if result.iter().any(|(t, _)| *t == token) || !consistent(&input, slot) {
            return None;
        }
        result.push((token, slot));
    }
    Some((input, result))
}
