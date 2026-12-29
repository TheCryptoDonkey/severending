// The fixture includes this extension beside the original input queue.
// Both paths deliver exactly one PlayerInput per player step.
use crate::window::Slot;

pub struct Played {
    highest_real: u32,
    highest_action: u32,
    complete: bool,
    real_for_pace: bool,
}
impl Played {
    pub fn new(last_action: u32) -> Self {
        Self {
            highest_real: 0,
            highest_action: last_action,
            complete: true,
            real_for_pace: false,
        }
    }
    pub fn real_for_pace(&self) -> bool {
        self.real_for_pace
    }
    pub fn is_complete(&self) -> bool {
        self.complete
    }
}

impl InputQueue {
    /// Before calling this, authenticate the challenge, parse and validate
    /// the command, and push the ordinary payload. A truncated action prefix
    /// must wait for retransmission. An old epoch can never repair a new one.
    pub fn take_bound(&mut self, log: &mut Played, request: Option<Slot>) -> (PlayerInput, Option<Slot>) {
        log.real_for_pace = false;
        let Some(next) = self.next else {
            return (self.take(), None);
        };
        let request = request.filter(|r| r.valid() && r.epoch == self.epoch && r.seq <= self.newest);
        let ready = request.filter(|r| {
            r.seq <= next && r.seq > log.highest_real && r.before == log.highest_action && log.complete
        });
        if let Some(r) = ready {
            let first = self.actions.front().copied();
            let ordered = match (r.action, first) {
                (None, Some(f)) => f.seq > r.seq && f.num == r.before + 1,
                (None, None) => self.last_action == r.before,
                (Some(a), Some(f)) => f.seq == r.seq && f.num == r.before + 1 && f.action == a,
                (Some(_), None) => false,
            };
            let agrees = self.mvs.get(&r.seq).is_none_or(|(mv, _)| *mv == r.input().mv);
            if ordered && agrees && next - r.seq <= STALE_ACTION {
                if next == r.seq && self.mvs.contains_key(&r.seq) {
                    let actual = self.take();
                    log.real_for_pace = true;
                    log.highest_real = r.seq;
                    log.highest_action = r.before + u32::from(r.action.is_some());
                    return (actual, (actual == r.input()).then_some(r));
                }
                // A gap was played as guesses. The full missing slot has now
                // arrived rather than a bare watermark. Use it NOW, replacing
                // no real later input and never backdating it. The next
                // ordinary command stays queued for the next host tick.
                if r.action.is_some() {
                    self.actions.pop_front();
                }
                self.mvs.remove(&r.seq);
                if next == r.seq {
                    self.next = Some(next + 1);
                    self.missing = 0;
                }
                self.last_mv = r.input().mv;
                log.highest_real = r.seq;
                log.highest_action = r.before + u32::from(r.action.is_some());
                return (r.input(), Some(r));
            }
        }
        let first = self.actions.front().copied();
        let (mv_real, seq) = (self.mvs.contains_key(&next), next);
        let actual = self.take();
        log.real_for_pace = mv_real;
        if mv_real {
            log.highest_real = log.highest_real.max(seq);
        }
        if first.is_some_and(|f| f.seq + STALE_ACTION < seq) {
            log.complete = false;
        }
        if actual.action.is_some() {
            if actual.action_num != log.highest_action.saturating_add(1) {
                log.complete = false;
            }
            log.highest_action = actual.action_num;
        }
        (actual, None)
    }
}
