//! A samurai whom the rules have moved far in one tick, so that nobody is left in anybody, is drawn as going there and not as a jump. No longer than
//! that takes: what hits is where the rules have them.

use glam::Vec2;
use sev_sim::tune::FAR_ENOUGH;
use sev_sim::{MAX_PLAYERS, TICK_HZ};

/// Seconds in which they are drawn there.
pub const GOES: f32 = 0.1;

/// By how much each samurai is drawn beside the place where they are. Moments are in ticks.
#[derive(Clone, Copy, Default)]
pub struct Moved([Option<(f64, Vec2)>; MAX_PLAYERS]);

impl Moved {
    /// Samurai `k` was moved from one place to another, and is drawn setting out at this moment.
    pub fn begin(&mut self, k: usize, now: f64, from: Vec2, to: Vec2) {
        let still = self.by(k, now);
        if let Some(m) = self.0.get_mut(k) {
            if m.is_none_or(|m| m.0 != now) {
                *m = Some((now, from + still - to));
            }
        }
    }

    /// How far beside their place they are drawn at this moment.
    pub fn by(&self, k: usize, now: f64) -> Vec2 {
        let Some((since, off)) = self.0.get(k).copied().flatten() else {
            return Vec2::ZERO;
        };
        let gone = (now - since) as f32 / (GOES * TICK_HZ as f32);
        if (0.0..1.0).contains(&gone) {
            off * (1.0 - gone)
        } else {
            Vec2::ZERO
        }
    }
}

/// Whether somebody who went this fast at the most cannot have got so far by themselves, in so many seconds.
pub fn is_moved(from: Vec2, to: Vec2, fastest: f32, seconds: f32) -> bool {
    from.distance(to) > fastest * seconds + FAR_ENOUGH
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec2;

    #[test]
    fn whoever_was_moved_gets_there_in_a_tenth_of_a_second_and_without_a_jump() {
        let mut m = Moved::default();
        let (from, to) = (vec2(1.0, 0.0), vec2(2.2, 0.0));
        m.begin(1, 100.0, from, to);
        // Asked once more in the same moment it does not begin again.
        m.begin(1, 100.0, from, to);
        let at = |now: f64| to + m.by(1, now);
        assert!(at(100.0).distance(from) < 1e-6, "{}", at(100.0));
        let steps: Vec<f32> = (0..12)
            .map(|n| at(100.0 + n as f64).distance(at(101.0 + n as f64)))
            .collect();
        assert!(steps.iter().all(|s| *s < 0.21), "{steps:?}");
        assert!(at(103.0).distance(to) > 0.5 && at(106.0) == to && at(400.0) == to);
        assert_eq!(m.by(0, 101.0), Vec2::ZERO);
        // Moved again on the way: from where they are drawn.
        let before = at(102.0);
        m.begin(1, 102.0, to, vec2(2.2, 1.0));
        assert!((vec2(2.2, 1.0) + m.by(1, 102.0)).distance(before) < 1e-6);
    }
}
