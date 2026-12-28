//! Write every effect, two minutes of music and a busy minute to
//! `docs/local/audio/new/`, and print the figures used to check them. Nothing is played.

use sev_audio::{Mood, Offline, Place, Sfx, SR};
use std::io::Write;
use std::path::{Path, PathBuf};

fn wav(path: &Path, data: &[f32]) -> std::io::Result<()> {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let bytes = data.len() as u32 * 2;
    let rate = SR as u32;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + bytes).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&2u16.to_le_bytes())?;
    f.write_all(&rate.to_le_bytes())?;
    f.write_all(&(rate * 4).to_le_bytes())?;
    f.write_all(&4u16.to_le_bytes())?;
    f.write_all(&16u16.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&bytes.to_le_bytes())?;
    for s in data {
        f.write_all(&((s * 32767.0).round() as i16).to_le_bytes())?;
    }
    f.flush()
}

fn report(name: &str, data: &[f32]) {
    let peak = data.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let dc = data.iter().map(|&s| f64::from(s)).sum::<f64>() / data.len() as f64;
    let rms = (data.iter().map(|s| s * s).sum::<f32>() / data.len() as f32).sqrt();
    let mut step = 0.0f32;
    for i in 2..data.len() {
        step = step.max((data[i] - data[i - 2]).abs());
    }
    println!(
        "{name:<20} peak {:>6.2} dBFS  rms {:>6.2}  dc {dc:>9.6}  largest step {step:.3}",
        20.0 * peak.max(1e-9).log10(),
        20.0 * rms.max(1e-9).log10()
    );
}

/// A busy minute late in a night: the same calls whatever the volumes.
fn busy(place: Place, volumes: (f32, f32, f32)) -> Vec<f32> {
    use Sfx::*;
    let mut a = Offline::at(place);
    a.set_volumes(volumes.0, volumes.1, volumes.2);
    a.set_mood(Mood::Run { pressure: 0.8 });
    a.render(4.0);
    let mut out = Vec::new();
    // (tenths of a second into a six-second scene, sound, gain, place)
    let scene: [(u32, Sfx, f32, f32); 34] = [
        (0, Groan, 0.8, -0.5),
        (3, StepSoft, 0.5, 0.0),
        (6, StepSoft, 0.5, 0.0),
        (8, Swing, 0.85, 0.0),
        (9, Slice, 1.0, 0.1),
        (10, Yelp, 0.8, 0.1),
        (12, Squeak, 0.9, 0.6),
        (14, Moan, 0.6, -0.8),
        (17, Swing, 0.85, 0.0),
        (18, Clack, 1.0, 0.3),
        (19, Snick, 1.0, 0.3),
        (22, GloveTap, 0.9, -0.4),
        (25, Punch, 0.9, -0.3),
        (26, Hurt, 1.0, 0.0),
        (29, Jump, 0.7, 0.0),
        (32, Land, 0.8, 0.0),
        (33, SwingHeavy, 0.9, 0.0),
        (35, Slice, 1.0, 0.0),
        (36, Bat, 0.9, -0.2),
        (38, StallCrack, 1.0, 0.5),
        (43, StallCrash, 1.0, 0.5),
        (44, Yelp, 0.8, 0.5),
        (46, Scuttle, 0.8, -0.6),
        (48, Snap, 0.9, -0.5),
        (49, Whiff, 0.45, 0.0),
        (50, Spin, 1.0, 0.0),
        (51, Slice, 1.0, -0.3),
        (52, Clack, 1.0, 0.2),
        (53, Snick, 1.0, 0.4),
        (54, Roll, 0.75, 0.0),
        (55, Arrive, 0.7, 0.9),
        (56, Boing, 0.9, 0.3),
        (57, StepSoft, 0.5, 0.0),
        (58, Dodge, 0.7, 0.0),
    ];
    for tenth in 0..600u32 {
        for &(at, sfx, gain, pan) in &scene {
            if tenth % 60 == at {
                a.play(sfx, gain, pan, 1.0);
            }
        }
        if tenth == 300 {
            a.play(DrumCall, 1.0, 0.0, 1.0);
        }
        for &(at, sfx, gain, pan) in extra(place) {
            if tenth % 120 == at {
                a.play(sfx, gain, pan, 1.0);
            }
        }
        out.extend(a.render(0.1));
    }
    out
}

/// What a place adds to the scene, in tenths of a second into each twelve.
fn extra(place: Place) -> &'static [(u32, Sfx, f32, f32)] {
    use Sfx::*;
    match place {
        Place::Fair => &[(20, Join, 1.0, 0.4), (81, Join, 0.6, -0.6)],
        Place::Bath => &[
            (2, HugMmm, 0.9, -0.5),
            (11, RollWet, 1.0, 0.0),
            (16, SlideWet, 1.0, 0.1),
            (24, SplashSmall, 0.9, -0.3),
            (31, SplashBig, 1.0, 0.4),
            (45, ClimbOut, 0.9, 0.4),
            (60, SteamHiss, 1.0, -0.6),
            (70, HugAww, 1.0, 0.3),
            (83, PickUp, 1.0, 0.3),
            (95, Join, 1.0, 0.2),
            (96, Join, 1.0, 0.0),
            (97, Join, 1.0, -0.2),
        ],
        Place::Train => &[
            (5, LampPass, 1.0, -0.7),
            (15, DrumHup, 1.0, 0.5),
            (22, Thump, 1.0, 0.5),
            (30, TrainHorn, 1.0, 0.0),
            (40, DrumPulse, 0.8, 0.5),
            (45, DrumPulse, 0.8, 0.5),
            (55, Beam, 1.0, -0.2),
            (58, Bonk, 1.0, 0.1),
            (65, Overboard, 1.0, 0.8),
            (90, LampPass, 0.8, 0.7),
            (100, Join, 1.0, -0.3),
        ],
        Place::Snow => &[
            (1, StepSnow, 1.0, 0.0),
            (4, StepSnow, 1.0, 0.0),
            (7, StepPath, 1.0, 0.0),
            (9, StepPath, 1.0, 0.0),
            (20, DrumHup, 1.0, -0.5),
            (27, Thump, 1.0, -0.5),
            (40, BellStruck, 1.0, 0.0),
            (41, BellWave, 1.0, 0.0),
            (62, SlideSnow, 1.0, 0.0),
            (70, HugAww, 1.0, 0.4),
            (84, PickUp, 1.0, 0.4),
            (96, Join, 1.0, 0.3),
            (105, HugMmm, 0.8, -0.3),
        ],
    }
}

fn run(place: Place) -> Vec<f32> {
    let mut a = Offline::at(place);
    let mut out = Vec::new();
    for (mood, seconds) in [
        (Mood::Run { pressure: 0.1 }, 15.0),
        (Mood::Run { pressure: 0.35 }, 15.0),
        (Mood::Run { pressure: 0.6 }, 22.0),
        (Mood::Run { pressure: 1.0 }, 30.0),
        (Mood::Peril { pressure: 0.8 }, 12.0),
        (Mood::Run { pressure: 0.7 }, 14.0),
        (Mood::Results, 12.0),
    ] {
        a.set_mood(mood);
        out.extend(a.render(seconds));
    }
    out
}

const PLACES: &str = "\
music_two_minutes_<place>.wav (two minutes, with the place's background):
  0:00 calm run, 0:15 warming, 0:30 busier, 0:52 full, 1:22 one down (peril),
  1:34 saved, 1:48 results.
busy_minute_<place>.wav (music, effects and background as in a crowded late night):
  the fair's six-second scene of fights throughout, a drum call at 0:30, and every
  twelve seconds the place's own, at these seconds into the twelve:
  fair:  2.0 and 8.1 join.
  bath:  0.2 hugger mmm, 1.1 wet roll, 1.6 wet slide, 2.4 small splash,
         3.1 big splash, 4.5 climbing out, 6.0 steam, 7.0 hugger aww,
         8.3 pick up, 9.5 three joins a tenth apart (one should be heard).
  train: 0.5 lamp post, 1.5 drummer hup, 2.2 thump, 3.0 horn, 4.0 and 4.5 drum
         pulse, 5.5 beam, 5.8 bonk, 6.5 overboard, 9.0 lamp post, 10.0 join.
  snow:  0.1 to 0.9 steps (two deep, two path), 2.0 drummer hup, 2.7 thump,
         4.0 great bell, 4.1 its wave, 6.2 slide, 7.0 hugger aww, 8.4 pick up,
         9.6 join, 10.5 hugger mmm.
change_of_place.wav: fair, then bath at 0:12, night train at 0:24, snow bell at
  0:36 and the fair again at 0:48, the music playing through.
";

fn main() -> std::io::Result<()> {
    let dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/local/audio/new")
        });
    std::fs::create_dir_all(&dir)?;
    let save = |name: &str, data: &[f32]| {
        report(name, data);
        wav(&dir.join(format!("{name}.wav")), data)
    };

    for _ in 0..3 {
        println!("sound bank built in {:?}", Offline::build_time());
    }

    let started = std::time::Instant::now();
    let decoded: usize = Offline::clips()
        .into_iter()
        .filter_map(|c| c.2.map(|d| d.len()))
        .sum();
    println!(
        "{:.0} s of sound decoded on one thread in {:?}",
        decoded as f32 / SR,
        started.elapsed()
    );

    // Every effect, every variant in turn, with a list of when each is heard.
    let mut tour = Vec::new();
    let mut list = String::new();
    for sfx in Sfx::ALL {
        let kind = if Offline::recorded(sfx) {
            "recorded"
        } else {
            "synthesised"
        };
        // The first place it is heard in.
        let mut a = Place::ALL
            .into_iter()
            .map(Offline::at)
            .find(|a| !a.variants(sfx).is_empty())
            .expect("every effect is somewhere");
        let lengths: Vec<usize> = a.variants(sfx).iter().map(|v| v.len()).collect();
        let at = tour.len() as f32 / 2.0 / SR;
        list += &format!(
            "{:>2}:{:04.1}  {sfx:?}, {} of them, {kind}\n",
            (at / 60.0) as u32,
            at % 60.0,
            lengths.len()
        );
        let longest = lengths.iter().max().copied().unwrap_or(0) as f32 / SR;
        let mut one = Vec::new();
        for _ in 0..lengths.len() {
            a.play(sfx, 1.0, 0.0, 1.0);
            one.extend(a.render(longest + 0.25));
        }
        one.extend(a.render(0.4));
        report(&format!("{sfx:?}"), &one);
        tour.extend(one);
    }
    std::fs::write(dir.join("tour_of_all_sounds.txt"), list)?;
    save("tour_of_all_sounds", &tour)?;

    // Two minutes as a run goes: calm, warming, full, in peril, saved, over.
    save("music_two_minutes", &run(Place::Fair))?;

    for (name, mood) in [
        ("music_menu", Mood::Menu),
        ("music_run_calm", Mood::Run { pressure: 0.0 }),
        ("music_run_mid", Mood::Run { pressure: 0.5 }),
        ("music_run_full", Mood::Run { pressure: 1.0 }),
        ("music_peril", Mood::Peril { pressure: 0.7 }),
        ("music_results", Mood::Results),
    ] {
        let mut a = Offline::new();
        a.set_volumes(1.0, 1.0, 0.0);
        a.set_mood(mood);
        save(name, &a.render(30.0))?;
    }

    let mut a = Offline::new();
    a.set_volumes(0.0, 0.0, 1.0);
    a.set_mood(Mood::Run { pressure: 0.5 });
    save("background_one_minute", &a.render(60.0))?;

    save("busy_minute", &busy(Place::Fair, (1.0, 1.0, 0.7)))?;
    save("busy_minute_effects", &busy(Place::Fair, (0.0, 1.0, 0.0)))?;
    save("busy_minute_music", &busy(Place::Fair, (1.0, 0.0, 0.0)))?;
    save(
        "busy_minute_background",
        &busy(Place::Fair, (0.0, 0.0, 0.7)),
    )?;

    for (place, name) in Place::ALL
        .into_iter()
        .zip(["fair", "bath", "train", "snow"])
    {
        save(
            &format!("busy_minute_{name}"),
            &busy(place, (1.0, 1.0, 0.7)),
        )?;
        save(&format!("music_two_minutes_{name}"), &run(place))?;
        let mut a = Offline::at(place);
        a.set_volumes(1.0, 1.0, 0.0);
        a.set_mood(Mood::Run { pressure: 0.6 });
        save(&format!("music_run_{name}"), &a.render(30.0))?;
    }
    std::fs::write(dir.join("places.txt"), PLACES)?;

    let mut a = Offline::new();
    a.set_mood(Mood::Run { pressure: 0.6 });
    let mut out = a.render(12.0);
    for place in [Place::Bath, Place::Train, Place::Snow, Place::Fair] {
        a.set_place(place);
        out.extend(a.render(12.0));
    }
    save("change_of_place", &out)?;

    // Everything at once, to show what the limiter does.
    let mut a = Offline::new();
    a.set_mood(Mood::Run { pressure: 1.0 });
    let mut pile = Vec::new();
    for i in 0..600 {
        for k in 0..4 {
            a.play(Sfx::ALL[(i * 7 + k * 11) % Sfx::ALL.len()], 1.0, 0.0, 1.0);
        }
        pile.extend(a.render(1.0 / 60.0));
    }
    save("pile_up", &pile)
}
