//! Recorded effects, adaptive music on recorded instruments, and the fair at night.
//! The clips are inside the binary; nothing is loaded from disk. What has no
//! recording is synthesised. `assets/SOURCES.tsv` says where every clip comes from.
//!
//! [`Audio`] is what the game uses. [`Offline`] drives the same engine without a
//! device, for tests and for rendering WAV files.

mod bank;
mod clips;
mod device;
mod dsp;
mod mixer;
mod music;
mod sfx;

#[doc(hidden)]
pub use mixer::{Begun, Cut, Watch};
use mixer::{Cmd, Engine, Shared};
use std::cell::RefCell;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use dsp::SR;
pub use mixer::MAX_VOICES;

/// One short line per source of recordings, for the credits screen.
pub const CREDITS: &str = include_str!("../assets/credits.txt");

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Sfx {
    Swing,
    SwingHeavy,
    Spin,
    /// Dry wooden clack: a seam parting.
    Clack,
    Bat,
    Whiff,
    Jump,
    Land,
    Roll,
    Snag,
    /// Shuffler groan before a swat.
    Groan,
    /// Sprinter's soles before a dash.
    Squeak,
    /// Boxer tapping gloves.
    GloveTap,
    Punch,
    Kick,
    Snap,
    Boing,
    Scuttle,
    Hurt,
    Dodge,
    /// Two-note call from a fallen friend.
    HelpCall,
    Rescued,
    Arrive,
    /// The bell for a bonus passage.
    BellOpen,
    BellCross,
    BellDone,
    Tick,
    Go,
    GameOver,
    UiTap,
    UiBack,
    UiReady,
    StepSoft,
    /// A cut at the waist: the big one. `Clack` is a shoulder, `Snick` a wrist or fingers.
    Slice,
    Snick,
    /// Idle voices from the crowd: one of a comic choir.
    Moan,
    /// A zombie surprised to be in two halves.
    Yelp,
    /// The post of a stall is cut, it lands, the crowd heaves it back up.
    StallCrack,
    StallCrash,
    StallHeave,
    /// Big drums: the next act of the night begins.
    DrumCall,
    /// The great bell that ends the night, and everybody losing interest.
    NightBell,
    Sigh,
    /// A lantern earned, on the results screen. Played up to three times, rising in pitch.
    LanternLit,
    /// A hugger's cosy "mmm", idle.
    HugMmm,
    /// "Aww!": a hugger winding up a hug.
    HugAww,
    /// Tape pulled off the roll: a hugger picks a piece up.
    PickUp,
    /// Two parts become one.
    Join,
    /// "Hup!": a drummer winding up a thump.
    DrumHup,
    /// One stroke of the drum on a drummer's belly.
    DrumPulse,
    /// The drummer's blow.
    Thump,
    RollWet,
    SlideWet,
    SplashSmall,
    SplashBig,
    ClimbOut,
    SteamHiss,
    /// The horn that warns of a tunnel.
    TrainHorn,
    Beam,
    /// A head meeting the beam.
    Bonk,
    Overboard,
    /// A lantern post going by the train.
    LampPass,
    StepSnow,
    StepPath,
    SlideSnow,
    /// The great bell, close to.
    BellStruck,
    /// Its ring running out over the snow.
    BellWave,
}

/// Where the night is: which sounds are loaded, what plays behind, and on what.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Place {
    #[default]
    Fair,
    Bath,
    Train,
    Snow,
}

impl Place {
    pub const ALL: [Place; 4] = [Place::Fair, Place::Bath, Place::Train, Place::Snow];
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mood {
    Menu,
    /// 0 calm to 1 overrun.
    Run {
        pressure: f32,
    },
    /// Nearly over: one standing, one down.
    Peril {
        pressure: f32,
    },
    Results,
    Silent,
}

impl Sfx {
    /// Every effect, in declaration order.
    pub const ALL: [Sfx; 67] = {
        use Sfx::*;
        [
            Swing,
            SwingHeavy,
            Spin,
            Clack,
            Bat,
            Whiff,
            Jump,
            Land,
            Roll,
            Snag,
            Groan,
            Squeak,
            GloveTap,
            Punch,
            Kick,
            Snap,
            Boing,
            Scuttle,
            Hurt,
            Dodge,
            HelpCall,
            Rescued,
            Arrive,
            BellOpen,
            BellCross,
            BellDone,
            Tick,
            Go,
            GameOver,
            UiTap,
            UiBack,
            UiReady,
            StepSoft,
            Slice,
            Snick,
            Moan,
            Yelp,
            StallCrack,
            StallCrash,
            StallHeave,
            DrumCall,
            NightBell,
            Sigh,
            LanternLit,
            HugMmm,
            HugAww,
            PickUp,
            Join,
            DrumHup,
            DrumPulse,
            Thump,
            RollWet,
            SlideWet,
            SplashSmall,
            SplashBig,
            ClimbOut,
            SteamHiss,
            TrainHorn,
            Beam,
            Bonk,
            Overboard,
            LampPass,
            StepSnow,
            StepPath,
            SlideSnow,
            BellStruck,
            BellWave,
        ]
    };
}

/// The open stream, and what is needed to notice that it has died.
struct Device {
    stream: Option<rodio::OutputStream>,
    /// Block count last seen, and when it last moved.
    beats: u64,
    moved: Instant,
    polled: Instant,
    tried: Instant,
}

/// The game's audio. Never fails: without a device every call is harmless.
///
/// The output stream is not `Send`, so keep this on the thread that made it.
pub struct Audio {
    shared: Arc<Shared>,
    engine: Arc<Mutex<Engine>>,
    device: RefCell<Device>,
    /// False for [`Audio::silent`], which never touches a device.
    wants_device: bool,
}

impl Default for Audio {
    fn default() -> Audio {
        Audio::new()
    }
}

impl Audio {
    /// Open the default output and build the sounds on a background thread.
    /// Effects asked for before they are ready (well under a second) are dropped.
    /// Starts at the fair; see [`Audio::set_place`].
    pub fn new() -> Audio {
        let audio = Audio::with(true);
        audio.load();
        audio.device.borrow_mut().stream = device::open(&audio.engine, &audio.shared);
        audio
    }

    /// No device and no sounds: for headless runs and screenshots.
    pub fn silent() -> Audio {
        Audio::with(false)
    }

    fn with(wants_device: bool) -> Audio {
        let shared = Arc::new(Shared::new());
        let now = Instant::now();
        Audio {
            engine: Arc::new(Mutex::new(Engine::new(Arc::clone(&shared)))),
            shared,
            device: RefCell::new(Device {
                stream: None,
                beats: 0,
                moved: now,
                polled: now,
                tried: now,
            }),
            wants_device,
        }
    }

    /// Play a one-shot. `gain` multiplies the effect's own level, `pan` runs from
    /// -1 (left) to 1 (right), `pitch` is a playback-rate ratio (0.25 to 4).
    pub fn play(&self, sfx: Sfx, gain: f32, pan: f32, pitch: f32) {
        self.send(sfx, gain, pan, pitch, None);
    }

    /// The same for what says that a blow is coming: nothing that does not say so holds it back or takes its place.
    /// `due` is how many seconds it is until the blow.
    pub fn warn(&self, sfx: Sfx, gain: f32, pan: f32, pitch: f32, due: f32) {
        self.send(sfx, gain, pan, pitch, Some(due));
    }

    fn send(&self, sfx: Sfx, gain: f32, pan: f32, pitch: f32, warns: Option<f32>) {
        if self.shared.suspended.load(Relaxed) || !self.wants_device {
            return;
        }
        self.shared.send(Cmd::Play {
            sfx,
            gain,
            pan,
            pitch,
            warns,
        });
    }

    /// Move to another place: its background, its instruments and its sounds. Cheap
    /// to call every frame. The old place fades out at once; the new one is loaded
    /// on a background thread, and its sounds are left out until it is there.
    pub fn set_place(&self, place: Place) {
        if self.shared.set_place(place) && self.wants_device {
            self.load();
        }
        self.shared.sweep();
    }

    fn load(&self) {
        let shared = Arc::clone(&self.shared);
        let build = move || {
            let started = Instant::now();
            shared.load();
            log::info!("sounds ready in {:?}", started.elapsed());
        };
        if let Err(e) = std::thread::Builder::new()
            .name("sev-audio-bank".into())
            .spawn(build)
        {
            log::warn!("could not build the sound bank ({e}); running without it");
        }
    }

    /// Choose the music. Cheap to call every frame; a new mood lands on the next
    /// beat, a new pressure just moves the layers.
    pub fn set_mood(&self, mood: Mood) {
        self.shared.set_mood(mood);
        self.shared.sweep();
        self.watch();
    }

    /// Lower the music by `amount` (0 to 1) for `seconds`.
    pub fn duck(&self, amount: f32, seconds: f32) {
        if !self.shared.suspended.load(Relaxed) && self.wants_device {
            self.shared.send(Cmd::Duck { amount, seconds });
        }
    }

    /// Music, effects and background volumes, each 0 to 1. The background is the
    /// fair at night, heard while a run is on.
    pub fn set_volumes(&self, music: f32, effects: f32, background: f32) {
        self.shared.set_volumes(music, effects, background);
    }

    /// The app has gone to the background: fade out and let go of the device.
    pub fn suspend(&self) {
        if self.shared.suspended.swap(true, Relaxed) {
            return;
        }
        let mut d = self.device.borrow_mut();
        if d.stream.is_some() {
            // Long enough for the fade to leave the device buffer.
            std::thread::sleep(Duration::from_millis(30));
            d.stream = None;
        }
    }

    /// Undo [`Audio::suspend`]. The music carries on from where it was.
    pub fn resume(&self) {
        if !self.shared.suspended.load(Relaxed) {
            return;
        }
        self.shared.clear_queue();
        self.shared.flush.store(true, Relaxed);
        self.shared.suspended.store(false, Relaxed);
        if self.wants_device {
            let mut d = self.device.borrow_mut();
            d.stream = device::open(&self.engine, &self.shared);
            let now = Instant::now();
            (d.moved, d.polled, d.tried) = (now, now, now);
        }
    }

    /// Reopen a device that has stopped asking for sound (unplugged, rerouted or
    /// absent at start-up).
    fn watch(&self) {
        if !self.wants_device || self.shared.suspended.load(Relaxed) {
            return;
        }
        let mut d = self.device.borrow_mut();
        let now = Instant::now();
        let beats = self.shared.beats.load(Relaxed);
        // After a gap in polling (a hitch, a debugger) start timing afresh.
        if beats != d.beats || now - d.polled > Duration::from_millis(500) {
            d.beats = beats;
            d.moved = now;
        }
        d.polled = now;
        let dead = d.stream.is_none() || now - d.moved > Duration::from_millis(1500);
        if dead && now - d.tried > Duration::from_secs(5) {
            d.tried = now;
            d.moved = now;
            d.stream = None;
            self.shared.clear_queue();
            d.stream = device::open(&self.engine, &self.shared);
        }
    }
}

/// The engine without a device, built synchronously.
#[doc(hidden)]
pub struct Offline {
    engine: Engine,
    /// The bank last loaded, for looking into.
    loaded: Arc<bank::Bank>,
}

impl Default for Offline {
    fn default() -> Offline {
        Offline::new()
    }
}

/// Each place's bank, built once.
fn cached(place: Place) -> Arc<bank::Bank> {
    use std::sync::OnceLock;
    static BANKS: [OnceLock<Arc<bank::Bank>>; 4] = [const { OnceLock::new() }; 4];
    let have: Vec<_> = match place {
        Place::Fair => Vec::new(),
        _ => vec![cached(Place::Fair)],
    };
    Arc::clone(BANKS[place as usize].get_or_init(|| Arc::new(bank::Bank::load(place, &have))))
}

impl Offline {
    pub fn new() -> Offline {
        Offline::at(Place::Fair)
    }

    /// Already there, everything loaded.
    pub fn at(place: Place) -> Offline {
        let shared = Arc::new(Shared::new());
        shared.set_place(place);
        let bank = cached(place);
        shared.post(Arc::clone(&bank));
        let mut engine = Engine::new(shared);
        engine.seq.log = Some(Vec::new());
        engine.grid_log = Some(Vec::new());
        Offline {
            engine,
            loaded: bank,
        }
    }

    pub fn play(&mut self, sfx: Sfx, gain: f32, pan: f32, pitch: f32) {
        self.engine.shared.send(Cmd::Play {
            sfx,
            gain,
            pan,
            pitch,
            warns: None,
        });
    }

    /// As [`Audio::warn`].
    pub fn warn(&mut self, sfx: Sfx, gain: f32, pan: f32, pitch: f32, due: f32) {
        self.engine.shared.send(Cmd::Play {
            sfx,
            gain,
            pan,
            pitch,
            warns: Some(due),
        });
    }

    /// Write down from now on what becomes of every warning, and all that is heard before the limiter.
    pub fn watch(&mut self) {
        self.engine.watch = Some(Box::default());
    }

    /// What has been written down.
    pub fn watched(&self) -> &Watch {
        self.engine.watch.as_deref().expect("nobody watches")
    }

    /// How many seconds a warning takes if nothing cuts it off.
    pub fn long(&self, b: &Begun) -> f32 {
        self.loaded.samples[usize::from(b.sample)].data.len() as f32 / b.rate / SR
    }

    /// One of the warnings by itself as it is in the whole, `seconds` of it from its beginning.
    pub fn alone(&self, b: &Begun, seconds: f32) -> Vec<[f32; 2]> {
        let data = &self.loaded.samples[usize::from(b.sample)].data;
        let volume = self.engine.effects_vol;
        (0..(seconds * SR) as usize)
            .map(|n| {
                let at = n as f64 * f64::from(b.rate);
                let (i, f) = (at as usize, at.fract() as f32);
                let next = data.get(i + 1).copied();
                let s = next.map_or(0.0, |next| data[i] + (next - data[i]) * f) * volume;
                [s * b.left, s * b.right]
            })
            .collect()
    }

    pub fn set_mood(&mut self, mood: Mood) {
        self.engine.shared.set_mood(mood);
    }

    /// As [`Audio::set_place`], with the loading done before it returns.
    pub fn set_place(&mut self, place: Place) {
        self.ask_place(place);
        self.finish_loading();
    }

    /// Change place without loading anything yet, as while the background thread works.
    pub fn ask_place(&mut self, place: Place) {
        self.engine.shared.set_place(place);
    }

    pub fn finish_loading(&mut self) {
        self.engine.shared.load();
        if let Some(bank) = self.engine.shared.posted() {
            self.loaded = bank;
        }
    }

    pub fn duck(&mut self, amount: f32, seconds: f32) {
        self.engine.shared.send(Cmd::Duck { amount, seconds });
    }

    pub fn set_volumes(&mut self, music: f32, effects: f32, background: f32) {
        self.engine.shared.set_volumes(music, effects, background);
    }

    pub fn set_suspended(&mut self, suspended: bool) {
        self.engine.shared.suspended.store(suspended, Relaxed);
    }

    /// Interleaved stereo at [`SR`].
    pub fn render(&mut self, seconds: f32) -> Vec<f32> {
        let mut out = vec![0.0; (seconds * SR) as usize * 2];
        // Device-sized pieces, as the real callback asks.
        for chunk in out.chunks_mut(512) {
            self.engine.render(chunk);
        }
        self.engine.shared.sweep();
        out
    }

    pub fn active_voices(&self) -> usize {
        self.engine.active_voices()
    }

    pub fn active_of(&self, sfx: Sfx) -> usize {
        self.engine.active_of(sfx)
    }

    /// Every music note so far: (sixteenth counted from the start, instrument and
    /// pitch). Which recorded stroke of a drum was used does not show here.
    pub fn music_log(&self) -> &[(u64, u16)] {
        self.engine.seq.log.as_deref().unwrap_or(&[])
    }

    /// Each sixteenth played in time with the rails: the frame since the rails began,
    /// and which sixteenth of their grid it is.
    pub fn grid_log(&self) -> &[(u64, u64)] {
        self.engine.grid_log.as_deref().unwrap_or(&[])
    }

    /// The variants of an effect as the game plays them, for inspection. None if
    /// the effect belongs to another place.
    pub fn variants(&self, sfx: Sfx) -> Vec<&[f32]> {
        let bank = &self.loaded;
        let (first, count, _) = bank.sfx[sfx as usize];
        (first..first + u16::from(count))
            .filter(|&id| bank.holds(id))
            .map(|id| &bank.samples[usize::from(id)].data[..])
            .collect()
    }

    /// Those of them that a warning at this pitch may be drawn from.
    pub fn warnings(&self, sfx: Sfx, pitch: f32) -> Vec<&[f32]> {
        let low = sfx::too_low_to_warn(sfx, pitch);
        let all = self.variants(sfx).into_iter().enumerate();
        all.filter(|(n, _)| !low.contains(&(*n as u8)))
            .map(|(_, data)| data)
            .collect()
    }

    /// The level of an effect at gain 1.
    pub fn level(sfx: Sfx) -> f32 {
        sfx::rule_for(sfx).level
    }

    /// The loops behind a run at this place, joined and ready to go round.
    pub fn background(&self) -> Vec<&[f32]> {
        let bank = &self.loaded;
        (bank.fair.iter().copied())
            .chain(bank.bed)
            .filter(|&id| bank.holds(id))
            .map(|id| &bank.samples[usize::from(id)].data[..])
            .collect()
    }

    /// Whether an effect is played from recordings.
    pub fn recorded(sfx: Sfx) -> bool {
        !clips::sfx(sfx).is_empty()
    }

    /// Bytes the sounds of the loaded place take up in memory.
    pub fn bytes(&self) -> usize {
        self.loaded.bytes()
    }

    /// Bytes held right now, by the engine and whatever waits for it or to be freed.
    pub fn memory(&self) -> usize {
        self.engine.memory()
    }

    /// Build the fair's sounds afresh and say how long it took.
    pub fn build_time() -> Duration {
        let started = Instant::now();
        std::hint::black_box(bank::Bank::load(Place::Fair, &[]));
        started.elapsed()
    }

    /// Load `to` on this thread alone, coming from `from` or from nothing: what has
    /// to be timed to judge a slower machine.
    pub fn load_alone(from: Option<Place>, to: Place) {
        let have: Vec<_> = from.into_iter().map(cached).collect();
        std::hint::black_box(bank::Bank::load_on(to, &have, 1));
    }

    /// Every embedded clip: name, size in the binary, and what it decodes to.
    pub fn clips() -> Vec<(&'static str, usize, Option<Vec<f32>>)> {
        bank::every_clip()
            .map(|c| (c.name, c.ogg.len(), bank::decode(c)))
            .collect()
    }
}
