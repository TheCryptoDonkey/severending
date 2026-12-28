//! The gentle beginning that somebody alone has in endless, and so in the Try-out.

use crate::director::secs;
use crate::tune::*;
use crate::types::*;
use crate::Sim;

impl Sim {
    /// One Shuffler, then a Sprinter, then more of both.
    pub(crate) fn script_gently(&mut self) {
        for (t, kind) in GENTLE_OPENING {
            let t = t + self.rng.range(-OPENING_JITTER, OPENING_JITTER);
            self.director.script.push((secs(t), kind, None));
        }
        self.director.next_arrival = secs(GENTLE_STEADY_FROM);
    }

    /// Somebody alone in the first two minutes of endless: they come slower, and nobody comes in answer to the way it is played.
    pub(crate) fn gentle(&self) -> bool {
        let endless = matches!(self.config.scenario, Scenario::Run | Scenario::Tryout);
        endless && self.config.players <= 1 && self.world.tick < secs(GENTLE)
    }
}
