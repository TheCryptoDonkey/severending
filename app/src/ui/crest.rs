//! Eight crests, told apart by shape first and colour second.

use super::{poly, Palette};
use egui::{pos2, vec2, Color32, Painter, Pos2, Stroke};

pub const COLOURS: [Color32; 8] = [
    Color32::from_rgb(0xff, 0x5a, 0x3c),
    Color32::from_rgb(0x2f, 0xd9, 0xc8),
    Color32::from_rgb(0xff, 0xc2, 0x47),
    Color32::from_rgb(0xa8, 0xf0, 0x4a),
    Color32::from_rgb(0xc4, 0x8c, 0xff),
    Color32::from_rgb(0xff, 0x7a, 0xb6),
    Color32::from_rgb(0x6d, 0xa8, 0xff),
    Color32::from_rgb(0xf6, 0xef, 0xd8),
];

/// A crest on a round badge of radius `r`, ringed in `ring`.
pub fn badge(p: &Painter, c: Pos2, r: f32, crest: u8, ring: Color32) {
    p.circle_filled(c + vec2(0.0, r * 0.1), r, Color32::from_black_alpha(90));
    p.circle_filled(c, r, Palette::INK);
    p.circle_stroke(c, r - r * 0.07, Stroke::new(r * 0.13, ring));
    emblem(
        p,
        c,
        r * 0.62,
        crest,
        COLOURS[crest as usize % 8],
        Palette::INK,
    );
}

/// Just the shape, fitting a circle of radius `r`; `hole` paints its cut-outs.
pub fn emblem(p: &Painter, c: Pos2, r: f32, crest: u8, col: Color32, hole: Color32) {
    let at = |x: f32, y: f32| pos2(c.x + x * r, c.y + y * r);
    let tri = |a: Pos2, b: Pos2, d: Pos2| poly(p, vec![a, b, d], col);
    let ring = |n: usize, rad: f32, rot: f32| {
        (0..n)
            .map(|i| {
                let a = rot + i as f32 / n as f32 * std::f32::consts::TAU;
                at(a.cos() * rad, a.sin() * rad)
            })
            .collect::<Vec<_>>()
    };
    match crest % 8 {
        // Rising sun.
        0 => {
            p.circle_filled(c, r * 0.48, col);
            for i in 0..8 {
                let a = i as f32 / 8.0 * std::f32::consts::TAU;
                let d = vec2(a.cos(), a.sin());
                let n = vec2(-d.y, d.x);
                tri(
                    c + d * r,
                    c + d * r * 0.6 + n * r * 0.17,
                    c + d * r * 0.6 - n * r * 0.17,
                );
            }
        }
        // Crescent.
        1 => {
            p.circle_filled(c, r * 0.9, col);
            p.circle_filled(at(0.0, -0.38), r * 0.72, hole);
        }
        // Three peaks.
        2 => {
            tri(at(-1.0, 0.6), at(-0.45, -0.3), at(0.1, 0.6));
            tri(at(-0.1, 0.6), at(0.55, -0.35), at(1.0, 0.6));
            tri(at(-0.6, 0.6), at(0.05, -0.8), at(0.7, 0.6));
        }
        // Diamond.
        3 => {
            poly(p, ring(4, 1.0, 0.0), col);
            poly(p, ring(4, 0.4, 0.0), hole);
        }
        // Star.
        4 => {
            let outer = ring(5, 1.0, -std::f32::consts::FRAC_PI_2);
            let inner = ring(
                5,
                0.45,
                -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI / 5.0,
            );
            poly(p, inner.clone(), col);
            for i in 0..5 {
                tri(outer[i], inner[i], inner[(i + 4) % 5]);
            }
        }
        // Well frame.
        5 => {
            for v in [-0.42, 0.42] {
                p.line_segment([at(v, -0.85), at(v, 0.85)], Stroke::new(r * 0.26, col));
                p.line_segment([at(-0.85, v), at(0.85, v)], Stroke::new(r * 0.26, col));
            }
        }
        // Twin blades.
        6 => {
            poly(
                p,
                vec![
                    at(-0.95, 0.65),
                    at(0.55, -0.9),
                    at(0.8, -0.65),
                    at(-0.7, 0.9),
                ],
                col,
            );
            poly(
                p,
                vec![
                    at(0.95, 0.65),
                    at(-0.55, -0.9),
                    at(-0.8, -0.65),
                    at(0.7, 0.9),
                ],
                col,
            );
        }
        // Flame.
        _ => {
            poly(
                p,
                vec![
                    at(0.0, -1.0),
                    at(0.62, 0.0),
                    at(0.6, 0.45),
                    at(0.3, 0.85),
                    at(-0.3, 0.85),
                    at(-0.6, 0.45),
                    at(-0.55, 0.05),
                    at(-0.32, -0.28),
                ],
                col,
            );
            poly(
                p,
                vec![
                    at(0.02, -0.05),
                    at(0.28, 0.45),
                    at(0.0, 0.7),
                    at(-0.28, 0.45),
                ],
                hole,
            );
        }
    }
}

/// A seat's own sign, the one on its helmet: crescent moon, antlers, a fan of sun rays, a hare's ears.
pub fn seat_emblem(p: &Painter, c: Pos2, r: f32, seat: usize, col: Color32, hole: Color32) {
    let at = |x: f32, y: f32| pos2(c.x + x * r, c.y + y * r);
    let limb = |a: Pos2, b: Pos2, w: f32| {
        p.line_segment([a, b], Stroke::new(r * w, col));
        p.circle_filled(b, r * w * 0.5, col);
    };
    match seat % 4 {
        0 => emblem(p, c, r, 1, col, hole),
        1 => {
            for s in [-1.0, 1.0] {
                limb(at(s * 0.12, 0.9), at(s * 0.45, 0.15), 0.24);
                limb(at(s * 0.45, 0.15), at(s * 0.62, -0.85), 0.22);
                limb(at(s * 0.45, 0.15), at(s * 0.98, -0.25), 0.2);
                limb(at(s * 0.56, -0.4), at(s * 0.14, -0.72), 0.18);
            }
        }
        2 => {
            let hub = at(0.0, 0.55);
            for i in 0..7 {
                let a = (-180.0 + i as f32 * 30.0_f32).to_radians();
                let d = vec2(a.cos(), a.sin());
                let n = vec2(-d.y, d.x);
                poly(
                    p,
                    vec![
                        hub + d * r * 0.42 + n * r * 0.04,
                        hub + d * r * 1.28 + n * r * 0.17,
                        hub + d * r * 1.28 - n * r * 0.17,
                        hub + d * r * 0.42 - n * r * 0.04,
                    ],
                    col,
                );
            }
            poly(
                p,
                (0..=10)
                    .map(|i| {
                        let a = std::f32::consts::PI * (1.0 + i as f32 / 10.0);
                        hub + vec2(a.cos(), a.sin()) * r * 0.34
                    })
                    .collect(),
                col,
            );
        }
        _ => {
            for s in [-1.0_f32, 1.0] {
                let ear = |w: f32, h: f32| -> Vec<Pos2> {
                    let mid = at(s * 0.5, -0.14);
                    let up = vec2(s * 0.32, -0.95);
                    let side = vec2(-up.y, up.x);
                    (0..24)
                        .map(|i| {
                            let a = i as f32 / 24.0 * std::f32::consts::TAU;
                            mid + up * a.sin() * r * h + side * a.cos() * r * w
                        })
                        .collect()
                };
                poly(p, ear(0.23, 0.9), col);
                poly(p, ear(0.07, 0.55), hole);
            }
            p.circle_filled(at(0.0, 0.66), r * 0.34, col);
        }
    }
}

/// A seat's ring: solid, dashed, double or dotted.
pub fn seat_ring(p: &Painter, c: Pos2, r: f32, seat: usize, col: Color32, width: f32) {
    let circle = |r: f32| -> Vec<Pos2> {
        (0..=64)
            .map(|i| {
                let a = i as f32 / 64.0 * std::f32::consts::TAU;
                c + vec2(a.cos(), a.sin()) * r
            })
            .collect()
    };
    match seat % 4 {
        0 => {
            p.circle_stroke(c, r, Stroke::new(width, col));
        }
        1 => {
            let dash = std::f32::consts::TAU * r / 9.0;
            p.extend(egui::Shape::dashed_line(
                &circle(r),
                Stroke::new(width, col),
                dash * 0.66,
                dash * 0.34,
            ));
        }
        2 => {
            p.circle_stroke(c, r + width * 0.35, Stroke::new(width * 0.55, col));
            p.circle_stroke(c, r - width * 0.95, Stroke::new(width * 0.55, col));
        }
        _ => {
            let n = (std::f32::consts::TAU * r / (width * 2.1)).round().max(8.0);
            for i in 0..n as u32 {
                let a = i as f32 / n * std::f32::consts::TAU;
                p.circle_filled(c + vec2(a.cos(), a.sin()) * r, width * 0.66, col);
            }
        }
    }
}

/// A seat's sign on a round badge in its colour and ring.
pub fn seat_badge(p: &Painter, c: Pos2, r: f32, seat: usize, col: Color32) {
    p.circle_filled(c + vec2(0.0, r * 0.1), r, Color32::from_black_alpha(90));
    p.circle_filled(c, r, Palette::INK);
    seat_ring(p, c, r - r * 0.09, seat, col, (r * 0.13).max(2.0));
    seat_emblem(p, c, r * 0.56, seat, col, Palette::INK);
}
