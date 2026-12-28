//! Angles and collision against the fair's bounds, blocks, posts, barriers and fallen stalls.

use crate::arena::{Arena, Barrier, Block, Ground, Pool, StallSpot};
use crate::tune;
use glam::{vec2, Vec2};
use std::f32::consts::{PI, TAU};

/// Unit ground vector for a yaw: yaw 0 faces +Z.
pub fn dir(yaw: f32) -> Vec2 {
    vec2(yaw.sin(), yaw.cos())
}

/// The left-hand side of a character facing `yaw`.
pub fn left(yaw: f32) -> Vec2 {
    vec2(yaw.cos(), -yaw.sin())
}

pub fn yaw_of(d: Vec2) -> f32 {
    d.x.atan2(d.y)
}

/// Wraps to [-PI, PI).
pub fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

pub fn turn_towards(from: f32, to: f32, max: f32) -> f32 {
    wrap(from + wrap(to - from).clamp(-max, max))
}

pub(crate) fn rect_distance(p: Vec2, min: Vec2, max: Vec2) -> f32 {
    p.distance(p.clamp(min, max))
}

/// Pushes a circle out of a rectangle. Returns true if it moved.
fn push_rect(p: &mut Vec2, r: f32, min: Vec2, max: Vec2) -> bool {
    let c = p.clamp(min, max);
    let d = *p - c;
    let len2 = d.length_squared();
    if len2 >= r * r {
        return false;
    }
    if len2 > 1e-10 {
        *p = c + d / len2.sqrt() * r;
    } else {
        let pen = [p.x - min.x, max.x - p.x, p.y - min.y, max.y - p.y];
        let mut best = 0;
        for i in 1..4 {
            if pen[i] < pen[best] {
                best = i;
            }
        }
        match best {
            0 => p.x = min.x - r,
            1 => p.x = max.x + r,
            2 => p.y = min.y - r,
            _ => p.y = max.y + r,
        }
    }
    true
}

fn push_circle(p: &mut Vec2, r: f32, centre: Vec2, radius: f32) -> bool {
    let d = *p - centre;
    let want = r + radius;
    let len2 = d.length_squared();
    if len2 >= want * want {
        return false;
    }
    let n = if len2 > 1e-10 { d / len2.sqrt() } else { Vec2::X };
    *p = centre + n * want;
    true
}

/// Keeps a circle inside the rounded-rectangle bounds.
fn clamp_bounds(arena: &Arena, p: &mut Vec2, r: f32) {
    let b = &arena.bounds;
    let cr = b.corner_radius;
    let inner_min = b.min + Vec2::splat(cr);
    let inner_max = b.max - Vec2::splat(cr);
    let c = p.clamp(inner_min, inner_max);
    if c.x != p.x && c.y != p.y {
        let d = *p - c;
        let lim = cr - r;
        if d.length_squared() > lim * lim {
            *p = c + d.normalize_or_zero() * lim;
        }
    } else {
        *p = p.clamp(b.min + Vec2::splat(r), b.max - Vec2::splat(r));
    }
}

/// True if a circle here overlaps no block or post and lies within the bounds.
pub fn is_free(arena: &Arena, p: Vec2, r: f32) -> bool {
    is_free_but(arena, p, r, false)
}

/// The same with the stalls that lie across their gaps as solid as everything else.
pub(crate) fn is_free_on(ground: Ground, p: Vec2, r: f32) -> bool {
    is_free(ground.arena, p, r) && ground.fallen_stalls().all(|s| rect_distance(p, s.min, s.max) >= r - 1e-3)
}

/// The same with the water left out: for whoever is on the way out of it.
pub(crate) fn is_free_over_water(arena: &Arena, p: Vec2, r: f32) -> bool {
    is_free_but(arena, p, r, true)
}

/// The pool under this spot, if any.
pub(crate) fn pool_at(arena: &Arena, p: Vec2) -> Option<&Pool> {
    arena.pools.iter().find(|o| p.cmpgt(o.min).all() && p.cmplt(o.max).all())
}

/// Whether a block is water.
fn is_water(arena: &Arena, b: &Block) -> bool {
    arena.pools.iter().any(|o| o.min == b.min && o.max == b.max)
}

/// With `wet`, the water does not count: for what is thrown over it or lies in it.
fn is_free_but(arena: &Arena, p: Vec2, r: f32, wet: bool) -> bool {
    let mut q = p;
    clamp_bounds(arena, &mut q, r);
    let clear = |pos: Vec2, radius: f32| p.distance(pos) >= r + radius - 1e-3;
    q.distance_squared(p) < 1e-6
        && arena.blocks.iter().all(|b| (wet && is_water(arena, b)) || rect_distance(p, b.min, b.max) >= r - 1e-3)
        && arena.posts.iter().all(|o| clear(o.pos, o.radius))
        && arena.stalls.iter().all(|s| clear(s.post, s.radius))
}

/// The most that a stall pushes anyone in one tick. Whoever walks into it is stopped dead; whoever it lands on, or who comes down on top of
/// it, slides clear in a few ticks instead of jumping.
pub const EASE: f32 = 0.25;

/// So many steps of 5 cm along it are tried on the way off a stall.
const SIDESTEPS: i32 = 20;

/// The shortest way off a stall for a circle that overlaps it.
pub(crate) fn way_off(arena: &Arena, s: &StallSpot, p: Vec2, r: f32) -> Option<Vec2> {
    legs_off(arena, s, p, r).map(|[along, across]| along + across)
}

/// That way as it can be gone past the corner of a wall: so far along the stall first, then straight off it.
fn legs_off(arena: &Arena, s: &StallSpot, p: Vec2, r: f32) -> Option<[Vec2; 2]> {
    let d = p - p.clamp(s.min, s.max);
    let len = d.length();
    if len >= r {
        return None;
    }
    if len > 1e-4 && is_free(arena, p + d / len * (r - len), r) {
        return Some([Vec2::ZERO, d / len * (r - len)]);
    }
    // On top of it: across, because its ends are against walls and its own post. On one side or the other, whichever is nearer, with the steps along it
    // that it takes where a wall is in the way.
    let (lo, hi) = (s.min - p - r, s.max - p + r);
    let upright = s.max.x - s.min.x < s.max.y - s.min.y;
    let (along, ways) = if upright { (Vec2::Y, [vec2(lo.x, 0.0), vec2(hi.x, 0.0)]) } else { (Vec2::X, [vec2(0.0, lo.y), vec2(0.0, hi.y)]) };
    let beside = |across: Vec2| {
        let mut steps = (0..=SIDESTEPS).flat_map(|k| [0.05, -0.05].map(|step| along * (step * k as f32)));
        steps.find(|&w| is_free(arena, p + w + across, r)).map(|w| [w, across])
    };
    let long = |w: &[Vec2; 2]| w[0].length() + w[1].length();
    let [one, other] = ways.map(beside);
    let nearest = || if ways[1].length_squared() < ways[0].length_squared() { ways[1] } else { ways[0] };
    match (one, other) {
        (Some(a), Some(b)) => Some(if long(&b) < long(&a) { b } else { a }),
        (a, b) => a.or(b).or_else(|| Some([Vec2::ZERO, nearest()])),
    }
}

/// The shortest way out of the stall that a circle here is partly in, if it is in one by more than touching it.
pub(crate) fn way_out(ground: Ground, p: Vec2, r: f32) -> Option<Vec2> {
    ground.fallen_stalls().find_map(|s| way_off(ground.arena, s, p, r)).filter(|w| w.length_squared() > 1e-6)
}

/// Resolves a circle against the arena alone. With `barriers`, barriers are solid too.
pub fn collide(arena: &Arena, start: Vec2, r: f32, barriers: bool) -> Vec2 {
    collide_on(Ground::clear(arena), start, r, barriers, false)
}

/// Resolves a circle against everything solid at this moment. With `stalls`, those lying across their gaps are.
pub fn collide_on(ground: Ground, start: Vec2, r: f32, barriers: bool, stalls: bool) -> Vec2 {
    resolve(ground, start, r, barriers, stalls, false)
}

/// As [`collide_on`], but over the water: a loose piece in the air may come down in it.
pub(crate) fn collide_wet(ground: Ground, start: Vec2, r: f32, stalls: bool) -> Vec2 {
    resolve(ground, start, r, false, stalls, true)
}

fn resolve(ground: Ground, start: Vec2, r: f32, barriers: bool, stalls: bool, wet: bool) -> Vec2 {
    let arena = ground.arena;
    let mut p = if start.is_finite() { start } else { Vec2::ZERO };
    let mut solid = Ground { fallen: if stalls { ground.fallen } else { 0 }, ..ground };
    if solid.fallen_stalls().any(|s| rect_distance(p, s.min, s.max) < r) {
        // Out of the walls first: the way off is chosen by what is free.
        p = collide(arena, p, r, barriers);
    }
    for (i, s) in arena.stalls.iter().enumerate() {
        if solid.fallen >> i & 1 == 1 {
            if let Some([along, across]) = legs_off(arena, s, p, r).filter(|w| (w[0] + w[1]).length_squared() > EASE * EASE) {
                let first = along.clamp_length_max(EASE);
                p += first + across.clamp_length_max(EASE - first.length());
                solid.fallen &= !(1 << i);
            }
        }
    }
    for _ in 0..4 {
        let mut moved = false;
        for b in &arena.blocks {
            if !(wet && is_water(arena, b)) {
                moved |= push_rect(&mut p, r, b.min, b.max);
            }
        }
        for o in &arena.posts {
            moved |= push_circle(&mut p, r, o.pos, o.radius);
        }
        for s in &arena.stalls {
            moved |= push_circle(&mut p, r, s.post, s.radius);
        }
        if barriers {
            for b in &arena.barriers {
                moved |= push_rect(&mut p, r, b.min, b.max);
            }
        }
        for s in solid.fallen_stalls() {
            moved |= push_rect(&mut p, r, s.min, s.max);
        }
        clamp_bounds(arena, &mut p, r);
        if !moved {
            return p;
        }
    }
    let free = |p: Vec2| is_free_but(arena, p, r, wet) && solid.fallen_stalls().all(|s| rect_distance(p, s.min, s.max) >= r - 1e-3);
    if free(p) {
        return p;
    }
    // Last resort: the nearest free point on widening rings.
    for ring in 1..40 {
        for k in 0..16 {
            let q = p + dir(k as f32 * TAU / 16.0) * (ring as f32 * 0.25);
            if free(q) {
                return q;
            }
        }
    }
    p
}

/// The barrier within `pad` of a samurai at `p`, if any.
pub(crate) fn barrier_near(arena: &Arena, p: Vec2, pad: f32) -> Option<(usize, &Barrier)> {
    arena.barriers.iter().enumerate().find(|(_, b)| rect_distance(p, b.min, b.max) <= tune::SAMURAI_RADIUS + pad)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaw_zero_faces_plus_z_with_left_at_plus_x() {
        assert!(dir(0.0).distance(Vec2::Y) < 1e-6);
        assert!(left(0.0).distance(Vec2::X) < 1e-6);
        assert!((yaw_of(Vec2::X) - PI / 2.0).abs() < 1e-6);
        assert!((wrap(3.0 * PI / 2.0) + PI / 2.0).abs() < 1e-5);
    }

    /// Pushing into a corner must not trap anyone: steering away gives full speed again.
    #[test]
    fn corners_do_not_wedge() {
        let arena = Arena::fair();
        // Where two shop walls meet inwards, and a rounded corner of the bounds.
        for (start, into) in [(vec2(-6.0, -6.0), vec2(-1.0, -1.0)), (vec2(20.0, 13.0), vec2(1.0, 1.0))] {
            let mut p = start;
            let step = tune::RUN_SPEED * crate::types::DT;
            for _ in 0..120 {
                p = collide(arena, p + into.normalize() * step, tune::SAMURAI_RADIUS, true);
                assert!(is_free(arena, p, tune::SAMURAI_RADIUS - 0.01), "{p}");
            }
            let stuck = p;
            for _ in 0..30 {
                p = collide(arena, p - into.normalize() * step, tune::SAMURAI_RADIUS, true);
            }
            assert!(p.distance(stuck) > 30.0 * step * 0.95, "{stuck} to {p}");
        }
    }

    /// Whoever a stall comes down on slides out by the shortest way, wherever they stood in its gap and however big they are: on the side they are on, also
    /// next to a wall, where that takes a step along it. Over to the other side only from its very middle, where that is shorter.
    #[test]
    fn whoever_is_under_a_stall_slides_out_by_the_shortest_way() {
        let (mut told, mut slowest, mut over) = (0, 0, 0);
        for place in [crate::Place::Fair, crate::Place::Bath] {
            let arena = Arena::of(place);
            for (n, s) in arena.stalls.iter().enumerate() {
                let ground = Ground { fallen: 1 << n, ..Ground::clear(arena) };
                let across = if s.max.x - s.min.x < s.max.y - s.min.y { Vec2::X } else { Vec2::Y };
                let off = |p: Vec2| (p - (s.min + s.max) * 0.5).dot(across);
                let half = (s.max - s.min).dot(across) * 0.5;
                for r in [tune::RADIUS_LEG, tune::RADIUS_LEGS, tune::RADIUS_BODY] {
                    let (from, size) = (s.min - r, s.max - s.min + 2.0 * r);
                    for k in 0..80 * 40 {
                        let start = from + size * vec2((k % 80) as f32 + 0.5, (k / 80) as f32 + 0.5) / vec2(80.0, 40.0);
                        if !is_free(arena, start, r) || off(start).abs() < 0.005 {
                            continue;
                        }
                        let (mut p, mut ticks) = (start, 0);
                        while !is_free_on(ground, p, r) && ticks < 60 {
                            p = collide_on(ground, p, r, false, true);
                            ticks += 1;
                        }
                        (told, slowest) = (told + 1, slowest.max(ticks));
                        // How far along it one has to go for a way out on this side, 1 to 1 or -1.
                        let along = |side: f32| {
                            let out = start + across * (side * (half + r + 1e-3) - off(start));
                            let step = |k: i32| (Vec2::ONE - across) * (k as f32 * 0.01);
                            (0..=100)
                                .find(|k| is_free(arena, out + step(*k), r) || is_free(arena, out - step(*k), r))
                                .map_or(9.0, |k| k as f32 * 0.01)
                        };
                        let own = off(start).signum();
                        // In steps of 5 cm.
                        let shorter = along(own) - off(start).abs() > along(-own) + off(start).abs() - 0.06;
                        let same = off(p) * own > 0.0;
                        over += !same as usize;
                        assert!(is_free_on(ground, p, r) && (same || shorter), "{} from {start} to {p} in {ticks}, {r} m", s.id);
                    }
                }
            }
        }
        println!("{told} places, out in {slowest} ticks at the most, {over} times on the other side as that was shorter");
        assert!(told > 5000 && slowest <= 5 && over * 50 < told, "{told} {slowest} {over}");
    }
}
