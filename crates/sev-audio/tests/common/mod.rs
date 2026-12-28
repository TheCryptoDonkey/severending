//! Shared by the tests.

#![allow(dead_code)]

use sev_audio::{Offline, Place, Sfx};

/// The first place an effect is heard in.
pub fn home(sfx: Sfx) -> Place {
    Place::ALL
        .into_iter()
        .find(|&p| !Offline::at(p).variants(sfx).is_empty())
        .unwrap_or_else(|| panic!("{sfx:?} is in no place"))
}

/// The loudest tenth of a second, weighted as the ear hears it (ITU-R BS.1770's two
/// filters), in dB. What check_places.py calls loudness.
pub fn loudness(d: &[f32]) -> f32 {
    let mut x: Vec<f64> = d.iter().map(|&s| f64::from(s)).collect();
    // A short sound still fills its window.
    x.resize(x.len().max(4_800), 0.0);
    for (b, a) in [
        (
            [
                1.535_124_859_586_97,
                -2.691_696_189_406_38,
                1.198_392_810_852_85,
            ],
            [-1.690_659_293_182_41, 0.732_480_774_215_85],
        ),
        (
            [1.0, -2.0, 1.0],
            [-1.990_047_454_833_98, 0.990_072_250_366_21],
        ),
    ] {
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        for s in &mut x {
            let y = b[0] * *s + b[1] * x1 + b[2] * x2 - a[0] * y1 - a[1] * y2;
            (x2, x1, y2, y1) = (x1, *s, y1, y);
            *s = y;
        }
    }
    let square: Vec<f64> = x.iter().map(|s| s * s).collect();
    let mut sum: f64 = square[..4_800].iter().sum();
    let mut best = sum;
    for i in 4_800..square.len() {
        sum += square[i] - square[i - 4_800];
        best = best.max(sum);
    }
    (-0.691 + 10.0 * (best / 4_800.0).max(1e-12).log10()) as f32
}

/// How loud an effect's loudest variant is as the game plays it at gain 1.
pub fn played(sfx: Sfx) -> f32 {
    Offline::at(home(sfx))
        .variants(sfx)
        .into_iter()
        .map(loudness)
        .fold(f32::MIN, f32::max)
        + 20.0 * Offline::level(sfx).log10()
}
