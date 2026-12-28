//! Small offline synthesis toolkit. Everything here runs while the sound bank is
//! built, never in the audio callback.

use std::f32::consts::TAU;

/// The rate the bank and mixer run at. The output layer converts if the device differs.
pub const SR: f32 = 48_000.0;

/// Sample count for a duration.
pub fn samples(seconds: f32) -> usize {
    (seconds * SR) as usize
}

/// xorshift64*: small, seedable and good enough for noise and variation.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        // splitmix64, so neighbouring seeds give unrelated streams.
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Rng((z ^ (z >> 31)) | 1)
    }

    pub fn next_u32(&mut self) -> u32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u32
    }

    /// 0..1.
    pub fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }

    /// -1..1.
    pub fn bi(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

/// Topology-preserving state variable filter; safe to sweep.
#[derive(Clone, Copy, Default)]
pub struct Svf {
    a: f32,
    b: f32,
}

/// One step's two outputs.
pub struct Bands {
    pub low: f32,
    pub band: f32,
}

impl Svf {
    pub fn run(&mut self, x: f32, cutoff: f32, q: f32) -> Bands {
        let g = (std::f32::consts::PI * cutoff.clamp(10.0, SR * 0.45) / SR).tan();
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        let v1 = a1 * (self.a + g * (x - self.b));
        let v2 = self.b + g * v1;
        self.a = 2.0 * v1 - self.a;
        self.b = 2.0 * v2 - self.b;
        // Band output is scaled to unity gain at the centre.
        Bands {
            low: v2,
            band: v1 * k,
        }
    }
}

/// Piecewise linear envelope through `(seconds, value)` points.
pub fn env(t: f32, points: &[(f32, f32)]) -> f32 {
    if t <= points[0].0 {
        return points[0].1;
    }
    for w in points.windows(2) {
        let ((t0, v0), (t1, v1)) = (w[0], w[1]);
        if t < t1 {
            return v0 + (v1 - v0) * (t - t0) / (t1 - t0).max(1e-6);
        }
    }
    points[points.len() - 1].1
}

/// A buffer under construction.
pub struct Buf(pub Vec<f32>);

impl Buf {
    pub fn new(seconds: f32) -> Buf {
        Buf(vec![0.0; samples(seconds)])
    }

    /// Add `f(t)` from `at` seconds for `len` seconds (`t` counts from `at`).
    pub fn add(&mut self, at: f32, len: f32, mut f: impl FnMut(f32) -> f32) {
        let start = samples(at);
        let end = (start + samples(len)).min(self.0.len());
        for i in start..end {
            self.0[i] += f((i - start) as f32 / SR);
        }
    }

    /// A struck resonance: a sine that decays by 60 dB over `t60` seconds.
    pub fn partial(&mut self, at: f32, freq: f32, t60: f32, amp: f32) {
        let k = 6.9 / t60;
        let w = TAU * freq / SR;
        let mut n = 0.0f32;
        let attack = 0.0008;
        self.add(at, t60 * 1.1, |t| {
            let s = (w * n).sin() * (-k * t).exp() * (t / attack).min(1.0);
            n += 1.0;
            s * amp
        });
    }

    /// A sine gliding from `f0` to `f1` (time constant `glide`), decaying over `t60`.
    pub fn thump(&mut self, at: f32, f0: f32, f1: f32, glide: f32, t60: f32, amp: f32) {
        let k = 6.9 / t60;
        let mut ph = 0.0f32;
        self.add(at, t60 * 1.1, |t| {
            let f = f1 + (f0 - f1) * (-t / glide).exp();
            ph += TAU * f / SR;
            ph.sin() * (-k * t).exp() * (t / 0.0015).min(1.0) * amp
        });
    }

    /// Band-passed noise burst with its own decay.
    pub fn burst(&mut self, at: f32, freq: f32, q: f32, t60: f32, amp: f32, rng: &mut Rng) {
        let k = 6.9 / t60;
        let mut f = Svf::default();
        self.add(at, t60 * 1.1, |t| {
            f.run(rng.bi(), freq, q).band * (-k * t).exp() * (t / 0.0006).min(1.0) * amp
        });
    }

    /// Noise through a swept band-pass, shaped by an envelope: air moving.
    pub fn whoosh(
        &mut self,
        at: f32,
        freq: &[(f32, f32)],
        level: &[(f32, f32)],
        q: f32,
        amp: f32,
        rng: &mut Rng,
    ) {
        let len = level[level.len() - 1].0;
        let (mut a, mut b) = (Svf::default(), Svf::default());
        self.add(at, len, |t| {
            let x = a.run(rng.bi(), env(t, freq), q).band;
            let y = b.run(x, env(t, freq) * 1.15, q).band;
            let e = env(t, level);
            y * e * e * amp
        });
    }

    /// Gentle low-pass over the whole buffer.
    pub fn lowpass(&mut self, cutoff: f32) {
        let mut f = Svf::default();
        for s in &mut self.0 {
            *s = f.run(*s, cutoff, 0.7).low;
        }
    }

    /// Warm saturation: rounds peaks and adds body. `drive` above 1 is stronger.
    pub fn saturate(&mut self, drive: f32) {
        let p = self.peak().max(1e-9);
        for s in &mut self.0 {
            *s = (*s / p * drive).tanh();
        }
    }

    pub fn peak(&self) -> f32 {
        self.0.iter().fold(0.0f32, |m, s| m.max(s.abs()))
    }

    /// Remove DC and subsonics, de-click both ends and normalise the peak to 1.
    pub fn finish(mut self) -> Vec<f32> {
        let r = 1.0 - TAU * 30.0 / SR;
        let (mut x1, mut y1) = (0.0, 0.0);
        for s in &mut self.0 {
            let y = *s - x1 + r * y1;
            x1 = *s;
            y1 = y;
            *s = y;
        }
        let n = self.0.len();
        let head = samples(0.001).min(n);
        for i in 0..head {
            self.0[i] *= i as f32 / head as f32;
        }
        let tail = (n / 5).min(samples(0.04)).max(1);
        for i in 0..tail {
            let g = i as f32 / tail as f32;
            self.0[n - 1 - i] *= g * g;
        }
        let p = self.peak().max(1e-9);
        for s in &mut self.0 {
            *s /= p;
        }
        self.0
    }
}

/// Karplus-Strong plucked string.
///
/// `bright` (0..1) is how much treble the excitation keeps, `t60` the ring time,
/// `buzz` adds the rattle of a shamisen's lowest string.
pub fn pluck(freq: f32, t60: f32, bright: f32, buzz: f32, seconds: f32, rng: &mut Rng) -> Buf {
    // The loop filter delays by half a sample; the all-pass supplies the fraction.
    let period = SR / freq - 0.5;
    let n = (period.floor() as usize).max(2);
    let frac = period - n as f32;
    let c = (1.0 - frac) / (1.0 + frac);
    let mut line: Vec<f32> = (0..n).map(|_| rng.bi()).collect();
    let mut lp = 0.0;
    for s in &mut line {
        lp += (*s - lp) * bright;
        *s = lp;
    }
    // Pick position: a comb at about a seventh of the string.
    let pick = (n / 7).max(1);
    let orig = line.clone();
    for i in 0..n {
        line[i] = orig[i] - orig[(i + n - pick) % n];
    }
    let mean = line.iter().sum::<f32>() / n as f32;
    line.iter_mut().for_each(|s| *s -= mean);

    let g = 0.001f32.powf(1.0 / (t60 * freq));
    let mut out = Buf::new(seconds);
    let (mut idx, mut prev, mut apx, mut apy) = (0usize, 0.0f32, 0.0f32, 0.0f32);
    for s in out.0.iter_mut() {
        let x = line[idx];
        let avg = 0.5 * (x + prev) * g;
        prev = x;
        let y = c * avg + apx - c * apy;
        apx = avg;
        apy = y;
        line[idx] = y;
        idx = (idx + 1) % n;
        *s = x + buzz * (x * x * x.signum() - x * 0.2).clamp(-0.5, 0.5);
    }
    out
}
