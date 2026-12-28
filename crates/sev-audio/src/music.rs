//! The score and the sequencer that plays it.
//!
//! Phrases are written out by hand; a seeded generator, keyed by a phrase counter
//! that never goes back, varies ornaments, fills and doublings on top of them.

use crate::bank::{Bank, Drum, Tone};
use crate::dsp::{Rng, SR};
use crate::mixer::{Note, Pool};
use crate::{Mood, Place};

/// (step within a four-bar phrase, scale degree, length in steps). Degree 0 is D4.
type Line = &'static [(u8, i8, u8)];

const YO: [i32; 5] = [0, 2, 5, 7, 9];
const IN: [i32; 5] = [0, 1, 5, 7, 8];

fn pitch(mode: &[i32; 5], degree: i32) -> i32 {
    62 + 12 * degree.div_euclid(5) + mode[degree.rem_euclid(5) as usize]
}

// ---- menu: unhurried, warm ------------------------------------------------------

const MENU_FLUTE_A: Line = &[
    (0, 5, 6),
    (6, 6, 2),
    (8, 7, 8),
    (20, 8, 4),
    (24, 7, 4),
    (28, 6, 4),
    (32, 5, 6),
    (38, 3, 2),
    (40, 5, 12),
];
const MENU_FLUTE_B: Line = &[
    (0, 8, 4),
    (4, 9, 4),
    (8, 10, 8),
    (16, 9, 2),
    (18, 8, 2),
    (20, 7, 8),
    (32, 8, 6),
    (38, 7, 2),
    (40, 6, 4),
    (44, 7, 4),
    (48, 5, 12),
];
const MENU_FLUTE_C: Line = &[
    (8, 3, 4),
    (12, 5, 4),
    (16, 6, 12),
    (40, 7, 2),
    (42, 6, 2),
    (44, 5, 4),
    (48, 3, 8),
    (56, 5, 8),
];
/// Koto figures, one per bar of the phrase, as degree offsets on eighths.
const MENU_KOTO: [[i8; 8]; 4] = [
    [0, 3, 5, 7, 8, 7, 5, 3],
    [-1, 3, 4, 6, 8, 6, 4, 3],
    [-2, 2, 3, 5, 7, 5, 3, 2],
    [0, 3, 5, 8, 10, 8, 7, 3],
];
const MENU_FORM: [u8; 12] = [0, 1, 0, 2, 1, 0, 2, 2, 0, 1, 1, 2];

// ---- run: festival drive --------------------------------------------------------

struct Section {
    flute: Line,
    /// Shamisen root per bar.
    roots: [i8; 4],
    /// Shamisen ostinato: offsets from the root on sixteenths, 99 is a rest.
    bass: [i8; 16],
    /// Koto answer, played across two bars.
    koto: Line,
    /// `D` big drum, `d` soft, `T` middle drum, `t` soft.
    taiko: &'static str,
    /// `x` tight drum, `.` soft tight drum, `k` rim.
    shime: &'static str,
    /// Hand gong: `C` ringing, `c` damped.
    kane: &'static str,
}

const R: i8 = 99;

const SECTIONS: [Section; 4] = [
    Section {
        flute: &[
            (0, 5, 3),
            (4, 5, 2),
            (6, 6, 2),
            (8, 7, 6),
            (16, 8, 4),
            (20, 7, 2),
            (22, 6, 2),
            (24, 5, 8),
            (32, 7, 3),
            (36, 8, 2),
            (38, 9, 2),
            (40, 10, 6),
            (48, 8, 2),
            (50, 7, 2),
            (52, 6, 4),
            (56, 5, 8),
        ],
        roots: [0, 0, -2, -1],
        bass: [0, R, 0, 5, R, 0, R, 3, 0, R, 0, 5, R, 3, 2, R],
        koto: &[
            (2, 10, 2),
            (6, 8, 2),
            (10, 7, 2),
            (14, 8, 2),
            (18, 10, 2),
            (20, 11, 2),
            (22, 10, 2),
            (26, 7, 4),
        ],
        taiko: "D..t..D.D.t.T...",
        shime: "x.k.x.k.x.k.x.kk",
        kane: "C.c.C.ccC.c.C.cc",
    },
    Section {
        flute: &[
            (0, 10, 2),
            (3, 10, 1),
            (4, 9, 2),
            (6, 8, 2),
            (8, 10, 4),
            (12, 8, 4),
            (18, 7, 2),
            (20, 8, 4),
            (24, 7, 2),
            (26, 6, 2),
            (28, 5, 4),
            (32, 6, 2),
            (34, 7, 2),
            (36, 8, 4),
            (40, 11, 8),
            (48, 10, 12),
        ],
        roots: [-2, -2, -4, -5],
        bass: [0, 0, R, 0, 5, R, 0, R, 0, 0, R, 0, 6, 5, R, 3],
        koto: &[
            (0, 5, 2),
            (3, 7, 2),
            (6, 8, 2),
            (8, 10, 4),
            (16, 8, 2),
            (19, 7, 2),
            (22, 5, 2),
            (24, 3, 4),
        ],
        taiko: "D.tt..T.D..tT.T.",
        shime: "x..kx..kx..kx.k.",
        kane: "C..cC..cC..cC.c.",
    },
    Section {
        flute: &[
            (4, 3, 2),
            (6, 5, 2),
            (8, 7, 8),
            (20, 6, 2),
            (22, 5, 2),
            (24, 3, 8),
            (36, 5, 2),
            (38, 7, 2),
            (40, 8, 4),
            (44, 7, 4),
            (48, 6, 2),
            (50, 5, 2),
            (52, 6, 4),
            (56, 5, 8),
        ],
        roots: [0, -1, -2, 0],
        bass: [0, R, R, 3, 5, R, 3, R, 0, R, R, 3, 5, 6, 5, 3],
        koto: &[
            (0, 7, 2),
            (2, 8, 2),
            (4, 10, 2),
            (6, 8, 2),
            (12, 12, 4),
            (16, 11, 2),
            (18, 10, 2),
            (20, 8, 2),
            (22, 10, 2),
            (28, 7, 4),
        ],
        taiko: "D...T.t.D.D.T...",
        shime: "xkxkx.xkxkxkx.xk",
        kane: "C.ccC.ccC.ccC.cc",
    },
    Section {
        flute: &[
            (0, 8, 1),
            (1, 9, 1),
            (2, 8, 2),
            (4, 10, 4),
            (10, 8, 2),
            (12, 7, 4),
            (16, 8, 1),
            (17, 9, 1),
            (18, 8, 2),
            (20, 12, 8),
            (32, 11, 2),
            (34, 10, 2),
            (36, 8, 2),
            (38, 10, 2),
            (40, 7, 6),
            (48, 8, 4),
            (52, 6, 4),
            (56, 5, 8),
        ],
        roots: [-4, -2, -1, 0],
        bass: [0, 5, 0, R, 0, 5, 0, R, 0, 5, 0, 6, 0, 5, 3, 2],
        koto: &[
            (1, 5, 1),
            (3, 7, 1),
            (5, 8, 1),
            (7, 10, 1),
            (9, 12, 4),
            (17, 12, 1),
            (19, 10, 1),
            (21, 8, 1),
            (23, 7, 1),
            (25, 5, 4),
        ],
        taiko: "DtD.T.tDD.tDT.Tt",
        shime: "x.xkx.xkx.xkxkxk",
        kane: "C.cCc.C.C.cCc.cc",
    },
];

const RUN_FORM: [u8; 16] = [0, 0, 1, 0, 2, 1, 0, 2, 3, 0, 1, 2, 0, 3, 2, 1];

/// Phrase-end fills, replacing the last bar's drumming from `0` onwards.
const FILLS: [&str; 5] = [
    "D...T.T.TtTtD.D.",
    "D.D.D.t.TTttTTDD",
    "D..T..T.D.TTTtD.",
    "T.tTT.tTDDD.D...",
    "D...tttTTTTTD.DD",
];

/// Which arrangement is sounding.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Silent,
    Menu,
    Run,
    Peril,
    Results,
}

pub fn split(mood: Mood) -> (Kind, f32) {
    match mood {
        Mood::Menu => (Kind::Menu, 0.0),
        Mood::Run { pressure } => (Kind::Run, pressure),
        Mood::Peril { pressure } => (Kind::Peril, pressure),
        Mood::Results => (Kind::Results, 0.0),
        Mood::Silent => (Kind::Silent, 0.0),
    }
}

impl Kind {
    /// Somebody is out there fighting: the fair is heard around them.
    pub fn in_play(self) -> bool {
        matches!(self, Kind::Run | Kind::Peril)
    }

    fn bpm(self) -> f32 {
        match self {
            Kind::Run | Kind::Peril => 132.0,
            _ => 96.0,
        }
    }
}

/// The night train's rolling rhythm, over the beats of its rail joints: `R` and `r`
/// the two wheels going over, `.` a puff of steam.
const RAILS: &[u8; 16] = b"Rr.. r. .Rr.r . ";
/// The bathhouse's wood blocks: `h` high, `l` low.
const TOKS: &[u8; 16] = b"h..l..h...l.h.l.";
/// Small sticks under the snow: `c` a tick.
const FLAKES: &[u8; 16] = b"....c.......c.cc";

pub struct Sequencer {
    /// Whose instruments are playing; none while a place is on its way out or in.
    pub place: Option<Place>,
    /// The night train: a run keeps to the grid of the rails.
    pub on_rails: bool,
    pub kind: Kind,
    pub wanted: Kind,
    pub pressure: f32,
    /// Sixteenths since the current arrangement began.
    step: u64,
    /// Samples until the next sixteenth.
    pub countdown: f64,
    /// Bars played per arrangement, never reset.
    menu_bar: u64,
    run_bar: u64,
    /// Smoothed pressure, moved once a beat.
    heat: f32,
    rng: Rng,
    fill: usize,
    /// Strokes played, to pick a different recording for each.
    turn: u32,
    /// Offline only: (step, note) of everything played.
    pub log: Option<Vec<(u64, u16)>>,
    total_steps: u64,
}

/// Fixed places on the stage, -1 left to 1 right.
mod pan {
    pub const KOTO: f32 = -0.45;
    pub const SHAMISEN: f32 = 0.3;
    pub const BLOCK: f32 = 0.55;
    pub const SHIME: f32 = -0.25;
    pub const BELL: f32 = 0.4;
}

/// The gains in the score suit a sample whose loudness follows from its peak. These
/// bring each recorded instrument to that, measured above the reach of a phone's speaker.
mod trim {
    use crate::bank::Drum;
    pub const KOTO: f32 = 1.65;
    pub const SHAMISEN: f32 = 1.4;
    pub const FLUTE: f32 = 1.1;

    pub const MARIMBA: f32 = 1.0;
    pub const FIDDLE: f32 = 1.2;
    pub const CHIME: f32 = 1.2;
    pub const LOWFLUTE: f32 = 1.2;

    pub fn drum(d: Drum) -> f32 {
        match d {
            Drum::Odaiko => 1.0,
            Drum::Chu => 1.15,
            Drum::Shime => 1.2,
            Drum::Rim | Drum::Heart => 0.85,
            Drum::BlockHi => 0.78,
            Drum::BlockLo => 0.7,
            Drum::TokLo => 0.7,
            Drum::Kane | Drum::Chiki | Drum::TokHi => 1.0,
        }
    }
}

struct Out<'a> {
    pool: &'a mut Pool,
    bank: &'a Bank,
    log: Option<&'a mut Vec<(u64, u16)>>,
    step: u64,
    step_len: f32,
    /// Level of the whole arrangement: the sparse ones have no effects over them.
    lift: f32,
    turn: u32,
    place: Option<Place>,
}

impl Out<'_> {
    /// Play a sample; `hold` in steps releases it early, 0 lets it ring.
    fn note(&mut self, tone: Tone, gain: f32, pan: f32, room: f32, hold: f32, delay: f32) {
        let gain = gain * self.lift;
        if gain < 0.004 {
            return;
        }
        if let Some(log) = self.log.as_deref_mut() {
            log.push((self.step, tone.key));
        }
        self.pool.start(Note {
            id: tone.id,
            gain,
            pan,
            room,
            rate: tone.rate,
            delay: (delay * SR) as u32,
            hold: (hold * self.step_len) as u32,
        });
    }

    fn drum(&mut self, d: Drum, gain: f32, pan: f32) {
        self.turn = self.turn.wrapping_add(1);
        let tone = self.bank.drum(d, self.turn);
        let room = if d == Drum::Odaiko { 0.12 } else { 0.18 };
        self.note(tone, gain * trim::drum(d), pan, room, 0.0, 0.0);
    }

    /// Each part of the score on whatever the place plays it on.
    fn koto(&mut self, midi: i32, gain: f32, delay: f32) {
        match self.place {
            Some(Place::Fair) => {
                if let Some(tone) = self.bank.koto(midi) {
                    self.note(tone, gain * trim::KOTO, pan::KOTO, 0.32, 0.0, delay);
                }
            }
            Some(Place::Bath) => self.marimba(midi, gain, pan::KOTO, delay),
            Some(Place::Train) => self.fiddle(midi, gain * 0.75, pan::KOTO, 1.8, delay),
            Some(Place::Snow) => {
                if let Some(tone) = self.bank.chime(midi + 12) {
                    let gain = gain * trim::CHIME;
                    self.note(tone, gain, pan::KOTO, 0.4, 0.0, delay);
                }
            }
            None => {}
        }
    }

    /// The lowest voice, in the middle: the floor under the shamisen.
    fn bass(&mut self, midi: i32, gain: f32) {
        match self.place {
            Some(Place::Fair) => {
                if let Some(tone) = self.bank.koto(midi) {
                    self.note(tone, gain * trim::KOTO, 0.0, 0.08, 7.0, 0.0);
                }
            }
            Some(Place::Bath) => self.marimba(midi, gain, 0.0, 0.0),
            Some(Place::Train) => self.fiddle(midi, gain * 0.75, 0.0, 6.0, 0.0),
            Some(Place::Snow) => self.lowflute(midi, gain * 0.8, 0.0, 7.0),
            None => {}
        }
    }

    fn shamisen(&mut self, midi: i32, gain: f32) {
        match self.place {
            Some(Place::Fair) => {
                if let Some(tone) = self.bank.shamisen(midi) {
                    self.note(tone, gain * trim::SHAMISEN, pan::SHAMISEN, 0.1, 0.0, 0.0);
                }
            }
            Some(Place::Bath) => self.marimba(midi, gain * 0.8, pan::SHAMISEN, 0.0),
            // Short strokes, rolling along with the wheels.
            Some(Place::Train) => self.fiddle(midi, gain * 0.5, pan::SHAMISEN, 0.8, 0.0),
            // Snow is still: only the beats, on the bells.
            Some(Place::Snow) if self.step.is_multiple_of(4) => {
                if let Some(tone) = self.bank.chime(midi + 24) {
                    let gain = gain * trim::CHIME * 0.4;
                    self.note(tone, gain, pan::SHAMISEN, 0.3, 0.0, 0.0);
                }
            }
            _ => {}
        }
    }

    fn flute(&mut self, midi: i32, gain: f32, steps: u8) {
        let hold = f32::from(steps) * 0.93;
        match self.place {
            Some(Place::Fair) => {
                if let Some(tone) = self.bank.flute(midi) {
                    self.note(tone, gain * trim::FLUTE, 0.05, 0.4, hold, 0.0);
                }
            }
            // A marimba dies away where a flute holds on: struck harder to carry the tune.
            Some(Place::Bath) => self.marimba(midi, gain * 1.4, 0.05, 0.0),
            Some(Place::Train) => self.fiddle(midi, gain, 0.05, hold, 0.0),
            Some(Place::Snow) => self.lowflute(midi - 12, gain, 0.05, hold),
            None => {}
        }
    }

    fn marimba(&mut self, midi: i32, gain: f32, pan: f32, delay: f32) {
        if let Some(tone) = self.bank.marimba(midi) {
            self.note(tone, gain * trim::MARIMBA, pan, 0.22, 0.0, delay);
        }
    }

    fn fiddle(&mut self, midi: i32, gain: f32, pan: f32, hold: f32, delay: f32) {
        if let Some(tone) = self.bank.fiddle(midi) {
            self.note(tone, gain * trim::FIDDLE, pan, 0.25, hold, delay);
        }
    }

    fn lowflute(&mut self, midi: i32, gain: f32, pan: f32, hold: f32) {
        if let Some(tone) = self.bank.lowflute(midi) {
            self.note(tone, gain * trim::LOWFLUTE, pan, 0.4, hold, 0.0);
        }
    }

    /// The fair's procession: hand gong and bells. Elsewhere they stay at home.
    fn procession(&mut self, tone: Tone, gain: f32, pan: f32, room: f32) {
        if self.place == Some(Place::Fair) {
            self.note(tone, gain, pan, room, 0.0, 0.0);
        } else if self.place == Some(Place::Snow) {
            self.koto(74, gain, 0.0);
        }
    }

    /// The place's own percussion, over the drums everywhere shares.
    fn colour(&mut self, s16: u8) {
        let i = usize::from(s16);
        match self.place {
            Some(Place::Fair) => match s16 {
                2 | 10 => self.drum(Drum::BlockHi, 0.085, pan::BLOCK),
                6 | 14 => self.drum(Drum::BlockLo, 0.085, pan::BLOCK),
                _ => {}
            },
            Some(Place::Bath) => match TOKS[i] {
                b'h' => self.drum(Drum::TokHi, 0.085, pan::BLOCK),
                b'l' => self.drum(Drum::TokLo, 0.085, -pan::BLOCK),
                _ => {}
            },
            Some(Place::Train) => match RAILS[i] {
                b'R' => self.drum(Drum::BlockLo, 0.09, -0.2),
                b'r' => self.drum(Drum::Rim, 0.07, 0.2),
                b'.' => self.drum(Drum::Shime, 0.035, pan::BLOCK),
                _ => {}
            },
            Some(Place::Snow) if FLAKES[i] == b'c' => self.drum(Drum::Rim, 0.04, pan::BLOCK),
            Some(Place::Snow) => {}
            None => {}
        }
    }

    /// The two soft knocks of the menu.
    fn knock(&mut self, s16: u8) {
        match self.place {
            Some(Place::Fair | Place::Train | Place::Snow) => {
                self.drum(Drum::BlockLo, 0.07, pan::BLOCK)
            }
            Some(Place::Bath) if s16 == 4 => self.drum(Drum::TokHi, 0.07, pan::BLOCK),
            Some(Place::Bath) => self.drum(Drum::TokLo, 0.07, pan::BLOCK),
            None => {}
        }
    }
}

impl Sequencer {
    pub fn new() -> Sequencer {
        Sequencer {
            place: Some(Place::Fair),
            on_rails: false,
            kind: Kind::Silent,
            wanted: Kind::Silent,
            pressure: 0.0,
            step: 0,
            countdown: 0.0,
            menu_bar: 0,
            run_bar: 0,
            heat: 0.0,
            rng: Rng::new(0xFA17),
            fill: 0,
            log: None,
            turn: 0,
            total_steps: 0,
        }
    }

    fn step_len(&self) -> f32 {
        SR * 60.0 / self.kind.bpm() / 4.0
    }

    /// Target level of the two continuous beds: (drone, tremolo).
    pub fn beds(&self) -> (f32, f32) {
        match self.kind {
            Kind::Silent => (0.0, 0.0),
            Kind::Menu => (0.11, 0.0),
            Kind::Run => (0.10 + 0.07 * self.heat, 0.0),
            Kind::Peril => (0.17, 0.035 + 0.04 * self.pressure.clamp(0.0, 1.0)),
            Kind::Results => (0.13, 0.0),
        }
    }

    /// Called when `countdown` has run out: advance one sixteenth. `grid` is the
    /// sixteenth of the rails when it is they that say so.
    pub fn tick(&mut self, bank: &Bank, pool: &mut Pool, grid: Option<u64>) {
        // A change of arrangement lands on the next beat; from silence, at once.
        let beat = self.kind == Kind::Silent || grid.unwrap_or(self.step).is_multiple_of(4);
        // A run on the train may only begin on the grid.
        let held = self.on_rails && grid.is_none() && self.wanted.in_play();
        if self.wanted != self.kind && beat && !held {
            let fade = if self.wanted == Kind::Silent {
                0.8
            } else {
                0.45
            };
            pool.release_all(fade);
            // Whoever is left mid-phrase comes back at the top of the next one.
            if self.step > 0 {
                match self.kind {
                    Kind::Run => self.run_bar = self.run_bar.next_multiple_of(4),
                    Kind::Menu => self.menu_bar = self.menu_bar.next_multiple_of(4),
                    _ => {}
                }
            }
            self.kind = self.wanted;
            self.step = 0;
            self.heat = self.pressure.clamp(0.0, 1.0);
        }
        let len = self.step_len();
        match grid {
            None => self.countdown += f64::from(len),
            // Where to carry on from if the next step is not the rails'.
            Some(k) => {
                self.countdown = f64::from(len);
                if self.kind.in_play() {
                    self.step = k;
                }
            }
        }
        let s16 = (self.step % 16) as u8;
        if s16.is_multiple_of(4) {
            let target = self.pressure.clamp(0.0, 1.0);
            self.heat += (target - self.heat) * 0.5;
        }
        let mut log = self.log.take();
        {
            let mut out = Out {
                pool,
                bank,
                log: log.as_mut(),
                turn: self.turn,
                place: self.place,
                step: self.total_steps,
                step_len: len,
                lift: match self.kind {
                    Kind::Menu => 1.25,
                    Kind::Results => 1.5,
                    Kind::Peril => 1.3,
                    // A calm run has few layers: hold it up until they arrive.
                    Kind::Run => 1.35 - 0.35 * (self.heat * 2.0).min(1.0),
                    Kind::Silent => 1.0,
                },
            };
            match self.kind {
                Kind::Silent => {}
                Kind::Menu => self.menu(&mut out, s16),
                Kind::Run => self.run(&mut out, s16),
                Kind::Peril => self.peril(&mut out, s16),
                Kind::Results => self.results(&mut out, s16),
            }
            self.turn = out.turn;
        }
        self.log = log;
        if s16 == 15 {
            match self.kind {
                Kind::Menu => self.menu_bar += 1,
                Kind::Run => self.run_bar += 1,
                _ => {}
            }
        }
        self.step += 1;
        self.total_steps += 1;
    }

    fn menu(&mut self, o: &mut Out, s16: u8) {
        let phrase = self.menu_bar / 4;
        let bar = (self.menu_bar % 4) as u8;
        let which = MENU_FORM[(phrase % MENU_FORM.len() as u64) as usize];
        let at = bar * 16 + s16;
        // Variation belongs to the phrase, so it is stable within one.
        let mut pr = Rng::new(0xBEEF ^ phrase.wrapping_mul(2_654_435_761));
        let octave_koto = pr.unit() < 0.3;
        let skip = 1 + (pr.next_u32() % 6) as u8;

        if s16.is_multiple_of(2) {
            let i = s16 / 2;
            if i != skip || self.rng.unit() < 0.5 {
                let mut deg = i32::from(MENU_KOTO[usize::from(bar)][usize::from(i)]);
                if octave_koto && i >= 4 {
                    deg += 5;
                }
                let accent = if i == 0 { 0.2 } else { 0.13 };
                let g = accent * self.rng.range(0.85, 1.1);
                let d = self.rng.range(0.0, 0.012);
                o.koto(pitch(&YO, deg - 5) + 12, g, d);
            }
        }
        let line = match which {
            0 => MENU_FLUTE_A,
            1 => MENU_FLUTE_B,
            _ => MENU_FLUTE_C,
        };
        for &(st, deg, l) in line {
            if st == at {
                let deg = i32::from(deg);
                if l >= 6 && self.rng.unit() < 0.35 {
                    // A grace note from above.
                    o.flute(pitch(&YO, deg + 1), 0.07, 1);
                }
                o.flute(pitch(&YO, deg), 0.17, l);
            }
        }
        if s16 == 0 {
            o.drum(Drum::Odaiko, 0.16, 0.0);
            let root = i32::from(SECTIONS[0].roots[usize::from(bar)]);
            o.shamisen(pitch(&YO, root), 0.15);
            o.bass(pitch(&YO, root - 5), 0.13);
        }
        if s16 == 8 {
            o.shamisen(pitch(&YO, -2), 0.1);
        }
        if s16 == 4 || s16 == 12 {
            o.knock(s16);
        }
        if s16 == 14 && self.rng.unit() < 0.3 && o.place == Some(Place::Fair) {
            o.drum(Drum::BlockHi, 0.05, pan::BLOCK);
        }
        if at == 0 && phrase.is_multiple_of(2) {
            let bell = o.bank.bell_lo;
            o.procession(bell, 0.07, pan::BELL, 0.4);
        }
    }

    fn run(&mut self, o: &mut Out, s16: u8) {
        let phrase = self.run_bar / 4;
        let bar = (self.run_bar % 4) as u8;
        let sec = &SECTIONS[usize::from(RUN_FORM[(phrase % RUN_FORM.len() as u64) as usize])];
        let at = bar * 16 + s16;
        let heat = self.heat;
        let mut pr = Rng::new(0x51DE ^ phrase.wrapping_mul(2_654_435_761));
        let lift = pr.unit() < 0.22;
        let double = pr.unit() < 0.4;
        let tacet_bass_bar = (pr.next_u32() % 8) as u8;
        let i = usize::from(s16);
        // 0 below the threshold, then fading up over a tenth of the range.
        let layer = |from: f32| ((heat - from) * 10.0 + 0.4).clamp(0.0, 1.0);

        if s16 == 0 && bar == 3 {
            self.fill = (self.rng.next_u32() as usize) % FILLS.len();
        }
        let filling = bar == 3 && s16 >= 8;

        // Drums. The big drum is always there.
        let pattern = if filling {
            FILLS[self.fill].as_bytes()
        } else {
            sec.taiko.as_bytes()
        };
        let wob = self.rng.range(0.9, 1.08);
        match pattern[i] {
            b'D' => o.drum(Drum::Odaiko, 0.34 * wob, 0.0),
            b'd' => o.drum(Drum::Odaiko, 0.18 * wob, 0.0),
            b'T' => o.drum(Drum::Chu, (0.15 + 0.1 * heat) * wob, -0.15),
            b't' => o.drum(Drum::Chu, (0.07 + 0.08 * heat) * wob, 0.15),
            _ => {}
        }
        o.colour(s16);
        let l = layer(0.2);
        match sec.shime.as_bytes()[i] {
            b'x' => o.drum(Drum::Shime, 0.11 * l * wob, pan::SHIME),
            b'.' => o.drum(Drum::Shime, 0.05 * l * wob, pan::SHIME),
            b'k' => o.drum(Drum::Rim, 0.06 * l, -pan::SHIME),
            _ => {}
        }
        if s16 % 2 == 1 {
            o.drum(Drum::Shime, 0.045 * layer(0.85) * wob, 0.35);
        }

        // Shamisen ostinato.
        let off = sec.bass[i];
        if off != R && !(filling && bar * 2 == tacet_bass_bar) {
            let deg = i32::from(sec.roots[usize::from(bar)]) + i32::from(off);
            let accent = if s16.is_multiple_of(8) { 0.26 } else { 0.18 };
            o.shamisen(pitch(&IN, deg), accent * self.rng.range(0.85, 1.1));
            if s16.is_multiple_of(8) {
                o.bass(pitch(&IN, deg - 5), 0.17);
            }
        }

        // Koto answers over two bars.
        let l = layer(0.3);
        let at2 = at % 32;
        for &(st, deg, _) in sec.koto {
            if st == at2 && self.rng.unit() > 0.08 {
                let mut deg = i32::from(deg);
                if lift && bar >= 2 {
                    deg -= 5;
                }
                o.koto(pitch(&IN, deg), 0.14 * l, 0.0);
                if double && heat > 0.7 {
                    o.koto(pitch(&IN, deg - 5), 0.07 * l, 0.018);
                }
            }
        }

        // The flute takes the tune once things warm up.
        let l = layer(0.42);
        for &(st, deg, len) in sec.flute {
            if st == at {
                let mut deg = i32::from(deg);
                if lift && len <= 2 {
                    deg += 1;
                }
                if len >= 4 && self.rng.unit() < 0.4 {
                    o.flute(pitch(&IN, deg + 1), 0.06 * l, 1);
                }
                o.flute(pitch(&IN, deg), 0.15 * l, len);
            }
        }

        // The hand gong: "chan-chiki, chan-chiki", the sound of a procession.
        let l = layer(0.55);
        let gong = if o.place == Some(Place::Fair) {
            sec.kane.as_bytes()[i]
        } else {
            0
        };
        match gong {
            b'C' => o.drum(Drum::Kane, 0.06 * l * wob, 0.5),
            b'c' => o.drum(Drum::Chiki, 0.05 * l * wob, 0.5),
            _ => {}
        }

        // Festival handbell.
        let l = layer(0.65);
        if s16 % 8 == 4 {
            let bell = if (s16 == 12) == bar.is_multiple_of(2) {
                o.bank.bell_hi
            } else {
                o.bank.bell_lo
            };
            o.procession(bell, 0.05 * l, pan::BELL, 0.3);
        }
        if at == 0 && phrase.is_multiple_of(4) {
            let bell = o.bank.bell_lo;
            o.procession(bell, 0.09, -pan::BELL, 0.4);
        }
    }

    fn peril(&mut self, o: &mut Out, s16: u8) {
        let bar = self.step / 16;
        // Lub-dub, twice a bar.
        match s16 {
            0 | 8 => o.drum(Drum::Heart, 0.48, 0.0),
            3 | 11 => o.drum(Drum::Heart, 0.28, 0.0),
            _ => {}
        }
        if s16 == 0 && bar.is_multiple_of(2) {
            const SIGH: [i32; 6] = [1, 0, 3, 1, -2, 0];
            let deg = SIGH[(self.rng.next_u32() % 6) as usize];
            o.koto(pitch(&IN, deg), 0.13, 0.0);
            o.koto(pitch(&IN, deg - 5), 0.08, 0.04);
        }
        if s16 == 12 && bar % 4 == 3 {
            o.drum(Drum::Rim, 0.08, pan::BLOCK);
        }
        if self.pressure > 0.6 && s16 % 4 == 2 {
            o.drum(Drum::Shime, 0.05, pan::SHIME);
        }
    }

    fn results(&mut self, o: &mut Out, s16: u8) {
        let bar = self.step / 16;
        match bar {
            // The cadence.
            0 => {
                const RUN: [(u8, i32); 6] = [(0, 8), (2, 7), (4, 6), (6, 5), (8, 3), (12, 5)];
                for (st, deg) in RUN {
                    if st == s16 {
                        o.koto(pitch(&YO, deg), 0.2, 0.0);
                    }
                }
                match s16 {
                    0 | 8 => o.drum(Drum::Chu, 0.22, -0.1),
                    12 => {
                        o.drum(Drum::Odaiko, 0.36, 0.0);
                        for (n, deg) in [0, 3, 5, 8].into_iter().enumerate() {
                            o.koto(pitch(&YO, deg), 0.13, 0.03 * n as f32);
                        }
                        o.flute(pitch(&YO, 5), 0.13, 12);
                        let bell = o.bank.bell_lo;
                        o.procession(bell, 0.12, pan::BELL, 0.5);
                    }
                    _ => {}
                }
            }
            1 => {}
            // The quiet bed.
            _ => {
                if s16.is_multiple_of(4) && self.rng.unit() < 0.65 {
                    const SOFT: [i32; 6] = [0, 3, 5, 6, 7, 8];
                    let deg = SOFT[(self.rng.next_u32() % 6) as usize];
                    let d = self.rng.range(0.0, 0.03);
                    o.koto(pitch(&YO, deg), 0.14, d);
                }
                if s16 == 0 && bar % 4 == 2 {
                    o.shamisen(pitch(&YO, 0), 0.13);
                    o.bass(pitch(&YO, -5), 0.13);
                }
                if s16 == 8 && bar % 8 == 5 {
                    o.flute(pitch(&YO, 5 + (self.rng.next_u32() % 3) as i32), 0.11, 8);
                }
                if s16 == 0 && bar.is_multiple_of(8) {
                    let bell = o.bank.bell_lo;
                    o.procession(bell, 0.05, pan::BELL, 0.5);
                }
            }
        }
    }
}
