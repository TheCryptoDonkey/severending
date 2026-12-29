//! One host-authoritative opportunity for one standing guest against a stationary low arc.
//! All absolute times are local monotonic microseconds. No cross-phone subtraction.
//! The simulation still owns physical contact, stance, shield, damage and event order.
use crate::wire::unpack_mv;
use sev_sim::{Action, AttackKind, PieceId, PlayerInput, Samurai, MAX_PLAYERS};

pub const REACTION_US: u64 = 330_000;
pub const GRACE_US: u64 = 400_000;
pub const GRACE_TICKS: u32 = 24;
pub const STARTUP: u32 = 3;
pub const LAST_CLEAR: u32 = 34;
const INPUT_GAP_US: u64 = 50_000;
const ROUND_RISK_US: u64 = 10_000_000;
const ROUND_RISK_TICKS: u32 = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Short {
    HandGrab,
    SleeveTrip,
}
impl Short {
    pub fn attack(self) -> AttackKind {
        match self {
            Self::HandGrab => AttackKind::AnkleGrab,
            Self::SleeveTrip => AttackKind::Trip,
        }
    }
}

/// Host-owned key. The challenged peer sends only a unique handle for this record.
/// `generation` changes on join, resume or a round boundary, independent of u8 input epochs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub generation: u64,
    pub seat: u8,
    pub piece: PieceId,
    pub wind: u32,
    pub target: u8,
    pub kind: Short,
    pub token: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Local {
    pub tick: u32,
    pub us: u64,
}

/// The complete decision, including "no action". Every earlier action must be
/// accounted for at the host. Never reconstruct this from a sequence watermark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub epoch: u8,
    pub seq: u32,
    pub before: u32,
    pub action: Option<Action>,
    pub mv: [i8; 2],
}
impl Slot {
    pub fn input(self) -> PlayerInput {
        PlayerInput {
            mv: unpack_mv(self.mv),
            action: self.action,
            action_num: if self.action.is_some() {
                self.before.saturating_add(1)
            } else {
                0
            },
        }
    }
    pub fn valid(self) -> bool {
        self.seq > 0 && self.seq <= u32::MAX / 2 && self.before < u32::MAX / 2 && !self.mv.contains(&i8::MIN)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seal {
    pub key: Key,
    pub slot: Slot,
}

/// Guest-side capture. Call draw_complete only for a visible, legible cue in a
/// presented frame. A missing presentation fence supplies no positive evidence.
pub struct Capture {
    key: Key,
    since: Option<u64>,
    polled: Option<u64>,
    first: Option<Seal>,
}
impl Capture {
    pub fn new(key: Key) -> Self {
        Self {
            key,
            since: None,
            polled: None,
            first: None,
        }
    }
    pub fn draw_complete(&mut self, key: Key, when: u64) {
        if self.key == key && self.since.is_none() && self.first.is_none() {
            self.since = Some(when);
            self.polled = Some(when);
        }
    }
    pub fn lost_focus_or_cue(&mut self) {
        self.since = None;
        self.polled = None;
    }
    /// A genuine input poll after draining the platform input queue, before the
    /// predictor's catch-up loop. A repeated command remains exactly the same.
    pub fn poll(&mut self, us: u64, slot: Slot, usable: bool) -> Option<Seal> {
        if self.first.is_some() {
            return self.first;
        }
        let gap = us.checked_sub(self.polled?);
        if !usable || gap.is_none_or(|g| g > INPUT_GAP_US) || !slot.valid() {
            self.lost_focus_or_cue();
            return None;
        }
        self.polled = Some(us);
        if us.checked_sub(self.since?)? >= REACTION_US {
            self.first = Some(Seal { key: self.key, slot });
        }
        self.first
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Uncommitted,
    Clock,
    Identity,
    Conflict,
    Occupied,
    Expired,
    Interrupted,
    ActionMismatch,
    TooEarly,
    Exhausted,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Ordinary hit from the same contact or its reserved consequence.
    Hurt {
        contact: u32,
        at: u32,
        used: u32,
    },
    /// A real jump cleared the attack at the original contact.
    Jump {
        contact: u32,
        used: u32,
    },
    /// A real jump cleared the deferred consequence. Never an on-time dodge.
    Recovered {
        contact: u32,
        at: u32,
        used: u32,
    },
    /// Irreversible, bounded fallback for this seat. No shield or scored survival.
    Withdraw(Cause),
    /// No causal escape finding is possible.
    Cancelled,
    NoContact,
    OrdinaryDefense,
    Superseded,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contact {
    WouldHurt,
    LowCleared,
    Shielded,
    NoContact,
    Cancelled,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Physical {
    pub key: Key,
    pub result: Contact,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Used {
    at: u32,
    jumped: bool,
    eligible: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ingest {
    New,
    Repeat,
    Ignore,
    Fault,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    /// No choice first received after the original contact can be used.
    CommitByContact,
    /// Delayed choices may affect survival in bounded, non-scored play only.
    Assisted,
}

/// There is no inference of display from packet receipt. `proved_packet` is
/// host-side evidence that the actual warning challenge packet was acknowledged.
/// Verify the packet in the channel before decoding its enclosed guest report.
pub struct Window {
    key: Key,
    issued: Local,
    epoch: u8,
    policy: Policy,
    shown: bool,
    seal: Option<Seal>,
    used: Option<Used>,
    received: Option<Local>,
    contact: Option<Local>,
    done: Option<Outcome>,
    last: Local,
    fault: Option<Cause>,
}
impl Window {
    pub fn new(key: Key, epoch: u8, issued: Local, policy: Policy) -> Option<Self> {
        if key.seat == 0 || key.seat as usize >= MAX_PLAYERS || key.wind > issued.tick || key.token == 0 {
            return None;
        }
        Some(Self {
            key,
            issued,
            epoch,
            policy,
            shown: false,
            seal: None,
            used: None,
            received: None,
            contact: None,
            done: None,
            last: issued,
            fault: None,
        })
    }
    pub fn presented(&mut self, key: Key, proved_packet: bool) {
        if self.key == key && proved_packet {
            self.shown = true;
        }
    }
    /// A receipt may repeat the presentation proof. An earlier valid receipt
    /// cannot be amended, even if later packets contain another action.
    pub fn receive(&mut self, now: Local, offer: Seal) -> Ingest {
        if self.done.is_some() || self.key != offer.key || self.epoch != offer.slot.epoch || !self.shown {
            return Ingest::Ignore;
        }
        if self.fault.is_some() {
            return Ingest::Fault;
        }
        if !offer.slot.valid()
            || now.tick < self.last.tick
            || now.us < self.last.us
            || now.us.checked_sub(self.issued.us).is_none_or(|d| d < REACTION_US)
        {
            self.fault = Some(Cause::Clock);
            return Ingest::Fault;
        }
        match self.seal {
            None => {
                self.seal = Some(offer);
                self.received = Some(now);
                Ingest::New
            }
            Some(s) if s == offer => Ingest::Repeat,
            Some(_) => {
                self.fault = Some(Cause::Conflict);
                Ingest::Fault
            }
        }
    }
    pub fn ticket(&self) -> Option<Slot> {
        if self.done.is_some() || self.used.is_some() || self.fault.is_some() {
            None
        } else {
            self.seal.map(|s| s.slot)
        }
    }
    /// Called only after this exact input was used by the real player step.
    /// The hook must run before contact resolution in the same simulation tick.
    pub fn used(&mut self, now: Local, actual: Slot, before: &Samurai, free_at_choice: bool, jump_event: bool) {
        if self.ticket() != Some(actual) || self.used.is_some() {
            self.fault = Some(Cause::ActionMismatch);
            return;
        }
        if now.tick < self.last.tick
            || now.us < self.last.us
            || self.received.is_none_or(|r| r.tick > now.tick || r.us > now.us)
        {
            self.fault = Some(Cause::Clock);
            return;
        }
        let eligible = before.connected
            && free_at_choice
            && before.buffered.is_none()
            && before.last_action_num == actual.before;
        let jumped = actual.action == Some(Action::Jump);
        if jumped != jump_event && eligible {
            self.fault = Some(Cause::ActionMismatch);
            return;
        }
        self.used = Some(Used {
            at: now.tick,
            jumped: jumped && jump_event,
            eligible,
        });
    }
    pub fn pending(&self) -> bool {
        self.contact.is_some() && self.done.is_none()
    }
    pub fn outcome(&self) -> Option<Outcome> {
        self.done
    }
    fn finish(&mut self, out: Outcome) -> Option<Outcome> {
        self.done = Some(out);
        Some(out)
    }
    /// A canonical physical result is delivered once, with the struck bit
    /// already claimed. Subsequent steps cannot replace that attack. The
    /// caller emits effects only on the transition to a terminal result.
    pub fn step(
        &mut self,
        now: Local,
        physical: Option<Physical>,
        clear_low: bool,
        interrupted: bool,
        budget: &mut Budget,
    ) -> Option<Outcome> {
        if self.done.is_some() {
            return None;
        }
        if now.us < self.last.us || now.tick < self.last.tick {
            self.fault = Some(Cause::Clock);
        }
        self.last = now;
        if let Some(p) = physical {
            if self.key != p.key || self.contact.is_some() {
                return self.finish(Outcome::Withdraw(Cause::Identity));
            }
            match p.result {
                Contact::Cancelled => return self.finish(Outcome::Cancelled),
                Contact::NoContact => return self.finish(Outcome::NoContact),
                Contact::Shielded => return self.finish(Outcome::OrdinaryDefense),
                Contact::LowCleared => {
                    if self.fault.is_none() && clear_low {
                        if let Some(u) = self.used.filter(|u| u.eligible && u.jumped) {
                            if now
                                .tick
                                .checked_sub(u.at)
                                .is_some_and(|d| (STARTUP..=LAST_CLEAR).contains(&d))
                            {
                                return self.finish(Outcome::Jump {
                                    contact: now.tick,
                                    used: u.at,
                                });
                            }
                        }
                    }
                    return self.finish(Outcome::OrdinaryDefense);
                }
                Contact::WouldHurt => self.contact = Some(now),
            }
        }
        let hit = self.contact?;
        if interrupted {
            return self.finish(Outcome::Superseded);
        }
        if let Some(reason) = self.fault {
            return self.finish(Outcome::Withdraw(reason));
        }
        if self.policy == Policy::CommitByContact
            && self.received.is_none_or(|r| r.tick > hit.tick || r.us > hit.us)
        {
            return self.finish(Outcome::Withdraw(Cause::Uncommitted));
        }
        if now.us - hit.us > GRACE_US || now.tick - hit.tick > GRACE_TICKS {
            return self.finish(Outcome::Withdraw(Cause::Expired));
        }
        let waiting = self.used.is_none_or(|u| u.at.saturating_add(STARTUP) > hit.tick);
        if waiting && !budget.reserve(hit, now) {
            return self.finish(Outcome::Withdraw(Cause::Exhausted));
        }
        if let Some(u) = self.used {
            if !u.eligible {
                return self.finish(Outcome::Withdraw(Cause::Occupied));
            }
            if u.at > now.tick {
                return self.finish(Outcome::Withdraw(Cause::Clock));
            }
            if hit.tick.saturating_sub(u.at) > LAST_CLEAR {
                return self.finish(Outcome::Withdraw(Cause::TooEarly));
            }
            if now.tick - u.at >= STARTUP {
                if u.jumped {
                    if now.tick <= hit.tick || now.tick - u.at > LAST_CLEAR || !clear_low {
                        return self.finish(Outcome::Withdraw(Cause::Interrupted));
                    }
                    return self.finish(Outcome::Recovered {
                        contact: hit.tick,
                        at: now.tick,
                        used: u.at,
                    });
                }
                return self.finish(Outcome::Hurt {
                    contact: hit.tick,
                    at: now.tick,
                    used: u.at,
                });
            }
        }
        if now.us - hit.us >= GRACE_US || now.tick - hit.tick >= GRACE_TICKS {
            return self.finish(Outcome::Withdraw(Cause::Expired));
        }
        None
    }
}

/// One per seat, retained across pauses and reconnects. Charge the union of
/// waiting time, including overlap. The host keeps ticking regardless.
#[derive(Default)]
pub struct Budget {
    pub ticks: u32,
    pub us: u64,
    last: Option<Local>,
    pub assisted: bool,
}
impl Budget {
    fn reserve(&mut self, hit: Local, now: Local) -> bool {
        self.assisted = true;
        let last = self.last.unwrap_or(hit);
        if now.us < last.us || now.tick < last.tick {
            return false;
        }
        let delta_t = now.tick - last.tick.max(hit.tick);
        let delta_us = now.us - last.us.max(hit.us);
        self.ticks = self.ticks.saturating_add(delta_t);
        self.us = self.us.saturating_add(delta_us);
        self.last = Some(now);
        self.ticks <= ROUND_RISK_TICKS && self.us <= ROUND_RISK_US
    }
}

/// Feed an existing smoothed delay estimator only on a strictly advancing,
/// host-observed packet tag coupled to a genuine used input and a sent picture.
/// A newer picture than the ACK is a contradiction, never a latency sample.
#[derive(Default)]
pub struct AckPace {
    frontier: Option<u32>,
    held: u8,
}
impl AckPace {
    pub fn next(
        &mut self,
        tick: u32,
        confirmed: Option<u32>,
        picture: Option<u32>,
        real: bool,
        mut observe: impl FnMut(Option<u32>, u32) -> u8,
    ) -> u8 {
        if let (Some(tag), Some(have)) = (confirmed, picture) {
            if real && have <= tag && tag <= tick && tick - tag <= 30 && self.frontier.is_none_or(|f| tag > f) {
                self.frontier = Some(tag);
                self.held = observe(Some(tag), tick);
            }
        }
        if self.frontier.is_none_or(|tag| tick.saturating_sub(tag) > 30) {
            if self.held > 0 {
                let _ = observe(None, tick);
            }
            self.held = 0;
        }
        self.held
    }
}

/// Session adapter for the proposed non-scoring fallback. Keep this with the
/// seat, not the socket. No global pause, hit count or rechargeable protection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Active,
    CatchingUp,
    Spectator,
}
pub struct Seat {
    pub bank: Budget,
    pub phase: Presence,
    pub generation: u64,
    parked: Option<Local>,
    stable: Option<Local>,
    last_ack: Option<(u32, Local)>,
}
impl Seat {
    pub fn new(generation: u64) -> Self {
        Self {
            bank: Budget::default(),
            phase: Presence::Active,
            generation,
            parked: None,
            stable: None,
            last_ack: None,
        }
    }
    pub fn scored(&self) -> bool {
        !self.bank.assisted && self.phase == Presence::Active
    }
    /// A withdrawal moves only this seat to an inactive, non-scoring state.
    /// The caller clears pending inputs, snapshots and ticket mappings, and
    /// does not add a shield, health or a revive on return.
    pub fn on_result(&mut self, out: Outcome, now: Local) {
        if self.phase != Presence::Active {
            return;
        }
        if let Outcome::Withdraw(why) = out {
            self.bank.assisted = true;
            self.phase = Presence::Spectator;
            if let Some(new) = self.generation.checked_add(1) {
                self.generation = new;
                if matches!(why, Cause::Expired | Cause::Uncommitted) {
                    self.phase = Presence::CatchingUp;
                    self.parked = Some(now);
                    self.stable = None;
                    self.last_ack = None;
                }
            }
        }
    }
    /// A real host-issued, post-withdrawal snapshot on the fresh channel
    /// must advance. Only a safe re-entry point with no old threats can resume.
    pub fn recovery_step(&mut self, now: Local, tag: Option<u32>, fresh_generation: u64, safe: bool) -> Presence {
        if self.phase != Presence::CatchingUp {
            return self.phase;
        }
        let parked = self.parked.expect("inactive seat has a start");
        if now.tick < parked.tick || now.us < parked.us || !self.bank.reserve(parked, now) {
            self.phase = Presence::Spectator;
            return self.phase;
        }
        let advanced = tag.filter(|t| {
            *t > parked.tick
                && *t <= now.tick
                && now.tick - *t <= 15
                && fresh_generation == self.generation
                && self.last_ack.is_none_or(|(last, _)| *t > last)
        });
        if self
            .last_ack
            .is_some_and(|(_, p)| now.us.saturating_sub(p.us) > 100_000 || now.tick.saturating_sub(p.tick) > 6)
        {
            self.stable = None;
        }
        if let Some(t) = advanced {
            self.last_ack = Some((t, now));
            let since = *self.stable.get_or_insert(now);
            if safe && now.us.saturating_sub(since.us) >= 500_000 && now.tick.saturating_sub(since.tick) >= 30 {
                self.phase = Presence::Active;
                self.parked = None;
            }
        }
        self.phase
    }
}
