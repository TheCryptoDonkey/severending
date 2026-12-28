//! The real-time side: voices, the reverb and the master chain.
//!
//! Nothing here allocates, blocks or logs once an [`Engine`] exists.

use crate::bank::{Bank, Pack, ENV_BLOCK};
use crate::dsp::{Rng, SR};
use crate::music::{split, Kind, Sequencer};
use crate::sfx::{louder_to_warn, pack_of, too_low_to_warn, Rule};
use crate::{Mood, Place, Sfx};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, Weak};

/// Most effect voices sounding at once.
pub const MAX_VOICES: usize = 32;
/// Extra slots in which stolen voices fade out without a click.
const GHOSTS: usize = 34;
const MUSIC_VOICES: usize = 64;
const QUEUE: usize = 256;
/// So many warnings of one effect may sound at once. As long as there are fewer none of them makes room for another.
const WARNINGS: usize = 8;
/// A warning has been heard after this long, and half of itself.
const HEARD: f32 = 0.2;
/// Blows that come within this long of each other come equally soon: then the fainter warning gives way.
const AS_SOON: f32 = 0.1;
/// One picture. Warnings are asked for once in each, so of two blows less than half of this apart it is only rounding that makes one the sooner.
const PICTURE: f32 = 1.0 / 60.0;
/// Frames rendered between looks at the controls.
const BLOCK: usize = 128;
/// Loops that make up the fair at night.
const FAIR: usize = 3;
const BED_GLIDE: f32 = 0.000_08;
/// The fair opens and closes over about two seconds.
const FAIR_GLIDE: f32 = 0.000_03;
/// Overall level of the music against the effects.
const MUSIC_TRIM: f32 = 0.47;
/// The fair at full volume, water, insects and wind: under the quietest music, never
/// competing with a cue.
const FAIR_TRIM: [f32; FAIR] = [0.09, 0.06, 0.17];
/// The one loop of the bathhouse, the train and the snow, as loud as the fair's three.
const BED_TRIM: [f32; 4] = [0.0, BATH_TRIM, TRAIN_TRIM, SNOW_TRIM];
const BATH_TRIM: f32 = 0.25;
const TRAIN_TRIM: f32 = 0.25;
const SNOW_TRIM: f32 = 0.17;
/// An old place is gone in this long.
const LEAVE: f32 = 0.6;
/// The rails and the night train's music: 352 sixteenths at 132 beats a minute
/// are exactly the 40 s of the loop.
const RAIL_FRAMES: u64 = 1_920_000;
const RAIL_STEPS: u64 = 352;
/// No sample ever leaves louder than this (about -1.5 dBFS).
const CEILING: f32 = 0.84;
const KNEE: f32 = 0.62;

#[derive(Clone, Copy)]
pub enum Cmd {
    Play {
        sfx: Sfx,
        gain: f32,
        pan: f32,
        pitch: f32,
        /// It says that a blow is coming in so many seconds, and goes before everything that does not.
        warns: Option<f32>,
    },
    Duck {
        amount: f32,
        seconds: f32,
    },
}

struct Float(AtomicU32);

impl Float {
    fn new(v: f32) -> Float {
        Float(AtomicU32::new(v.to_bits()))
    }
    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed);
    }
}

/// What the game thread tells the audio thread.
pub struct Shared {
    queue: Mutex<Vec<Cmd>>,
    mood: AtomicU32,
    pressure: Float,
    music: Float,
    effects: Float,
    background: Float,
    pub suspended: AtomicBool,
    /// Drop whatever effects were sounding (set on resume).
    pub flush: AtomicBool,
    /// Counts rendered blocks, so a dead device can be noticed.
    pub beats: AtomicU64,
    place: AtomicU32,
    /// A bank on its way to the audio thread.
    mail: Mutex<Option<Arc<Bank>>>,
    /// A bank the audio thread has finished with, to be freed elsewhere.
    trash: Mutex<Option<Arc<Bank>>>,
    /// One load at a time, and the banks that may still be alive to share from.
    made: Mutex<Vec<Weak<Bank>>>,
}

const KINDS: [Kind; 5] = [
    Kind::Silent,
    Kind::Menu,
    Kind::Run,
    Kind::Peril,
    Kind::Results,
];

impl Shared {
    pub fn new() -> Shared {
        Shared {
            queue: Mutex::new(Vec::with_capacity(QUEUE)),
            mood: AtomicU32::new(0),
            pressure: Float::new(0.0),
            music: Float::new(1.0),
            effects: Float::new(1.0),
            background: Float::new(1.0),
            suspended: AtomicBool::new(false),
            flush: AtomicBool::new(false),
            beats: AtomicU64::new(0),
            place: AtomicU32::new(0),
            mail: Mutex::new(None),
            trash: Mutex::new(None),
            made: Mutex::new(Vec::new()),
        }
    }

    /// Say where we are. True if that is somewhere else than before.
    pub fn set_place(&self, place: Place) -> bool {
        self.place.swap(place as u32, Relaxed) != place as u32
    }

    fn place(&self) -> Place {
        Place::ALL[self.place.load(Relaxed) as usize % Place::ALL.len()]
    }

    /// Leave a bank for the audio thread, in place of any it has not collected.
    pub fn post(&self, bank: Arc<Bank>) {
        if let Ok(mut made) = self.made.lock() {
            made.push(Arc::downgrade(&bank));
        }
        if let Ok(mut mail) = self.mail.lock() {
            *mail = Some(bank);
        }
    }

    /// The bank waiting for the audio thread.
    pub fn posted(&self) -> Option<Arc<Bank>> {
        self.mail.lock().ok().and_then(|m| m.clone())
    }

    /// Build the bank of wherever we now are and post it. Never on the audio thread.
    pub fn load(&self) {
        let Ok(mut made) = self.made.lock() else {
            return;
        };
        // Whatever still waits is out of date, or is already what is wanted.
        let waiting = self.mail.lock().ok().and_then(|mut m| m.take());
        made.retain(|b| b.strong_count() > 0);
        let mut have: Vec<Arc<Bank>> = made.iter().filter_map(Weak::upgrade).collect();
        have.extend(waiting);
        loop {
            let place = self.place();
            let bank = match have.iter().find(|b| b.place == place) {
                Some(b) => Arc::clone(b),
                None => {
                    let bank = Arc::new(Bank::load(place, &have));
                    made.push(Arc::downgrade(&bank));
                    bank
                }
            };
            // Somewhere else by now: go again, sharing what was just made.
            if self.place() != place {
                have.push(bank);
                continue;
            }
            if let Ok(mut mail) = self.mail.lock() {
                *mail = Some(bank);
            }
            return;
        }
    }

    /// Free what the audio thread has handed back.
    pub fn sweep(&self) {
        let old = self.trash.try_lock().ok().and_then(|mut t| t.take());
        drop(old);
    }

    pub fn send(&self, cmd: Cmd) {
        if let Ok(mut q) = self.queue.lock() {
            if q.len() < QUEUE {
                q.push(cmd);
            }
        }
    }

    /// Forget requests that are too old to be worth hearing.
    pub fn clear_queue(&self) {
        if let Ok(mut q) = self.queue.lock() {
            q.clear();
        }
    }

    pub fn set_mood(&self, mood: Mood) {
        let (kind, pressure) = split(mood);
        self.pressure.set(finite(pressure, 0.0).clamp(0.0, 1.0));
        let index = KINDS.iter().position(|&k| k == kind).unwrap_or(0);
        self.mood.store(index as u32, Relaxed);
    }

    pub fn set_volumes(&self, music: f32, effects: f32, background: f32) {
        self.music.set(finite(music, 1.0).clamp(0.0, 1.0));
        self.background.set(finite(background, 1.0).clamp(0.0, 1.0));
        self.effects.set(finite(effects, 1.0).clamp(0.0, 1.0));
    }
}

pub fn finite(v: f32, or: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        or
    }
}

/// A request to start one sample.
pub struct Note {
    pub id: u16,
    pub gain: f32,
    pub pan: f32,
    pub room: f32,
    pub rate: f32,
    /// Frames to wait before starting.
    pub delay: u32,
    /// Frames before a music note is released; 0 rings out.
    pub hold: u32,
}

#[derive(Clone, Copy, Default)]
struct Voice {
    live: bool,
    id: u16,
    pos: f64,
    rate: f64,
    left: f32,
    right: f32,
    room: f32,
    delay: u32,
    hold: u32,
    fade: f32,
    fade_step: f32,
    /// Effects only: which sound, and how much it resists being stolen.
    sfx: u8,
    priority: f32,
    /// Says that a blow is coming: nothing but another of these takes its place.
    warns: bool,
    /// The frame in which that blow comes.
    strikes: u64,
    /// Which of the warnings begun it is, for measuring.
    nth: u32,
}

/// A warning that began to sound, for measuring.
#[derive(Clone, Copy, Debug)]
pub struct Begun {
    pub sfx: Sfx,
    /// Which of those asked for, from 0.
    pub asked: usize,
    /// Frames since the engine began.
    pub at: u64,
    pub sample: u16,
    pub rate: f32,
    pub left: f32,
    pub right: f32,
}

/// A warning that was cut off by another, for measuring: both by their place among those begun.
#[derive(Clone, Copy, Debug)]
pub struct Cut {
    pub which: usize,
    pub by: usize,
    pub at: u64,
    /// So many seconds later than that of the other its blow comes, or came; sooner if this is under nought.
    pub later: f32,
    /// So many warnings of its kind and in all sounded just before, itself among them, and so many sounds of any sort.
    pub alike: usize,
    pub warnings: usize,
    pub sounds: usize,
}

/// What a tool wants to know of the warnings. Offline only.
#[derive(Default)]
pub struct Watch {
    pub asked: usize,
    pub begun: Vec<Begun>,
    /// So many were cut off by another before their end.
    pub stolen: usize,
    /// So many were left out, as the least urgent of more than play at once, or as fainter and no more than 0.1 s sooner than the others.
    pub left_out: usize,
    /// Which those were.
    pub given_up: Vec<Sfx>,
    /// The same, by their place among those asked for.
    pub out: Vec<usize>,
    /// So many seconds later than the last blow told of by those that stay theirs would have come; sooner if this is under nought.
    pub out_later: Vec<f32>,
    /// Which was cut off, and by which.
    pub cut: Vec<(Sfx, Sfx)>,
    /// The same, one by one.
    pub cuts: Vec<Cut>,
    /// All that is heard, before the limiter.
    pub all: Vec<[f32; 2]>,
}

/// Seconds by which frame `a` comes after frame `b`.
fn between(a: u64, b: u64) -> f32 {
    (a as f64 - b as f64) as f32 / SR
}

impl Voice {
    fn from(n: &Note) -> Voice {
        Voice {
            live: true,
            id: n.id,
            pos: 0.0,
            rate: f64::from(n.rate),
            left: n.gain * (1.0 - n.pan).min(1.0),
            right: n.gain * (1.0 + n.pan).min(1.0),
            room: n.room,
            delay: n.delay,
            hold: n.hold,
            fade: 1.0,
            fade_step: 0.0,
            ..Voice::default()
        }
    }

    fn release(&mut self, seconds: f32) {
        let step = 1.0 / (seconds * SR);
        self.fade_step = self.fade_step.max(step);
    }

    /// Still needed in `bank`, but not there.
    fn stranded(&self, bank: &Bank) -> bool {
        self.live && !bank.holds(self.id)
    }

    fn releasing(&self) -> bool {
        self.fade_step > 0.0
    }

    /// A warning that sounds, of effect `k` or, without it, of any.
    fn warning(&self, k: Option<usize>) -> bool {
        self.live && !self.releasing() && self.warns && k.is_none_or(|k| self.sfx == k as u8)
    }

    /// Seconds from `clock` until the blow it warns of. Once that has come nobody needs the warning, and it counts as later than any.
    fn left(&self, clock: u64) -> f32 {
        let left = self.strikes.checked_sub(clock);
        left.map_or(f32::INFINITY, |left| left as f32 / SR)
    }

    /// Whether as a warning it has been heard.
    fn heard(&self, bank: &Bank) -> bool {
        let share = self.pos / bank.samples[usize::from(self.id)].data.len().max(1) as f64;
        let sounded = self.pos / (self.rate * f64::from(SR));
        sounded >= f64::from(HEARD) && share >= 0.5
    }

    /// Roughly how loud this voice will still get.
    fn loudness(&self, bank: &Bank) -> f32 {
        let ahead = &bank.samples[usize::from(self.id)].ahead;
        let a = ahead
            .get(self.pos as usize / ENV_BLOCK)
            .copied()
            .unwrap_or(0.0);
        a * self.left.max(self.right) * self.fade
    }

    fn mix(&mut self, bank: &Bank, dry: &mut [[f32; 2]], wet: &mut [[f32; 2]]) {
        let data = &bank.samples[usize::from(self.id)].data;
        let end = data.len().saturating_sub(1);
        for (d, w) in dry.iter_mut().zip(wet.iter_mut()) {
            if self.delay > 0 {
                // Released before it started: it never sounds.
                if self.releasing() {
                    self.live = false;
                    return;
                }
                self.delay -= 1;
                continue;
            }
            let i = self.pos as usize;
            if i >= end {
                self.live = false;
                return;
            }
            let f = (self.pos - i as f64) as f32;
            let s = (data[i] + (data[i + 1] - data[i]) * f) * self.fade;
            let (l, r) = (s * self.left, s * self.right);
            d[0] += l;
            d[1] += r;
            w[0] += l * self.room;
            w[1] += r * self.room;
            self.pos += self.rate;
            if self.hold > 0 {
                self.hold -= 1;
                if self.hold == 0 {
                    self.release(0.12);
                }
            }
            if self.fade_step > 0.0 {
                self.fade -= self.fade_step;
                if self.fade <= 0.0 {
                    self.live = false;
                    return;
                }
            }
        }
    }
}

/// The music's own voices, so effects can never cut a phrase short.
pub struct Pool {
    voices: [Voice; MUSIC_VOICES],
}

impl Pool {
    pub fn start(&mut self, n: Note) {
        let slot = match self.voices.iter().position(|v| !v.live) {
            Some(i) => i,
            None => {
                // Full: replace the one furthest into its sample.
                let mut best = 0;
                for i in 1..MUSIC_VOICES {
                    if self.voices[i].pos > self.voices[best].pos {
                        best = i;
                    }
                }
                best
            }
        };
        self.voices[slot] = Voice::from(&n);
    }

    fn stranded(&self, bank: &Bank) -> bool {
        self.voices.iter().any(|v| v.stranded(bank))
    }

    pub fn release_all(&mut self, seconds: f32) {
        for v in &mut self.voices {
            if v.live {
                v.release(seconds);
            }
        }
    }
}

/// Four delay lines mixed through each other: a small courtyard.
struct Room {
    lines: [Vec<f32>; 4],
    at: [usize; 4],
    damp: [f32; 4],
}

impl Room {
    fn new() -> Room {
        Room {
            lines: [1_433, 1_867, 2_239, 2_777].map(|n| vec![0.0; n]),
            at: [0; 4],
            damp: [0.0; 4],
        }
    }

    fn run(&mut self, l: f32, r: f32) -> (f32, f32) {
        let mut x = [0.0f32; 4];
        for (i, (x, damp)) in x.iter_mut().zip(&mut self.damp).enumerate() {
            *damp += (self.lines[i][self.at[i]] - *damp) * 0.45;
            *x = *damp;
        }
        let (a, b, c, d) = (x[0] + x[1], x[0] - x[1], x[2] + x[3], x[2] - x[3]);
        let fb = [a + c, b + d, a - c, b - d];
        // A whisper of offset keeps the tail clear of denormals.
        let input = [l, r, l, r];
        for i in 0..4 {
            self.lines[i][self.at[i]] = input[i] * 0.5 + fb[i] * 0.38 + 1.0e-18;
            self.at[i] += 1;
            if self.at[i] == self.lines[i].len() {
                self.at[i] = 0;
            }
        }
        (x[0] + x[2], x[1] + x[3])
    }
}

/// A looping bed whose level glides.
#[derive(Default)]
struct Bed {
    at: usize,
    level: f32,
}

impl Bed {
    /// `glide` is the share of the way to `target` covered each frame. `fade` is a
    /// second gain and how much it moves each frame: how much of the place is here.
    fn mix(
        &mut self,
        data: &[f32],
        target: f32,
        glide: f32,
        fade: (f32, f32),
        out: &mut [[f32; 2]],
    ) {
        if (self.level < 1.0e-5 && target == 0.0) || data.is_empty() {
            return;
        }
        // The right channel reads half a loop later, for width.
        let half = data.len() / 2;
        for (i, f) in out.iter_mut().enumerate() {
            let here = (fade.0 + fade.1 * i as f32).clamp(0.0, 1.0);
            self.level += (target - self.level) * glide;
            let mut j = self.at + half;
            if j >= data.len() {
                j -= data.len();
            }
            f[0] += data[self.at] * self.level * here;
            f[1] += data[j] * self.level * here;
            self.at += 1;
            if self.at == data.len() {
                self.at = 0;
            }
        }
    }
}

pub struct Engine {
    pub shared: Arc<Shared>,
    bank: Option<Arc<Bank>>,
    /// The place just left, until it can be handed back.
    old: Option<Arc<Bank>>,
    /// How much of this bank's place is heard: 0 to 1.
    here: f32,
    leaving: bool,
    bed: Bed,
    /// Frames since the rails began.
    rail: u64,
    /// Offline only: (rail frame, grid sixteenth) of each step in time with them.
    pub grid_log: Option<Vec<(u64, u64)>>,
    inbox: Vec<Cmd>,
    voices: [Voice; MAX_VOICES + GHOSTS],
    pool: Pool,
    pub seq: Sequencer,
    drone: Bed,
    tremolo: Bed,
    fair: [Bed; FAIR],
    room: Room,
    rng: Rng,
    clock: u64,
    last_start: [u64; Sfx::ALL.len()],
    last_variant: [u8; Sfx::ALL.len()],
    /// Offline only.
    pub watch: Option<Box<Watch>>,
    duck_amount: f32,
    duck_frames: u64,
    duck: f32,
    music_vol: f32,
    pub effects_vol: f32,
    gate: f32,
    limit: f32,
    dc_in: [f32; 2],
    dc_out: [f32; 2],
}

impl Engine {
    pub fn new(shared: Arc<Shared>) -> Engine {
        Engine {
            shared,
            bank: None,
            old: None,
            here: 1.0,
            leaving: false,
            bed: Bed::default(),
            rail: 0,
            grid_log: None,
            inbox: Vec::with_capacity(QUEUE),
            voices: [Voice::default(); MAX_VOICES + GHOSTS],
            pool: Pool {
                voices: [Voice::default(); MUSIC_VOICES],
            },
            seq: Sequencer::new(),
            drone: Bed::default(),
            tremolo: Bed::default(),
            fair: Default::default(),
            room: Room::new(),
            rng: Rng::new(0x0DDB),
            clock: 0,
            last_start: [0; Sfx::ALL.len()],
            last_variant: [0; Sfx::ALL.len()],
            watch: None,
            duck_amount: 0.0,
            duck_frames: 0,
            duck: 1.0,
            music_vol: 1.0,
            effects_vol: 1.0,
            gate: 1.0,
            limit: 1.0,
            dc_in: [0.0; 2],
            dc_out: [0.0; 2],
        }
    }

    /// Effect voices sounding (not counting those fading out after being stolen).
    pub fn active_voices(&self) -> usize {
        self.voices
            .iter()
            .filter(|v| v.live && !v.releasing())
            .count()
    }

    /// Voices of one effect sounding.
    pub fn active_of(&self, sfx: Sfx) -> usize {
        self.voices
            .iter()
            .filter(|v| v.live && !v.releasing() && v.sfx == sfx as u8)
            .count()
    }

    pub fn memory(&self) -> usize {
        let mail = self.shared.posted();
        let trash = self.shared.trash.lock().ok().and_then(|t| t.clone());
        let held = [&self.bank, &self.old, &mail, &trash];
        Bank::bytes_of(held.into_iter().flatten().map(|b| &**b))
    }

    /// Fill `out` with interleaved stereo.
    pub fn render(&mut self, out: &mut [f32]) {
        for chunk in out.chunks_mut(BLOCK * 2) {
            self.block(chunk);
        }
        self.shared.beats.fetch_add(1, Relaxed);
    }

    /// Where there is no place for one more warning, of effect `k` or, without it, of any: the one that gives way to `new`, or none if that is `new` itself.
    /// Only one whose blow comes later than the new one's may, or one that is fainter if they come equally soon; never one whose blow comes sooner, be it by a
    /// tick. Of those first whoever has been heard, then the last to strike, and of several that strike equally late the faintest. So the more urgent goes
    /// first with one exception: a new one that is fainter and strikes no more than 0.1 s sooner is left out.
    fn gives_way(&self, bank: &Bank, k: Option<usize>, new: &Voice) -> Option<usize> {
        let (own, loud) = (new.left(self.clock), new.loudness(bank));
        let may = |v: &Voice| {
            let left = v.left(self.clock);
            let as_soon = left >= own - 0.5 * PICTURE && v.loudness(bank) < loud;
            v.warning(k) && (left > own + AS_SOON || as_soon)
        };
        let any_heard = self.voices.iter().any(|v| may(v) && v.heard(bank));
        let those = || {
            let voices = self.voices.iter().enumerate();
            voices.filter(|(_, v)| may(v) && (v.heard(bank) || !any_heard))
        };
        let last = those().fold(0.0f32, |m, (_, v)| m.max(v.left(self.clock)));
        let late = those().filter(|(_, v)| v.left(self.clock) >= last - AS_SOON);
        let faintest = late.min_by(|a, b| a.1.loudness(bank).total_cmp(&b.1.loudness(bank)));
        faintest.map(|(i, _)| i)
    }

    /// A warning waits for nobody and takes no other's place as long as there is anything else. What warns of nothing never takes the place of one.
    fn start(&mut self, sfx: Sfx, gain: f32, pan: f32, pitch: f32, due: Option<f32>) {
        let warns = due.is_some();
        let Some(bank) = self.bank.as_deref() else {
            return;
        };
        let k = sfx as usize;
        let (first, variants, rule) = bank.sfx[k];
        if let Some(watch) = self.watch.as_mut().filter(|_| warns) {
            watch.asked += 1;
        }
        if !warns
            && self.last_start[k] != 0
            && self.clock - self.last_start[k] < (SR * rule.gap) as u64
        {
            return;
        }
        // Not loaded, or a sound of the place we are leaving.
        if !bank.holds(first) || (self.leaving && pack_of(sfx) != Pack::Core) {
            return;
        }
        let gain = finite(gain, 0.0).clamp(0.0, 2.0);
        if gain <= 0.0 {
            return;
        }

        let mut same = 0;
        let mut all = 0;
        let mut warnings = 0;
        let (mut quiet_same, mut quiet_all) = (None, None);
        let (mut low_same, mut low_all) = (f32::MAX, f32::MAX);
        for (i, v) in self.voices.iter().enumerate() {
            if !v.live || v.releasing() {
                continue;
            }
            let worth = v.loudness(bank) * v.priority;
            all += 1;
            warnings += usize::from(v.warns);
            if worth < low_all && !v.warns {
                (low_all, quiet_all) = (worth, Some(i));
            }
            if v.sfx == k as u8 && v.warns == warns {
                same += 1;
                if worth < low_same {
                    (low_same, quiet_same) = (worth, Some(i));
                }
            }
        }
        let most = if warns {
            WARNINGS
        } else {
            usize::from(rule.voices)
        };
        if !warns && all >= MAX_VOICES && same < most && quiet_all.is_none() {
            return;
        }
        // Where the new one is a warning and every place it might have is another warning's, it goes by whose blow comes when.
        let crowd = if !warns {
            None
        } else if same >= most {
            Some(Some(k))
        } else if all >= MAX_VOICES && quiet_all.is_none() {
            Some(None)
        } else {
            None
        };
        let mut victim = if crowd.is_some() {
            None
        } else if same >= most {
            quiet_same
        } else if all >= MAX_VOICES {
            quiet_all
        } else {
            None
        };
        if let Some(i) = victim {
            if !warns && outranked(&rule, &self.voices[i]) {
                return;
            }
        }

        // Any of them but the last one again, and as a warning none that a phone's speaker hardly gives.
        let low = if warns {
            too_low_to_warn(sfx, finite(pitch, 1.0))
        } else {
            &[]
        };
        let fit = || (0..variants).filter(|v| !low.contains(v));
        let many = fit().count().max(1);
        let nth = self.rng.next_u32() as usize % many;
        let mut variant = fit().nth(nth).unwrap_or(0);
        if many > 1 && variant == self.last_variant[k] {
            variant = fit().nth((nth + 1) % many).unwrap_or(0);
        }
        self.last_variant[k] = variant;
        if !warns {
            self.last_start[k] = self.clock;
        }

        let jitter = 1.0 + self.rng.bi() * rule.jitter;
        let level = if rule.jitter > 0.0 {
            1.0 + self.rng.bi() * 0.08
        } else {
            1.0
        };
        let note = Note {
            id: first + u16::from(variant),
            gain: rule.level * gain * level * if warns { louder_to_warn(sfx) } else { 1.0 },
            pan: finite(pan, 0.0).clamp(-1.0, 1.0),
            room: rule.room,
            rate: finite(pitch, 1.0).clamp(0.25, 4.0) * jitter,
            delay: 0,
            hold: 0,
        };
        let new = Voice {
            sfx: k as u8,
            priority: rule.priority,
            warns,
            strikes: self.clock + (finite(due.unwrap_or(0.0), 0.0).clamp(0.0, 60.0) * SR) as u64,
            nth: self.watch.as_ref().map_or(0, |w| w.begun.len() as u32),
            ..Voice::from(&note)
        };
        if let Some(among) = crowd {
            victim = self.gives_way(bank, among, &new);
            if victim.is_none() {
                if let Some(watch) = self.watch.as_mut() {
                    watch.left_out += 1;
                    watch.given_up.push(sfx);
                    watch.out.push(watch.asked - 1);
                    let others = self.voices.iter().filter(|v| v.warning(among));
                    let last = others.map(|v| v.strikes).max().unwrap_or(0);
                    watch.out_later.push(between(new.strikes, last));
                }
                return;
            }
        }
        if let Some(i) = victim {
            if let Some(watch) = self.watch.as_mut().filter(|_| self.voices[i].warns) {
                watch.stolen += 1;
                let whose = Sfx::ALL[usize::from(self.voices[i].sfx)];
                watch.cut.push((whose, sfx));
                watch.cuts.push(Cut {
                    which: self.voices[i].nth as usize,
                    by: watch.begun.len(),
                    at: self.clock,
                    later: between(self.voices[i].strikes, new.strikes),
                    alike: same,
                    warnings,
                    sounds: all,
                });
            }
            self.voices[i].release(0.006);
        }
        // A free slot, else the ghost closest to silence.
        let mut slot = 0;
        let mut faintest = f32::MAX;
        for (i, v) in self.voices.iter().enumerate() {
            if !v.live {
                slot = i;
                break;
            }
            if v.releasing() && v.fade < faintest {
                (faintest, slot) = (v.fade, i);
            }
        }
        self.voices[slot] = new;
        if let Some(watch) = self.watch.as_mut().filter(|_| warns) {
            let v = &self.voices[slot];
            watch.begun.push(Begun {
                sfx,
                asked: watch.asked - 1,
                at: self.clock,
                sample: v.id,
                rate: note.rate,
                left: v.left,
                right: v.right,
            });
        }
    }

    /// Take a new bank when there is one and nothing here still needs the old.
    /// Nothing is freed or waited for: what is busy is tried again next block.
    fn move_on(&mut self) {
        let wanted = self.shared.place();
        if self.old.is_some() {
            if let Ok(mut trash) = self.shared.trash.try_lock() {
                if trash.is_none() {
                    *trash = self.old.take();
                }
            }
        }
        let leaving = self.bank.as_deref().is_some_and(|b| b.place != wanted);
        if leaving && !self.leaving {
            for v in self.voices.iter_mut().filter(|v| v.live) {
                if pack_of(Sfx::ALL[usize::from(v.sfx)]) != Pack::Core {
                    v.release(0.4);
                }
            }
            self.pool.release_all(0.45);
        }
        self.leaving = leaving;
        if self.old.is_some() || (self.bank.is_some() && !(leaving && self.here <= 0.0)) {
            return;
        }
        let Ok(mut mail) = self.shared.mail.try_lock() else {
            return;
        };
        let ready = mail.as_deref().is_some_and(|new| {
            new.place == wanted
                && !self.pool.stranded(new)
                && !self.voices.iter().any(|v| v.stranded(new))
        });
        if ready {
            self.old = std::mem::replace(&mut self.bank, mail.take());
            self.leaving = false;
            self.here = 1.0;
            self.fair = Default::default();
            self.bed = Bed::default();
            self.rail = 0;
        }
    }

    fn controls(&mut self) {
        self.move_on();
        if self.shared.flush.swap(false, Relaxed) {
            self.voices.iter_mut().for_each(|v| v.live = false);
            self.gate = 0.0;
        }
        // Never wait for the game thread: what is missed now is read next block.
        if let Ok(mut q) = self.shared.queue.try_lock() {
            std::mem::swap(&mut *q, &mut self.inbox);
        }
        for i in 0..self.inbox.len() {
            match self.inbox[i] {
                Cmd::Play {
                    sfx,
                    gain,
                    pan,
                    pitch,
                    warns,
                } => self.start(sfx, gain, pan, pitch, warns),
                Cmd::Duck { amount, seconds } => {
                    let frames = (finite(seconds, 0.0).clamp(0.0, 30.0) * SR) as u64;
                    let amount = finite(amount, 0.0).clamp(0.0, 1.0);
                    if self.duck_frames == 0 || amount >= self.duck_amount {
                        self.duck_amount = amount;
                    }
                    self.duck_frames = self.duck_frames.max(frames);
                }
            }
        }
        self.inbox.clear();
        self.seq.place = self
            .bank
            .as_deref()
            .map(|b| b.place)
            .filter(|_| !self.leaving);
        let kind = KINDS[self.shared.mood.load(Relaxed) as usize % KINDS.len()];
        self.seq.wanted = kind;
        self.seq.pressure = self.shared.pressure.get();
    }

    fn block(&mut self, out: &mut [f32]) {
        self.controls();
        let frames = out.len() / 2;
        let mut fx = [[0.0f32; 2]; BLOCK];
        let mut music = [[0.0f32; 2]; BLOCK];
        let mut fair = [[0.0f32; 2]; BLOCK];
        let mut send_fx = [[0.0f32; 2]; BLOCK];
        let mut send_music = [[0.0f32; 2]; BLOCK];

        if let Some(bank) = self.bank.as_deref() {
            for v in self.voices.iter_mut().filter(|v| v.live) {
                v.mix(bank, &mut fx[..frames], &mut send_fx[..frames]);
            }
            // Split at sixteenth boundaries so notes start on the sample. On the
            // train the boundaries are counted from where the rails began.
            let train = bank.place == Place::Train;
            self.seq.on_rails = train;
            let mut done = 0;
            while done < frames {
                let mut span = frames - done;
                let mut free = true;
                if train {
                    let now = self.rail + done as u64;
                    // The first grid line at or after now, and the first after it.
                    let line = |k: u64| (k * RAIL_FRAMES).div_ceil(RAIL_STEPS);
                    let after = now * RAIL_STEPS / RAIL_FRAMES + 1;
                    let k = (now * RAIL_STEPS).saturating_sub(RAIL_STEPS - 1);
                    let k = k.div_ceil(RAIL_FRAMES);
                    span = span.min((line(after) - now) as usize);
                    // Join the grid on a beat; once on it, stay.
                    let join = self.seq.wanted.in_play()
                        && (self.seq.kind == Kind::Silent || k.is_multiple_of(4));
                    if line(k) == now && (self.seq.kind.in_play() || join) {
                        self.seq.tick(bank, &mut self.pool, Some(k));
                        if let Some(log) = self.grid_log.as_mut() {
                            log.push((now, k));
                        }
                        free = false;
                    }
                    free = free && !self.seq.kind.in_play();
                }
                if free {
                    if self.seq.countdown < 1.0 {
                        self.seq.tick(bank, &mut self.pool, None);
                    }
                    span = (self.seq.countdown as usize).clamp(1, span);
                    self.seq.countdown -= span as f64;
                }
                for v in self.pool.voices.iter_mut().filter(|v| v.live) {
                    v.mix(
                        bank,
                        &mut music[done..done + span],
                        &mut send_music[done..done + span],
                    );
                }
                done += span;
            }
            let (drone, tremolo) = self.seq.beds();
            self.drone.mix(
                &bank.samples[usize::from(bank.drone)].data,
                drone,
                BED_GLIDE,
                (1.0, 0.0),
                &mut music[..frames],
            );
            self.tremolo.mix(
                &bank.samples[usize::from(bank.tremolo)].data,
                tremolo,
                BED_GLIDE,
                (1.0, 0.0),
                &mut music[..frames],
            );
            // On its own bus: neither the music's volume nor a duck touches it.
            let open = if self.seq.kind.in_play() { 1.0 } else { 0.0 };
            let level = open * self.shared.background.get();
            // Out over the place being left, back if we turn round.
            let step = if self.leaving { -1.0 } else { 1.0 } / (LEAVE * SR);
            let fade = (self.here, step);
            for ((bed, &id), trim) in self.fair.iter_mut().zip(&bank.fair).zip(FAIR_TRIM) {
                bed.mix(
                    &bank.samples[usize::from(id)].data,
                    level * trim,
                    FAIR_GLIDE,
                    fade,
                    &mut fair[..frames],
                );
            }
            if let Some(id) = bank.bed {
                let data = &bank.samples[usize::from(id)].data;
                if train {
                    // Wherever the counter says, heard or not.
                    self.bed.at = (self.rail % data.len() as u64) as usize;
                }
                let trim = BED_TRIM[bank.place as usize];
                self.bed
                    .mix(data, level * trim, FAIR_GLIDE, fade, &mut fair[..frames]);
            }
            self.here = (self.here + step * frames as f32).clamp(0.0, 1.0);
            if train {
                self.rail += frames as u64;
            }
        }

        let music_target = self.shared.music.get() * MUSIC_TRIM;
        let effects_target = self.shared.effects.get();
        let gate_target = if self.shared.suspended.load(Relaxed) {
            0.0
        } else {
            1.0
        };
        let r = 1.0 - std::f32::consts::TAU * 18.0 / SR;

        for (i, frame) in out.chunks_exact_mut(2).enumerate() {
            let ducked = if self.duck_frames > 0 {
                self.duck_frames -= 1;
                1.0 - self.duck_amount
            } else {
                1.0
            };
            // Down quickly, back up gently.
            let k = if ducked < self.duck { 0.002 } else { 0.000_1 };
            self.duck += (ducked - self.duck) * k;
            self.music_vol += (music_target - self.music_vol) * 0.002;
            self.effects_vol += (effects_target - self.effects_vol) * 0.002;
            self.gate += (gate_target - self.gate).clamp(-0.002, 0.002);
            // Land on zero, or a muted channel would crawl through denormals.
            for (gain, target) in [
                (&mut self.duck, ducked),
                (&mut self.music_vol, music_target),
                (&mut self.effects_vol, effects_target),
            ] {
                if (*gain - target).abs() < 1.0e-5 {
                    *gain = target;
                }
            }

            let m = self.music_vol * self.duck;
            let e = self.effects_vol;
            let (rl, rr) = self.room.run(
                send_music[i][0] * m + send_fx[i][0] * e,
                send_music[i][1] * m + send_fx[i][1] * e,
            );
            let mut x = [
                music[i][0] * m + fx[i][0] * e + rl * 0.6 + fair[i][0],
                music[i][1] * m + fx[i][1] * e + rr * 0.6 + fair[i][1],
            ];
            for (c, s) in x.iter_mut().enumerate() {
                let y = *s - self.dc_in[c] + r * self.dc_out[c] + 1.0e-18;
                self.dc_in[c] = *s;
                self.dc_out[c] = y;
                *s = y;
            }
            if let Some(watch) = &mut self.watch {
                watch.all.push(x);
            }
            // Peak limiter with a quick attack and slow release, then a soft knee.
            let peak = x[0].abs().max(x[1].abs());
            let need = if peak > CEILING { CEILING / peak } else { 1.0 };
            let k = if need < self.limit { 0.08 } else { 0.000_15 };
            self.limit += (need - self.limit) * k;
            for (c, s) in frame.iter_mut().enumerate() {
                *s = knee(x[c] * self.limit) * self.gate;
            }
        }
        self.clock += frames as u64;
    }
}

/// Whether a new sound must be left out rather than take this voice.
fn outranked(rule: &Rule, voice: &Voice) -> bool {
    rule.yields && voice.priority > rule.priority
}

/// Straight below the knee, then bending towards the ceiling it never reaches.
fn knee(x: f32) -> f32 {
    let a = x.abs();
    if a <= KNEE {
        return x;
    }
    let over = a - KNEE;
    let room = CEILING - KNEE;
    (KNEE + over * room / (room + over)).copysign(x)
}
