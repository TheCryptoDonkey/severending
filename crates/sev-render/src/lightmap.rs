//! The lantern light map, baked once on the CPU: warm irradiance over the floor with soft shadows from
//! the blockers, and contact darkening in alpha.

use crate::Lantern;
use glam::{Vec2, Vec3};

pub const WIDTH: u32 = 256;
pub const HEIGHT: u32 = 192;
const WARM: Vec3 = Vec3::new(1.0, 0.62, 0.28);
/// Half size of a lantern as a light source: what softens the shadow edges.
const SOURCE: f32 = 0.55;
const SAMPLES: usize = 9;

pub struct LightMap {
    /// World xz of the first texel's outer corner.
    pub min: Vec2,
    pub size: Vec2,
    /// Row major, `WIDTH x HEIGHT`: rgb irradiance, a ambient visibility.
    pub texels: Vec<[f32; 4]>,
}

impl LightMap {
    /// Bilinear sample at a world xz.
    pub fn sample(&self, at: Vec2) -> [f32; 4] {
        let uv = (at - self.min) / self.size;
        let x = (uv.x * WIDTH as f32 - 0.5).clamp(0.0, (WIDTH - 1) as f32);
        let y = (uv.y * HEIGHT as f32 - 0.5).clamp(0.0, (HEIGHT - 1) as f32);
        let (x0, y0) = (x as u32, y as u32);
        let (x1, y1) = ((x0 + 1).min(WIDTH - 1), (y0 + 1).min(HEIGHT - 1));
        let (fx, fy) = (x.fract(), y.fract());
        let t = |x: u32, y: u32| self.texels[(y * WIDTH + x) as usize];
        std::array::from_fn(|c| {
            let a = t(x0, y0)[c] * (1.0 - fx) + t(x1, y0)[c] * fx;
            let b = t(x0, y1)[c] * (1.0 - fx) + t(x1, y1)[c] * fx;
            a * (1.0 - fy) + b * fy
        })
    }
}

/// Half extents of the play area, judged from where the lanterns and blockers are.
pub fn play_extent(lanterns: &[Lantern], blockers: &[(Vec2, Vec2, f32)]) -> Vec2 {
    let mut ext = Vec2::ZERO;
    for l in lanterns {
        ext = ext.max(Vec2::new(l.pos.x, l.pos.z).abs());
    }
    for (min, max, _) in blockers {
        ext = ext.max(min.abs()).max(max.abs());
    }
    if ext.x < 4.0 || ext.y < 4.0 {
        Vec2::new(24.0, 17.0)
    } else {
        ext
    }
}

/// Where the segment from `from` to `to` enters the box, as a fraction of its length.
fn entry(from: Vec2, to: Vec2, min: Vec2, max: Vec2) -> Option<f32> {
    let d = to - from;
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for axis in 0..2 {
        if d[axis].abs() < 1e-6 {
            if from[axis] < min[axis] || from[axis] > max[axis] {
                return None;
            }
        } else {
            let a = (min[axis] - from[axis]) / d[axis];
            let b = (max[axis] - from[axis]) / d[axis];
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
    }
    (t0 <= t1).then_some(t0)
}

pub fn bake(lanterns: &[Lantern], blockers: &[(Vec2, Vec2, f32)]) -> LightMap {
    let ext = play_extent(lanterns, blockers) + Vec2::splat(4.0);
    let min = -ext;
    let size = ext * 2.0;
    let mut texels = vec![[0.0; 4]; (WIDTH * HEIGHT) as usize];
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let p = min
                + size
                    * Vec2::new(
                        (x as f32 + 0.5) / WIDTH as f32,
                        (y as f32 + 0.5) / HEIGHT as f32,
                    );
            let mut sum = Vec3::ZERO;
            for l in lanterns {
                let centre = Vec2::new(l.pos.x, l.pos.z);
                let d = p.distance(centre) / l.radius.max(0.01);
                if d >= 1.0 {
                    continue;
                }
                // A broad pool with a brighter heart.
                let pool = (1.0 - d * d).powi(2);
                let heart = (1.0 - (d * 2.2).min(1.0)).powi(2);
                let mut seen = 0.0;
                for s in 0..SAMPLES {
                    let offset = if s == 0 {
                        Vec2::ZERO
                    } else {
                        let a = (s - 1) as f32 / (SAMPLES - 1) as f32 * std::f32::consts::TAU;
                        Vec2::new(a.cos(), a.sin()) * SOURCE
                    };
                    let target = centre + offset;
                    let blocked = blockers.iter().any(|&(bmin, bmax, h)| {
                        // Surfaces on a blocker are not shadowed by it.
                        let inside = p.cmpge(bmin).all() && p.cmple(bmax).all();
                        h > 0.01
                            && !inside
                            && entry(p, target, bmin, bmax).is_some_and(|t| t * l.pos.y < h)
                    });
                    if !blocked {
                        seen += 1.0;
                    }
                }
                let visibility = seen / SAMPLES as f32;
                sum +=
                    WARM * l.intensity * (pool * 0.95 + heart * 0.45) * (0.12 + 0.88 * visibility);
            }
            // Compress overlaps so clustered lanterns never burn out.
            sum /= 1.0 + sum.max_element() * 0.28;
            let mut ao = 1.0f32;
            for &(bmin, bmax, h) in blockers {
                if h <= 0.01 {
                    continue;
                }
                let d = (bmin - p).max(p - bmax).max(Vec2::ZERO).length();
                let reach = (h * 0.45).clamp(0.3, 1.4);
                if d < reach {
                    let k = 1.0 - d / reach;
                    ao = ao.min(1.0 - 0.45 * k * k);
                }
            }
            texels[(y * WIDTH + x) as usize] = [sum.x, sum.y, sum.z, ao];
        }
    }
    LightMap { min, size, texels }
}

/// IEEE half precision, rounding to nearest; enough for non-negative irradiance.
pub fn to_half(v: f32) -> u16 {
    let bits = v.clamp(0.0, 60000.0).to_bits();
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    if exp <= 0 {
        return 0;
    }
    let half = ((exp as u32) << 10) | ((bits >> 13) & 0x3ff);
    (half + ((bits >> 12) & 1)) as u16
}
