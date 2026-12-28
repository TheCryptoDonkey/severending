//! The way from one place to another round whatever nobody can go over: for a samurai who is drawn somewhere else than where the host has them, and may
//! not be drawn going through a wall.

use glam::{vec2, Vec2};
use sev_sim::geom::is_free;
use sev_sim::tune::SAMURAI_RADIUS;
use sev_sim::Arena;

/// A samurai's middle stays this far from a wall on the way. Less than where they can stand: at a corner that is no further off to either side.
const CLEAR: f32 = 0.24;
/// Corners are passed a little outside, so that rounding does not put them in the wall.
const PAST: f32 = 0.01;

#[derive(Clone, Copy)]
struct Wall {
    min: Vec2,
    max: Vec2,
}

impl Wall {
    fn holds(&self, p: Vec2) -> bool {
        p.cmpgt(self.min).all() && p.cmplt(self.max).all()
    }

    /// Whether some of the way between the two is inside.
    fn is_between(&self, a: Vec2, b: Vec2) -> bool {
        let (mut from, mut to) = (0.0f32, 1.0f32);
        for i in 0..2 {
            let (at, way) = (a[i], b[i] - a[i]);
            if way.abs() < 1e-6 {
                if at <= self.min[i] || at >= self.max[i] {
                    return false;
                }
                continue;
            }
            let (x, y) = ((self.min[i] - at) / way, (self.max[i] - at) / way);
            (from, to) = (from.max(x.min(y)), to.min(x.max(y)));
        }
        to - from > 1e-5
    }

    fn corners(&self) -> [Vec2; 4] {
        let (a, b) = (self.min - PAST, self.max + PAST);
        [a, vec2(b.x, a.y), b, vec2(a.x, b.y)]
    }
}

/// Everything too high to be gone over, wider by what a samurai keeps off it.
fn walls(arena: &Arena) -> Vec<Wall> {
    let blocks = arena.blocks.iter().map(|b| Wall {
        min: b.min - CLEAR,
        max: b.max + CLEAR,
    });
    // As wide as nobody can stand, whatever side they come from.
    let post = |at: Vec2, radius: f32| {
        let half = (radius + SAMURAI_RADIUS) * std::f32::consts::FRAC_1_SQRT_2 - PAST;
        Wall {
            min: at - half,
            max: at + half,
        }
    };
    let posts = arena.posts.iter().map(|p| post(p.pos, p.radius));
    let stalls = arena.stalls.iter().map(|s| post(s.post, s.radius));
    blocks.chain(posts).chain(stalls).collect()
}

/// Whether a way leads over something, or begins on it. `near`: also if it only comes as near as nobody can stand.
pub fn leads_over((min, max): (Vec2, Vec2), near: bool, from: Vec2, way: &[Vec2]) -> bool {
    let wide = if near { CLEAR } else { 0.0 };
    let wall = Wall {
        min: min - wide,
        max: max + wide,
    };
    let starts = std::iter::once(&from).chain(way);
    wall.holds(from) || starts.zip(way).any(|(a, b)| wall.is_between(*a, *b))
}

/// The corners of the shortest way round everything, and its end. Straight there if that is free, or if there is no way at all.
pub fn way_round(arena: &Arena, from: Vec2, to: Vec2) -> Vec<Vec2> {
    let walls = walls(arena);
    let is_open = |a: Vec2, b: Vec2| !walls.iter().any(|w| w.is_between(a, b));
    let is_in = |p: Vec2| walls.iter().any(|w| w.holds(p));
    if is_open(from, to) || is_in(from) || is_in(to) {
        return vec![to];
    }
    let mut spots = vec![from, to];
    // Of those outside, and of those in a gap too narrow, there is nothing to be had.
    let corners = walls.iter().flat_map(Wall::corners);
    spots.extend(corners.filter(|p| !is_in(*p) && is_free(arena, *p, CLEAR / 2.0)));
    // How far it is to each, from which other one, and whether that is settled.
    let mut far = vec![(f32::MAX, 0usize, false); spots.len()];
    far[0].0 = 0.0;
    loop {
        let open = (0..spots.len()).filter(|i| !far[*i].2 && far[*i].0 < f32::MAX);
        let guess = |i: &usize| far[*i].0 + spots[*i].distance(to);
        let Some(i) = open.min_by(|a, b| guess(a).total_cmp(&guess(b))) else {
            return vec![to];
        };
        if i == 1 {
            break;
        }
        far[i].2 = true;
        for k in 1..spots.len() {
            let there = far[i].0 + spots[i].distance(spots[k]);
            if !far[k].2 && there < far[k].0 && is_open(spots[i], spots[k]) {
                (far[k].0, far[k].1) = (there, i);
            }
        }
    }
    let mut way = vec![to];
    let mut at = far[1].1;
    while at != 0 {
        way.push(spots[at]);
        at = far[at].1;
    }
    way.reverse();
    way
}

#[cfg(test)]
mod tests {
    use super::*;
    use sev_sim::geom::collide;
    use sev_sim::Place;

    /// From anywhere a samurai can stand to anywhere near by, in every place: there is a way, and it is in no wall.
    #[test]
    fn there_is_a_way_round_everything_everywhere() {
        let mut dice = crate::tests::net::Dice(9);
        let mut longest = 0.0f32;
        for place in Place::ALL {
            let arena = Arena::of(place);
            let size = arena.bounds.max - arena.bounds.min;
            let mut round = 0;
            for _ in 0..3000 {
                let mut some = |min: Vec2, size: Vec2| {
                    let at = min + size * vec2(dice.unit() as f32, dice.unit() as f32);
                    collide(arena, at, SAMURAI_RADIUS, false)
                };
                let from = some(arena.bounds.min, size);
                let to = some(from - 2.5, Vec2::splat(5.0));
                // What begins outside the bounds may be left in something at their edge.
                if ![from, to].iter().all(|p| is_free(arena, *p, 0.3)) {
                    continue;
                }
                let way = way_round(arena, from, to);
                assert_eq!(*way.last().unwrap(), to);
                round += (way.len() > 1) as u32;
                let mut at = from;
                let mut gone = 0.0;
                for next in way {
                    let steps = (at.distance(next) / 0.05).ceil().max(1.0) as u32;
                    for k in 0..=steps {
                        let p = at.lerp(next, k as f32 / steps as f32);
                        assert!(
                            is_free(arena, p, 0.05),
                            "{place:?}: {p} from {from} to {to}"
                        );
                    }
                    gone += at.distance(next);
                    at = next;
                }
                longest = longest.max(gone);
            }
            println!("{place:?}: {round} of 3000 go round something");
            assert!(round > 20);
        }
        println!("the longest way {longest:.1} m");
    }

    #[test]
    fn nobody_is_held_up_who_is_said_to_be_in_a_wall() {
        let arena = Arena::fair();
        let (inside, outside) = (vec2(-16.0, -7.0), vec2(0.0, 0.0));
        assert_eq!(way_round(arena, outside, inside), [inside]);
        assert_eq!(way_round(arena, inside, outside), [outside]);
    }
}
