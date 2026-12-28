//! Stalls: cut through the post, fall across a gap, lie there for a while and are heaved back up.

use crate::arena::Ground;
use crate::cut::radius_of;
use crate::geom;
use crate::tune::*;
use crate::types::*;
use crate::Sim;

/// Too big to get under a fallen stall.
pub(crate) fn is_big(shape: Shape) -> bool {
    matches!(shape, Shape::Whole | Shape::Upper | Shape::Legs | Shape::Leg)
}

impl Sim {
    /// What is solid right now.
    pub(crate) fn ground(&self) -> Ground<'static> {
        self.world.ground()
    }

    pub(crate) fn step_stalls(&mut self) {
        for i in 0..self.arena.stalls.len() {
            let was = self.world.stalls[i];
            let now = was.next();
            self.world.stalls[i] = now;
            match (was, now) {
                (Stall::Falling { .. }, Stall::Down { .. }) => {
                    self.events.push(Event::StallDown { stall: i as u8 });
                    self.land_on_pieces(i);
                }
                (Stall::Down { .. }, Stall::Rising { .. }) => self.events.push(Event::StallUp { stall: i as u8 }),
                _ => {}
            }
        }
    }

    pub(crate) fn cut_stall(&mut self, player: usize, i: usize) {
        self.world.stalls[i] = Stall::Falling { t: 0.0 };
        self.swings[player].landed = true;
        self.events.push(Event::StallCut { player: player as u8, stall: i as u8 });
    }

    /// Everything the stall comes down on goes over and out. Nobody is hurt: collision slides the samurai clear.
    fn land_on_pieces(&mut self, i: usize) {
        let tick = self.world.tick;
        let spot = &self.arena.stalls[i];
        for (p, extra) in self.world.pieces.iter_mut().zip(&mut self.extra) {
            let r = radius_of(p.shape);
            let reach = if is_big(p.shape) { r } else { 0.0 };
            if geom::rect_distance(p.pos, spot.min, spot.max) > reach || matches!(p.mind, Mind::Arrive { .. }) || crate::mind::out_of_it(p)
            {
                continue;
            }
            let way = geom::way_off(self.arena, spot, p.pos, r).unwrap_or_default();
            p.vel = way.normalize_or_zero() * STALL_SHOVE;
            p.vy = STALL_POP;
            p.mind = if p.shape == Shape::Whole {
                Mind::Tripped { t: 0.0, total: TRIP_TIME }
            } else {
                Mind::Tumble { t: 0.0, total: SPLIT_TUMBLE }
            };
            extra.drive = 0.0;
            extra.hit_at = tick;
        }
    }
}
