//! The guest's copy of the run: recent snapshots of every piece, and a clock that plays them back smoothly a little behind the host.

use crate::ahead::{Ahead, Samurais};
use crate::among::Word;
use crate::blend;
use crate::guest::MOST_EVENTS;
use crate::moved::{is_moved, Moved};
use crate::record::Record;
use crate::snapshot::{self, Globals, Head, Part, Shelf};
use glam::Vec2;
use sev_sim::{Event, Parts, Piece, PieceId, Samurai, Score, World, DT};
use std::collections::{BTreeMap, VecDeque};

/// Snapshots kept per piece: more than the longest playback delay needs.
const KEEP: usize = 40;
const MAX_TRACKS: usize = 1024;
/// Nothing is from further ahead than this many ticks: whoever was away for longer is told everything afresh. One packet that claims to be would
/// otherwise shut out all that is real until the run gets there.
const LEAP: u32 = 240;
/// Words of this phone's own hurts that may wait for the next frame.
const MAX_HURTS: usize = 64;
/// Playback normally sits this many ticks (100 ms) behind the quickest snapshots.
const DELAY: f64 = 6.0;
/// However bad the weather, never further behind than half a second: by then it is the network's turn to look bad.
const MOST_DELAY: f64 = 30.0;
/// How far a piece may coast past the newest snapshot before it waits for the next.
const COAST: f64 = 6.0;
/// The longest a cut is held back waiting for all its pieces to arrive.
const HOLD: f64 = 30.0;
const HOLD_EVENT: f64 = 15.0;
/// Zombies held back at once. There are never more in the rules, and putting them back takes time for each pair of them: with more than that,
/// somebody means harm, and they are shown as they are.
const MOST_HELD: usize = 32;

/// Decides which host tick to show. Works in ticks of the local clock.
struct Playback {
    at: f64,
    /// Local arrival time minus tick, for recent snapshots: the smallest is the quickest trip, the spread is the jitter.
    trips: VecDeque<f64>,
    /// Do not start moving until the delay has built up.
    filling: bool,
}

impl Playback {
    fn heard(&mut self, now: f64, tick: u32) {
        self.trips.push_back(now - tick as f64);
        if self.trips.len() > 90 {
            self.trips.pop_front();
        }
    }

    fn delay(&self, interval: f64) -> Option<f64> {
        let mut trips: Vec<f64> = self.trips.iter().copied().collect();
        // When the host stalls, every later trip looks longer by the time it lost: judge the most by what came lately, not by the best ever.
        let most = trips
            .iter()
            .rev()
            .take(8)
            .copied()
            .fold(f64::INFINITY, f64::min)
            + MOST_DELAY;
        trips.sort_by(f64::total_cmp);
        let quickest = *trips.first()?;
        let slow = trips[(trips.len() - 1) * 95 / 100];
        Some((slow + interval + 0.5).max(quickest + DELAY).min(most))
    }

    /// Move on by `ticks`, bending the speed slightly to stay the right distance behind.
    fn advance(&mut self, ticks: f64, now: f64, interval: f64, newest: f64) {
        let Some(delay) = self.delay(interval) else {
            return;
        };
        let want = now - delay;
        let behind = want - self.at;
        if self.filling {
            self.filling = behind < 0.0;
        } else if behind > 30.0 {
            self.at = want;
        } else {
            // A few percent in ordinary weather; more only after one of the phones has stalled.
            self.at += ticks * (1.0 + (behind * 0.05).clamp(-0.5, 0.6));
        }
        self.at = self.at.min(newest + COAST);
    }
}

#[derive(Default)]
pub(crate) struct Track {
    pub(crate) samples: VecDeque<(u32, Piece)>,
    /// The newest of them as it was told, with all that was announced.
    pub(crate) last: Option<(u32, Record)>,
}

pub struct Replica {
    run: Option<u8>,
    pub newest: u32,
    globals: VecDeque<(u32, Globals)>,
    pub(crate) tracks: BTreeMap<PieceId, Track>,
    /// The last snapshots as they were told: what the next ones are told as changes to.
    shelf: Shelf,
    /// Pieces that have become part of another, and from which tick on: shown until playback gets there.
    leaving: BTreeMap<PieceId, (u32, Track)>,
    /// Every piece as it was last shown, to hold a cut or a join back until it is complete.
    shown: BTreeMap<PieceId, Piece>,
    /// Zombies whose pieces do not add up yet, and since when.
    held: BTreeMap<PieceId, f64>,
    playback: Playback,
    events: VecDeque<(u32, Event)>,
    /// Wind-ups, which are not to wait for the picture of their tick.
    at_once: Vec<(u32, Event)>,
    /// This phone's own hurts. They wait for nothing, and have a list to themselves so that nothing else can take their place.
    hurts: Vec<Event>,
    /// Announced attacks, which run by this phone's own clock.
    pub ahead: Ahead,
    /// The own clock: the host tick, and part of one, at which this phone's own samurai is shown. `None` while the game stands still.
    pub own: Option<f64>,
    /// Whose samurai is this phone's own, and where it is drawn.
    pub me: Option<(u8, Vec2)>,
    /// How far the ticks of the run are from those of the score, which this phone's own samurai goes by. Nought but at the very end.
    pub lag: f64,
    /// Ticks gone by since the world was shown last.
    passed: f64,
    /// Blows given by the own clock.
    given: Vec<Event>,
    /// Ticks between the latest snapshots that arrived.
    gaps: VecDeque<u32>,
    /// Who was moved far by the host of late, and is drawn on the way.
    moved: Moved,
}

fn insert<T>(samples: &mut VecDeque<(u32, T)>, tick: u32, value: T) {
    let at = samples
        .iter()
        .rposition(|s| s.0 <= tick)
        .map_or(0, |i| i + 1);
    if at > 0 && samples[at - 1].0 == tick {
        return;
    }
    samples.insert(at, (tick, value));
    if samples.len() > KEEP {
        samples.pop_front();
    }
}

type Sample<'a, T> = Option<&'a (u32, T)>;

/// The samples on either side of `at`.
fn around<T>(samples: &VecDeque<(u32, T)>, at: f64) -> (Sample<'_, T>, Sample<'_, T>) {
    let next = samples.partition_point(|s| s.0 as f64 <= at);
    (
        next.checked_sub(1).and_then(|i| samples.get(i)),
        samples.get(next),
    )
}

/// All samurai by the newest word of them, and this phone's own where it is drawn.
fn samurai(globals: &VecDeque<(u32, Globals)>, own: Option<(u8, Vec2)>) -> Samurais<'_> {
    let (tick, told) = globals.back().map_or((0, &[][..]), |g| (g.0, &g.1.players));
    Samurais { tick, told, own }
}

fn secs(ticks: f64) -> f32 {
    ticks as f32 * DT
}

impl Replica {
    pub fn new() -> Replica {
        Replica {
            run: None,
            newest: 0,
            globals: VecDeque::new(),
            tracks: BTreeMap::new(),
            shelf: Shelf::default(),
            leaving: BTreeMap::new(),
            shown: BTreeMap::new(),
            held: BTreeMap::new(),
            playback: Playback {
                at: 0.0,
                trips: VecDeque::new(),
                filling: true,
            },
            events: VecDeque::new(),
            at_once: Vec::new(),
            hurts: Vec::new(),
            ahead: Ahead::default(),
            own: None,
            me: None,
            lag: 0.0,
            passed: 0.0,
            given: Vec::new(),
            gaps: VecDeque::new(),
            moved: Moved::default(),
        }
    }

    /// The tick of a part, if there may be anything in it that this phone does not have yet. A small one can be told as changes to a full place, and
    /// takes as long to read as a large one.
    pub fn news(&self, bytes: &[u8]) -> Option<u32> {
        let (head, _) = Head::read(bytes)?;
        let is_so = self.run == Some(head.run) && !self.is_from_nowhere(head.tick);
        let known = self.shelf.has(head.tick, head.lo, head.hi);
        let new_globals = head.has_globals && self.wants_globals(head.tick);
        (is_so && (!known || new_globals)).then_some(head.tick)
    }

    /// Not those of a tick that they are here of, nor any too old to be kept.
    fn wants_globals(&self, tick: u32) -> bool {
        let is_kept = self.globals.len() < KEEP || self.globals.front().is_some_and(|g| g.0 < tick);
        is_kept && self.globals.iter().all(|g| g.0 != tick)
    }

    /// Read one part of a snapshot, which may be told as changes to one that is here already. If that turns out not to be what the host has, it goes,
    /// and with [`Replica::have`] the host hears that it cannot be built on.
    pub fn read(&mut self, bytes: &[u8]) -> Option<Part> {
        let part = snapshot::read(bytes, &self.shelf);
        if part.is_none() {
            let (head, _) = Head::read(bytes)?;
            if let Some(tick) = head.false_base(&self.shelf) {
                log::warn!("snapshot {tick} is not what the host has");
                self.shelf.distrust(tick);
            }
        }
        part
    }

    /// The snapshots before and after the moment that is shown, if all of both has come.
    #[cfg(test)]
    pub fn between(&self) -> Option<(u32, u32)> {
        self.shelf.around(self.playback.at)
    }

    #[cfg(test)]
    pub fn weight(&self) -> (usize, usize) {
        self.shelf.weight()
    }

    /// Every queue that messages fill: what is in it, and the most there may be.
    #[cfg(test)]
    pub fn queues(&self) -> Vec<(&'static str, usize, usize)> {
        let samples = self.tracks.values().map(|t| t.samples.len()).max();
        vec![
            ("tracks", self.tracks.len(), MAX_TRACKS),
            ("samples of one", samples.unwrap_or(0), KEEP),
            ("leaving", self.leaving.len(), MAX_TRACKS),
            ("globals", self.globals.len(), KEEP),
            ("events", self.events.len(), 4096),
            ("wind-ups", self.at_once.len(), MAX_TRACKS),
            ("own hurts", self.hurts.len(), MAX_HURTS),
            ("snapshots kept", self.shelf.weight().0, 64),
        ]
    }

    #[cfg(test)]
    pub fn waits_for(&self) -> usize {
        self.held.len()
    }

    #[cfg(test)]
    pub fn distrusted(&self) -> Option<u32> {
        self.shelf.distrusted()
    }

    /// The newest snapshot that the next ones can be told as changes to: every part of it is here, and nothing speaks against it.
    pub fn have(&self) -> Option<u32> {
        self.shelf.newest_base()
    }

    /// Take in one part of a snapshot. `reset` starts a run afresh. Gives back the globals if they are the newest yet.
    pub fn insert(&mut self, now: f64, part: Part, reset: bool, moving: bool) -> Option<Globals> {
        if reset {
            *self = Replica {
                run: Some(part.run),
                newest: part.tick,
                ..Replica::new()
            };
            self.playback.at = part.tick as f64;
        } else if self.run != Some(part.run) || self.is_from_nowhere(part.tick) {
            return None;
        }
        if part.tick > self.newest {
            let newest_before = std::mem::replace(&mut self.newest, part.tick);
            if moving {
                let gap = part.tick - newest_before;
                if gap <= 12 {
                    self.gaps.push_back(gap);
                    if self.gaps.len() > 9 {
                        self.gaps.pop_front();
                    }
                }
                self.playback.heard(now * 60.0, part.tick);
            }
        }
        let was_whole = self.shelf.whole(part.tick).is_some();
        self.shelf.add(&part);
        let is_last = !was_whole && self.shelf.whole(part.tick).is_some();
        // Whatever this part speaks for and does not mention is gone, unless we know it from later than this.
        let listed = |id: &PieceId| part.records.binary_search_by_key(id, |r| r.id).is_ok();
        let gone = |(id, t): (&PieceId, &Track)| {
            (!listed(id) && t.samples.back().is_none_or(|s| s.0 < part.tick)).then_some(*id)
        };
        let gone: Vec<PieceId> = self
            .tracks
            .range(part.lo..=part.hi)
            .filter_map(gone)
            .collect();
        for id in gone {
            if let Some(track) = self.tracks.remove(&id) {
                if self.leaving.len() < MAX_TRACKS {
                    self.leaving.insert(id, (part.tick, track));
                }
            }
        }
        // One that was already known to be gone may have gone earlier than that.
        for (id, (gone, track)) in self.leaving.range_mut(part.lo..=part.hi) {
            let since = track.samples.back().is_none_or(|s| s.0 < part.tick);
            if !listed(id) && since {
                *gone = part.tick.min(*gone);
            }
        }
        // Whoever is not known and was not in the newest snapshot of which all is here has gone since.
        let whole = self.shelf.newest_whole();
        let is_past = whole.is_some_and(|w| part.tick < w);
        for record in part.records {
            let (id, piece) = (record.id, record.piece(part.tick));
            // A straggling packet from before it went does not bring it back.
            if let Some((gone, track)) = self.leaving.get_mut(&id) {
                if part.tick < *gone {
                    insert(&mut track.samples, part.tick, piece);
                    continue;
                }
            }
            let known = self.tracks.contains_key(&id);
            if known || !is_past && self.tracks.len() < MAX_TRACKS {
                let track = self.tracks.entry(id).or_default();
                insert(&mut track.samples, part.tick, piece);
                if track.last.as_ref().is_none_or(|l| l.0 < part.tick) {
                    track.last = Some((part.tick, record));
                }
            }
        }
        if is_last {
            self.sweep(part.tick);
        }
        let globals = part.globals?;
        let newest = self.globals.back().is_none_or(|g| g.0 < part.tick);
        insert(&mut self.globals, part.tick, globals.clone());
        if newest {
            self.lag = part.tick as f64 - globals.score.ticks as f64;
        }
        newest.then_some(globals)
    }

    /// All of this tick is here. Whoever is not in it, and of whom there is no later word, has gone: a part from before it may have come in between.
    fn sweep(&mut self, tick: u32) {
        let old = |t: &Track| t.samples.back().is_none_or(|s| s.0 < tick);
        let gone = self
            .tracks
            .iter()
            .filter(|(_, t)| old(t))
            .map(|(id, _)| *id);
        for id in gone.collect::<Vec<_>>() {
            if let Some(track) = self.tracks.remove(&id) {
                if self.leaving.len() < MAX_TRACKS {
                    self.leaving.insert(id, (tick, track));
                }
            }
        }
    }

    pub fn newest_score(&self) -> Option<Score> {
        self.globals.back().map(|g| g.1.score)
    }

    /// Whether a tick is one that the run cannot have come to.
    pub fn is_from_nowhere(&self, tick: u32) -> bool {
        tick > self.newest.saturating_add(LEAP)
    }

    /// Events of one tick. `me` is this phone's own player.
    pub fn push_events(&mut self, tick: u32, events: Vec<Event>, me: u8) {
        // They would wait for ever, and all that come later behind them.
        if self.is_from_nowhere(tick) {
            return;
        }
        for event in events {
            let mine = matches!(event, Event::Hurt { player, .. } | Event::Tripped { player, .. } if player == me);
            self.ahead.hear(tick, &event);
            if self.ahead.is_known(tick, &event) {
                continue;
            }
            if let (true, Event::Hurt { piece, .. } | Event::Tripped { piece, .. }) = (mine, event)
            {
                self.ahead
                    .has_hurt(tick, piece, self.own.unwrap_or(self.playback.at));
            }
            if mine {
                if self.hurts.len() < MAX_HURTS {
                    self.hurts.push(event);
                }
            } else if matches!(event, Event::WindUp { .. }) {
                if self.at_once.len() < MAX_TRACKS {
                    self.at_once.push((tick, event));
                }
            } else if self.events.len() < 4096 {
                self.events.push_back((tick, event));
            }
        }
    }

    /// The simulation is about to move again, or this phone has just woken: what was measured before says nothing about now.
    pub fn restart(&mut self) {
        self.playback.trips.clear();
        self.playback.filling = true;
        self.gaps.clear();
    }

    /// Ticks between snapshots as they have been arriving lately, so that a few lost ones do not count: 0 before any.
    pub fn spacing(&self) -> u32 {
        let mut gaps: Vec<u32> = self.gaps.iter().copied().collect();
        gaps.sort_unstable();
        gaps.get(gaps.len() / 2).copied().unwrap_or(0)
    }

    /// The host tick being shown.
    pub fn at(&self) -> f64 {
        self.playback.at
    }

    pub fn advance(&mut self, dt: f64, now: f64, interval: u32, moving: bool) {
        let newest = self.newest as f64;
        self.passed += dt * 60.0;
        if moving {
            self.playback
                .advance(dt * 60.0, now * 60.0, interval as f64, newest);
        } else {
            // Stopped: play out what is left, then hold still.
            self.playback.at = (self.playback.at + dt * 60.0).min(newest);
        }
    }

    /// Events whose moment has come.
    pub fn take_events(&mut self, out: &mut Vec<Event>) {
        out.append(&mut self.given);
        // What has hurt this phone's own samurai is over by its own clock.
        out.append(&mut self.hurts);
        let (at, ahead) = (self.playback.at, &self.ahead);
        self.at_once.retain(|&(tick, event)| {
            // A wind-up is heard as soon as it is seen.
            let waits = matches!(event, Event::WindUp { piece, .. } if at < tick as f64 && !ahead.is_shown(piece));
            if !waits {
                out.push(event);
            }
            waits
        });
        // No more in a frame than are read in one, or a host could have thousands of them wait for the same moment.
        for _ in 0..MOST_EVENTS {
            let Some(&(tick, event)) = self.events.front() else {
                return;
            };
            let late = self.playback.at - tick as f64;
            // A cut waits for its loose piece to be there to look at.
            let early = matches!(event, Event::Cut { loose, .. } if late < HOLD_EVENT && !self.shown.contains_key(&loose));
            if late < 0.0 || early {
                return;
            }
            // It may have been given by the own clock while this waited.
            if !self.ahead.is_known(tick, &event) {
                self.ahead.is_given(tick, &event);
                out.push(event);
            }
            self.events.pop_front();
        }
    }

    /// Which run the snapshots are of.
    pub fn run(&self) -> Option<u8> {
        self.run
    }

    /// Fill `world` with the state at the playback clock. Leaves it alone if nothing is known yet.
    pub fn show(&mut self, world: &mut World) {
        let at = self.playback.at;
        let (a, b) = around(&self.globals, at);
        let Some(a) = a.or(b) else { return };
        let after = (at - a.0 as f64).max(0.0);
        world.tick = at.max(0.0) as u32;
        let ticks = after as u32;
        world.bell = (0..ticks.min(600)).fold(a.1.bell, |bell, _| bell.next());
        world.players = (0..a.1.players.len())
            .filter_map(|i| player_at(i, a, b, after))
            .collect();
        for (i, s) in world.players.iter_mut().enumerate() {
            let next = b.and_then(|b| Some((b.0, b.1.players.get(i)?)));
            if let (Some(from), Some((tick, to))) = (a.1.players.get(i), next) {
                let fastest = from.vel.length().max(to.vel.length());
                let gap = secs(tick.saturating_sub(a.0) as f64);
                // Drawn no longer between the two, but where they were moved to and on the way there.
                if is_moved(from.pos, to.pos, fastest, gap) {
                    self.moved.begin(i, a.0 as f64, from.pos, to.pos);
                    s.pos = to.pos;
                }
            }
            s.pos += self.moved.by(i, at);
        }
        world.offer = a.1.offer.clone();
        if let Some(offer) = &mut world.offer {
            offer.left = (offer.left - secs(after)).max(0.0);
        }
        world.score = a.1.score;
        if let Some(b) = b {
            world.score.ticks = world
                .score
                .ticks
                .saturating_add(after as u32)
                .min(b.1.score.ticks.max(a.1.score.ticks));
        }
        world.stalls = std::array::from_fn(|i| {
            let later = b.map(|b| (b.1.stalls[i], secs((b.0 - a.0) as f64)));
            blend::stall(a.1.stalls[i], later, secs(after))
        });
        world.rescues = a.1.rescues;
        world.over = a.1.over;

        world.pieces.clear();
        world.pieces.extend(
            self.tracks
                .values()
                .filter_map(|t| piece_at(&t.samples, at)),
        );
        // Word that it is gone may come before word of what it has become part of: until then it stays, for a while.
        let taken = |limb: &Piece| {
            let mut kin = world.pieces.iter().filter(|p| p.origin == limb.origin);
            kin.any(|p| p.parts.singly().any(limb.parts.singly()))
        };
        let so = self.shelf.told_at(at).is_some();
        self.leaving.retain(|_, (gone, track)| {
            let late = at - *gone as f64;
            let last = track.samples.back();
            late < 0.0 || !so && late < HOLD && last.is_some_and(|(_, limb)| !taken(limb))
        });
        if !self.leaving.is_empty() {
            let leaving = self.leaving.values();
            world
                .pieces
                .extend(leaving.filter_map(|(_, t)| piece_at(&t.samples, at)));
            world.pieces.sort_by_key(|p| p.id);
        }
        self.hold_unfinished_cuts(&mut world.pieces);
        let passed = std::mem::take(&mut self.passed);
        let samurai = samurai(&self.globals, self.me);
        let (tracks, given) = (&self.tracks, &mut self.given);
        self.ahead
            .show(tracks, (at, self.own), samurai, passed, world, given);
    }

    /// What this phone's own samurai is reckoned by.
    pub fn word(&self) -> Word<'_> {
        Word {
            tracks: Some(&self.tracks),
            lag: self.lag,
            samurai: samurai(&self.globals, None),
        }
    }

    /// The pieces of one zombie add up to exactly one zombie. When they do not, part of a snapshot may still be on its way: keep showing that
    /// zombie as it was, rather than one with a limb too many or too few. If every part is there and says the same, it is so: something has
    /// crumbled, or somebody else wears it.
    fn hold_unfinished_cuts(&mut self, pieces: &mut Vec<Piece>) {
        let at = self.playback.at;
        let sums = add_up(pieces.iter().map(part_of));
        let told = add_up(self.shelf.told_at(at).into_iter().flatten());
        let whole = |origin: &PieceId| is_sound(origin, &sums, &told);
        // One of which there is nothing left is not waited for either.
        self.held.retain(|origin, since| {
            !whole(origin) && (sums.contains_key(origin) || at - *since < HOLD)
        });
        for &origin in sums.keys().filter(|o| !whole(o)) {
            self.held.entry(origin).or_insert(at);
        }
        if !self.held.is_empty() {
            let waits = |(origin, since): (&PieceId, &f64)| (at - since < HOLD).then_some(*origin);
            let waiting: Vec<PieceId> = self.held.iter().filter_map(waits).collect();
            self.show_as_before(waiting, &told, pieces);
        }
        self.shown.clear();
        self.shown.extend(pieces.iter().map(|p| (p.id, p.clone())));
    }

    /// Put these zombies back to how they were last shown, with every piece they had then: one that has since become part of another may be
    /// known to be gone long before the rest of its zombie is known.
    fn show_as_before(&self, mut zombies: Vec<PieceId>, told: &Sums, pieces: &mut Vec<Piece>) {
        // Two that have swapped a part can only go back together.
        let mut i = 0;
        while let Some(&origin) = zombies.get(i) {
            if zombies.len() > MOST_HELD {
                return;
            }
            for p in pieces.iter() {
                let Some(was) = self.shown.get(&p.id).filter(|was| was.origin != p.origin) else {
                    continue;
                };
                for (one, other) in [(p.origin, was.origin), (was.origin, p.origin)] {
                    if one == origin && !zombies.contains(&other) {
                        zombies.push(other);
                    }
                }
            }
            i += 1;
        }
        // One never yet shown complete has nothing to go back to.
        let before = add_up(self.shown.values().map(part_of));
        zombies.retain(|origin| is_sound(origin, &before, told));
        let mut back: Vec<Piece> = Vec::new();
        for was in self.shown.values() {
            if !zombies.contains(&was.origin) {
                continue;
            }
            // It goes on moving, if there is still word of it.
            let now = pieces.iter().find(|p| p.id == was.id);
            back.push(Piece {
                parts: was.parts,
                shape: was.shape,
                legs: was.legs,
                origin: was.origin,
                ..now.unwrap_or(was).clone()
            });
        }
        pieces.retain(|p| {
            !zombies.contains(&p.origin) && back.binary_search_by_key(&p.id, |b| b.id).is_err()
        });
        pieces.append(&mut back);
        pieces.sort_by_key(|p| p.id);
    }
}

/// All the parts there are of each zombie, and whether one of them is there twice.
type Sums = BTreeMap<PieceId, (u16, bool)>;

/// This zombie is all there, or as much of it as the host has told.
fn is_sound(origin: &PieceId, sums: &Sums, told: &Sums) -> bool {
    let sum = sums.get(origin);
    sum.is_some_and(|sum| is_whole(sum) || !sum.1 && told.get(origin) == Some(sum))
}

/// Whose it is and what.
fn part_of(p: &Piece) -> (PieceId, Parts) {
    (p.origin, p.parts)
}

/// What the pieces of each zombie add up to, and whether any part is there twice.
fn add_up(pieces: impl Iterator<Item = (PieceId, Parts)>) -> Sums {
    let mut sums: BTreeMap<PieceId, (u16, bool)> = BTreeMap::new();
    for (origin, parts) in pieces {
        let (all, twice) = sums.entry(origin).or_default();
        // A pair of legs is two, or two that are apart would never make a pair.
        let parts = parts.singly().0;
        *twice |= *all & parts != 0;
        *all |= parts;
    }
    sums
}

fn is_whole(&(all, twice): &(u16, bool)) -> bool {
    all == Parts::ALL.singly().0 && !twice
}

fn player_at(
    i: usize,
    a: &(u32, Globals),
    b: Option<&(u32, Globals)>,
    after: f64,
) -> Option<Samurai> {
    let from = a.1.players.get(i)?;
    let to = b.and_then(|b| Some((b.0, b.1.players.get(i)?)));
    Some(match to {
        Some((tick, to)) if tick > a.0 => {
            blend::samurai(from, to, secs(after), secs((tick - a.0) as f64))
        }
        _ => {
            let mut s = from.clone();
            s.pos += s.vel * secs(after.min(COAST));
            s
        }
    })
}

/// When a piece became what it is in this sample: a cut leaves both halves tumbling, and the tumble knows its age.
fn became(tick: u32, piece: &Piece) -> f64 {
    tick as f64
        - blend::mind_time(&piece.mind)
            .map_or(0.0, |t| (t * 60.0) as f64 - 1.0)
            .max(0.0)
}

pub(crate) fn piece_at(samples: &VecDeque<(u32, Piece)>, at: f64) -> Option<Piece> {
    match around(samples, at) {
        (Some((from, a)), Some((to, b))) => {
            let (after, gap) = (secs(at - *from as f64), secs((to - from) as f64));
            let mut piece = blend::piece(a, b, after, gap);
            if (a.parts, a.shape) != (b.parts, b.shape) && at >= became(*to, b) {
                (piece.parts, piece.shape, piece.legs) = (b.parts, b.shape, b.legs);
            }
            Some(piece)
        }
        (Some((from, a)), None) => {
            Some(blend::piece_onward(a, secs((at - *from as f64).min(COAST))))
        }
        // Not in any snapshot yet, but the first one that has it says it was already there.
        (None, Some((to, b))) => {
            (at >= became(*to, b)).then(|| blend::piece_onward(b, secs(at - *to as f64)))
        }
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::{decode, encode, tests::busy_world, InputReport, PART};
    use glam::Vec2;
    use sev_sim::{AttackKind, Mind, Shape};

    fn feed(replica: &mut Replica, now: f64, world: &World, reset: bool, skip: Option<usize>) {
        for (i, part) in encode(world, 1, InputReport::default(), PART)
            .iter()
            .enumerate()
        {
            if Some(i) != skip {
                replica.insert(now, decode(part).unwrap(), reset && i == 0, true);
            }
        }
    }

    fn whole_world(n: u32) -> World {
        let mut world = busy_world(n);
        for p in &mut world.pieces {
            (p.origin, p.parts, p.shape, p.mind, p.vel) =
                (p.id, Parts::ALL, Shape::Whole, Mind::Roam, Vec2::ZERO);
        }
        world
    }

    /// A phone that shows tick 100 of a world in which the first zombie does this, and whose own clock stands at 115.
    fn ahead_of(tick: u32, mind: Mind, ways: Vec<sev_sim::Way>) -> (Replica, World) {
        let mut world = whole_world(3);
        (world.tick, world.ways) = (tick, ways);
        (world.pieces[0].mind, world.pieces[0].pos) = (mind, Vec2::ZERO);
        let mut replica = Replica::new();
        feed(&mut replica, 0.0, &world, true, None);
        replica.own = Some(tick as f64 + 15.0);
        replica.show(&mut world);
        (replica, world)
    }

    #[test]
    fn only_what_can_be_an_attack_is_shown_ahead() {
        let winds = |t: f32, total: f32| Mind::WindUp {
            attack: AttackKind::Swat,
            t,
            total,
        };
        let is_ahead = |tick, mind| ahead_of(tick, mind, Vec::new()).0.ahead.is_shown(0);
        assert!(is_ahead(100, winds(0.1, 1.0)));
        assert!(!is_ahead(100, winds(0.1, 6.0)), "it takes for ever");
        assert!(
            !is_ahead(3, winds(0.5, 1.0)),
            "it began before the beginning"
        );
    }

    /// Whoever is said to be on a way that is nowhere near is shown on it: how far off it was says nothing.
    #[test]
    fn a_way_that_is_nowhere_near_is_no_measure() {
        let points = [
            Vec2::new(-10.0, 9.0),
            Vec2::new(10.0, 9.0),
            Vec2::ZERO,
            Vec2::ZERO,
            Vec2::ZERO,
        ];
        let way = sev_sim::Way {
            piece: 0,
            points,
            count: 2,
            half: 0.5,
            from: 98,
            ticks: 40,
        };
        let mind = Mind::Strike {
            attack: AttackKind::Dash,
            t: 2.0 * DT,
            total: 40.0 * DT,
        };
        let (_, shown) = ahead_of(100, mind, vec![way]);
        let off = (shown.pieces[0].pos.y - 9.0).abs();
        assert!(off < 0.1, "{off}");
    }

    #[test]
    fn whoever_is_hurt_hears_of_it_at_once_and_sees_by_whom() {
        let (mut replica, mut world) = ahead_of(100, Mind::Roam, Vec::new());
        replica.own = Some(125.0);
        let blow = Event::Strike {
            piece: 0,
            attack: AttackKind::Swat,
        };
        let hurts = |player| Event::Tripped { player, piece: 0 };
        // Nothing of the strike was ever in a snapshot, and the picture is not there yet either.
        replica.push_events(110, vec![blow, hurts(0), hurts(1)], 1);
        let mut out = Vec::new();
        replica.take_events(&mut out);
        assert_eq!(out, [hurts(1)]);
        let strikes = |world: &World| matches!(world.pieces[0].mind, Mind::Strike { .. });
        replica.show(&mut world);
        assert!(strikes(&world), "they see who did it");
        for _ in 0..20 {
            replica.advance(DT as f64, 0.0, 2, false);
            replica.show(&mut world);
        }
        assert!(!strikes(&world), "and it is over");
    }

    #[test]
    fn a_cut_never_shows_a_limb_twice_or_not_at_all_even_when_half_of_it_is_lost() {
        let mut world = whole_world(90);
        world.tick = 100;
        let mut replica = Replica::new();
        feed(&mut replica, 0.0, &world, true, None);
        let mut shown = world.clone();
        let mut switched = None;
        for step in 1..60u32 {
            world.tick = 100 + step;
            if step == 11 {
                // The first zombie loses its legs, which land at the far end of the list, in another part of the snapshot.
                world.pieces[0].parts = Parts::ALL.without(Parts::LEGS);
                world.pieces[0].shape = Shape::Upper;
                let mut legs = world.pieces[0].clone();
                (legs.id, legs.parts, legs.shape) = (90, Parts::LEGS, Shape::Legs);
                world.pieces.push(legs);
                for p in [0, 90] {
                    world.pieces[p].mind = Mind::Tumble {
                        t: 0.0,
                        total: 0.75,
                    };
                }
            }
            for p in &mut world.pieces {
                if let Mind::Tumble { t, .. } = &mut p.mind {
                    *t += DT;
                }
            }
            let now = step as f64 * DT as f64;
            if step % 2 == 0 {
                // For a while only the first part gets through.
                feed(
                    &mut replica,
                    now,
                    &world,
                    false,
                    (12..18).contains(&step).then_some(1),
                );
            }
            replica.advance(DT as f64, now, 2, true);
            replica.show(&mut shown);
            let mask = shown
                .pieces
                .iter()
                .filter(|p| p.origin == 0)
                .fold((0, 0), |m, p| (m.0 | p.parts.0, m.1 + p.parts.0));
            assert_eq!(mask, (Parts::ALL.0, Parts::ALL.0), "step {step}");
            if shown.pieces.len() == 91 && switched.is_none() {
                switched = Some(replica.at());
            }
        }
        let switched = switched.expect("the cut shows in the end");
        assert!((111.0..=119.0).contains(&switched), "{switched}");
    }

    /// Two legs that go their own ways are a pair all the same, and one that is there twice is one too many.
    #[test]
    fn legs_are_counted_one_by_one() {
        let upper = Parts::ALL.without(Parts::LEGS);
        let (l, r) = (Parts::LEG_L, Parts::LEG_R);
        for (parts, whole) in [
            (vec![Parts::ALL], true),
            (vec![upper, Parts::LEGS], true),
            (vec![upper, l, r], true),
            (vec![upper, l], false),
            (vec![upper, Parts::LEGS, l], false),
            (vec![upper, l, l], false),
        ] {
            let mut pieces = whole_world(parts.len() as u32).pieces;
            for (p, parts) in pieces.iter_mut().zip(&parts) {
                (p.origin, p.parts) = (0, *parts);
            }
            assert_eq!(
                is_whole(&add_up(pieces.iter().map(part_of))[&0]),
                whole,
                "{parts:?}"
            );
        }
    }

    /// The other way round: two halves become one, and the half that goes is on screen until the moment the other is whole.
    #[test]
    fn halves_that_join_again_never_show_a_limb_twice_or_not_at_all() {
        for (lost, until, latest) in [
            (None, 18, 119.0),
            (Some(0), 18, 119.0),
            (Some(1), 18, 119.0),
            // The half that is gone is known long before the other is known to be whole.
            (Some(0), 30, 131.0),
            // So long before that nobody holds the zombie together any more but the half itself.
            (Some(0), 56, 160.0),
        ] {
            let mut world = whole_world(90);
            world.tick = 100;
            world.pieces[0].parts = Parts::ALL.without(Parts::LEGS);
            world.pieces[0].shape = Shape::Upper;
            let mut legs = world.pieces[0].clone();
            (legs.id, legs.parts, legs.shape) = (90, Parts::LEGS, Shape::Legs);
            world.pieces.push(legs);
            let mut replica = Replica::new();
            feed(&mut replica, 0.0, &world, true, None);
            let mut shown = world.clone();
            let mut late = Vec::new();
            let mut switched = None;
            for step in 1..80u32 {
                world.tick = 100 + step;
                if step == 11 {
                    late = encode(&world, 1, InputReport::default(), PART);
                    world.pieces.pop();
                    (world.pieces[0].parts, world.pieces[0].shape) = (Parts::ALL, Shape::Whole);
                    world.pieces[0].mind = Mind::Tripped { t: 0.3, total: 1.2 };
                }
                if let Mind::Tripped { t, .. } = &mut world.pieces[0].mind {
                    *t = (*t + DT).min(1.2);
                }
                let now = step as f64 * DT as f64;
                if step % 2 == 0 {
                    let skip = lost.filter(|_| (12..until).contains(&step));
                    feed(&mut replica, now, &world, false, skip);
                }
                if step == 14 {
                    // One from before the join turns up after it.
                    for part in &late {
                        replica.insert(now, decode(part).unwrap(), false, true);
                    }
                }
                replica.advance(DT as f64, now, 2, true);
                replica.show(&mut shown);
                let mask = shown
                    .pieces
                    .iter()
                    .filter(|p| p.origin == 0)
                    .fold((0, 0), |m, p| (m.0 | p.parts.0, m.1 + p.parts.0));
                assert_eq!(
                    mask,
                    (Parts::ALL.0, Parts::ALL.0),
                    "step {step}, losing {lost:?}"
                );
                if shown.pieces.len() == 90 && switched.is_none() {
                    switched = Some(replica.at());
                }
            }
            let switched = switched.expect("the join shows in the end");
            assert!((111.0..=latest).contains(&switched), "{switched}");
            assert!(replica.leaving.is_empty());
        }
    }

    /// Two joins of one zombie right after each other, with part of the word of them lost: a hand goes back to its sleeve, and the legs to the
    /// body. While the zombie is held back for the one, what went with the other has to be there still.
    #[test]
    fn two_joins_in_a_row_never_show_a_limb_twice_or_not_at_all() {
        let hand = Parts::PALM_L.with(Parts::FINGERS_L);
        for lost in [None, Some(0), Some(1)] {
            for (apart, legs_first) in (0..9).flat_map(|n| [(n, false), (n, true)]) {
                let mut world = whole_world(90);
                world.tick = 100;
                let body = Parts::ALL.without(Parts::LEGS).without(Parts::ARM_L);
                (world.pieces[0].parts, world.pieces[0].shape) = (body.without(hand), Shape::Upper);
                for (id, parts, shape) in [
                    (90, Parts::ARM_L, Shape::Sleeve),
                    (91, hand, Shape::Hand),
                    (92, Parts::LEGS, Shape::Legs),
                ] {
                    let mut piece = world.pieces[0].clone();
                    (piece.id, piece.parts, piece.shape) = (id, parts, shape);
                    world.pieces.push(piece);
                }
                let mut replica = Replica::new();
                feed(&mut replica, 0.0, &world, true, None);
                let mut shown = world.clone();
                for step in 1..70u32 {
                    world.tick = 100 + step;
                    let (hand_at, legs_at) = if legs_first {
                        (11 + apart, 11)
                    } else {
                        (11, 11 + apart)
                    };
                    for (at, part, onto) in [(hand_at, 91, 90), (legs_at, 92, 0)] {
                        if step == at {
                            let i = world.pieces.iter().position(|p| p.id == part).unwrap();
                            let part = world.pieces.remove(i);
                            let onto = world.pieces.iter_mut().find(|p| p.id == onto).unwrap();
                            onto.parts = onto.parts.with(part.parts);
                            onto.mind = Mind::Tripped { t: 0.3, total: 1.2 };
                        }
                    }
                    let now = step as f64 * DT as f64;
                    if step % 2 == 0 {
                        let skip = lost.filter(|_| (12..24).contains(&step));
                        feed(&mut replica, now, &world, false, skip);
                    }
                    replica.advance(DT as f64, now, 2, true);
                    replica.show(&mut shown);
                    let zombie = || shown.pieces.iter().filter(|p| p.origin == 0);
                    let mask = zombie().fold((0, 0), |m, p| (m.0 | p.parts.0, m.1 + p.parts.0));
                    assert_eq!(
                        mask,
                        (Parts::ALL.0, Parts::ALL.0),
                        "step {step}, {apart} apart, legs first {legs_first}, losing {lost:?}"
                    );
                }
                assert_eq!(shown.pieces.len(), 91, "body and arm in the end");
            }
        }
    }

    /// Zombies 0 and 1 have lost their legs. The body of 0 takes the legs of 1, and 1 gets those of 0 in exchange. Then 1 gets up as well, on its
    /// new legs. All of that in a moment, while half of every snapshot is lost.
    #[test]
    fn a_swap_of_parts_never_shows_a_limb_twice_or_not_at_all() {
        for lost in [None, Some(0), Some(1)] {
            for apart in [1, 2, 3, 5, 8] {
                let mut world = whole_world(90);
                world.tick = 100;
                for n in 0..2 {
                    let body = &mut world.pieces[n];
                    (body.parts, body.shape) = (Parts::ALL.without(Parts::LEGS), Shape::Upper);
                    let mut legs = body.clone();
                    (legs.id, legs.parts, legs.shape) = (90 + n as u32, Parts::LEGS, Shape::Legs);
                    world.pieces.push(legs);
                }
                let mut replica = Replica::new();
                feed(&mut replica, 0.0, &world, true, None);
                let mut shown = world.clone();
                for step in 1..70u32 {
                    world.tick = 100 + step;
                    if step == 11 {
                        let theirs = world.pieces.pop().unwrap();
                        assert_eq!(theirs.id, 91);
                        world.pieces[90].origin = 1;
                        (world.pieces[0].parts, world.pieces[0].shape) = (Parts::ALL, Shape::Whole);
                        world.pieces[0].mind = Mind::Tripped { t: 0.3, total: 1.2 };
                    }
                    if step == 11 + apart {
                        world.pieces.pop();
                        (world.pieces[1].parts, world.pieces[1].shape) = (Parts::ALL, Shape::Whole);
                        world.pieces[1].mind = Mind::Tripped { t: 0.3, total: 1.2 };
                    }
                    let now = step as f64 * DT as f64;
                    if step % 2 == 0 {
                        let skip = lost.filter(|_| (12..24).contains(&step));
                        feed(&mut replica, now, &world, false, skip);
                    }
                    replica.advance(DT as f64, now, 2, true);
                    replica.show(&mut shown);
                    let sums = add_up(shown.pieces.iter().map(part_of));
                    assert!(
                        sums.len() == 90 && sums.values().all(is_whole),
                        "step {step}, {apart} apart, losing {lost:?}: {:?} {:?}",
                        sums.get(&0),
                        sums.get(&1)
                    );
                }
                assert_eq!(shown.pieces.len(), 90, "both are up in the end");
                assert!(replica.leaving.is_empty() && replica.held.is_empty());
            }
        }
    }

    #[test]
    fn playback_stays_smooth_and_close_behind() {
        let world = whole_world(1);
        let mut replica = Replica::new();
        feed(
            &mut replica,
            0.0,
            &World {
                tick: 0,
                ..world.clone()
            },
            true,
            None,
        );
        let (mut last, mut waiting) = (0.0, Vec::new());
        let mut lag = 0.0;
        for step in 1..1200u32 {
            let now = step as f64;
            if step % 2 == 0 {
                let jitter = (step * 7919 % 97) as f64 / 97.0 * 4.0;
                waiting.push((now + 3.0 + jitter, step));
            }
            waiting.retain(|&(due, tick)| {
                if due <= now {
                    feed(
                        &mut replica,
                        now / 60.0,
                        &World {
                            tick,
                            ..world.clone()
                        },
                        false,
                        None,
                    );
                }
                due > now
            });
            replica.advance(1.0 / 60.0, now / 60.0, 2, true);
            if step > 60 {
                let moved = replica.at() - last;
                assert!((0.85..=1.25).contains(&moved), "step {step} moved {moved}");
                assert!(
                    replica.at() <= replica.newest as f64 + 1.0,
                    "ran past what is known"
                );
                lag = now - replica.at();
            }
            last = replica.at();
        }
        assert!((8.0..13.0).contains(&lag), "{lag} ticks behind");
    }

    #[test]
    fn parts_of_another_run_are_ignored_and_missing_pieces_go() {
        let mut world = whole_world(3);
        world.tick = 50;
        let mut replica = Replica::new();
        feed(&mut replica, 0.0, &world, true, None);
        let mut other = decode(
            &encode(
                &World {
                    tick: 60,
                    ..world.clone()
                },
                2,
                InputReport::default(),
                PART,
            )[0],
        )
        .unwrap();
        assert!(replica.insert(0.0, other.clone(), false, true).is_none());
        assert_eq!(replica.newest, 50);
        other.run = 1;
        other.records.remove(1);
        replica.insert(0.0, other, false, true);
        assert_eq!(replica.tracks.keys().copied().collect::<Vec<_>>(), [0, 2]);
    }
}
