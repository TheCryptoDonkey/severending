//! The guest's own samurai, moved at once and put right quietly. The guest runs the same movement code as the host on the same inputs, so the
//! two only disagree when something hits the samurai or a packet comes too late.

use crate::among::{Among, Word};
use crate::blend::turn;
use crate::moved::GOES;
use crate::round::{leads_over, way_round};
use crate::rules::Rules;
use crate::snapshot::InputReport;
use crate::wire::{pack_mv, unpack_mv, Inputs, NumberedAction, REPEAT_ACTIONS, REPEAT_INPUTS};
use glam::Vec2;
use sev_sim::geom::collide_on;
use sev_sim::tune::{BARRIER_CLEAR_Y, BUMP_REST, FAR_ENOUGH, SAMURAI_RADIUS, SLASH_STARTUP};
use sev_sim::{
    Action, Arena, Event, Ground, Piece, Place, PlayerInput, Samurai, Stall, Stance, Swing,
    MAX_STALLS, TICK_HZ,
};
use std::collections::VecDeque;

/// The own samurai is put right by no more than this in one picture, in metres, however far the host's word has it from here. In a picture of less than a
/// sixtieth of a second by as much less.
const STEP: f32 = 0.25;
/// Corrections fade by this factor per second to the power e.
const FADE: f32 = 12.0;
const MAX_HISTORY: usize = 120;
/// Never run more ticks than this in one frame: after a long stall the lost time is let go.
pub const MAX_CATCH_UP: u32 = 5;
/// Actions tapped while one is still waiting for its tick.
const MAX_TAPPED: usize = 3;
/// Inputs the host should still have in hand at the worst recent moment: enough to survive one lost packet.
const TARGET_MARGIN: f32 = 1.0;
/// Corrections by more than this are of somebody whom the host has moved: they are drawn there in the time that takes, and no longer.
const FAR: f32 = FAR_ENOUGH;
/// Ticks before the own samurai is told to have bumped into somebody again: the host leaves as long between two.
const BUMP_TICKS: u32 = (BUMP_REST * TICK_HZ as f32 + 0.5) as u32;
/// So high somebody is drawn who is put right over something low, in metres: over all of it.
const OVER: f32 = 0.5;
/// Seconds for which a stumble is drawn that was over before there was word of it.
const REEL: f32 = 0.3;
/// Seconds to turn a swing that the host has aimed elsewhere.
const AIM_TURN: f32 = 0.06;

type Stalls = [Stall; MAX_STALLS];

/// What a samurai can jump: the barriers, and the stalls that lie across their gaps.
fn low_things(ground: Ground<'static>) -> impl Iterator<Item = (Vec2, Vec2)> {
    let barriers = ground.arena.barriers.iter().map(|b| (b.min, b.max));
    barriers.chain(ground.fallen_stalls().map(|s| (s.min, s.max)))
}

pub(crate) fn ground_on(place: Place, stalls: &Stalls, ticks: u32) -> Ground<'static> {
    Ground {
        arena: Arena::of(place),
        fallen: sev_sim::fallen(stalls),
        place,
        ticks,
    }
}

/// Events the prediction gives at once; the host's copy of each is dropped when it arrives. Anything else the movement code reports, such as a
/// `Snag`, is left to the host, which knows more: it limits how often they come.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Early {
    Swing,
    Jump,
    Roll,
    /// Never matched with the host's: whose bump that is, see `Joined::is_own_bump`.
    Bump,
}

fn slash(s: &Samurai) -> Option<(Swing, f32, f32)> {
    match s.stance {
        Stance::Slash { swing, t, centre } => Some((swing, t, centre)),
        _ => None,
    }
}

fn early(event: &Event, me: u8) -> Option<Early> {
    match *event {
        Event::SwingStart { player, .. } if player == me => Some(Early::Swing),
        Event::Jump { player } if player == me => Some(Early::Jump),
        Event::Roll { player } if player == me => Some(Early::Roll),
        Event::Bumped { player, .. } if player == me => Some(Early::Bump),
        _ => None,
    }
}

/// How far prediction has been from the truth, in metres.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Drift {
    pub last: f32,
    pub worst: f32,
    pub sum: f32,
    pub checks: u32,
}

pub struct Predictor {
    me: u8,
    /// The host's last word.
    truth: Samurai,
    /// The stalls, from the same word.
    true_stalls: Stalls,
    prev: Samurai,
    cur: Samurai,
    /// The stalls as they will be by the tick of `cur`: one that falls or gets up on the way does so at the same tick here as on the host.
    stalls: Stalls,
    /// Part of the next tick already elapsed, in ticks.
    pub(crate) acc: f32,
    seq: u32,
    /// The last is the movement as it goes to the host. Packing the unpacked one again could turn it by half a degree.
    history: VecDeque<(u32, PlayerInput, [i8; 2])>,
    /// What is still to be hidden of past corrections.
    offset: Vec2,
    /// Seconds in which all of that is to be gone, for somebody who was moved far.
    hurry: f32,
    offset_y: f32,
    offset_yaw: f32,
    /// How high it is drawn at the least, on the way over something low.
    lift: f32,
    /// Aim assist is the host's alone, so a slash may turn out to be aimed elsewhere. This is what the shown centre is still off by.
    aim_off: f32,
    aim_speed: f32,
    /// The news came after start-up: finish this slash the way it was drawn.
    aim_kept: bool,
    tapped: VecDeque<Action>,
    unconfirmed: VecDeque<NumberedAction>,
    /// The low half of the tick of the newest snapshot this phone has all of. Goes to the host with the inputs.
    pub have: Option<u16>,
    next_num: u32,
    /// `next_num` when the last payload went out.
    told_num: u32,
    given: VecDeque<(Early, u32)>,
    /// Seconds since there was word of a hurt that has not been seen yet.
    reels: Option<f32>,
    /// Slightly faster or slower than real time, to keep the host supplied with inputs but not swamped.
    rate: f32,
    epoch: u8,
    running: bool,
    pub drift: Drift,
    scratch: Vec<Event>,
    place: Place,
    /// Ticks of play by the host's last word, and by the tick of `cur`.
    true_ticks: u32,
    pub(crate) ticks: u32,
    /// The last input that the host had used by its last word.
    last_used: Option<u32>,
    /// Everybody whom the samurai can bump into.
    among: Among,
    /// How often it has been put right, and how many ticks that were in all.
    #[cfg(test)]
    pub replays: (usize, usize),
    /// How far its picture has been moved in all by what was put right, beside its own way.
    #[cfg(test)]
    pub put_right: Vec2,
}

impl Predictor {
    pub fn new(me: u8, at: Samurai) -> Predictor {
        Predictor {
            me,
            truth: at.clone(),
            true_stalls: Stalls::default(),
            prev: at.clone(),
            cur: at,
            stalls: Stalls::default(),
            acc: 0.0,
            seq: 1,
            history: VecDeque::new(),
            offset: Vec2::ZERO,
            hurry: 0.0,
            offset_y: 0.0,
            offset_yaw: 0.0,
            lift: 0.0,
            aim_off: 0.0,
            aim_speed: 0.0,
            aim_kept: false,
            tapped: VecDeque::new(),
            unconfirmed: VecDeque::new(),
            have: None,
            next_num: 1,
            told_num: 1,
            given: VecDeque::new(),
            reels: None,
            rate: 1.0,
            epoch: 0,
            running: false,
            drift: Drift::default(),
            scratch: Vec::new(),
            place: Place::Fair,
            true_ticks: 0,
            ticks: 0,
            last_used: None,
            among: Among::default(),
            #[cfg(test)]
            replays: (0, 0),
            #[cfg(test)]
            put_right: Vec2::ZERO,
        }
    }

    pub fn set_player(&mut self, me: u8) {
        self.me = me;
    }

    pub fn set_place(&mut self, place: Place) {
        self.place = place;
    }

    /// The simulation has started moving. Inputs from before belong to the past.
    pub fn start(&mut self, epoch: u8) {
        self.stop();
        self.epoch = epoch;
        self.running = true;
        self.rate = 1.0;
    }

    pub fn stop(&mut self) {
        self.running = false;
        self.history.clear();
        self.tapped.clear();
        self.unconfirmed.clear();
        self.among.clear();
        self.last_used = None;
        // Whatever was predicted past the host's last word never happened.
        let before = self.view();
        self.forget_aim();
        (self.prev, self.cur, self.acc) = (self.truth.clone(), self.truth.clone(), 0.0);
        (self.stalls, self.ticks) = (self.true_stalls, self.true_ticks);
        self.hide_change(&before);
    }

    /// Put the samurai somewhere without any blending. The only way to be somewhere else at once, and only for what the game itself puts there: a new run,
    /// whoever joins one or comes back into it, another seat. The host tells all of that in a snapshot that begins afresh, or with the seat.
    pub fn place(&mut self, at: Samurai, stalls: Stalls, ticks: u32) {
        (self.true_stalls, self.stalls) = (stalls, stalls);
        (self.true_ticks, self.ticks) = (ticks, ticks);
        (self.truth, self.prev, self.cur) = (at.clone(), at.clone(), at);
        (self.offset, self.offset_y, self.offset_yaw) = (Vec2::ZERO, 0.0, 0.0);
        (self.hurry, self.lift) = (0.0, 0.0);
        self.forget_aim();
        self.among.clear();
        self.last_used = None;
    }

    /// Run the ticks this frame needs. Returns the payload to send if there was one.
    pub fn update(
        &mut self,
        dt: f32,
        input: PlayerInput,
        rules: &Rules,
        word: Word,
        out: &mut Vec<Event>,
    ) -> Option<Vec<u8>> {
        if let Some(t) = &mut self.reels {
            *t += dt;
            if *t >= REEL {
                self.reels = None;
            }
        }
        let fade = (-FADE * dt).exp();
        let shrink = |v: f32| if v.abs() < 1e-3 { 0.0 } else { v * fade };
        (self.offset_y, self.offset_yaw) = (shrink(self.offset_y), shrink(self.offset_yaw));
        self.among.fade(dt, self.acc.clamp(0.0, 1.0));
        if !self.aim_kept {
            self.aim_off -= self
                .aim_off
                .clamp(-self.aim_speed * dt, self.aim_speed * dt);
        }
        if !self.running {
            self.go(dt);
            return None;
        }
        if let Some(action) = input.action.filter(|_| self.tapped.len() < MAX_TAPPED) {
            self.tapped.push_back(action);
        }
        self.acc += dt * TICK_HZ as f32 * self.rate;
        let ticks = (self.acc as u32).min(MAX_CATCH_UP);
        self.acc = (self.acc - ticks as f32).min(1.0);
        let packed = pack_mv(input.mv);
        let mv = unpack_mv(packed);
        for _ in 0..ticks {
            let action = self.tapped.pop_front();
            if let Some(action) = action {
                self.unconfirmed.push_back(NumberedAction {
                    num: self.next_num,
                    seq: self.seq,
                    action,
                });
                self.next_num += 1;
            }
            let input = PlayerInput {
                mv,
                action,
                action_num: self.next_num - 1,
            };
            self.history.push_back((self.seq, input, packed));
            if self.history.len() > MAX_HISTORY {
                self.history.pop_front();
            }
            self.prev = self.cur.clone();
            self.step(rules, &input, word, self.seq);
            if slash(&self.cur).is_none_or(|(_, t, _)| t == 0.0) {
                self.forget_aim();
            }
            for event in &self.scratch {
                let Some(kind) = early(event, self.me) else {
                    continue;
                };
                // A correction can move the start of an action by a tick or two and make it happen twice here.
                let soon = if kind == Early::Bump { BUMP_TICKS } else { 12 };
                let again = self
                    .given
                    .iter()
                    .any(|g| g.0 == kind && self.seq - g.1 < soon);
                if !again {
                    self.given.push_back((kind, self.seq));
                    out.push(*event);
                }
            }
            self.seq += 1;
        }
        while self.given.front().is_some_and(|g| self.seq - g.1 > 120) {
            self.given.pop_front();
        }
        self.go(dt);
        (ticks > 0).then(|| self.payload())
    }

    /// This picture's part of the way to where the samurai is. It is drawn beside that by what is still hidden, and goes along with its own way; of what
    /// is hidden something is made up, the more the more there is. Never through a wall, and over what lies low.
    fn go(&mut self, dt: f32) {
        let hidden = self.offset;
        if hidden == Vec2::ZERO || dt <= 0.0 {
            return;
        }
        let at = self.blended();
        let ground = ground_on(self.place, &self.stalls, self.ticks);
        let most = STEP * (dt * TICK_HZ as f32).min(1.0);
        // Beside its place it may come up against something that is not in the way there.
        let wants = at.pos + hidden;
        let stands = |low: bool| {
            let to = collide_on(ground, wants, SAMURAI_RADIUS, low, low);
            wants + (to - wants).clamp_length_max(most)
        };
        let mut from = stands(false);
        let mut way = way_round(ground.arena, from, at.pos);
        let is_over = self.lift > 0.0;
        let goes_over = low_things(ground).any(|low| leads_over(low, is_over, from, &way));
        if !goes_over && at.y + self.offset_y <= BARRIER_CLEAR_Y {
            from = stands(true);
            way = way_round(ground.arena, from, at.pos);
        }
        let legs = |way: &[Vec2]| {
            let starts = std::iter::once(from).chain(way.iter().copied());
            let legs = starts.zip(way.iter()).map(|(a, b)| a.distance(*b));
            legs.sum::<f32>()
        };
        let left = legs(&way);
        let step = if self.hurry > 0.0 {
            // What was reckoned for a correction that could be made up in time is too little for a longer one.
            self.hurry = self.hurry.max(left * dt / most);
            left * dt / self.hurry
        } else {
            left * (1.0 - (-FADE * dt).exp())
        };
        self.hurry = (self.hurry - dt).max(0.0);
        let mut goes = step.min(most - wants.distance(from)).max(0.0);
        let mut to = from;
        if left - goes < 1e-3 {
            to = at.pos;
        } else {
            for corner in way {
                let far = to.distance(corner);
                if far > goes {
                    to += (corner - to) * (goes / far);
                    break;
                }
                (to, goes) = (corner, goes - far);
            }
        }
        self.offset = to - at.pos;
        self.lift = 0.0;
        if goes_over && self.offset != Vec2::ZERO {
            let far = low_things(ground).map(|(min, max)| to.distance(to.clamp(min, max)));
            let far = far.fold(f32::MAX, f32::min);
            self.lift = OVER * (2.0 - 2.0 * far / SAMURAI_RADIUS).clamp(0.0, 1.0);
        }
        #[cfg(test)]
        {
            self.put_right += self.offset - hidden;
        }
    }

    /// The one place where this phone works out its own samurai ahead of the host, a tick at a time, whether for the first time or once more from the
    /// host's last word.
    fn step(&mut self, rules: &Rules, input: &PlayerInput, word: Word, seq: u32) {
        self.scratch.clear();
        let ground = ground_on(self.place, &self.stalls, self.ticks);
        let (cur, heard) = (&mut self.cur, &mut self.scratch);
        let when = (self.ticks, seq);
        self.among
            .step(rules, cur, input, (word, ground), when, heard, self.me);
        self.stalls = self.stalls.map(Stall::next);
        self.ticks = self.ticks.wrapping_add(1);
    }

    /// The moment, in ticks of the run, at which the samurai is shown: the tick before the one it is on its way to, and part of the next. `None`
    /// while the game stands still.
    pub fn clock(&self) -> Option<f64> {
        let part = self.acc.clamp(0.0, 1.0) as f64;
        self.running.then_some(self.ticks as f64 - 1.0 + part)
    }

    /// The input, and part of the next, with which the samurai is drawn.
    #[cfg(test)]
    pub fn input_clock(&self) -> Option<f64> {
        let part = self.acc.clamp(0.0, 1.0) as f64;
        self.running.then_some(self.seq as f64 - 2.0 + part)
    }

    /// The host says that it was hurt. If it was over it before there was word of that, by the way there and back alone, it is drawn stumbling all the
    /// same: a little of it, from now on, and only while it does nothing else.
    pub fn is_hurt(&mut self) {
        self.reels = Some(0.0);
    }

    /// There is an action the host has not been told about even once.
    pub fn has_news(&self) -> bool {
        self.told_num < self.next_num
    }

    /// The latest payload is on its way.
    pub fn told(&mut self) {
        self.told_num = self.next_num;
    }

    fn payload(&self) -> Vec<u8> {
        let mvs = self
            .history
            .iter()
            .skip(self.history.len().saturating_sub(REPEAT_INPUTS))
            .map(|(_, _, packed)| *packed)
            .collect();
        let actions = self
            .unconfirmed
            .iter()
            .take(REPEAT_ACTIONS)
            .copied()
            .collect();
        Inputs {
            epoch: self.epoch,
            newest: self.seq - 1,
            mvs,
            actions,
            have: self.have,
        }
        .write()
    }

    /// The host's word on this samurai. Start from it, run the inputs it has not used yet again, and hide the difference.
    pub fn correct(
        &mut self,
        truth: &Samurai,
        stalls: Stalls,
        ticks: u32,
        report: &InputReport,
        rules: &Rules,
        word: Word,
    ) {
        self.truth = truth.clone();
        (self.true_stalls, self.true_ticks) = (stalls, ticks);
        if self.running && report.epoch == self.epoch {
            self.unconfirmed.retain(|a| a.num > report.last_action);
            self.last_used = report.last_input;
            if let Some(last) = report.last_input {
                while self.history.front().is_some_and(|h| h.0 <= last) {
                    self.history.pop_front();
                }
            }
            let behind = TARGET_MARGIN - report.margin as f32;
            self.rate = if behind.abs() < 1.0 {
                1.0
            } else {
                1.0 + (behind * 0.02).clamp(-0.05, 0.08)
            };
        }
        self.again(rules, word);
    }

    /// Everything since the host's last word once more: that word is new, or there is more of it.
    pub fn again(&mut self, rules: &Rules, word: Word) {
        #[cfg(test)]
        {
            self.replays.0 += 1;
            self.replays.1 += self.history.len();
        }
        let before = self.view();
        let (was, swing) = (self.cur.pos, slash(&self.cur));
        self.cur.clone_from(&self.truth);
        (self.stalls, self.ticks) = (self.true_stalls, self.true_ticks);
        self.prev = self.cur.clone();
        let f = self.acc.clamp(0.0, 1.0);
        let ground = ground_on(self.place, &self.stalls, self.ticks);
        let last = self.last_used;
        let others = self
            .among
            .start((word, ground), self.ticks, &self.truth, last, f);
        let history = std::mem::take(&mut self.history);
        for (seq, input, _) in &history {
            self.prev.clone_from(&self.cur);
            self.step(rules, input, word, *seq);
        }
        self.history = history;
        self.among.hide(&others, f);
        if self.running {
            let off = was.distance(self.cur.pos);
            self.drift.last = off;
            self.drift.worst = self.drift.worst.max(off);
            self.drift.sum += off;
            self.drift.checks += 1;
        }
        match (swing, slash(&self.cur)) {
            (Some((a, t0, from)), Some((b, t1, to))) if a == b && (t0 - t1).abs() < 0.1 => {
                if turn(to, from).abs() > 1e-3 {
                    self.aim_off = turn(0.0, self.aim_off + turn(to, from));
                    self.aim_speed = self.aim_off.abs() / AIM_TURN;
                    // Swinging the blade round in the middle of its sweep would look like another slash altogether.
                    self.aim_kept |= t1 >= SLASH_STARTUP;
                }
            }
            _ => self.forget_aim(),
        }
        self.hide_change(&before);
    }

    /// A slash is over, or another has begun.
    fn forget_aim(&mut self) {
        if self.aim_kept {
            // The body was facing along the old aim: let it turn back from there.
            self.offset_yaw = turn(0.0, self.offset_yaw + self.aim_off);
        }
        (self.aim_off, self.aim_kept) = (0.0, false);
    }

    /// The samurai has just been moved. Keep drawing it where it was and let the difference fade.
    fn hide_change(&mut self, before: &Samurai) {
        let hidden = self.offset.length();
        (self.offset, self.offset_y, self.offset_yaw) = (Vec2::ZERO, 0.0, 0.0);
        let now = self.view();
        let offset = before.pos - now.pos;
        (self.offset, self.offset_y, self.offset_yaw) =
            (offset, before.y - now.y, turn(now.yaw, before.yaw));
        // Not begun again by every word that comes on the way.
        if offset.length() > hidden + FAR {
            self.hurry = GOES;
        }
    }

    fn blended(&self) -> Samurai {
        let f = self.acc.clamp(0.0, 1.0);
        let mut s = self.cur.clone();
        s.pos = self.prev.pos.lerp(self.cur.pos, f);
        s.y = self.prev.y + (self.cur.y - self.prev.y) * f;
        s.yaw = turn(0.0, self.prev.yaw + turn(self.prev.yaw, self.cur.yaw) * f);
        s
    }

    /// Whoever is close to the samurai is drawn where it bumps into them. `dt` seconds have gone by since the last time.
    pub fn show_others(&mut self, dt: f32, pieces: &mut [Piece]) {
        let (f, at) = (self.acc.clamp(0.0, 1.0), self.view().pos);
        self.among.show(f, dt * TICK_HZ as f32, at, pieces);
    }

    /// What is still hidden of where it was put.
    #[cfg(test)]
    pub fn hides(&self) -> f32 {
        self.offset.length()
    }

    #[cfg(test)]
    pub fn share(&self, id: sev_sim::PieceId) -> (f32, f32) {
        self.among.share(id)
    }

    /// The samurai to draw.
    pub fn view(&self) -> Samurai {
        let mut s = self.blended();
        s.pos += self.offset;
        s.y = (s.y + self.offset_y).max(self.lift);
        s.yaw = turn(
            0.0,
            s.yaw + self.offset_yaw + if self.aim_kept { self.aim_off } else { 0.0 },
        );
        if let Stance::Slash { centre, .. } = &mut s.stance {
            *centre = turn(0.0, *centre + self.aim_off);
        }
        if let (Stance::Free, Some(t)) = (s.stance, self.reels) {
            s.stance = Stance::Stumble { t };
        }
        s
    }

    /// This frame has been drawn with [`Predictor::view`]: whoever was seen to stumble by itself needs no more of it.
    pub fn is_drawn(&mut self) {
        if matches!(
            self.cur.stance,
            Stance::Stumble { .. } | Stance::Down { .. }
        ) {
            self.reels = None;
        }
    }

    /// True for an event of the host's that was already given here when it was predicted.
    pub fn is_echo(&mut self, event: &Event) -> bool {
        // A bump that is still here is of something small, which this phone does not reckon: it is nobody's echo, and the last one told stays counted.
        let Some(kind) = early(event, self.me).filter(|k| *k != Early::Bump) else {
            return false;
        };
        let Some(i) = self.given.iter().position(|g| g.0 == kind) else {
            return false;
        };
        self.given.remove(i);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::REAL;

    /// Full tilt in every direction: what the host unpacks is what was predicted with, to the last bit.
    #[test]
    fn the_host_reads_the_very_movement_that_was_predicted() {
        for i in 0..3600 {
            let mv = Vec2::from_angle(i as f32 * 0.1f32.to_radians());
            let mut p = Predictor::new(1, Samurai::at(Vec2::ZERO));
            p.start(1);
            let input = PlayerInput {
                mv,
                ..Default::default()
            };
            let sent = p
                .update(0.05, input, &REAL, Word::default(), &mut Vec::new())
                .unwrap();
            let read = Inputs::read(&sent).unwrap();
            assert_eq!(read.mvs.len(), p.history.len());
            for (packed, (_, used, _)) in read.mvs.iter().zip(&p.history) {
                assert_eq!(
                    unpack_mv(*packed),
                    used.mv,
                    "at {:.1} degrees",
                    i as f32 * 0.1
                );
            }
        }
    }

    /// The ticks of play are the host's word, whatever it says. Only a build that looks for overflows would stop here.
    #[test]
    fn the_last_tick_there_is_stops_nothing() {
        let mut p = Predictor::new(1, Samurai::at(Vec2::ZERO));
        p.place(Samurai::at(Vec2::ZERO), Stalls::default(), u32::MAX);
        p.start(1);
        p.update(
            0.05,
            PlayerInput::default(),
            &REAL,
            Word::default(),
            &mut Vec::new(),
        );
        let report = InputReport::default();
        let at = Samurai::at(Vec2::ZERO);
        p.correct(
            &at,
            Stalls::default(),
            u32::MAX,
            &report,
            &REAL,
            Word::default(),
        );
        assert!(p.history.len() > 1 && p.ticks as usize == p.history.len() - 1);
        assert!(p.clock().is_some_and(f64::is_finite));
    }

    /// The most there can be to work out again at one word, two seconds of inputs, among as many as there can be in the place and as tightly as they can
    /// stand. What it takes is told; the limit is only against something that never ends.
    #[test]
    fn two_seconds_among_a_full_place_are_worked_out_in_time() {
        use crate::replica::Track;
        use sev_sim::{RunConfig, Scenario, Sim, ZombieKind};
        let mut sim = Sim::new(RunConfig {
            scenario: Scenario::Quiet,
            ..RunConfig::default()
        });
        sim.world_mut().pieces.clear();
        for i in 0..180 {
            let way = Vec2::from_angle(i as f32 * 2.4) * 0.42 * (i as f32 + 2.0).sqrt();
            sim.spawn_zombie(ZombieKind::Shuffler, way, 0.0);
        }
        let track = |p: &Piece| Track {
            samples: [(0, p.clone())].into(),
            last: None,
        };
        let tracks = sim.world().pieces.iter().map(|p| (p.id, track(p)));
        let tracks = tracks.collect();
        let full = Word {
            tracks: Some(&tracks),
            ..Default::default()
        };
        for (word, name) in [(Word::default(), "nobody"), (full, "180")] {
            let mut p = Predictor::new(1, Samurai::at(Vec2::ZERO));
            p.start(1);
            for i in 0..60 {
                let input = PlayerInput {
                    mv: Vec2::from_angle(i as f32 * 0.7),
                    action: (i % 8 == 0).then_some(sev_sim::Action::Roll),
                    ..Default::default()
                };
                p.update(0.05, input, &REAL, word, &mut Vec::new());
            }
            let mut took: Vec<f64> = (0..50)
                .map(|_| {
                    let from = std::time::Instant::now();
                    p.again(&REAL, word);
                    from.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            took.sort_by(f64::total_cmp);
            println!(
                "{} ticks again among {name}: {:.3} ms in the middle, {:.3} at the most",
                p.history.len(),
                took[25],
                took[49]
            );
            assert!(took[25] < 50.0);
        }
    }

    /// The movement code reports every bump into a barrier; how many of them count is for the host to say.
    #[test]
    fn a_predicted_snag_is_kept_quiet() {
        let snagging = Rules {
            step_samurai: |_, _, _, _, events, player| {
                events.extend([Event::Snag { player, barrier: 0 }, Event::Jump { player }])
            },
            ..REAL
        };
        let mut p = Predictor::new(1, Samurai::at(Vec2::ZERO));
        p.start(1);
        let mut out = Vec::new();
        p.update(
            0.05,
            PlayerInput::default(),
            &snagging,
            Word::default(),
            &mut out,
        );
        assert_eq!(out, [Event::Jump { player: 1 }]);
        assert!(
            p.is_echo(&Event::Jump { player: 1 }),
            "the host's jump is old news"
        );
        assert!(
            !p.is_echo(&Event::Snag {
                player: 1,
                barrier: 0
            }),
            "the host's snag is not"
        );
        assert!(!p.is_echo(&Event::Jump { player: 0 }));
    }
}
