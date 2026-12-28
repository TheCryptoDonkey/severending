//! Breadth-first flow fields on a half-metre grid, and a spatial hash for separation.

use crate::arena::{Arena, Ground};
use crate::geom;
use crate::tune::*;
use glam::{vec2, Vec2};

const UNREACHED: u16 = u16::MAX;
/// A cell is open if its middle is at least this far from anything solid.
const CLEAR: f32 = 0.2;

#[derive(Clone, Debug)]
pub struct Grid {
    w: usize,
    h: usize,
    min: Vec2,
    blocked: Vec<bool>,
    /// At least `BACK_OFF_CLEAR` from anything solid.
    roomy: Vec<bool>,
}

impl Grid {
    /// Barriers are walkable: wholes climb them and small pieces pass under. So is every stall, until [`Grid::block_stalls`].
    pub fn new(arena: &Arena) -> Grid {
        let min = arena.bounds.min;
        let size = arena.bounds.max - min;
        let w = (size.x / NAV_CELL).ceil() as usize;
        let h = (size.y / NAV_CELL).ceil() as usize;
        let centre = |i: usize| min + vec2((i % w) as f32 + 0.5, (i / w) as f32 + 0.5) * NAV_CELL;
        let blocked = (0..w * h).map(|i| !geom::is_free(arena, centre(i), CLEAR)).collect();
        let roomy = (0..w * h).map(|i| geom::is_free(arena, centre(i), BACK_OFF_CLEAR)).collect();
        Grid { w, h, min, blocked, roomy }
    }

    /// Makes this the copy of `open` that big pieces see: closed wherever a stall lies.
    pub fn block_stalls(&mut self, open: &Grid, ground: Ground) {
        self.blocked.clone_from(&open.blocked);
        for s in ground.fallen_stalls() {
            let (x0, y0) = self.cell(s.min - CLEAR);
            let (x1, y1) = self.cell(s.max + CLEAR);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    if geom::rect_distance(self.centre(x, y), s.min, s.max) < CLEAR {
                        self.blocked[y * self.w + x] = true;
                    }
                }
            }
        }
    }

    fn cell(&self, p: Vec2) -> (usize, usize) {
        let q = (p - self.min) / NAV_CELL;
        ((q.x.max(0.0) as usize).min(self.w - 1), (q.y.max(0.0) as usize).min(self.h - 1))
    }

    fn centre(&self, x: usize, y: usize) -> Vec2 {
        self.min + vec2(x as f32 + 0.5, y as f32 + 0.5) * NAV_CELL
    }

    pub fn walkable(&self, p: Vec2) -> bool {
        let (x, y) = self.cell(p);
        !self.blocked[y * self.w + x]
    }

    /// Whether a straight walk between two points stays clear of blocks.
    pub fn line_clear(&self, a: Vec2, b: Vec2) -> bool {
        let n = (a.distance(b) / 0.4).ceil().max(1.0) as usize;
        (1..n).all(|i| self.walkable(a.lerp(b, i as f32 / n as f32)))
    }

    /// Nearest walkable cell to a point.
    fn seed(&self, p: Vec2) -> usize {
        let (cx, cy) = self.cell(p);
        for r in 0..8isize {
            for dy in -r..=r {
                for dx in -r..=r {
                    let (x, y) = (cx as isize + dx, cy as isize + dy);
                    if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
                        let i = y as usize * self.w + x as usize;
                        if !self.blocked[i] {
                            return i;
                        }
                    }
                }
            }
        }
        cy * self.w + cx
    }

    /// A field for this grid with all the room it will ever need, and no way anywhere yet.
    pub fn field(&self) -> Field {
        let mut field = Field::default();
        self.clear(&mut field);
        field
    }

    /// Fills `field` with step distances to `goal`.
    pub fn flood(&self, goal: Vec2, field: &mut Field) {
        self.clear(field);
        let start = self.seed(goal);
        field.dist[start] = 0;
        field.queue.push(start as u32);
        self.spread(field, |_| false, usize::MAX);
    }

    /// Fills `field` with step distances to `goal` by ways that lead past none that is `shut`, as far as it takes to get there from `from`. Whether
    /// one can.
    pub fn flood_to(&self, goal: Vec2, from: Vec2, shut: impl Fn(Vec2) -> bool, field: &mut Field) -> bool {
        self.clear(field);
        let (start, end) = (self.seed(goal), self.seed(from));
        field.dist[start] = 0;
        field.queue.push(start as u32);
        self.spread(field, |i| shut(self.centre(i % self.w, i / self.w)), end);
        field.dist[end] != UNREACHED
    }

    /// Fills `field` with step distances to the nearest spot with some room round it that is `out`, by ways that lead past none that is `shut`.
    pub fn flood_out(&self, out: impl Fn(Vec2) -> bool, shut: impl Fn(Vec2) -> bool, field: &mut Field) {
        self.clear(field);
        for i in 0..self.w * self.h {
            if self.roomy[i] && !self.blocked[i] && out(self.centre(i % self.w, i / self.w)) {
                field.dist[i] = 0;
                field.queue.push(i as u32);
            }
        }
        self.spread(field, |i| shut(self.centre(i % self.w, i / self.w)), usize::MAX);
    }

    fn clear(&self, field: &mut Field) {
        field.dist.clear();
        field.dist.resize(self.w * self.h, UNREACHED);
        field.queue.clear();
        field.queue.reserve(self.w * self.h);
    }

    /// On from those in the queue, until it is the turn of `until`.
    fn spread(&self, field: &mut Field, shut: impl Fn(usize) -> bool, until: usize) {
        let mut head = 0;
        while head < field.queue.len() {
            let i = field.queue[head] as usize;
            head += 1;
            if i == until {
                break;
            }
            let next = field.dist[i] + 1;
            let (x, y) = (i % self.w, i / self.w);
            let around =
                [(x > 0, i.wrapping_sub(1)), (x + 1 < self.w, i + 1), (y > 0, i.wrapping_sub(self.w)), (y + 1 < self.h, i + self.w)];
            for (ok, j) in around {
                if ok && !self.blocked[j] && field.dist[j] == UNREACHED && !shut(j) {
                    field.dist[j] = next;
                    field.queue.push(j as u32);
                }
            }
        }
    }

    pub fn reachable(&self, field: &Field, p: Vec2) -> bool {
        let i = self.seed(p);
        field.dist.get(i).is_some_and(|&d| d != UNREACHED)
    }

    /// Where the way downhill from `p` ends, or `None` if there is none.
    pub fn end_of(&self, field: &Field, p: Vec2) -> Option<Vec2> {
        let (x, y) = self.cell(p);
        let mut i = y * self.w + x;
        let mut left = *field.dist.get(i).filter(|&&d| d != UNREACHED)?;
        while left > 0 {
            let (x, y) = (i % self.w, i / self.w);
            let around =
                [(x > 0, i.wrapping_sub(1)), (x + 1 < self.w, i + 1), (y > 0, i.wrapping_sub(self.w)), (y + 1 < self.h, i + self.w)];
            i = around.into_iter().find(|&(ok, j)| ok && field.dist[j] < left)?.1;
            left = field.dist[i];
        }
        Some(self.centre(i % self.w, i / self.w))
    }

    /// Unit direction downhill from `p`, or `None` with no field.
    pub fn downhill(&self, field: &Field, p: Vec2) -> Option<Vec2> {
        if field.dist.is_empty() {
            return None;
        }
        let (x, y) = self.cell(p);
        let here = field.dist[y * self.w + x];
        let mut best: Option<(u16, f32, Vec2)> = None;
        for dy in -1..=1isize {
            for dx in -1..=1isize {
                let (nx, ny) = (x as isize + dx, y as isize + dy);
                if (dx == 0 && dy == 0) || nx < 0 || ny < 0 || nx as usize >= self.w || ny as usize >= self.h {
                    continue;
                }
                let (nx, ny) = (nx as usize, ny as usize);
                // No cutting across a blocked corner.
                if dx != 0 && dy != 0 && (self.blocked[y * self.w + nx] || self.blocked[ny * self.w + x]) {
                    continue;
                }
                let d = field.dist[ny * self.w + nx];
                if d == UNREACHED || d >= here {
                    continue;
                }
                let step = self.centre(nx, ny) - p;
                let len = step.length();
                if best.is_none_or(|(bd, bl, _)| d < bd || (d == bd && len < bl)) {
                    best = Some((d, len, step / len.max(1e-6)));
                }
            }
        }
        best.map(|b| b.2)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Field {
    dist: Vec<u16>,
    queue: Vec<u32>,
}

const HASH_CELL: f32 = 1.0;
const NONE: u32 = u32::MAX;

/// Linked lists of piece indices per metre cell, rebuilt each tick without allocating.
#[derive(Clone, Debug, Default)]
pub struct Hash {
    w: usize,
    h: usize,
    head: Vec<u32>,
    next: Vec<u32>,
}

impl Hash {
    pub fn for_so_many(points: usize) -> Hash {
        Hash { next: Vec::with_capacity(points), ..Hash::default() }
    }

    fn cell(&self, p: Vec2, min: Vec2) -> (usize, usize) {
        let q = (p - min) / HASH_CELL;
        ((q.x.max(0.0) as usize).min(self.w - 1), (q.y.max(0.0) as usize).min(self.h - 1))
    }

    pub fn build(&mut self, arena: &Arena, points: impl Iterator<Item = Vec2>) {
        let size = arena.bounds.max - arena.bounds.min;
        self.w = (size.x / HASH_CELL).ceil() as usize;
        self.h = (size.y / HASH_CELL).ceil() as usize;
        self.head.clear();
        self.head.resize(self.w * self.h, NONE);
        self.next.clear();
        for (i, p) in points.enumerate() {
            let (x, y) = self.cell(p, arena.bounds.min);
            self.next.push(self.head[y * self.w + x]);
            self.head[y * self.w + x] = i as u32;
        }
    }

    /// Calls `f` for every index in the nine cells around `p`.
    pub fn near(&self, arena: &Arena, p: Vec2, mut f: impl FnMut(usize)) {
        let (x, y) = self.cell(p, arena.bounds.min);
        for cy in y.saturating_sub(1)..(y + 2).min(self.h) {
            for cx in x.saturating_sub(1)..(x + 2).min(self.w) {
                let mut i = self.head[cy * self.w + cx];
                while i != NONE {
                    f(i as usize);
                    i = self.next[i as usize];
                }
            }
        }
    }
}
