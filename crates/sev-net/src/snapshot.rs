//! The state of a run, packed small. A snapshot is cut into parts that stand alone: each covers a range of piece ids and says so, so a lost
//! part leaves the others useful, and a piece missing from its own range is known to be gone.
//!
//! A part tells its pieces in full, or as what has changed since an earlier snapshot, its base. The base is one that the guest itself has said it
//! has all of, so a part that arrives can always be read, whatever was lost before it. With it goes a checksum of that base: if this phone's own is
//! another, for whatever reason, it is not built on any more, and the host is told so.

use crate::record::{records, Record, Sum};
use crate::wire::{BitReader, BitWriter};
use serde::{Deserialize, Serialize};
use sev_sim::tune::{
    BALANCE, BELL_REACH, BELL_REST, BELL_SPEED, STALL_DOWN, STALL_FALL, STALL_REST, STALL_RISE,
};
use sev_sim::{
    Arena, Bell, End, Parts, PassageOffer, PieceId, Place, Samurai, Score, Stall, Stance, World,
    DT, MAX_PLAYERS, MAX_STALLS,
};
#[cfg(test)]
use sev_sim::{Circle, Piece, Way};
use std::collections::VecDeque;

/// Lossy parts aim for this, leaving room in the packet for reliable messages.
pub const PART: usize = 900;
/// What a part has at least where it shares one packet with messages: they matter more, but the pieces have to have their turn as well.
pub const LEAST_PART: usize = PART / 2;
/// Run, what follows, tick, first and last piece id. What follows is a bit for the globals and, above it, how many ticks before this one the base
/// was: zero if the pieces are told in full. If they are not, a checksum of the base follows.
const HEAD: usize = 14;
const CHECK: usize = 2;
const HAS_GLOBALS: u8 = 1;
/// The oldest that a base may be, in ticks.
pub const BASE_AGE: u32 = 90;
/// The most bytes of a snapshot that are one guest's own: the length of the globals, which counts the report, and the report.
pub const OWN_MAX: usize = 16;
/// More pieces than there ever are, in one snapshot, whatever its bytes claim.
const MAX_PIECES: usize = 512;
/// More parts than a snapshot is ever cut into, and more snapshots than are ever worth keeping.
const MAX_PARTS: usize = 32;
const MAX_KEPT: usize = 64;
/// Ticks as they are told in the globals.
const TICKS: f32 = 60.0;

/// What the host tells a guest about its inputs, with every snapshot. The one thing in a snapshot that is not the same for everybody.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct InputReport {
    /// The epoch the numbers below belong to.
    pub epoch: u8,
    /// The guest's input the simulation used last.
    pub last_input: Option<u32>,
    /// Every action up to this number has been taken in.
    pub last_action: u32,
    /// Fewest inputs waiting at any recent tick; negative when they came too late.
    pub margin: i8,
}

/// Everything but the pieces. Travels in the first part only, or, on a narrow way, with whichever part goes when it is due; right after the
/// [`InputReport`].
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Globals {
    /// Exact, not rounded: a guest predicts from these and any rounding would show up as a correction.
    /// Seat by seat; empty seats cost nothing.
    #[serde(with = "packed_players")]
    pub players: Vec<Samurai>,
    #[serde(with = "packed_offer")]
    pub offer: Option<PassageOffer>,
    pub score: Score,
    #[serde(with = "packed_bell")]
    pub bell: Bell,
    #[serde(with = "packed_stalls")]
    pub stalls: [Stall; MAX_STALLS],
    pub rescues: u8,
    pub over: Option<End>,
}

/// A samurai mostly stands or runs on the ground, with nothing to protect it and nobody pulling it up. A byte says which of its numbers are not
/// nought, whether a move waits and whether its phone is there. After what there always is come only those numbers, each to the last bit, and the move.
mod packed_players {
    use super::*;
    use serde::de::{Deserializer, Error, SeqAccess, Visitor};
    use serde::ser::{SerializeTuple, Serializer};
    use sev_sim::Action;

    const NUMBERS: usize = 6;
    const WAITS: u8 = 1 << NUMBERS;
    const HERE: u8 = 2 << NUMBERS;
    /// The byte, what there always is, every number and the move.
    const MOST: usize = 1 + 5 + NUMBERS + 1;

    struct Tell<'a>(&'a Samurai);
    struct Told(Samurai);

    pub fn serialize<S: Serializer>(players: &[Samurai], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(players.iter().map(Tell))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Samurai>, D::Error> {
        let told = Vec::<Told>::deserialize(d)?;
        Ok(told.into_iter().map(|t| t.0).collect())
    }

    impl Serialize for Tell<'_> {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            // All of them are named, so that none that is added later is left out.
            let Samurai {
                pos,
                y,
                vel,
                vy,
                yaw,
                stance,
                balance,
                shield,
                rescue,
                last_action_num,
                buffered,
                connected,
            } = self.0;
            let numbers: [f32; NUMBERS] = [vel.x, vel.y, *y, *vy, *shield, *rescue];
            let there = |n: &f32| n.to_bits() != 0;
            let mut what = if *connected { HERE } else { 0 };
            if buffered.is_some() {
                what |= WAITS;
            }
            for (i, _) in numbers.iter().enumerate().filter(|n| there(n.1)) {
                what |= 1 << i;
            }
            let mut out = s.serialize_tuple(MOST)?;
            out.serialize_element(&what)?;
            out.serialize_element(pos)?;
            out.serialize_element(yaw)?;
            out.serialize_element(stance)?;
            out.serialize_element(balance)?;
            out.serialize_element(last_action_num)?;
            for number in numbers.iter().filter(|n| there(n)) {
                out.serialize_element(number)?;
            }
            if let Some(action) = buffered {
                out.serialize_element(action)?;
            }
            out.end()
        }
    }

    fn next<'de, T: Deserialize<'de>, A: SeqAccess<'de>>(seq: &mut A) -> Result<T, A::Error> {
        seq.next_element()?
            .ok_or_else(|| A::Error::custom("too short"))
    }

    impl<'de> Deserialize<'de> for Told {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Told, D::Error> {
            struct Player;
            impl<'de> Visitor<'de> for Player {
                type Value = Told;
                fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                    f.write_str("a samurai")
                }
                fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Told, A::Error> {
                    let what: u8 = next(&mut seq)?;
                    let mut samurai = Samurai::at(next(&mut seq)?);
                    samurai.yaw = next(&mut seq)?;
                    samurai.stance = next(&mut seq)?;
                    samurai.balance = next(&mut seq)?;
                    samurai.last_action_num = next(&mut seq)?;
                    let mut numbers = [0.0; NUMBERS];
                    for (i, number) in numbers.iter_mut().enumerate() {
                        if what >> i & 1 == 1 {
                            *number = next(&mut seq)?;
                        }
                    }
                    let [x, z, y, vy, shield, rescue] = numbers;
                    (samurai.vel.x, samurai.vel.y) = (x, z);
                    (samurai.y, samurai.vy) = (y, vy);
                    (samurai.shield, samurai.rescue) = (shield, rescue);
                    if what & WAITS != 0 {
                        samurai.buffered = Some(next::<Action, A>(&mut seq)?);
                    }
                    samurai.connected = what & HERE != 0;
                    Ok(Told(samurai))
                }
            }
            d.deserialize_tuple(MOST, Player)
        }
    }
}

/// Four seats' progress in the two bytes that two took: each byte holds a seat and, above it, the seat two further on.
mod packed_offer {
    use super::*;
    use serde::de::Deserializer;
    use serde::ser::Serializer;

    pub fn serialize<S: Serializer>(offer: &Option<PassageOffer>, s: S) -> Result<S::Ok, S::Error> {
        let packed = offer.as_ref().map(|o| {
            let p = o.progress;
            (
                o.passage,
                o.from_max,
                o.left,
                [p[0] | p[2] << 4, p[1] | p[3] << 4],
            )
        });
        packed.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<PassageOffer>, D::Error> {
        let packed = Option::<(u8, bool, f32, [u8; 2])>::deserialize(d)?;
        Ok(
            packed.map(|(passage, from_max, left, [a, b])| PassageOffer {
                passage,
                from_max,
                left,
                progress: [a & 15, b & 15, a >> 4, b >> 4],
            }),
        )
    }
}

/// A bell mostly rests, ready: one byte says so. Otherwise its time in ticks and whether it is ringing.
mod packed_bell {
    use super::*;
    use serde::de::Deserializer;
    use serde::ser::Serializer;

    pub fn serialize<S: Serializer>(bell: &Bell, s: S) -> Result<S::Ok, S::Error> {
        let (ring, t) = match *bell {
            Bell::Rest { rest } => (0, rest),
            Bell::Ring { t } => (1, t),
        };
        s.serialize_u16(((t * TICKS).round() as u16).min(u16::MAX >> 1) << 1 | ring)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Bell, D::Error> {
        let packed = u16::deserialize(d)?;
        let t = (packed >> 1) as f32 / TICKS;
        Ok(if packed & 1 == 0 {
            Bell::Rest { rest: t }
        } else {
            Bell::Ring { t }
        })
    }
}

/// Stalls mostly stand there: one byte says so for all of them. Otherwise three bits each for what they are doing, then the time of each that has
/// one, in ticks.
mod packed_stalls {
    use super::*;
    use serde::de::{Deserializer, Error, SeqAccess, Visitor};
    use serde::ser::{SerializeTuple, Serializer};

    const READY: u16 = 0;

    pub fn serialize<S: Serializer>(stalls: &[Stall; MAX_STALLS], s: S) -> Result<S::Ok, S::Error> {
        let packed = stalls.map(|s| match s {
            Stall::Up { rest } if rest <= 0.0 => (READY, 0.0),
            Stall::Up { rest: t } => (1, t),
            Stall::Falling { t } => (2, t),
            Stall::Down { left: t } => (3, t),
            Stall::Rising { t } => (4, t),
        });
        let states = packed
            .iter()
            .rev()
            .fold(0, |all, (state, _)| all << 3 | state);
        let mut out = s.serialize_tuple(1 + MAX_STALLS)?;
        out.serialize_element(&states)?;
        for (_, t) in packed.iter().filter(|p| p.0 != READY) {
            out.serialize_element(&((t * TICKS).round() as u16))?;
        }
        out.end()
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[Stall; MAX_STALLS], D::Error> {
        struct Stalls;
        impl<'de> Visitor<'de> for Stalls {
            type Value = [Stall; MAX_STALLS];
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("stalls")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut next = || {
                    seq.next_element::<u16>()?
                        .ok_or_else(|| A::Error::custom("too short"))
                };
                let mut states = next()?;
                let mut stalls = [Stall::default(); MAX_STALLS];
                for stall in &mut stalls {
                    let state = states & 7;
                    states >>= 3;
                    if state == READY {
                        continue;
                    }
                    let t = next()? as f32 / TICKS;
                    *stall = match state {
                        1 => Stall::Up { rest: t },
                        2 => Stall::Falling { t },
                        3 => Stall::Down { left: t },
                        4 => Stall::Rising { t },
                        _ => return Err(A::Error::custom("no such state")),
                    };
                }
                if states != 0 {
                    return Err(A::Error::custom("too many stalls"));
                }
                Ok(stalls)
            }
        }
        d.deserialize_tuple(1 + MAX_STALLS, Stalls)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Part {
    /// Counts runs, so a late packet of the last run cannot leak into this one.
    pub run: u8,
    pub tick: u32,
    /// What became of this guest's inputs. Comes with the globals.
    pub report: InputReport,
    pub globals: Option<Globals>,
    /// The part speaks for every id from `lo` to `hi`, both included.
    pub lo: PieceId,
    pub hi: PieceId,
    /// In id order. What a base has told already is in here all the same.
    pub records: Vec<Record>,
}

impl Part {
    #[cfg(test)]
    pub fn pieces(&self) -> impl Iterator<Item = Piece> + '_ {
        self.records.iter().map(|r| r.piece(self.tick))
    }

    #[cfg(test)]
    pub fn ways(&self) -> impl Iterator<Item = Way> + '_ {
        self.records.iter().filter_map(Record::way)
    }

    #[cfg(test)]
    pub fn circles(&self) -> impl Iterator<Item = Circle> + '_ {
        self.records.iter().filter_map(Record::circle)
    }
}

/// The pieces of one tick, as they were told or as they have been heard so far.
pub struct Kept {
    pub tick: u32,
    records: Vec<Record>,
    /// What the parts heard so far speak for, in order. Those that touch are one.
    ranges: Vec<(PieceId, PieceId)>,
}

impl Kept {
    /// Every part of it is there.
    fn is_whole(&self) -> bool {
        self.ranges == [(0, PieceId::MAX)]
    }

    /// Those from `lo` to `hi` for which no part heard so far has spoken.
    fn missing(&self, lo: PieceId, hi: PieceId) -> Vec<(PieceId, PieceId)> {
        let mut gaps = Vec::new();
        let mut next = Some(lo);
        for &(from, to) in self.ranges.iter().filter(|r| r.1 >= lo && r.0 <= hi) {
            if let Some(next) = next.filter(|n| *n < from) {
                gaps.push((next, from - 1));
            }
            next = to.checked_add(1);
        }
        gaps.extend(next.filter(|n| *n <= hi).map(|n| (n, hi)));
        gaps
    }

    fn within(&self, lo: PieceId, hi: PieceId) -> &[Record] {
        let from = self.records.partition_point(|r| r.id < lo);
        let to = self.records.partition_point(|r| r.id <= hi);
        &self.records[from..to.max(from)]
    }
}

fn sum_of(records: &[Record]) -> u16 {
    let mut sum = Sum::default();
    records.iter().for_each(|r| r.count_into(&mut sum));
    sum.end()
}

/// The last snapshots of one run, oldest first: on the host what it has told, on a guest what it has heard. Only those that are whole can be a base.
#[derive(Default)]
pub struct Shelf {
    run: u8,
    kept: VecDeque<Kept>,
    /// The newest of those that turned out not to be what the host has. This phone does not say that it has it, nor any before it.
    distrusted: Option<u32>,
}

impl Shelf {
    pub fn new(run: u8) -> Shelf {
        Shelf {
            run,
            kept: VecDeque::new(),
            distrusted: None,
        }
    }

    /// The host tells changes to this one, and it is not the one that is here.
    pub fn distrust(&mut self, tick: u32) {
        self.kept.retain(|k| k.tick != tick);
        self.distrusted = self.distrusted.max(Some(tick));
    }

    #[cfg(test)]
    pub fn records(&self, tick: u32) -> Option<&[Record]> {
        self.whole(tick).map(|k| &k.records[..])
    }

    #[cfg(test)]
    pub fn distrusted(&self) -> Option<u32> {
        self.distrusted
    }

    fn make_room(&mut self) {
        let newest = self.kept.back().map_or(0, |k| k.tick);
        let old = |k: &Kept| newest - k.tick > BASE_AGE + 30;
        while self.kept.len() > MAX_KEPT || self.kept.front().is_some_and(old) {
            self.kept.pop_front();
        }
    }

    /// On the host: put this tick's pieces on the shelf.
    pub fn put(&mut self, world: &World, run: u8) {
        if self.run != run || self.kept.back().is_some_and(|k| k.tick > world.tick) {
            *self = Shelf::new(run);
        }
        if self.kept.back().is_none_or(|k| k.tick < world.tick) {
            self.kept.push_back(Kept {
                tick: world.tick,
                records: records(world),
                ranges: vec![(0, PieceId::MAX)],
            });
            self.make_room();
        }
    }

    /// On a guest: put a part with the others of its snapshot. If the same tick is told in two ways, as when the game stops, the parts of both overlap:
    /// only what is still missing is taken.
    pub fn add(&mut self, part: &Part) {
        if self.run != part.run {
            *self = Shelf::new(part.run);
        }
        let mut at = self.kept.partition_point(|k| k.tick < part.tick);
        if self
            .kept
            .get(at)
            .is_some_and(|k| k.is_whole() && k.tick == part.tick)
        {
            return;
        }
        // Nobody cuts one like that: it starts anew.
        let fits = |k: &Kept| {
            k.ranges.len() < MAX_PARTS && k.records.len() + part.records.len() <= MAX_PIECES
        };
        let fresh = || Kept {
            tick: part.tick,
            records: Vec::new(),
            ranges: Vec::new(),
        };
        match self.kept.get_mut(at) {
            Some(kept) if kept.tick == part.tick => {
                if !fits(kept) {
                    *kept = fresh();
                }
            }
            _ => {
                self.kept.insert(at, fresh());
                let before = self.kept.len();
                self.make_room();
                let Some(moved) = at.checked_sub(before - self.kept.len()) else {
                    return;
                };
                at = moved;
            }
        }
        let kept = &mut self.kept[at];
        for (lo, hi) in kept.missing(part.lo, part.hi) {
            let from = kept.records.partition_point(|r| r.id < lo);
            let new = part.records.iter();
            let new = new.filter(|r| (lo..=hi).contains(&r.id)).cloned();
            kept.records.splice(from..from, new);
            let from = kept.ranges.partition_point(|r| r.0 < lo);
            kept.ranges.insert(from, (lo, hi));
        }
        // Those that touch become one.
        kept.ranges.dedup_by(|next, last| {
            let touch = last.1.checked_add(1) == Some(next.0);
            if touch {
                last.1 = next.1;
            }
            touch
        });
    }

    /// Whether all that a part of this tick with this range can say is here already.
    pub fn has(&self, tick: u32, lo: PieceId, hi: PieceId) -> bool {
        let at = self.kept.binary_search_by_key(&tick, |k| k.tick);
        at.is_ok_and(|at| self.kept[at].missing(lo, hi).is_empty())
    }

    /// The snapshot of this tick, if all of it is there.
    pub fn whole(&self, tick: u32) -> Option<&Kept> {
        let at = self.kept.binary_search_by_key(&tick, |k| k.tick).ok()?;
        self.kept.get(at).filter(|k| k.is_whole())
    }

    /// Whose parts everything was in the last snapshot before this moment, if every part of it is there.
    pub fn told_at(&self, at: f64) -> Option<impl Iterator<Item = (PieceId, Parts)> + '_> {
        let told = self.kept.iter().rev().find(|k| k.tick as f64 <= at);
        let told = told.filter(|k| k.is_whole())?;
        Some(told.records.iter().map(Record::part_of))
    }

    #[cfg(test)]
    pub fn around(&self, at: f64) -> Option<(u32, u32)> {
        let next = self.kept.partition_point(|k| k.tick as f64 <= at);
        let both = [next.checked_sub(1)?, next].map(|i| self.kept.get(i).filter(|k| k.is_whole()));
        Some((both[0]?.tick, both[1]?.tick))
    }

    pub fn newest_whole(&self) -> Option<u32> {
        let whole = self.kept.iter().rev().find(|k| k.is_whole());
        whole.map(|k| k.tick)
    }

    /// The newest that the next ones can be told as changes to. If there is none, all has to be told in full.
    pub fn newest_base(&self) -> Option<u32> {
        self.newest_whole().filter(|t| Some(*t) > self.distrusted)
    }

    #[cfg(test)]
    pub fn weight(&self) -> (usize, usize) {
        let records = self.kept.iter().map(|k| k.records.len());
        (self.kept.len(), records.sum())
    }
}

/// One part of a snapshot, the same for every guest with the same base. The few bytes that are a guest's own go in after the head: see
/// [`SharedPart::for_guest`].
pub struct SharedPart {
    head: [u8; HEAD],
    /// The checksum of its base, if it has one.
    check: Option<[u8; CHECK]>,
    /// How many bytes of `rest` are the globals. `None` in a part without them.
    globals: Option<usize>,
    rest: Vec<u8>,
}

impl SharedPart {
    /// The last piece that it tells of, or of which it says that it is not there.
    pub fn hi(&self) -> PieceId {
        let [.., a, b, c, d] = self.head;
        PieceId::from_le_bytes([a, b, c, d])
    }

    pub fn has_globals(&self) -> bool {
        self.globals.is_some()
    }

    /// The part as one guest gets it. `own` is that guest's [`own_bytes`].
    pub fn for_guest(&self, own: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEAD + CHECK + 2 + own.len() + self.rest.len());
        out.extend_from_slice(&self.head);
        out.extend(self.check.iter().flatten());
        if let Some(globals) = self.globals {
            out.extend_from_slice(&((own.len() + globals) as u16).to_le_bytes());
            out.extend_from_slice(own);
        }
        out.extend_from_slice(&self.rest);
        out
    }
}

/// All of a snapshot that differs from one guest to the next, but for the length in front of it: which of its inputs have been used.
pub fn own_bytes(report: &InputReport) -> Vec<u8> {
    let own = postcard::to_stdvec(report).unwrap_or_default();
    debug_assert!(own.len() + 2 <= OWN_MAX);
    own
}

/// Everything but the pieces, packed.
pub fn pack_globals(world: &World) -> Vec<u8> {
    let globals = Globals {
        players: world.players.clone(),
        offer: world.offer.clone(),
        score: world.score,
        bell: world.bell,
        stalls: world.stalls,
        rescues: world.rescues,
        over: world.over,
    };
    postcard::to_stdvec(&globals).unwrap_or_default()
}

/// Pack a tick into parts of at most `budget` bytes each, leaving room for `own` bytes of a guest's own. With a base, only what is different from it.
pub fn encode_shared(
    shelf: &Shelf,
    tick: u32,
    base: Option<u32>,
    globals: &[u8],
    own: usize,
    budget: usize,
) -> Vec<SharedPart> {
    let Some(now) = shelf.whole(tick) else {
        return Vec::new();
    };
    let base = base
        .filter(|b| (1..=BASE_AGE).contains(&tick.saturating_sub(*b)))
        .and_then(|b| shelf.whole(b));
    let mut parts = Vec::new();
    let mut lo = Some(0);
    while let Some(from) = lo {
        let globals = (from == 0).then_some(globals);
        let part = part_from(from, shelf.run, now, base, globals, own, budget);
        lo = part.hi().checked_add(1);
        parts.push(part);
    }
    parts
}

/// One part alone, in full: the pieces from `from` on, as many as there is room for, and before them the `globals`, if they are to go with it.
pub fn encode_from(
    from: PieceId,
    shelf: &Shelf,
    tick: u32,
    globals: Option<&[u8]>,
    own: usize,
    budget: usize,
) -> Option<SharedPart> {
    let now = shelf.whole(tick)?;
    Some(part_from(from, shelf.run, now, None, globals, own, budget))
}

/// The part that begins at `lo`.
fn part_from(
    lo: PieceId,
    run: u8,
    now: &Kept,
    base: Option<&Kept>,
    globals: Option<&[u8]>,
    own: usize,
    budget: usize,
) -> SharedPart {
    let tick = now.tick;
    let age = base.map_or(0, |b| tick - b.tick);
    let from = |records: &[Record]| records.partition_point(|r| r.id < lo);
    let known = base.map_or(&[][..], |b| &b.records[from(&b.records)..]);
    let mut known = known.iter().peekable();
    let mut pieces = now.records[from(&now.records)..].iter().peekable();
    let mut head = [0; HEAD];
    head[0] = run;
    head[1] = (globals.is_some() as u8 * HAS_GLOBALS) | ((age as u8) << 1);
    head[2..6].copy_from_slice(&tick.to_le_bytes());
    head[6..10].copy_from_slice(&lo.to_le_bytes());
    let mut rest = globals.map_or(Vec::new(), <[u8]>::to_vec);
    let check = if base.is_some() { CHECK } else { 0 };
    let taken = HEAD + check + globals.map_or(0, |_| 2 + own) + rest.len() + 2;
    // First what has become of every piece of the base, then those that it did not have.
    let (mut since, mut new) = (BitWriter::default(), BitWriter::default());
    let (mut count, mut last_new) = (0u16, lo.wrapping_sub(1));
    let mut hi = None;
    let done = loop {
        let next = match (known.peek(), pieces.peek()) {
            (None, None) => break true,
            (Some(k), None) => k.id,
            (None, Some(p)) => p.id,
            (Some(k), Some(p)) => k.id.min(p.id),
        };
        let before = (since.bits(), new.bits());
        let was = known.peek().filter(|k| k.id == next);
        let is = pieces.peek().filter(|p| p.id == next);
        match (was, is) {
            (Some(was), is) => was.write_since(&mut since, is.copied(), tick, age),
            (None, Some(is)) => is.write_full(&mut new, last_new, tick),
            (None, None) => {}
        }
        // One at least, or it would never end. No budget is so small.
        if taken + since.bytes.len() + new.bytes.len() > budget && hi.is_some() {
            since.back_to(before.0);
            new.back_to(before.1);
            break false;
        }
        if was.is_none() {
            (count, last_new) = (count + 1, next);
        }
        known.next_if(|k| k.id == next);
        pieces.next_if(|p| p.id == next);
        hi = Some(next);
    };
    let hi = hi.filter(|_| !done).unwrap_or(PieceId::MAX);
    head[10..14].copy_from_slice(&hi.to_le_bytes());
    // Told as changes, there is seldom anything new, and that takes one bit. What is saved here is what the checksum costs.
    if base.is_none() {
        rest.extend_from_slice(&count.to_le_bytes());
    } else {
        since.flag(count > 0);
        if count > 0 {
            since.var(count as u32);
        }
    }
    rest.extend_from_slice(&since.bytes);
    rest.extend_from_slice(&new.bytes);
    SharedPart {
        head,
        check: base.map(|b| sum_of(b.within(lo, hi)).to_le_bytes()),
        globals: globals.map(<[u8]>::len),
        rest,
    }
}

/// What a part says of itself, which can be looked at before any of it is read.
pub struct Head {
    pub run: u8,
    pub has_globals: bool,
    /// How many ticks before this one its base was, and the checksum of it. Zero if it needs none.
    age: u32,
    check: u16,
    pub tick: u32,
    pub lo: PieceId,
    pub hi: PieceId,
}

impl Head {
    pub fn read(bytes: &[u8]) -> Option<(Head, &[u8])> {
        let (head, mut rest) = bytes.split_at_checked(HEAD)?;
        let u32_at =
            |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
        let age = (head[1] >> 1) as u32;
        let mut check = [0; CHECK];
        if age > 0 {
            let (told, after) = rest.split_first_chunk()?;
            (check, rest) = (*told, after);
        }
        let head = Head {
            run: head[0],
            has_globals: head[1] & HAS_GLOBALS != 0,
            age,
            check: u16::from_le_bytes(check),
            tick: u32_at(2),
            lo: u32_at(6),
            hi: u32_at(10),
        };
        Some((head, rest))
    }

    /// What it is told as changes to, if that is on the shelf.
    fn base<'a>(&self, shelf: &'a Shelf) -> Option<&'a Kept> {
        let tick = self.tick.checked_sub(self.age).filter(|_| self.age > 0)?;
        shelf.whole(tick).filter(|_| shelf.run == self.run)
    }

    /// Whether the host has the same, as far as this part goes.
    fn fits(&self, base: &Kept) -> bool {
        sum_of(base.within(self.lo, self.hi)) == self.check
    }

    /// The tick of its base, if that is on the shelf but is not what the host has.
    pub fn false_base(&self, shelf: &Shelf) -> Option<u32> {
        let base = self.base(shelf)?;
        (!self.fits(base)).then_some(base.tick)
    }
}

/// Read one part. `None` if it makes no sense, if its base is not on the shelf, or if that is not the one that the host has.
pub fn read(bytes: &[u8], shelf: &Shelf) -> Option<Part> {
    let (head, mut rest) = Head::read(bytes)?;
    let Head {
        run,
        has_globals,
        age,
        tick,
        lo,
        hi,
        ..
    } = head;
    let known: &[Record] = if age > 0 {
        head.base(shelf).filter(|b| head.fits(b))?.within(lo, hi)
    } else {
        &[]
    };
    let (mut report, mut globals) = (InputReport::default(), None);
    if has_globals {
        let (len, after) = rest.split_first_chunk::<2>()?;
        let (body, after) = after.split_at_checked(u16::from_le_bytes(*len) as usize)?;
        rest = after;
        let told = postcard::from_bytes::<(InputReport, Globals)>(body);
        let told = told.ok().filter(|(_, g)| globals_are_sane(g))?;
        (report, globals) = (told.0, Some(told.1));
    }
    if lo > hi {
        return None;
    }
    let mut count = 0;
    if age == 0 {
        let (told, after) = rest.split_first_chunk::<2>()?;
        (count, rest) = (u16::from_le_bytes(*told) as usize, after);
    }
    let mut r = BitReader::new(rest);
    let mut old = Vec::with_capacity(known.len());
    for record in known {
        old.extend(record.read_since(&mut r, tick, age)?);
    }
    if age > 0 && r.flag()? {
        count = r.var()? as usize;
    }
    if count > MAX_PIECES - known.len().min(MAX_PIECES) {
        return None;
    }
    r.next_byte();
    let mut new: Vec<Record> = Vec::with_capacity(count.min(rest.len()));
    let mut last = lo.wrapping_sub(1);
    for i in 0..count {
        let record = Record::read_full(&mut r, last, tick)?;
        let in_order = record.id >= lo && record.id <= hi && (i == 0 || record.id > last);
        if !in_order {
            return None;
        }
        last = record.id;
        new.push(record);
    }
    if !r.is_done() {
        return None;
    }
    // Both are in order. One that is told as new although the base had it makes no sense.
    let mut all = Vec::with_capacity(old.len() + new.len());
    let mut new = new.into_iter().peekable();
    for record in old {
        while let Some(before) = new.next_if(|n| n.id < record.id) {
            all.push(before);
        }
        all.push(record);
    }
    all.extend(new);
    if all.windows(2).any(|w| w[0].id >= w[1].id) {
        return None;
    }
    Some(Part {
        run,
        tick,
        report,
        globals,
        lo,
        hi,
        records: all,
    })
}

/// A snapshot for one guest that has nothing yet.
#[cfg(test)]
pub fn encode(world: &World, run: u8, report: InputReport, budget: usize) -> Vec<Vec<u8>> {
    let mut shelf = Shelf::default();
    shelf.put(world, run);
    encode_since(&shelf, world, None, report, budget)
}

/// A snapshot of the newest tick on this shelf, for a guest that has all of `base`.
#[cfg(test)]
pub fn encode_since(
    shelf: &Shelf,
    world: &World,
    base: Option<u32>,
    report: InputReport,
    budget: usize,
) -> Vec<Vec<u8>> {
    let own = own_bytes(&report);
    let globals = pack_globals(world);
    encode_shared(shelf, world.tick, base, &globals, own.len(), budget)
        .iter()
        .map(|part| part.for_guest(&own))
        .collect()
}

/// A part that needs no base.
#[cfg(test)]
pub fn decode(bytes: &[u8]) -> Option<Part> {
    read(bytes, &Shelf::default())
}

fn globals_are_sane(g: &Globals) -> bool {
    let near = |v: f32| v.is_finite() && v.abs() < 1000.0;
    // Ids and counters are free to be anything; every number that ends up in a transform must be small and finite.
    let player = |s: &Samurai| {
        let stance = match s.stance {
            Stance::Free => true,
            Stance::Slash { t, centre, .. } => near(t) && near(centre),
            Stance::Spin { t, start, .. } => near(t) && near(start),
            Stance::Roll { t, yaw } => near(t) && near(yaw),
            Stance::Jump { t }
            | Stance::Stumble { t }
            | Stance::Down { t }
            | Stance::Rising { t }
            | Stance::Away { t } => t.is_finite() && t.abs() < 1e7,
        };
        let numbers = [
            s.pos.x, s.pos.y, s.y, s.vel.x, s.vel.y, s.vy, s.yaw, s.shield, s.rescue,
        ];
        stance && s.balance <= BALANCE && numbers.into_iter().all(near)
    };
    // The app looks players up by number. A room has at least two.
    let offer = |o: &PassageOffer| {
        let most = Place::ALL
            .iter()
            .map(|&p| Arena::of(p).passages.len())
            .max();
        near(o.left) && Some(o.passage as usize) < most
    };
    let bell = match g.bell {
        Bell::Rest { rest } => rest <= BELL_REST + DT,
        Bell::Ring { t } => t <= BELL_REACH / BELL_SPEED + DT,
    };
    let end = |e: &End| match e {
        End::Fell(b) => (b.player as usize) < MAX_PLAYERS,
        End::Bell => true,
    };
    // Whoever draws or predicts a stall counts on its times being ones the rules can make.
    let stall = |s: &Stall| {
        let (t, most) = match *s {
            Stall::Up { rest } => (rest, STALL_REST),
            Stall::Falling { t } => (t, STALL_FALL),
            Stall::Down { left } => (left, STALL_DOWN),
            Stall::Rising { t } => (t, STALL_RISE),
        };
        (0.0..=most + DT).contains(&t)
    };
    (2..=MAX_PLAYERS).contains(&g.players.len())
        && g.players.iter().all(player)
        && bell
        && g.offer.as_ref().is_none_or(offer)
        && g.stalls.iter().all(stall)
        && g.over.as_ref().is_none_or(end)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::numbers::{attack_of, kind_of};
    use crate::tests::made::{Crowd, FULL};
    use crate::tests::net::Dice;
    use glam::Vec2;
    use sev_sim::cut::shape_of;
    use sev_sim::{Action, AttackKind, Mind, Parts, RunConfig, Swing};

    /// Everything that a piece can be in a full place, and the most there are.
    const SETS: [Parts; 8] = [
        Parts::ALL,
        Parts(0xfd),
        Parts::LEGS,
        Parts(0x54),
        Parts::ARM_R,
        Parts(0xa0),
        Parts::LEG_L,
        Parts::LEG_R,
    ];

    /// A part as it would be without the globals.
    pub fn without_globals(part: &[u8]) -> Vec<u8> {
        let (_, rest) = Head::read(part).unwrap();
        let from = part.len() - rest.len();
        let len = u16::from_le_bytes([rest[0], rest[1]]) as usize;
        let mut part = part.to_vec();
        part.drain(from..from + 2 + len);
        part[1] &= !HAS_GLOBALS;
        part
    }

    /// A full arena: `n` pieces doing a bit of everything.
    pub fn busy_world(n: u32) -> World {
        let mut world = sev_sim::Sim::new(RunConfig {
            players: 2,
            ..Default::default()
        })
        .world()
        .clone();
        world.tick = 12_345;
        world.pieces.clear();
        for id in 0..n {
            let f = id as f32;
            let attack = attack_of(id % 17).unwrap();
            let kind = kind_of(id % 8).unwrap();
            let parts = SETS[id as usize % 8];
            let (t, total) = ((id % 40) as f32 / 60.0, 0.75);
            let mind = match id % 7 {
                0 => Mind::Arrive { t },
                1 => Mind::Tumble { t, total },
                2 => Mind::Tripped { t, total },
                3 => Mind::WindUp { attack, t, total },
                4 => Mind::Strike { attack, t, total },
                5 => Mind::Recover { t, total },
                _ => Mind::Roam,
            };
            let attacking = matches!(mind, Mind::WindUp { .. } | Mind::Strike { .. });
            let yaw = (f * 0.7).sin() * 3.0;
            world.pieces.push(Piece {
                id,
                origin: id / 4 * 4,
                kind,
                legs: kind_of(if id % 9 == 0 { 7 - id % 8 } else { id % 8 }).unwrap(),
                shape: shape_of(parts),
                parts,
                pos: Vec2::new((f * 1.3).sin() * 24.0, (f * 2.1).cos() * 17.0),
                y: if id % 5 == 0 { 0.7 } else { 0.0 },
                vel: Vec2::new((f * 3.0).sin() * 9.0, (f * 0.3).cos() * 6.0),
                vy: if id % 5 == 0 { -3.0 } else { 0.0 },
                yaw,
                mind,
                aim: if attacking {
                    (f * 0.9).cos() * 3.0
                } else {
                    yaw
                },
                target: (id % 4) as u8,
                phase: (f * 0.37).fract(),
                born_swing: 0,
                timer: 0.0,
                timer2: 0.0,
                homeward: mind == Mind::Roam && id % 2 == 0,
            });
        }
        world.score = Score {
            ticks: 12_345,
            passages: 3,
        };
        world
    }

    fn close(a: &Piece, b: &Piece) {
        assert_eq!(
            (a.id, a.origin, a.kind, a.legs, a.shape, a.parts, a.target),
            (b.id, b.origin, b.kind, b.legs, b.shape, b.parts, b.target)
        );
        assert_eq!(a.homeward, b.homeward);
        assert!(a.pos.distance(b.pos) < 0.004, "{} {}", a.pos, b.pos);
        assert!(
            (a.y - b.y).abs() < 0.01 && (a.vy - b.vy).abs() < 0.06 && a.vel.distance(b.vel) < 0.09
        );
        let turn = |x: f32, y: f32| {
            ((x - y + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI)
                .abs()
        };
        assert!(
            turn(a.yaw, b.yaw) < 0.007
                && turn(a.aim, b.aim) < 0.007
                && (a.phase - b.phase).abs() < 0.01
        );
        match (a.mind, b.mind) {
            (
                Mind::WindUp {
                    attack: x,
                    t: s,
                    total: m,
                },
                Mind::WindUp {
                    attack: y,
                    t: u,
                    total: n,
                },
            )
            | (
                Mind::Strike {
                    attack: x,
                    t: s,
                    total: m,
                },
                Mind::Strike {
                    attack: y,
                    t: u,
                    total: n,
                },
            ) => {
                assert!(x == y && (s - u).abs() < 1e-5 && (m - n).abs() < 1e-5)
            }
            (x, y) => assert_eq!(std::mem::discriminant(&x), std::mem::discriminant(&y)),
        }
    }

    /// With as many pieces as there are for long, and with the most that cutting whole ones can bring about.
    #[test]
    fn a_full_arena_round_trips_in_small_parts() {
        for pieces in [96, FULL] {
            round_trips(pieces);
        }
    }

    fn round_trips(many: usize) {
        let world = busy_world(many as u32);
        let report = InputReport {
            epoch: 2,
            last_input: Some(77),
            last_action: 9,
            margin: -3,
        };
        let parts = encode(&world, 5, report, PART);
        assert!(parts.iter().all(|p| p.len() <= PART));
        let total: usize = parts.iter().map(Vec::len).sum();
        let globals = encode(
            &World {
                pieces: Vec::new(),
                ..world.clone()
            },
            5,
            report,
            PART,
        )[0]
        .len();
        let each = (total - globals) as f32 / many as f32;
        println!(
            "{many} pieces: {} parts, {total} bytes, {globals} without pieces, {each:.1} per piece",
            parts.len()
        );
        assert!(each < 15.0);

        let mut pieces = Vec::new();
        let mut next = 0;
        for (i, bytes) in parts.iter().enumerate() {
            let part = decode(bytes).expect("own parts decode");
            assert_eq!((part.run, part.tick, part.lo), (5, 12_345, next));
            assert_eq!(part.globals.is_some(), i == 0);
            if let Some(g) = &part.globals {
                assert_eq!(g.players, world.players);
                assert_eq!((part.report, g.score), (report, world.score));
            }
            next = part.hi.wrapping_add(1);
            pieces.extend(part.pieces());
        }
        assert_eq!(next, 0, "the parts cover every id");
        assert_eq!(pieces.len(), many);
        pieces
            .iter()
            .zip(&world.pieces)
            .for_each(|(a, b)| close(a, b));
    }

    /// Encoded once, and only the first few bytes behind the head differ from one guest to the next.
    #[test]
    fn a_snapshot_is_the_same_for_everybody_but_for_sixteen_bytes() {
        let mut world = busy_world(96);
        let start = world.players[0].clone();
        world.players.resize(MAX_PLAYERS, start);
        let reports = [
            InputReport::default(),
            InputReport {
                epoch: 9,
                last_input: Some(77),
                last_action: 3,
                margin: -3,
            },
            InputReport {
                epoch: u8::MAX,
                last_input: Some(u32::MAX),
                last_action: u32::MAX,
                margin: i8::MIN,
            },
        ];
        let own = reports.map(|r| own_bytes(&r));
        let longest = own.iter().map(Vec::len).max().unwrap();
        assert!(2 + longest <= OWN_MAX, "{longest}");
        let mut shelf = Shelf::default();
        shelf.put(&world, 5);
        let globals = pack_globals(&world);
        let shared = encode_shared(&shelf, world.tick, None, &globals, longest, PART);
        for (report, own) in reports.iter().zip(&own) {
            for (i, part) in shared.iter().enumerate() {
                let bytes = part.for_guest(own);
                assert!(bytes.len() <= PART);
                let body = &bytes[HEAD + if i == 0 { 2 + own.len() } else { 0 }..];
                assert_eq!((&bytes[..HEAD], body), (&part.head[..], &part.rest[..]));
                let got = decode(&bytes).expect("own parts decode");
                assert_eq!(
                    got.report,
                    if i == 0 {
                        *report
                    } else {
                        InputReport::default()
                    }
                );
                assert_eq!(got.globals.is_some(), i == 0);
            }
        }
    }

    /// Told in full or as changes, a message ends where it ends: with a byte too many or too few it is not one of ours.
    #[test]
    fn a_part_is_as_long_as_it_says() {
        let mut shelf = Shelf::default();
        let mut world = busy_world(50);
        shelf.put(&world, 0);
        let base = world.tick;
        world.tick += 4;
        world.pieces.iter_mut().for_each(|p| p.pos.x += 0.3);
        shelf.put(&world, 0);
        for base in [None, Some(base)] {
            for mut bytes in encode_since(&shelf, &world, base, InputReport::default(), PART) {
                assert!(read(&bytes, &shelf).is_some());
                bytes.push(0);
                assert!(read(&bytes, &shelf).is_none(), "one too many");
                bytes.truncate(bytes.len() - 2);
                assert!(read(&bytes, &shelf).is_none(), "one too few");
            }
        }
    }

    /// More pieces than there ever are, one that is told twice, and a range that ends before it begins.
    #[test]
    fn what_cannot_be_is_refused() {
        let nobody = Shelf::default();
        let all = |many| encode(&busy_world(many), 0, InputReport::default(), 100_000).remove(0);
        assert!(read(&all(MAX_PIECES as u32), &nobody).is_some());
        assert!(read(&all(MAX_PIECES as u32 + 1), &nobody).is_none());
        let mut none = all(0);
        assert!(read(&none, &nobody).is_some());
        none[6..14].copy_from_slice(&[9, 0, 0, 0, 8, 0, 0, 0]);
        assert!(read(&none, &nobody).is_none());

        // New to a base that has it already.
        let mut world = busy_world(2);
        world.pieces.iter_mut().for_each(|p| p.vel = Vec2::ZERO);
        let (mut told, mut had) = (Shelf::default(), Shelf::default());
        had.put(&world, 0);
        let second = world.pieces.pop().expect("there are two");
        told.put(&world, 0);
        let base = Some(world.tick);
        world.tick += 1;
        world.pieces.push(second);
        told.put(&world, 0);
        let part = encode_since(&told, &world, base, InputReport::default(), PART).remove(0);
        assert_eq!(read(&part, &told).map(|p| p.records.len()), Some(2));
        assert!(read(&part, &had).is_none());
        // The checksum tells already. With one that fits, it still makes no sense.
        let mut fits = part.clone();
        let sum = sum_of(&had.whole(world.tick - 1).expect("it is there").records);
        fits[HEAD..HEAD + CHECK].copy_from_slice(&sum.to_le_bytes());
        assert!(Head::read(&fits).unwrap().0.false_base(&had).is_none());
        assert!(read(&fits, &had).is_none());
    }

    /// Two phones and what gets lost between them: whatever arrives can be read, and is what was told to the last bit. If nothing comes back for
    /// long, all is told in full again.
    #[test]
    fn changes_are_told_against_what_the_other_phone_has() {
        let mut dice = Dice(3);
        let (mut host, mut guest) = (Shelf::default(), Shelf::default());
        let mut world = busy_world(0);
        let (mut have, mut heard) = (None, None);
        let (mut full, mut changes) = ((0, 0), (0, 0));
        for tick in (30..1400).step_by(3) {
            // Its word gets lost, too, and for four seconds nothing of it gets through.
            let mute = (600..840).contains(&tick);
            if !mute && dice.below(10) != 0 {
                have = heard;
            }
            world.tick = tick;
            world.pieces.clone_from(&Crowd::Real.at(tick).0);
            host.put(&world, 7);
            let parts = encode_since(&host, &world, have, InputReport::default(), PART);
            let all = records(&world);
            for bytes in &parts {
                assert!(bytes.len() <= PART);
                let part = read(bytes, &guest).expect("it has what this is told against");
                let within = |r: &&Record| (part.lo..=part.hi).contains(&r.id);
                assert!(part.records.iter().eq(all.iter().filter(within)));
                if dice.below(20) != 0 {
                    guest.add(&part);
                }
            }
            let size: usize = parts.iter().map(Vec::len).sum();
            let old = have.is_none_or(|h| tick - h > BASE_AGE);
            let kind = if old { &mut full } else { &mut changes };
            *kind = (kind.0 + size, kind.1 + 1);
            // It had one of a few ticks before the silence at best.
            assert!(
                !old || tick < 60 || (600 + BASE_AGE - 15..870).contains(&tick),
                "{tick}"
            );
            heard = guest.newest_whole();
        }
        let each = |(bytes, n): (usize, usize)| bytes / n;
        println!("{} bytes in full, {} as changes", each(full), each(changes));
        assert!(full.1 > 40 && each(changes) * 2 < each(full));
    }

    /// However many come, and however far apart.
    #[test]
    fn nothing_is_kept_that_is_of_no_use_any_more() {
        let mut world = busy_world(30);
        let mut shelves = [Shelf::default(), Shelf::default()];
        for n in 0..300 {
            world.tick += if n < 200 { 1 } else { 40 };
            shelves[0].put(&world, 7);
            for part in encode(&world, 7, InputReport::default(), PART) {
                shelves[1].add(&decode(&part).unwrap());
            }
            for shelf in &shelves {
                assert!(shelf.kept.len() <= MAX_KEPT, "{}", shelf.kept.len());
                assert!(world.tick - shelf.kept[0].tick <= BASE_AGE + 30);
            }
        }
    }

    /// A part whose base is not here, is not whole, or is of another run says nothing.
    #[test]
    fn without_its_base_a_part_says_nothing() {
        let mut world = busy_world(FULL as u32);
        let mut host = Shelf::default();
        host.put(&world, 7);
        let report = InputReport::default();
        let first = encode_since(&host, &world, None, report, PART);
        assert!(first.len() > 2);
        world.tick += 3;
        host.put(&world, 7);
        let then = encode_since(&host, &world, Some(world.tick - 3), report, PART).remove(0);
        let mut guest = Shelf::default();
        for part in &first {
            assert_eq!(read(&then, &guest), None);
            guest.add(&decode(part).unwrap());
        }
        assert!(read(&then, &guest).is_some());
        let mut other = Shelf::default();
        for part in &first {
            let mut part = part.clone();
            part[0] = 8;
            other.add(&decode(&part).unwrap());
        }
        assert!(other.newest_whole().is_some());
        assert_eq!(read(&then, &other), None);
        // Nor does one with a base from before the beginning.
        let mut early = then.clone();
        early[2..6].copy_from_slice(&2u32.to_le_bytes());
        assert_eq!(read(&early, &guest), None);
    }

    /// The same tick told twice and cut differently, as when the game stops: whichever comes in full counts.
    #[test]
    fn a_tick_told_twice_comes_together() {
        let world = busy_world(60);
        let told = |budget| encode(&world, 7, InputReport::default(), budget);
        let (small, large) = (told(500), told(PART));
        let mut guest = Shelf::default();
        guest.add(&decode(&small[0]).unwrap());
        assert_eq!(guest.newest_whole(), None);
        large.iter().for_each(|p| guest.add(&decode(p).unwrap()));
        assert_eq!(guest.newest_whole(), Some(world.tick));
        small.iter().for_each(|p| guest.add(&decode(p).unwrap()));
        assert_eq!(guest.newest_whole(), Some(world.tick));
        let all = guest.whole(world.tick).unwrap();
        assert!(all.records == records(&world));
    }

    #[test]
    fn broken_parts_are_refused() {
        let mut world = busy_world(30);
        let bytes = encode(&world, 0, InputReport::default(), PART).remove(0);
        for cut in 0..bytes.len() {
            assert_eq!(decode(&bytes[..cut]), None);
        }
        world.players[0].stance = Stance::Slash {
            swing: Swing::Left,
            t: 0.1,
            centre: f32::NAN,
        };
        world.players[1].buffered = Some(Action::Jump);
        assert_eq!(
            decode(&encode(&world, 0, InputReport::default(), PART)[0]),
            None
        );
        world.players[0].stance = Stance::Free;
        world.players[1].pos.x = f32::INFINITY;
        assert_eq!(
            decode(&encode(&world, 0, InputReport::default(), PART)[0]),
            None
        );
    }

    #[test]
    fn stalls_and_the_end_take_next_to_nothing_and_come_through() {
        let mut world = busy_world(0);
        let size = |w: &World| encode(w, 0, InputReport::default(), PART)[0].len();
        let quiet = size(&world);
        // What every snapshot of a run without a fallen stall pays for having them.
        let globals = Globals {
            players: Vec::new(),
            offer: None,
            score: Score::default(),
            bell: Bell::default(),
            stalls: world.stalls,
            rescues: 0,
            over: None,
        };
        let alone = postcard::to_stdvec(&(InputReport::default(), globals)).unwrap();
        // The report, the count of players, the offer, the score; then a byte each for the bell, the stalls, the rescues and the end.
        assert_eq!(alone.len(), 4 + 1 + 1 + 2 + 1 + 3);

        let lives = [
            Stall::Up { rest: STALL_REST },
            Stall::Falling { t: 0.0 },
            Stall::Falling { t: STALL_FALL - DT },
            Stall::Down { left: STALL_DOWN },
            Stall::Down { left: DT },
            Stall::Rising { t: STALL_RISE },
            Stall::default(),
        ];
        for i in 0..lives.len() {
            world.stalls = std::array::from_fn(|k| lives[(i + k) % lives.len()]);
            for over in [None, Some(End::Bell)] {
                (world.over, world.rescues) = (over, i as u8);
                let part = decode(&encode(&world, 0, InputReport::default(), PART)[0]);
                let g = part
                    .and_then(|p| p.globals)
                    .expect("everything the rules make is let in");
                assert_eq!((g.over, g.rescues), (over, i as u8));
                for (a, b) in g.stalls.iter().zip(&world.stalls) {
                    assert_eq!(std::mem::discriminant(a), std::mem::discriminant(b));
                    let next = (a.next(), b.next());
                    assert_eq!(
                        std::mem::discriminant(&next.0),
                        std::mem::discriminant(&next.1)
                    );
                }
            }
            assert!(size(&world) <= quiet + 9);
        }
    }

    /// Whatever of it is nought or not, a samurai comes through to the last bit: whoever joined works out its own from these numbers.
    #[test]
    fn a_samurai_comes_through_to_the_last_bit() {
        let mut world = busy_world(0);
        let numbers = |s: &Samurai| [s.vel.x, s.vel.y, s.y, s.vy, s.shield, s.rescue];
        let size = |w: &World| encode(w, 0, InputReport::default(), PART)[0].len();
        let mut sizes = Vec::new();
        for which in 0..256u32 {
            // A nought with a sign is another number than one without.
            let number = |i: u32| match which >> i & 1 {
                0 => 0.0,
                _ if which == 63 => -0.0,
                _ => 0.1 + i as f32 * 1.3,
            };
            let sent = Samurai {
                vel: Vec2::new(number(0), number(1)),
                y: number(2),
                vy: number(3),
                shield: number(4),
                rescue: number(5),
                buffered: (which >> 6 & 1 == 1).then_some(Action::Slash(Swing::UpLeft)),
                connected: which >> 7 & 1 == 1,
                yaw: -1.7,
                last_action_num: which * 99,
                ..Samurai::at(Vec2::new(0.1, -7.3))
            };
            world.players[1] = sent.clone();
            let part = decode(&encode(&world, 0, InputReport::default(), PART)[0]);
            let globals = part.and_then(|p| p.globals).expect("it is sane");
            let got = &globals.players[1];
            assert_eq!(got, &sent);
            assert_eq!(
                numbers(got).map(f32::to_bits),
                numbers(&sent).map(f32::to_bits)
            );
            world.players[1].last_action_num = 0;
            sizes.push(size(&world));
        }
        // Whoever stands there costs 24 bytes less than with all of these numbers.
        assert_eq!(sizes[0b1011_1111] - sizes[0b1000_0000], 24);
    }

    #[test]
    fn hostile_stalls_and_ends_are_refused() {
        let mut world = busy_world(0);
        let bytes = encode(&world, 0, InputReport::default(), PART).remove(0);
        let globals = u16::from_le_bytes([bytes[14], bytes[15]]) as usize;
        // The globals end with the stalls, the rescues and the end; the count of pieces follows.
        let at = 16 + globals - 3;
        assert_eq!(bytes[at..], [0, 0, 0, 0, 0]);
        let with = |tail: &[u8]| {
            let mut all = bytes[..at].to_vec();
            all.extend_from_slice(tail);
            let len = (all.len() - 16) as u16;
            all[14..16].copy_from_slice(&len.to_le_bytes());
            all.extend_from_slice(&[0, 0]);
            decode(&all).and_then(|p| p.globals)
        };
        assert!(with(&[0, 7, 1, 1]).is_some_and(|g| g.over == Some(End::Bell) && g.rescues == 7));
        assert!(
            with(&[2, 5, 0, 0]).is_some_and(|g| g.stalls[0] == Stall::Falling { t: 5.0 / 60.0 })
        );
        let refused: [(&str, &[u8]); 10] = [
            ("a state that is none", &[5, 5, 0, 0]),
            ("the last one", &[7, 5, 0, 0]),
            ("a fifth stall", &[0x81, 0x40, 5, 5, 0, 0]),
            ("a time missing", &[2]),
            ("falls for minutes", &[2, 0xff, 0x7f, 0, 0]),
            ("lies there for ever", &[3, 0xff, 0xff, 3, 0, 0]),
            ("rests for ever", &[1, 0xff, 0xff, 3, 0, 0]),
            ("a third way to end", &[0, 0, 1, 2]),
            ("neither over nor not", &[0, 0, 2]),
            ("felled by nobody", &[0, 0, 1, 0, 9, 0, 0, 0]),
        ];
        for (what, tail) in refused {
            assert_eq!(with(tail), None, "{what}");
        }
        // And whatever else: no panic, and nothing out of range gets in.
        for a in 0..=255u8 {
            for b in 0..=255u8 {
                for tail in [
                    [a, b, 0, 0, 0, 0],
                    [a, 1, b, 3, 1, 1],
                    [b, a & 15, 2, 2, 2, a],
                ] {
                    for g in (1..=6).filter_map(|n| with(&tail[..n])) {
                        assert!(g.stalls.iter().all(|s| match *s {
                            Stall::Up { rest } => rest <= STALL_REST + DT,
                            Stall::Falling { t } => t <= STALL_FALL + DT,
                            Stall::Down { left } => left <= STALL_DOWN + DT,
                            Stall::Rising { t } => t <= STALL_RISE + DT,
                        }));
                    }
                }
            }
        }
        world.stalls[2] = Stall::Down { left: f32::NAN };
        let lost = decode(&encode(&world, 0, InputReport::default(), PART)[0]).unwrap();
        assert_eq!(lost.globals.unwrap().stalls[2], Stall::Down { left: 0.0 });
    }

    #[test]
    fn the_new_kinds_minds_and_four_seats_come_through() {
        let mut world = busy_world(5);
        let mut sim_players = world.players.clone();
        sim_players.extend(world.players.clone());
        world.players = sim_players;
        world.bell = Bell::Ring { t: 0.5 };
        let minds = [
            Mind::Held { by: 3 },
            Mind::Drum { t: 100.0 },
            Mind::Away { t: 0.5, total: 3.0 },
            Mind::WindUp {
                attack: AttackKind::Hug,
                t: 0.5,
                total: 0.85,
            },
            Mind::Strike {
                attack: AttackKind::Thump,
                t: 0.0,
                total: 0.15,
            },
        ];
        for (i, (p, mind)) in world.pieces.iter_mut().zip(minds).enumerate() {
            (p.kind, p.mind, p.target) = (kind_of(i as u32).unwrap(), mind, i as u8 % 4);
            (p.legs, p.homeward) = (p.kind, false);
        }
        let part = decode(&encode(&world, 0, InputReport::default(), PART)[0]).unwrap();
        let pieces: Vec<Piece> = part.pieces().collect();
        for (a, b) in pieces.iter().zip(&world.pieces) {
            assert_eq!((a.kind, a.target), (b.kind, b.target));
            assert_eq!(
                std::mem::discriminant(&a.mind),
                std::mem::discriminant(&b.mind)
            );
        }
        assert_eq!(pieces[0].mind, Mind::Held { by: 3 });
        assert_eq!(pieces[1].mind, Mind::Drum { t: 100.0 });
        let g = part.globals.unwrap();
        assert_eq!((g.players.len(), g.bell), (4, Bell::Ring { t: 0.5 }));
        world.offer = Some(PassageOffer {
            passage: 2,
            from_max: true,
            left: 3.5,
            progress: [2, 1, 0, 2],
        });
        let part = decode(&encode(&world, 0, InputReport::default(), PART)[0]).unwrap();
        assert_eq!(part.globals.unwrap().offer, world.offer);
    }

    #[test]
    fn scattered_ids_and_an_empty_arena_work() {
        let mut world = busy_world(3);
        world.pieces[0].id = 4_000_000_000;
        world.pieces[1].id = 7;
        world.pieces[2].id = 90;
        world.pieces.iter_mut().for_each(|p| p.origin = 7);
        let part = decode(&encode(&world, 0, InputReport::default(), PART)[0]).unwrap();
        assert_eq!(
            part.pieces().map(|p| p.id).collect::<Vec<_>>(),
            [7, 90, 4_000_000_000]
        );
        assert!(part.pieces().all(|p| p.origin == 7));
        world.pieces.clear();
        assert_eq!(encode(&world, 0, InputReport::default(), PART).len(), 1);
    }
}
