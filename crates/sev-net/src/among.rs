//! Whoever this phone's own samurai can bump into, worked out ahead with it.
//!
//! One tick of it is one tick of the host's, in the same order: whoever was shouldered goes aside, the samurai moves among everybody as they stand
//! at the beginning of the tick and pushes them, they walk on, and whoever is then still in somebody gives way. Only the search for room is left to
//! the host: on another picture it would find another place.
//!
//! Where somebody is by the host's word alone is a question of the word and the tick: see [`foretold`]. What is kept here from tick to tick is how far
//! this phone has moved them from there. A new word begins that afresh, for whatever the host knows of it is in the word.

use crate::ahead::{foretold, hidden, Samurais, FASTEST, MAKES_UP};
use crate::replica::Track;
use crate::rules::Rules;
use glam::Vec2;
use sev_sim::bodies::{go_aside, keeps_off, stand, step_back};
use sev_sim::cut::radius_of;
use sev_sim::tune::{
    roll_slide, roll_time, BODIES_NEAR, ROLL_LEAST, ROLL_LOSES, ROLL_SPEED, SAMURAI_RADIUS,
    SHOULDER, SHOULDER_SPEED,
};
use sev_sim::{
    is_charge, Body, Event, Ground, Mind, Piece, PieceId, PlayerInput, Samurai, Shape, Stance,
    Weight, DT,
};
use std::collections::{BTreeMap, VecDeque};

/// Whoever is this near is reckoned with, in metres: as far as the host looks when it makes room.
const NEAR: f32 = 3.3;
/// Every so many ticks it is looked who that is.
const EVERY: u32 = 8;
/// More than can stand so near. Whoever says there are more means harm: the nearest count.
const MOST: usize = 32;
/// Whoever was shouldered is remembered for as many inputs as there may be.
const MOST_SHOULDERED: usize = 16;
/// Whoever is reckoned on the other side of the samurai by the next word goes over there like any other correction. Beyond this it is a jump.
const SNAP: f32 = 3.0;

/// How soon somebody whom a word has put elsewhere is drawn there, per second. They leave as fast as they were going and get there softly: setting out at
/// once at full speed, with every word, is seen as trembling.
const GLIDES: f32 = 24.0;
/// Up to so near, middle to middle, somebody is drawn where the samurai bumps into them, and from so far on where everybody else is.
const HERE: f32 = 1.2;
const THERE: f32 = 2.6;
/// Ticks in which that may go from one to the other at the fastest.
const TURNS: f32 = 9.0;

/// What there is word of.
#[derive(Clone, Copy, Default)]
pub struct Word<'a> {
    pub tracks: Option<&'a BTreeMap<PieceId, Track>>,
    /// How far the ticks of the run are from those of play, by which the samurai goes.
    pub lag: f64,
    /// All the samurai, for whoever steps back. The own one is reckoned here.
    pub samurai: Samurais<'a>,
}

struct Near {
    /// As the word has it at the tick reached, but for its place: that is where it is reckoned.
    piece: Piece,
    /// Where the word has it.
    word: Vec2,
    /// Where it announced the blow it winds up to.
    place: Option<Vec2>,
    /// This phone has moved it from there.
    moved: bool,
    /// Where it was a tick before.
    prev: Vec2,
    aside: Vec2,
    /// What is still to be hidden of what a word put elsewhere, and how fast that is changing.
    off: Vec2,
    glide: Vec2,
    /// What was hidden in the last picture.
    held: Vec2,
}

/// How somebody was drawn before they were reckoned anew: where, and how fast they went.
pub struct Was {
    id: PieceId,
    at: Vec2,
    vel: Vec2,
}

/// Somebody shouldered aside by this phone's own reckoning: with which input, and how far they go. The host does not send that.
struct Shouldered {
    seq: u32,
    piece: PieceId,
    aside: Vec2,
}

/// How somebody is drawn: so far from the picture of the others they are reckoned, and that share of it is shown.
struct Drawn {
    gap: Vec2,
    share: f32,
    /// Where it was reckoned, and hidden, in the last picture.
    seen: Option<Vec2>,
}

#[derive(Default)]
pub struct Among {
    /// In the order of their ids.
    near: Vec<Near>,
    shouldered: VecDeque<Shouldered>,
    /// Ticks until it is looked who is near.
    wait: u32,
    bodies: Vec<Body>,
    drawn: BTreeMap<PieceId, Drawn>,
}

fn holds_up(shape: Shape) -> bool {
    matches!(shape, Shape::Whole | Shape::Upper | Shape::Legs)
}

fn is_big(shape: Shape) -> bool {
    matches!(shape, Shape::Whole | Shape::Upper)
}

/// What is left of going aside after so many ticks of it.
fn left_after(aside: Vec2, ticks: u32) -> Vec2 {
    let gone = SHOULDER_SPEED * DT * ticks as f32;
    let left = aside.length() - gone;
    if left > 1e-3 {
        aside * (left / aside.length())
    } else {
        Vec2::ZERO
    }
}

/// How many a roll has shouldered aside, by the speed that it has left: more than two cost no more.
fn lost_to(vel: Vec2) -> usize {
    let most = (1.0 - ROLL_LEAST) / ROLL_LOSES;
    let lost = (1.0 - vel.length() / ROLL_SPEED) / ROLL_LOSES;
    lost.round().clamp(0.0, most) as usize
}

impl Near {
    fn body(&self, ground: Ground) -> Option<Body> {
        let mut body = Body::of(&self.piece, ground.arena)?;
        body.aside = self.aside;
        (body.weight != Weight::Small).then_some(body)
    }

    /// Whoever winds up and was shouldered aside is back by the time they strike, as in the rules, unless one of these samurai is in between.
    fn step_back(&mut self, ground: Ground, samurai: impl Iterator<Item = Vec2>) {
        let is_off = |p: &Vec2| p.distance(self.piece.pos) >= 2e-3;
        let Some(place) = self.place.filter(is_off) else {
            return;
        };
        if let Some(to) = step_back(ground, &self.piece, place, samurai) {
            (self.piece.pos, self.moved) = (to, true);
        }
    }

    /// On to where the word has it a tick later, from where it is.
    fn walk(
        &mut self,
        (next, place): (Piece, Option<Vec2>),
        is_told: bool,
        ground: Ground,
        at: Vec2,
    ) {
        // A run begins where it was announced, and by the word it is there from its first tick on, wherever its runner was seen last.
        let sets_out = matches!(self.piece.mind, Mind::WindUp { .. })
            && matches!(next.mind, Mind::Strike { attack, .. } if is_charge(attack));
        let on_line = |p: Vec2| p.distance(next.pos) < 2.0 * FASTEST * DT;
        let is_there = is_told || sets_out && self.place.is_some_and(on_line);
        self.place = place;
        let (from, step) = (self.piece.pos, next.pos - self.word);
        let mut to = next.pos;
        if is_there {
            self.moved = false;
        } else {
            if self.moved {
                to = stand(ground, self.piece.shape, from + step);
            }
            let far = to.distance(at);
            if next.mind == Mind::Roam && far < keeps_off(next.shape) && far < from.distance(at) {
                (to, self.moved) = (from, true);
            }
        }
        self.word = next.pos;
        self.piece = Piece { pos: to, ..next };
    }
}

impl Among {
    /// How much of the own reckoning of somebody is drawn, and how much of a correction of it is still hidden, in metres.
    #[cfg(test)]
    pub fn share(&self, id: PieceId) -> (f32, f32) {
        let near = self.near.iter().find(|n| n.piece.id == id);
        let share = self.drawn.get(&id).map_or(0.0, |d| d.share);
        (share, near.map_or(0.0, |n| n.off.length()))
    }

    pub fn clear(&mut self) {
        self.near.clear();
        self.shouldered.clear();
        self.wait = 0;
    }

    /// Everybody as they are at the tick of a word, with whom the samurai is reckoned on from there. `last` is the last input that the host had used
    /// by then. Gives back how everybody was drawn, for [`Among::hide`].
    pub fn start(
        &mut self,
        (word, ground): (Word, Ground),
        tick: u32,
        samurai: &Samurai,
        last: Option<u32>,
        f: f32,
    ) -> Vec<Was> {
        let was = |n: &Near| Was {
            id: n.piece.id,
            at: n.shown(f),
            vel: n.vel() + n.glide,
        };
        let before = self.near.iter().map(was).collect();
        self.near.clear();
        self.gather(word, ground, tick, samurai.pos);
        self.wait = EVERY;
        match last {
            Some(last) => self.know_again(ground, samurai, last),
            None => self.shouldered.clear(),
        }
        before
    }

    /// Whoever was shouldered by the tick of the word and is still going aside goes on, or the roll would lose by them a second time. What came after
    /// the word is worked out once more. So is what the host has not come to yet: the speed of the roll says how many it has met.
    fn know_again(&mut self, ground: Ground, samurai: &Samurai, last: u32) {
        self.shouldered
            .retain(|s| s.seq <= last && last - s.seq < 60);
        let whole = roll_time(ground.place) + roll_slide(ground.place);
        if let Stance::Roll { t, .. } = samurai.stance {
            if t < whole {
                let since = (t / DT).round() as u32;
                let lost = lost_to(samurai.vel);
                let known = self.shouldered.iter().filter(|s| last - s.seq <= since);
                let known = known.count();
                if lost < known.min(lost_to(Vec2::ZERO)) {
                    self.shouldered
                        .truncate(self.shouldered.len() - (known - lost));
                } else if lost > known {
                    self.guess_whom(ground, samurai, last);
                }
            }
        }
        for s in &self.shouldered {
            if let Ok(i) = self.near.binary_search_by_key(&s.piece, |n| n.piece.id) {
                self.near[i].aside = left_after(s.aside, last - s.seq);
            }
        }
    }

    /// The host's roll has met somebody that this phone's has not. That was whoever is nearest in front of it.
    fn guess_whom(&mut self, ground: Ground, samurai: &Samurai, last: u32) {
        let (at, way) = (samurai.pos, samurai.vel.normalize_or_zero());
        let known = |id: PieceId| self.shouldered.iter().any(|s| s.piece == id);
        let gap = |b: &Body| b.pos.distance(at) - radius_of(b.shape) - SAMURAI_RADIUS;
        let all = self.near.iter().filter_map(|n| n.body(ground));
        let ahead = |b: &Body| b.rollable && (b.pos - at).dot(way) > 0.0 && gap(b) < 0.3;
        let those = all.filter(|b| ahead(b) && !known(b.id));
        if let Some(b) = those.min_by(|a, b| gap(a).total_cmp(&gap(b))) {
            let side = way.perp()
                * if (b.pos - at).dot(way.perp()) < 0.0 {
                    -1.0
                } else {
                    1.0
                };
            self.note(last, b.id, side * SHOULDER);
        }
    }

    fn note(&mut self, seq: u32, piece: PieceId, aside: Vec2) {
        self.shouldered.push_back(Shouldered { seq, piece, aside });
        if self.shouldered.len() > MOST_SHOULDERED {
            self.shouldered.pop_front();
        }
    }

    /// Who is near at this tick. Whoever is reckoned with already goes on as they are.
    fn gather(&mut self, word: Word, ground: Ground, tick: u32, at: Vec2) {
        let now = tick as f64 + word.lag;
        let soon = EVERY as f32 * DT;
        let speed = |p: &Piece| match p.mind {
            Mind::WindUp { .. } | Mind::Strike { .. } => FASTEST,
            _ => p.vel.length().min(FASTEST),
        };
        let is_near = |p: &Piece| p.pos.distance(at) < NEAR + (ROLL_SPEED + speed(p)) * soon;
        self.near.retain(|n| is_near(&n.piece));
        // Whoever may be, by the last place they were told in. Where they will be is worked out for the nearest of them only: it takes its time.
        let mut may: Vec<(f32, &Track)> = Vec::new();
        for (id, track) in word.tracks.into_iter().flatten() {
            let Some((n, last)) = track.samples.back() else {
                continue;
            };
            let gone = (now - *n as f64).abs().min(60.0) as f32 * DT * speed(last);
            let far = last.pos.distance(at);
            let is_known = || self.near.binary_search_by_key(id, |n| n.piece.id).is_ok();
            let reach = NEAR + (ROLL_SPEED + FASTEST) * soon + gone;
            if holds_up(last.shape) && far < reach && !is_known() {
                may.push((far, track));
            }
        }
        if may.len() > MOST {
            may.select_nth_unstable_by(MOST - 1, |a, b| a.0.total_cmp(&b.0));
            may.truncate(MOST);
        }
        for (_, track) in may {
            let there = foretold(track, now, ground);
            let there = there.filter(|(p, _)| holds_up(p.shape) && is_near(p));
            self.near.extend(there.map(|(piece, place)| Near {
                word: piece.pos,
                place,
                moved: false,
                prev: piece.pos,
                aside: Vec2::ZERO,
                off: Vec2::ZERO,
                glide: Vec2::ZERO,
                held: Vec2::ZERO,
                piece,
            }));
        }
        if self.near.len() > MOST {
            let far = |n: &Near| n.piece.pos.distance_squared(at);
            self.near.sort_by(|a, b| far(a).total_cmp(&far(b)));
            self.near.truncate(MOST);
        }
        self.near.sort_unstable_by_key(|n| n.piece.id);
    }

    /// One tick of the samurai and of everybody near it, from `tick` to the next.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        rules: &Rules,
        samurai: &mut Samurai,
        input: &PlayerInput,
        (word, ground): (Word, Ground),
        (tick, seq): (u32, u32),
        out: &mut Vec<Event>,
        me: u8,
    ) {
        if self.wait == 0 {
            self.gather(word, ground, tick, samurai.pos);
            self.wait = EVERY;
        }
        self.wait -= 1;
        // Everybody as they are at the beginning of the tick, the others by the newest word of them.
        let samurais = Samurais {
            own: Some((me, samurai.pos)),
            ..word.samurai
        };
        self.bodies.clear();
        for n in &mut self.near {
            n.prev = n.piece.pos;
            if n.aside != Vec2::ZERO {
                if let Some(to) = go_aside(ground, &n.piece, &mut n.aside) {
                    (n.piece.pos, n.moved) = (to, true);
                }
            }
            n.step_back(ground, samurais.at(tick as f64 + word.lag));
            let near = n.piece.pos.distance_squared(samurai.pos) < BODIES_NEAR * BODIES_NEAR;
            self.bodies.extend(n.body(ground).filter(|_| near));
        }
        (rules.step_samurai)(samurai, input, ground, &mut self.bodies, out, me);
        for i in 0..self.bodies.len() {
            let b = self.bodies[i];
            let Ok(k) = self.near.binary_search_by_key(&b.id, |n| n.piece.id) else {
                continue;
            };
            let n = &mut self.near[k];
            if b.push != Vec2::ZERO {
                let to = stand(ground, n.piece.shape, n.piece.pos + b.push);
                (n.piece.pos, n.moved) = (to, true);
            }
            if b.aside != n.aside {
                n.aside = b.aside;
                self.note(seq, b.id, b.aside);
            }
        }
        let next = tick as f64 + word.lag + 1.0;
        self.near.retain_mut(|n| {
            let track = word.tracks.and_then(|t| t.get(&n.piece.id));
            let Some((track, p)) = track.and_then(|t| Some((t, foretold(t, next, ground)?))) else {
                return false;
            };
            let is_told = track.samples.back().is_some_and(|s| s.0 as f64 == next);
            n.walk(p, is_told, ground, samurai.pos);
            true
        });
        self.bodies.clear();
        let bodies = self.near.iter().filter_map(|n| n.body(ground));
        self.bodies.extend(bodies.filter(|b| is_big(b.shape)));
        (rules.give_way)(ground, std::slice::from_mut(samurai), &mut self.bodies);
        for b in &self.bodies {
            if let Ok(k) = self.near.binary_search_by_key(&b.id, |n| n.piece.id) {
                let n = &mut self.near[k];
                if n.piece.pos != b.pos {
                    (n.piece.pos, n.moved) = (b.pos, true);
                }
            }
        }
    }

    /// Everybody has been reckoned anew. They go on being drawn where they were, and the difference fades.
    pub fn hide(&mut self, before: &[Was], f: f32) {
        for n in &mut self.near {
            if let Ok(i) = before.binary_search_by_key(&n.piece.id, |b| b.id) {
                let off = before[i].at - n.shown(f);
                if off.length() <= SNAP {
                    (n.off, n.glide) = (off, before[i].vel - n.vel());
                    n.held = off;
                }
            }
        }
    }

    /// What is hidden gets less in so many seconds, but nobody is drawn sliding faster than somebody who has been shouldered. Only whoever is about to
    /// strike is where they strike from as the blow begins, or in its first pictures if there was word of it too late. `f` of the way to the tick reached has been drawn until now.
    pub fn fade(&mut self, dt: f32, f: f32) {
        let less = (-GLIDES * dt).exp();
        for n in &mut self.near {
            // As a spring does that never swings past its rest.
            let pull = n.glide + n.off * GLIDES;
            let step = (n.off + pull * dt) * less - n.off;
            n.held = n.off;
            n.off += step.clamp_length_max(SHOULDER_SPEED * dt);
            // Of the tick reached; what is drawn is on the way there.
            let blow = match n.piece.mind {
                Mind::WindUp { t, total, .. } => Some(total - t),
                Mind::Strike { t, .. } => Some(-t),
                _ => None,
            };
            let left = blow.map(|b| b + (1.0 - f) * DT);
            let left = left.and_then(|l| {
                let late = l + MAKES_UP as f32 * dt.max(DT);
                [l, late].into_iter().find(|l| *l > 0.0)
            });
            if let Some(left) = left {
                let most = (1.0 - dt / left).max(0.0);
                n.off = n.off.clamp_length_max(n.held.length() * most);
            }
            n.glide = (n.glide - pull * GLIDES * dt) * less;
            n.glide = n.glide.clamp_length_max(SHOULDER_SPEED);
            if n.off.length() < 1e-4 && n.glide.length() < 1e-2 {
                (n.off, n.glide) = (Vec2::ZERO, Vec2::ZERO);
            }
        }
    }

    /// Draw whoever is close to the samurai where it bumps into them. `ticks` have gone by since the last time.
    pub fn show(&mut self, f: f32, ticks: f32, at: Vec2, pieces: &mut [Piece]) {
        let most = (ticks / TURNS).max(0.0);
        for p in pieces.iter_mut() {
            let near = self.near.binary_search_by_key(&p.id, |n| n.piece.id);
            // Somebody who is about to be seen cut or flung stays with the picture of that.
            let flies = |p: &Piece| matches!(p.mind, Mind::Tumble { .. } | Mind::Held { .. });
            let mut near = near.ok().map(|i| &mut self.near[i]);
            if let Some(n) = &mut near {
                let seen = self.drawn.get(&p.id).and_then(|d| d.seen);
                if let Some(seen) = seen.filter(|_| n.off != n.held) {
                    let now = n.shown(f) - n.off;
                    n.off = hidden(now, seen, (n.held, n.off), ticks as f64);
                }
            }
            let near = near.map(|n| &*n);
            let near = near.filter(|n| n.piece.shape == p.shape && !flies(&n.piece) && !flies(p));
            // While the picture catches up after a pause the two have nothing to do with each other.
            let near = near.filter(|n| n.shown(f).distance(p.pos) <= SNAP);
            let there = near.map(|n| n.shown(f));
            let far = there.map_or(THERE, |t| t.distance(at).min(p.pos.distance(at)));
            let x = ((THERE - far) / (THERE - HERE)).clamp(0.0, 1.0);
            let want = x * x * (3.0 - 2.0 * x);
            if want == 0.0 && !self.drawn.contains_key(&p.id) {
                continue;
            }
            let drawn = self.drawn.entry(p.id).or_insert(Drawn {
                gap: Vec2::ZERO,
                share: 0.0,
                seen: None,
            });
            drawn.gap = there.map_or(drawn.gap, |t| t - p.pos);
            drawn.seen = there;
            // Whoever runs down a line is drawn on it: nothing gets them off it, and what a word has put right a moment ago shall not either.
            if matches!(p.mind, Mind::Strike { attack, .. } if is_charge(attack)) {
                drawn.gap = Vec2::ZERO;
            }
            drawn.share += (want - drawn.share).clamp(-most, most);
            p.pos += drawn.gap * drawn.share;
        }
        self.drawn.retain(|id, d| {
            let is_here = pieces.binary_search_by_key(id, |p| p.id).is_ok();
            is_here && d.share > 0.0
        });
    }
}

impl Near {
    /// Where it is drawn, this far on the way to the tick reached.
    fn shown(&self, f: f32) -> Vec2 {
        self.prev.lerp(self.piece.pos, f) + self.off
    }

    /// How fast it goes in this tick, wherever it is drawn.
    fn vel(&self) -> Vec2 {
        (self.piece.pos - self.prev) / DT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::records;
    use crate::rules::REAL;
    use glam::vec2;
    use sev_sim::tune::RUN_SPEED;
    use sev_sim::{Action, RunConfig, Scenario, Sim, ZombieKind};

    /// A quiet place with this one in it, wide awake but going nowhere.
    fn sim_with(kind: ZombieKind, at: Vec2) -> Sim {
        let mut sim = Sim::new(RunConfig {
            seed: 4,
            scenario: Scenario::Quiet,
            ..RunConfig::default()
        });
        sim.world_mut().pieces.clear();
        sim.spawn_zombie(kind, at, 0.0);
        let p = sim.world_mut().pieces.last_mut().unwrap();
        (p.mind, p.vel) = (Mind::Roam, Vec2::ZERO);
        sim
    }

    fn ground() -> Ground<'static> {
        let config = RunConfig::default();
        crate::predict::ground_on(config.place, &Default::default(), 0)
    }

    fn word(tracks: &BTreeMap<PieceId, Track>) -> Word<'_> {
        Word {
            tracks: Some(tracks),
            ..Default::default()
        }
    }

    fn told(tick: u32, pieces: &[Piece]) -> BTreeMap<PieceId, Track> {
        let track = |p: &Piece| Track {
            samples: [(tick, p.clone())].into(),
            last: None,
        };
        pieces.iter().map(|p| (p.id, track(p))).collect()
    }

    /// A roll goes through somebody and shoulders them aside. From whichever tick of that the host's word is, what is worked out from there on is the
    /// same as if there had been no word: the roll loses its quarter once, and they go as far as they would have.
    #[test]
    fn a_roll_loses_its_quarter_once_whenever_there_is_word() {
        for kind in [ZombieKind::Shuffler, ZombieKind::Sprinter] {
            let me = vec2(0.0, 6.0);
            let sim = sim_with(kind, me + vec2(0.2, -1.6));
            let ground = ground();
            let mut s = Samurai::at(me);
            let input = |tick: u32| PlayerInput {
                mv: vec2(0.0, -1.0),
                action: (tick == 0).then_some(Action::Roll),
                action_num: 1,
            };
            let step = |among: &mut Among, s: &mut Samurai, tracks: &_, tick| {
                let place = (word(tracks), ground);
                among.step(
                    &REAL,
                    s,
                    &input(tick),
                    place,
                    (tick, tick),
                    &mut Vec::new(),
                    0,
                );
            };
            let first = told(0, &sim.world().pieces);
            let mut among = Among::default();
            among.start((word(&first), ground), 0, &s, None, 1.0);
            let mut went = vec![(s.clone(), among.near[0].piece.clone())];
            for tick in 0..40 {
                step(&mut among, &mut s, &first, tick);
                went.push((s.clone(), among.near[0].piece.clone()));
            }
            assert_eq!(among.shouldered.len(), 1, "{kind:?}");
            let aside = went[40].1.pos.distance(went[0].1.pos);
            assert!(aside > 0.75, "{kind:?}: only {aside} m aside");
            for from in 1..40u32 {
                let (truth, piece) = &went[from as usize];
                let tracks = told(from, std::slice::from_ref(piece));
                // What this phone had reckoned by the time the word came: up to the end.
                let mut again = Among {
                    shouldered: among
                        .shouldered
                        .iter()
                        .map(|s| Shouldered { ..*s })
                        .collect(),
                    ..Default::default()
                };
                let mut s = truth.clone();
                again.start((word(&tracks), ground), from, &s, Some(from - 1), 1.0);
                for tick in from..40 {
                    step(&mut again, &mut s, &tracks, tick);
                }
                let off = s.pos.distance(went[40].0.pos);
                let theirs = again.near[0].piece.pos.distance(went[40].1.pos);
                assert!(
                    off < 0.02 && theirs < 0.02 && again.shouldered.len() <= 1,
                    "{kind:?}, word of tick {from}: {off} m off, {theirs} m for who was shouldered"
                );
            }
        }
    }

    /// Whoever was shouldered aside as they wound up is back where they announced it by the time they strike, but not through the samurai.
    #[test]
    fn whoever_winds_up_steps_back_unless_somebody_is_in_between() {
        for (blocked, side) in [(false, 1.0), (false, -1.0), (true, 1.0)] {
            let me = vec2(0.0, 6.0);
            let mut sim = sim_with(ZombieKind::Shuffler, me - vec2(0.0, 1.1));
            let mut track = Track::default();
            let mut announced = None;
            let (mut now, mut strikes) = (0, 0);
            while announced.is_none() || now < strikes - 12 {
                let s = &mut sim.world_mut().players[0];
                (s.pos, s.vel) = (me, Vec2::ZERO);
                sim.step(&[]);
                now = sim.world().tick;
                assert!(now < 300, "it never winds up");
                let mut all = records(sim.world());
                let mut p = sim.world().pieces[0].clone();
                let Mind::WindUp { t, total, .. } = p.mind else {
                    continue;
                };
                let place = *announced.get_or_insert(p.pos);
                strikes = now + ((total - t) / DT).round() as u32;
                if now > strikes - 20 {
                    p.pos = place + vec2(0.6 * side, 0.0);
                }
                track.samples.push_back((now, p));
                track.last = Some((now, all.remove(0)));
            }
            let place = announced.unwrap();
            let last = track.samples.back().unwrap().1.clone();
            let tracks = BTreeMap::from([(last.id, track)]);
            // Out of the way, or where it wants to go.
            let mut s = Samurai::at(if blocked { place } else { me + vec2(0.0, 1.0) });
            if blocked {
                s.pos = last.pos + (place - last.pos).normalize() * 0.75;
            }
            let ground = ground();
            let mut among = Among::default();
            among.start((word(&tracks), ground), now, &s, None, 1.0);
            for tick in now..strikes - 1 {
                let (place, tick) = ((word(&tracks), ground), (tick, tick));
                let input = PlayerInput::default();
                among.step(&REAL, &mut s, &input, place, tick, &mut Vec::new(), 0);
            }
            let there = among.near[0].piece.pos;
            let far = there.distance(place);
            if blocked {
                assert!(far > 0.5, "through the samurai, {far} m from its place");
            } else {
                assert!(far < 0.01, "{far} m from its place");
            }
        }
    }

    /// A word that has somebody a hand's breadth elsewhere: they are drawn going there without a jolt, not past it, and soon are there.
    #[test]
    fn whoever_a_word_puts_elsewhere_goes_there_softly() {
        let me = vec2(0.0, 6.0);
        let mut sim = sim_with(ZombieKind::Shuffler, me - vec2(0.0, 1.5));
        sim.world_mut().pieces[0].mind = Mind::Recover { t: 0.0, total: 9.0 };
        let mut among = Among::default();
        let first = told(0, &sim.world().pieces);
        among.start((word(&first), ground()), 0, &Samurai::at(me), None, 1.0);
        let was = among.near[0].shown(1.0);
        sim.world_mut().pieces[0].pos.x += 0.1;
        let second = told(1, &sim.world().pieces);
        let place = (word(&second), ground());
        let before = among.start(place, 1, &Samurai::at(me), None, 1.0);
        among.hide(&before, 1.0);
        assert!(
            among.near[0].shown(1.0).distance(was) < 1e-6,
            "it is seen at once"
        );
        let (mut at, mut step) = (was.x, 0.0);
        for frame in 0..24 {
            among.fade(DT, 1.0);
            let now = among.near[0].shown(1.0).x;
            let jolt = (now - at - step).abs();
            assert!(jolt < 0.01, "frame {frame}: {jolt} m from one to the next");
            assert!(now < was.x + 0.1 + 1e-5, "frame {frame}: past it");
            (at, step) = (now, now - at);
        }
        assert!((at - was.x - 0.1).abs() < 1e-3, "at {at} after 0.4 s");
    }

    /// Whoever winds up stands firm from the same tick on here as on the host, whichever tick after they began the host's word is of: this phone's own
    /// samurai, who runs at them all the while, is where the host has it.
    #[test]
    fn whoever_winds_up_stands_firm_in_the_same_tick_as_on_the_host() {
        for kind in [ZombieKind::Shuffler, ZombieKind::Boxer] {
            let me = vec2(0.0, 6.0);
            let mut sim = sim_with(kind, me - vec2(0.1, 0.9));
            let run = PlayerInput {
                mv: vec2(0.0, -1.0),
                ..Default::default()
            };
            // The host's ticks from the one on in which it began to wind up.
            let mut host: Vec<(u32, Samurai, Piece, crate::record::Record)> = Vec::new();
            loop {
                let w = sim.world_mut();
                w.players[0].shield = 1.0;
                if host.is_empty() {
                    // Close by and at full speed, whenever that will be.
                    w.pieces[0].pos = me - vec2(0.1, 0.8);
                    (w.players[0].pos, w.players[0].vel) = (me, vec2(0.0, -RUN_SPEED));
                }
                sim.step(&[run]);
                let w = sim.world();
                assert!(w.tick < 400, "{kind:?} never winds up");
                let winds = matches!(w.pieces[0].mind, Mind::WindUp { .. });
                if !winds && !host.is_empty() {
                    break;
                }
                if winds {
                    let record = records(w).remove(0);
                    host.push((w.tick, w.players[0].clone(), w.pieces[0].clone(), record));
                }
            }
            let gone = host[0].2.pos.distance(host[12].2.pos);
            assert!(gone > 0.2, "{kind:?} was pushed by only {gone} m");
            for from in 0..20 {
                let (now, samurai, piece, record) = &host[from];
                let samples = host[..=from].iter().map(|h| (h.0, h.2.clone()));
                let track = Track {
                    samples: samples.collect(),
                    last: Some((*now, record.clone())),
                };
                let tracks = BTreeMap::from([(piece.id, track)]);
                let mut s = samurai.clone();
                let mut among = Among::default();
                let place = (word(&tracks), ground());
                among.start(place, *now, &s, None, 1.0);
                for (tick, there, theirs, _) in &host[from + 1..] {
                    let when = (*tick - 1, *tick);
                    among.step(&REAL, &mut s, &run, place, when, &mut Vec::new(), 0);
                    let off = s.pos.distance(there.pos);
                    let they = among.near[0].piece.pos.distance(theirs.pos);
                    assert!(
                        off < 0.01 && they < 0.01,
                        "{kind:?}, word {from} ticks into it, tick {tick}: {off} m off, {they} m"
                    );
                }
            }
        }
    }

    /// The same with a thousand who have all announced a run: that goes by what was announced and not by their speed.
    #[test]
    fn a_thousand_who_have_announced_a_run_are_only_the_nearest() {
        let me = vec2(0.0, 6.0);
        let mut sim = sim_with(ZombieKind::Sprinter, me - vec2(0.0, 6.0));
        while !matches!(sim.world().pieces[0].mind, Mind::WindUp { .. }) {
            assert!(sim.world().tick < 400, "it never winds up");
            let s = &mut sim.world_mut().players[0];
            (s.pos, s.vel) = (me, Vec2::ZERO);
            sim.step(&[]);
        }
        let now = sim.world().tick;
        let one = &sim.world().pieces[0];
        let tracks: BTreeMap<PieceId, Track> = (0..1024)
            .map(|id| {
                // Told to be on top of the samurai, and to run from where they announced it.
                let at = if id % 2 == 0 { me } else { one.pos };
                let p = Piece {
                    id,
                    pos: at,
                    ..one.clone()
                };
                let track = Track {
                    samples: [(now, p)].into(),
                    last: Some((now, records(sim.world()).remove(0))),
                };
                (id, track)
            })
            .collect();
        let mut s = Samurai::at(me);
        let mut among = Among::default();
        let place = (word(&tracks), ground());
        among.start(place, now, &s, None, 1.0);
        let mut runs = 0;
        for n in 0..120 {
            let input = PlayerInput::default();
            among.step(
                &REAL,
                &mut s,
                &input,
                place,
                (now + n, n),
                &mut Vec::new(),
                0,
            );
            assert!(among.near.len() <= MOST);
            assert!(among.near.iter().all(|n| n.piece.pos.is_finite()));
            let run = |n: &&Near| matches!(n.piece.mind, Mind::Strike { .. });
            runs += among.near.iter().filter(run).count();
        }
        assert!(runs > 0, "nobody ran");
        assert!(s.pos.is_finite() && s.vel.is_finite() && s.pos.length() < 100.0);
    }

    /// Whatever a snapshot says of how many there are and where: as many as can be near are reckoned with, and everything stays finite.
    #[test]
    fn a_thousand_in_one_spot_are_only_the_nearest() {
        let me = vec2(0.0, 6.0);
        let sim = sim_with(ZombieKind::Shuffler, me);
        let one = &sim.world().pieces[0];
        let minds = [
            Mind::Roam,
            Mind::WindUp {
                attack: sev_sim::AttackKind::Dash,
                t: 0.0,
                total: f32::MAX,
            },
            Mind::Tumble { t: 0.0, total: 0.0 },
            Mind::Recover {
                t: f32::MAX,
                total: 0.0,
            },
        ];
        let all: Vec<Piece> = (0..1024)
            .map(|i| Piece {
                id: i,
                mind: minds[i as usize % 4],
                vel: vec2(1e6, -1e6) * (i % 3) as f32,
                ..one.clone()
            })
            .collect();
        for tick in [0, u32::MAX - 200] {
            let tracks = told(tick, &all);
            let mut s = Samurai::at(me);
            let mut among = Among::default();
            let place = (word(&tracks), ground());
            among.start(place, tick, &s, None, 1.0);
            for n in 0..120 {
                let input = PlayerInput {
                    mv: vec2(1.0, 0.0),
                    ..Default::default()
                };
                among.step(
                    &REAL,
                    &mut s,
                    &input,
                    place,
                    (tick + n, n),
                    &mut Vec::new(),
                    0,
                );
                assert!(among.near.len() <= MOST);
            }
            assert!(s.pos.is_finite() && s.vel.is_finite() && s.pos.length() < 100.0);
            assert!(among.near.iter().all(|n| n.piece.pos.is_finite()));
        }
    }
}
