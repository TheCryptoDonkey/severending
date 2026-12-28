//! The fair sounds as it did before there were other places: what a fixed input
//! makes, bit for bit, as recorded on commit 7e5a220. Never record it again to make
//! a change pass.

use sev_audio::{Mood, Offline, Sfx, SR};

const RECORDED: u64 = 0x88c5_bd72_c36d_9f6d;

/// FNV-1a over the bits of every sample.
fn hash(h: &mut u64, data: &[f32]) {
    for s in data {
        for b in s.to_bits().to_le_bytes() {
            *h = (*h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

/// Every effect the fair has, every mood, ducks and volumes.
fn play() -> (u64, usize) {
    let old = &Sfx::ALL[..44];
    let moods = [
        Mood::Menu,
        Mood::Run { pressure: 0.1 },
        Mood::Run { pressure: 0.6 },
        Mood::Peril { pressure: 0.8 },
        Mood::Run { pressure: 1.0 },
        Mood::Results,
        Mood::Silent,
        Mood::Run { pressure: 0.3 },
    ];
    let mut a = Offline::new();
    let mut h = 0xcbf2_9ce4_8422_2325;
    let mut frames = 0;
    let mut n = 0usize;
    for (m, mood) in moods.into_iter().enumerate() {
        a.set_mood(mood);
        a.set_volumes(1.0 - 0.05 * m as f32, 1.0 - 0.03 * m as f32, 0.7);
        if m == 2 {
            a.duck(0.6, 3.0);
        }
        for tick in 0..900 {
            if tick % 7 == 0 {
                let s = old[n * 13 % old.len()];
                let pan = (n % 9) as f32 / 4.0 - 1.0;
                a.play(
                    s,
                    0.4 + (n % 5) as f32 * 0.2,
                    pan,
                    0.9 + (n % 3) as f32 * 0.1,
                );
                n += 1;
            }
            // A pile-up now and then, to reach the limiter and the voice cap.
            if tick % 400 == 100 {
                for &s in old {
                    a.play(s, 1.0, 0.0, 1.0);
                }
            }
            let out = a.render(1.0 / 60.0);
            frames += out.len() / 2;
            hash(&mut h, &out);
        }
    }
    (h, frames / SR as usize)
}

#[test]
fn the_fair_is_bit_for_bit_what_it_was() {
    let (h, seconds) = play();
    println!("{seconds} s of the fair: {h:#018x}");
    assert_eq!(h, RECORDED, "{h:#018x}");
}
