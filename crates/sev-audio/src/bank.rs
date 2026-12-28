//! Every sample the mixer can play: recorded clips decoded from Ogg Vorbis, and
//! synthesised stand-ins for whatever has no recording.
//!
//! A bank is built on a background thread, then shared read-only with the callback.
//! Every sample has the same number in every bank, so a voice carries on across a
//! change of place; a bank holds only the sound of its place, the rest is empty.

use crate::clips;
use crate::dsp::{samples, SR};
use crate::sfx::{self, Rule};
use crate::{Place, Sfx};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

/// Block size of the loudness-ahead table used when choosing a voice to steal.
pub const ENV_BLOCK: usize = 1024;

/// An embedded recording: mono Ogg Vorbis at [`SR`], or at half of it.
pub struct Clip {
    pub name: &'static str,
    pub ogg: &'static [u8],
    /// Length once decoded; the codec pads the last packet.
    pub frames: u32,
    /// Stored at half of [`SR`], and doubled as it is decoded.
    pub half: bool,
}

/// An embedded loop. Its last `tail` frames carry on past the seam and are faded
/// into the start after decoding, so the join does not depend on the codec.
pub struct Loop {
    pub clip: Clip,
    pub tail: u32,
}

pub struct Sample {
    pub data: Vec<f32>,
    /// Per block: the loudest the sample will be from there to its end.
    pub ahead: Vec<f32>,
}

/// Lowest and highest MIDI note of each pitched instrument.
pub const KOTO: (i32, i32) = (38, 93);
pub const SHAMISEN: (i32, i32) = (50, 76);
pub const FLUTE: (i32, i32) = (62, 93);
pub const MARIMBA: (i32, i32) = (38, 93);
pub const FIDDLE: (i32, i32) = (52, 87);
pub const CHIME: (i32, i32) = (72, 98);
pub const LOWFLUTE: (i32, i32) = (50, 77);

/// Sounds that are loaded together.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pack {
    /// Heard everywhere, never freed.
    Core,
    /// The fair at night.
    Fair,
    /// What only the hugger and the drummer have: every place but the fair.
    Kinds,
    Bath,
    Train,
    Snow,
}

impl Pack {
    pub fn wanted(self, place: Place) -> bool {
        match self {
            Pack::Core => true,
            Pack::Fair => place == Place::Fair,
            Pack::Kinds => place != Place::Fair,
            Pack::Bath => place == Place::Bath,
            Pack::Train => place == Place::Train,
            Pack::Snow => place == Place::Snow,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Drum {
    Odaiko,
    Chu,
    Shime,
    Rim,
    BlockHi,
    BlockLo,
    Heart,
    /// The hand gong of a festival band, ringing and damped.
    Kane,
    Chiki,
    /// The bathhouse's wood blocks.
    TokHi,
    TokLo,
}

pub const DRUMS: [Drum; 11] = [
    Drum::Odaiko,
    Drum::Chu,
    Drum::Shime,
    Drum::Rim,
    Drum::BlockHi,
    Drum::BlockLo,
    Drum::Heart,
    Drum::Kane,
    Drum::Chiki,
    Drum::TokHi,
    Drum::TokLo,
];

/// One sample at one speed, and which note of which instrument that makes.
#[derive(Clone, Copy)]
pub struct Tone {
    pub id: u16,
    pub rate: f32,
    pub key: u16,
}

pub struct Bank {
    pub place: Place,
    pub samples: Vec<Arc<Sample>>,
    /// First sample and variant count per effect, in `Sfx::ALL` order.
    pub sfx: Vec<(u16, u8, Rule)>,
    koto: Vec<Tone>,
    shamisen: Vec<Tone>,
    flute: Vec<Tone>,
    marimba: Vec<Tone>,
    fiddle: Vec<Tone>,
    chime: Vec<Tone>,
    lowflute: Vec<Tone>,
    drums: [(u16, u8); DRUMS.len()],
    pub bell_lo: Tone,
    pub bell_hi: Tone,
    pub drone: u16,
    pub tremolo: u16,
    /// The fair at night: loops of different lengths, so the whole never repeats.
    pub fair: Vec<u16>,
    /// The one loop of another place.
    pub bed: Option<u16>,
}

/// How to make one sample. Planning is instant; the work is shared out.
enum Job {
    Clip(&'static Clip),
    Loop(&'static Loop),
    Effect(Sfx, u8),
    Synth(fn() -> Vec<f32>),
}

impl Job {
    /// Roughly how long it takes, in frames decoded.
    fn cost(&self) -> u32 {
        match self {
            Job::Clip(c) => c.frames,
            Job::Loop(l) => l.clip.frames,
            Job::Effect(..) | Job::Synth(_) => 480_000,
        }
    }

    fn run(&self) -> Vec<f32> {
        match self {
            Job::Clip(c) => decode(c).unwrap_or_default(),
            Job::Loop(l) => decode(&l.clip)
                .map(|d| close_loop(d, l.tail as usize))
                .unwrap_or_default(),
            Job::Effect(s, v) => sfx::build(*s, *v),
            Job::Synth(f) => f(),
        }
    }
}

/// Samples that keep their levels relative to each other.
struct Plan {
    jobs: Vec<Job>,
    groups: Vec<(Pack, std::ops::Range<usize>)>,
}

impl Plan {
    /// Add a group and return its first index.
    fn group(&mut self, pack: Pack, jobs: impl IntoIterator<Item = Job>) -> u16 {
        let first = self.jobs.len();
        self.jobs.extend(jobs);
        self.groups.push((pack, first..self.jobs.len()));
        first as u16
    }

    /// Make what `place` needs and `have` does not already hold.
    fn run(self, place: Place, have: &[Arc<Bank>], threads: usize) -> Vec<Arc<Sample>> {
        static EMPTY: OnceLock<Arc<Sample>> = OnceLock::new();
        let empty = EMPTY.get_or_init(|| Arc::new(Sample::new(Vec::new())));
        let mut out: Vec<Arc<Sample>> = vec![Arc::clone(empty); self.jobs.len()];
        let mut groups = Vec::new();
        let mut order = Vec::new();
        for (pack, g) in self.groups.iter().filter(|g| g.0.wanted(place)) {
            let held = have
                .iter()
                .find(|b| !g.is_empty() && !b.samples[g.start].data.is_empty());
            match held {
                Some(bank) => out[g.clone()].clone_from_slice(&bank.samples[g.clone()]),
                None => {
                    groups.push((*pack, g.clone()));
                    order.extend(g.clone());
                }
            }
        }
        // Longest first, so that no thread is left with a big one at the end.
        order.sort_by_key(|&i| std::cmp::Reverse(self.jobs[i].cost()));
        let next = AtomicUsize::new(0);
        let done: Vec<Mutex<Vec<f32>>> = self.jobs.iter().map(|_| Mutex::default()).collect();
        let work = || {
            while let Some((job, out)) = {
                order
                    .get(next.fetch_add(1, Relaxed))
                    .map(|&i| (&self.jobs[i], &done[i]))
            } {
                let data = job.run();
                if let Ok(mut slot) = out.lock() {
                    *slot = data;
                }
            }
        };
        std::thread::scope(|s| {
            for _ in 1..threads {
                // Without a helper this thread simply does more of the work.
                let _ = std::thread::Builder::new()
                    .name("sev-audio-decode".into())
                    .spawn_scoped(s, work);
            }
            work();
        });
        let mut data: Vec<Vec<f32>> = done
            .into_iter()
            .map(|m| m.into_inner().unwrap_or_default())
            .collect();
        for (_, g) in groups {
            let group = &mut data[g.clone()];
            let peak = group
                .iter()
                .flatten()
                .fold(1.0e-9f32, |m, s| m.max(s.abs()));
            for s in group.iter_mut().flatten() {
                *s /= peak;
            }
            for i in g {
                out[i] = Arc::new(Sample::new(std::mem::take(&mut data[i])));
            }
        }
        out
    }
}

impl Sample {
    fn new(data: Vec<f32>) -> Sample {
        let mut ahead: Vec<f32> = data
            .chunks(ENV_BLOCK)
            .map(|c| c.iter().fold(0.0f32, |m, s| m.max(s.abs())))
            .collect();
        for i in (1..ahead.len()).rev() {
            ahead[i - 1] = ahead[i - 1].max(ahead[i]);
        }
        Sample { data, ahead }
    }
}

/// Decode a clip to exactly its stated length.
pub fn decode(clip: &Clip) -> Option<Vec<f32>> {
    use lewton::inside_ogg::OggStreamReader;
    use lewton::samples::InterleavedSamples;
    let frames = clip.frames as usize / if clip.half { 2 } else { 1 };
    let mut out = Vec::with_capacity(frames + 4096);
    let mut read = || -> Result<(), lewton::VorbisError> {
        let mut r = OggStreamReader::new(std::io::Cursor::new(clip.ogg))?;
        while let Some(p) = r.read_dec_packet_generic::<InterleavedSamples<f32>>()? {
            out.extend_from_slice(&p.samples);
        }
        Ok(())
    };
    if let Err(e) = read() {
        log::warn!("sound {} would not decode ({e})", clip.name);
        return None;
    }
    out.resize(frames, 0.0);
    if clip.half {
        out = double(&out);
    }
    // The codec smears a sharp attack back to the first frame: start from nothing.
    for (i, s) in out.iter_mut().take(16).enumerate() {
        *s *= i as f32 / 16.0;
    }
    Some(out)
}

/// Twice the rate: each new sample from the eight either side of it, through a
/// windowed sinc.
fn double(d: &[f32]) -> Vec<f32> {
    const SIDE: usize = 8;
    let mut taps: [f32; SIDE] = std::array::from_fn(|i| {
        let x = i as f32 + 0.5;
        (PI * x).sin() / (PI * x) * (0.5 + 0.5 * (PI * x / SIDE as f32).cos())
    });
    let sum: f32 = taps.iter().sum();
    taps.iter_mut().for_each(|t| *t *= 0.5 / sum);
    let at = |i: usize| d.get(i).copied().unwrap_or(0.0);
    let mut out = Vec::with_capacity(d.len() * 2);
    for (i, &s) in d.iter().enumerate() {
        let mut between = 0.0;
        for (k, t) in taps.iter().enumerate() {
            between += t * (at(i.wrapping_sub(k)) + at(i + 1 + k));
        }
        out.push(s);
        out.push(between);
    }
    out
}

/// Fade the frames past the seam into the start, at constant power.
fn close_loop(mut data: Vec<f32>, tail: usize) -> Vec<f32> {
    let len = data.len().saturating_sub(tail);
    for i in 0..tail.min(len) {
        let x = i as f32 / tail as f32 * FRAC_PI_2;
        data[i] = data[i] * x.sin() + data[len + i] * x.cos();
    }
    data.truncate(len);
    data
}

/// Every clip in the binary, whatever it is for.
pub fn every_clip() -> impl Iterator<Item = &'static Clip> {
    let sfx = Sfx::ALL.into_iter().flat_map(clips::sfx);
    let drums = DRUMS.into_iter().flat_map(clips::drum);
    let notes = [
        clips::KOTO,
        clips::SHAMISEN,
        clips::FLUTE,
        clips::MARIMBA,
        clips::FIDDLE,
        clips::CHIME,
        clips::LOWFLUTE,
    ];
    sfx.chain(drums)
        .chain(notes.into_iter().flatten().map(|(_, c)| c))
        .chain([&clips::BELL_LO, &clips::BELL_HI])
        .chain(clips::FAIR.iter().map(|l| &l.clip))
        .chain([&clips::BATH_ROOM, &clips::TRAIN_RAILS, &clips::SNOW_WIND].map(|l| &l.clip))
}

/// The pitch classes the two modes use, relative to D.
fn used(midi: i32) -> bool {
    matches!((midi - 62).rem_euclid(12), 0 | 1 | 2 | 5 | 7 | 8 | 9)
}

/// Spread sparsely recorded notes over a range, each from its nearest neighbour.
fn spread(first: u16, roots: &[(i32, Clip)], range: (i32, i32), instrument: u16) -> Vec<Tone> {
    (range.0..=range.1)
        .map(|m| {
            let (i, root) = roots
                .iter()
                .enumerate()
                .min_by_key(|(_, r)| (r.0 - m).abs())
                .map_or((0, m), |(i, r)| (i, r.0));
            Tone {
                id: if used(m) { first + i as u16 } else { u16::MAX },
                rate: 2f32.powf((m - root) as f32 / 12.0),
                key: instrument << 8 | m as u16,
            }
        })
        .collect()
}

impl Bank {
    pub fn koto(&self, midi: i32) -> Option<Tone> {
        pick(&self.koto, midi, KOTO)
    }

    pub fn shamisen(&self, midi: i32) -> Option<Tone> {
        pick(&self.shamisen, midi, SHAMISEN)
    }

    pub fn flute(&self, midi: i32) -> Option<Tone> {
        pick(&self.flute, midi, FLUTE)
    }

    /// `turn` chooses among the recorded strokes.
    pub fn marimba(&self, midi: i32) -> Option<Tone> {
        pick(&self.marimba, midi, MARIMBA)
    }

    pub fn fiddle(&self, midi: i32) -> Option<Tone> {
        pick(&self.fiddle, midi, FIDDLE)
    }

    pub fn chime(&self, midi: i32) -> Option<Tone> {
        pick(&self.chime, midi, CHIME)
    }

    pub fn lowflute(&self, midi: i32) -> Option<Tone> {
        pick(&self.lowflute, midi, LOWFLUTE)
    }

    /// Whether a sample is in this bank.
    pub fn holds(&self, id: u16) -> bool {
        !self.samples[usize::from(id)].data.is_empty()
    }

    pub fn drum(&self, d: Drum, turn: u32) -> Tone {
        let (first, count) = self.drums[d as usize];
        Tone {
            id: first + (turn % u32::from(count.max(1))) as u16,
            rate: 1.0,
            key: 0x400 | d as u16,
        }
    }

    /// Bytes of sound held in memory.
    pub fn bytes(&self) -> usize {
        Bank::bytes_of([self])
    }

    /// Bytes held by several banks, counting what they share once.
    pub fn bytes_of<'a>(banks: impl IntoIterator<Item = &'a Bank>) -> usize {
        let mut seen = std::collections::HashSet::new();
        banks
            .into_iter()
            .flat_map(|b| &b.samples)
            .filter(|s| seen.insert(Arc::as_ptr(s)))
            .map(|s| std::mem::size_of_val(&s.data[..]) + std::mem::size_of_val(&s.ahead[..]))
            .sum()
    }

    /// The bank of one place. What `have` already holds is shared, not made again.
    pub fn load(place: Place, have: &[Arc<Bank>]) -> Bank {
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 6));
        Bank::load_on(place, have, threads)
    }

    pub fn load_on(place: Place, have: &[Arc<Bank>], threads: usize) -> Bank {
        let mut plan = Plan {
            jobs: Vec::with_capacity(500),
            groups: Vec::with_capacity(120),
        };
        let clips = |c: &'static [Clip]| c.iter().map(Job::Clip);
        let notes = |c: &'static [(i32, Clip)]| c.iter().map(|(_, c)| Job::Clip(c));

        let sfx = Sfx::ALL
            .into_iter()
            .map(|s| {
                let rule = sfx::rule_for(s);
                let pack = sfx::pack_of(s);
                let recorded = clips::sfx(s);
                if recorded.is_empty() {
                    let jobs = (0..rule.variants).map(|v| Job::Effect(s, v));
                    (plan.group(pack, jobs), rule.variants, rule)
                } else {
                    let first = plan.group(pack, clips(recorded));
                    (first, recorded.len() as u8, rule)
                }
            })
            .collect();

        let mut pitched = |pack, c: &'static [(i32, Clip)], range, key| {
            spread(plan.group(pack, notes(c)), c, range, key)
        };
        let koto = pitched(Pack::Core, clips::KOTO, KOTO, 1);
        let shamisen = pitched(Pack::Core, clips::SHAMISEN, SHAMISEN, 2);
        let flute = pitched(Pack::Core, clips::FLUTE, FLUTE, 3);
        let marimba = pitched(Pack::Bath, clips::MARIMBA, MARIMBA, 6);
        let fiddle = pitched(Pack::Train, clips::FIDDLE, FIDDLE, 7);
        let chime = pitched(Pack::Snow, clips::CHIME, CHIME, 8);
        let lowflute = pitched(Pack::Snow, clips::LOWFLUTE, LOWFLUTE, 9);
        let drums = DRUMS.map(|d| {
            let c = clips::drum(d);
            let pack = match d {
                Drum::TokHi | Drum::TokLo => Pack::Bath,
                _ => Pack::Core,
            };
            (plan.group(pack, clips(c)), c.len() as u8)
        });
        let mut bell = |c: &'static Clip, key: u16| Tone {
            id: plan.group(Pack::Core, [Job::Clip(c)]),
            rate: 1.0,
            key: 0x500 | key,
        };
        let bell_lo = bell(&clips::BELL_LO, 0);
        let bell_hi = bell(&clips::BELL_HI, 1);
        let drone = plan.group(Pack::Core, [Job::Synth(drone_loop)]);
        let tremolo = plan.group(Pack::Core, [Job::Synth(tremolo_loop)]);
        let fair = clips::FAIR
            .iter()
            .map(|l| plan.group(Pack::Fair, [Job::Loop(l)]))
            .collect();
        let beds = [
            (Place::Bath, Pack::Bath, &clips::BATH_ROOM),
            (Place::Train, Pack::Train, &clips::TRAIN_RAILS),
            (Place::Snow, Pack::Snow, &clips::SNOW_WIND),
        ];
        let mut bed = None;
        for (at, pack, l) in beds {
            let id = plan.group(pack, [Job::Loop(l)]);
            if at == place {
                bed = Some(id);
            }
        }

        Bank {
            place,
            samples: plan.run(place, have, threads),
            sfx,
            koto,
            shamisen,
            flute,
            marimba,
            fiddle,
            chime,
            lowflute,
            drums,
            bell_lo,
            bell_hi,
            drone,
            tremolo,
            fair,
            bed,
        }
    }
}

fn pick(table: &[Tone], midi: i32, range: (i32, i32)) -> Option<Tone> {
    // Fold out-of-range notes back by octaves so a phrase never drops one.
    let mut m = midi;
    while m < range.0 {
        m += 12;
    }
    while m > range.1 {
        m -= 12;
    }
    table
        .get((m - range.0) as usize)
        .copied()
        .filter(|t| t.id != u16::MAX)
}

/// Six seconds that join end to start: every partial completes whole cycles.
fn seamless(partials: &[(f32, f32, f32, f32)]) -> Vec<f32> {
    const LEN: f32 = 6.0;
    let n = samples(LEN);
    let snap = |f: f32| (f * LEN).round() / LEN;
    let mut out = vec![0.0f32; n];
    for &(f, amp, swell, depth) in partials {
        let (f, swell) = (snap(f), snap(swell));
        for (i, s) in out.iter_mut().enumerate() {
            let t = i as f64 / f64::from(SR);
            let ph = (f64::from(f) * t).fract() as f32 * TAU;
            let sw = (f64::from(swell) * t).fract() as f32 * TAU;
            *s += ph.sin() * amp * (1.0 - depth * (0.5 + 0.5 * sw.cos()));
        }
    }
    out
}

fn drone_loop() -> Vec<f32> {
    seamless(&[
        (73.42, 0.8, 0.17, 0.25),
        (73.83, 0.5, 0.33, 0.2),
        (110.0, 0.45, 0.33, 0.6),
        (146.83, 0.4, 0.5, 0.5),
        (220.0, 0.12, 0.67, 0.8),
        (293.66, 0.07, 0.83, 0.9),
    ])
}

fn tremolo_loop() -> Vec<f32> {
    seamless(&[
        (1_174.66, 0.5, 11.0, 0.85),
        (1_244.51, 0.28, 10.5, 0.85),
        (1_760.0, 0.16, 11.5, 0.9),
        (2_349.32, 0.05, 11.0, 0.9),
    ])
}
