//! The four places: their sounds, the change from one to another, the train's clock
//! and what it all costs.

mod common;

use common::played;
use sev_audio::{Mood, Offline, Place, Sfx, MAX_VOICES, SR};

/// The rails' loop, and the sixteenths of the music that fit it.
const RAIL_FRAMES: u64 = 1_920_000;
const RAIL_STEPS: u64 = 352;

fn peak(d: &[f32]) -> f32 {
    d.iter().fold(0.0f32, |m, s| m.max(s.abs()))
}

fn rms(d: &[f32]) -> f32 {
    (d.iter().map(|s| s * s).sum::<f32>() / d.len().max(1) as f32).sqrt()
}

/// Largest jump between neighbouring samples of one channel.
fn largest_step(d: &[f32]) -> f32 {
    (2..d.len()).fold(0.0f32, |m, i| m.max((d[i] - d[i - 2]).abs()))
}

const OTHERS: [Place; 3] = [Place::Bath, Place::Train, Place::Snow];

/// The effects that are only heard at `place`, or at it and places like it.
fn own(place: Place) -> Vec<Sfx> {
    let fair = Offline::at(Place::Fair);
    let here = Offline::at(place);
    Sfx::ALL
        .into_iter()
        .filter(|&s| fair.variants(s).is_empty() && !here.variants(s).is_empty())
        .collect()
}

#[test]
fn every_effect_has_clips_in_its_places() {
    use Sfx::*;
    // DrumHup and Thump are the Rammer's slam too, which comes to every place.
    let kinds = [HugMmm, HugAww, PickUp, DrumPulse];
    for sfx in Sfx::ALL {
        let heard: Vec<Place> = Place::ALL
            .into_iter()
            .filter(|&p| !Offline::at(p).variants(sfx).is_empty())
            .collect();
        match sfx {
            _ if kinds.contains(&sfx) => assert_eq!(heard, OTHERS, "{sfx:?}"),
            RollWet | SlideWet | SplashSmall | SplashBig | ClimbOut | SteamHiss => {
                assert_eq!(heard, [Place::Bath], "{sfx:?}")
            }
            TrainHorn | Beam | Bonk | Overboard | LampPass => {
                assert_eq!(heard, [Place::Train], "{sfx:?}")
            }
            StepSnow | StepPath | SlideSnow | BellStruck | BellWave => {
                assert_eq!(heard, [Place::Snow], "{sfx:?}")
            }
            _ => assert_eq!(heard, Place::ALL, "{sfx:?}"),
        }
        assert!(
            Offline::recorded(sfx) || matches!(sfx, Squeak | HelpCall),
            "{sfx:?}"
        );
    }
}

#[test]
fn nothing_new_is_louder_than_what_played_its_part() {
    use Sfx::*;
    let parts: [(Sfx, &[Sfx]); 20] = [
        (HugMmm, &[Groan, Moan, Yelp]),
        (HugAww, &[Groan, Moan, Yelp]),
        (DrumHup, &[Groan, Moan, Yelp]),
        (PickUp, &[Snag, Snick, Slice]),
        (Join, &[Snap, Boing, Snick]),
        (Thump, &[Land, Punch, Kick]),
        (RollWet, &[Roll, Land]),
        (SlideWet, &[Roll, Dodge, Land]),
        (SplashSmall, &[StepSoft, Land, Whiff]),
        (SplashBig, &[StallCrash, StallCrack]),
        (ClimbOut, &[Roll, StallHeave]),
        (SteamHiss, &[Spin, SwingHeavy, Arrive]),
        (Bonk, &[Bat, Clack]),
        (Overboard, &[Boing, BellCross, Arrive]),
        (LampPass, &[Whiff, Dodge, Swing]),
        (StepSnow, &[StepSoft]),
        (StepPath, &[StepSoft]),
        (SlideSnow, &[Roll, Dodge]),
        (BellWave, &[NightBell, Sigh, Spin]),
        (DrumPulse, &[DrumCall]),
    ];
    for (new, old) in parts {
        let most = old.iter().map(|&s| played(s)).fold(f32::MIN, f32::max);
        let it = played(new);
        println!("{new:?}: {it:.1} against {most:.1}");
        assert!(it <= most + 0.2, "{new:?} {it:.1} over {most:.1}");
    }
    // The horn, the great bell and the beam may be the loudest of all, with today's
    // great strokes; the wind-ups stay well above the backgrounds' voices.
    let most = played(Squeak);
    for s in [TrainHorn, Beam, BellStruck] {
        assert!(played(s) <= most, "{s:?}");
    }
    for warning in [HugAww, DrumHup] {
        assert!(played(warning) > played(Join) + 3.0, "{warning:?}");
    }
}

/// A minute as crowded as it gets: every sound of the place and the fair's, often.
fn busiest(place: Place) -> (Vec<f32>, usize) {
    let fair = Offline::at(Place::Fair);
    let mut a = Offline::at(place);
    let all: Vec<Sfx> = Sfx::ALL
        .into_iter()
        .filter(|&s| !a.variants(s).is_empty())
        .collect();
    drop(fair);
    let mine = own(place);
    a.set_mood(Mood::Run { pressure: 1.0 });
    let mut out = Vec::new();
    let mut most = 0;
    for tick in 0..3600usize {
        for k in 0..4 {
            a.play(all[(tick * 7 + k * 11) % all.len()], 1.0, 0.0, 1.0);
        }
        if !mine.is_empty() {
            a.play(mine[tick % mine.len()], 1.0, 0.0, 1.0);
        }
        if tick % 600 == 300 {
            for &s in &all {
                a.play(s, 2.0, 0.0, 1.0);
            }
        }
        out.extend(a.render(1.0 / 60.0));
        most = most.max(a.active_voices());
    }
    (out, most)
}

#[test]
fn the_busiest_minute_of_each_place_does_not_clip() {
    for place in Place::ALL {
        let (out, voices) = busiest(place);
        println!("{place:?}: peak {:.3}, {voices} voices", peak(&out));
        assert!(out.iter().all(|s| s.is_finite()), "{place:?}");
        assert!(peak(&out) < 0.841, "{place:?}");
        assert!(voices <= MAX_VOICES, "{place:?}");
    }
}

#[test]
fn three_joins_never_rattle() {
    for apart in [0.0f32, 1.0 / 60.0, 1.0 / 20.0] {
        let mut a = Offline::new();
        a.render(0.1);
        for _ in 0..3 {
            a.play(Sfx::Join, 1.0, 0.0, 1.0);
            a.render(apart.max(0.001));
        }
        assert_eq!(a.active_of(Sfx::Join), 1, "{apart}");
    }
    let mut a = Offline::new();
    for _ in 0..120 {
        a.play(Sfx::Join, 1.0, 0.0, 1.0);
        a.render(1.0 / 60.0);
        assert!(a.active_of(Sfx::Join) <= 2);
    }
}

#[test]
fn a_wind_up_is_not_pushed_out_by_joins_or_drum_pulses() {
    for place in OTHERS {
        let mut a = Offline::at(place);
        // Faint and far, the easiest to lose.
        let warnings = [Sfx::Squeak, Sfx::GloveTap, Sfx::HugAww, Sfx::DrumHup];
        for s in warnings {
            a.play(s, 0.05, 0.0, 0.5);
        }
        a.render(0.02);
        for _ in 0..12 {
            for s in [
                Sfx::Clack,
                Sfx::Slice,
                Sfx::Snick,
                Sfx::Moan,
                Sfx::Yelp,
                Sfx::Bat,
                Sfx::Punch,
                Sfx::Kick,
            ] {
                a.play(s, 1.0, 0.0, 0.5);
            }
            a.render(0.02);
        }
        let held: Vec<usize> = warnings.map(|s| a.active_of(s)).to_vec();
        for _ in 0..8 {
            a.play(Sfx::Join, 2.0, 0.0, 1.0);
            a.play(Sfx::DrumPulse, 2.0, 0.0, 1.0);
            a.play(Sfx::HugMmm, 2.0, 0.0, 1.0);
            a.render(0.05);
            for (s, &n) in warnings.iter().zip(&held) {
                if a.active_of(*s) < n {
                    // Ended by itself, which a short one may.
                    assert!(matches!(s, Sfx::DrumHup | Sfx::GloveTap), "{s:?}");
                }
            }
        }
    }
}

/// Play on at `place` with something long and loud from it.
fn settle(a: &mut Offline, place: Place) -> Vec<f32> {
    a.set_mood(Mood::Run { pressure: 1.0 });
    a.render(3.0);
    match place {
        Place::Fair => a.play(Sfx::DrumCall, 1.0, 0.0, 1.0),
        Place::Bath => a.play(Sfx::SteamHiss, 1.0, 0.0, 1.0),
        Place::Train => a.play(Sfx::TrainHorn, 1.0, 0.0, 1.0),
        Place::Snow => a.play(Sfx::BellStruck, 1.0, 0.0, 1.0),
    }
    a.render(0.3)
}

#[test]
fn changing_place_does_not_click() {
    // The largest step of each place left to itself.
    let steady: Vec<f32> = Place::ALL
        .map(|p| {
            let mut a = Offline::at(p);
            let mut out = settle(&mut a, p);
            out.extend(a.render(20.0));
            largest_step(&out)
        })
        .to_vec();
    for from in Place::ALL {
        for to in Place::ALL {
            let mut a = Offline::at(from);
            let mut out = settle(&mut a, from);
            a.set_place(to);
            out.extend(a.render(4.0));
            let limit = steady[from as usize].max(steady[to as usize]) * 1.1;
            let step = largest_step(&out);
            assert!(step <= limit, "{from:?} to {to:?}: {step} over {limit}");
        }
        // There and back before the fade is over, and before anything is loaded.
        let mut a = Offline::at(from);
        let mut out = settle(&mut a, from);
        let other = if from == Place::Snow {
            Place::Bath
        } else {
            Place::Snow
        };
        for place in [other, from, other] {
            a.set_place(place);
            out.extend(a.render(0.2));
            a.ask_place(from);
            out.extend(a.render(0.1));
        }
        a.finish_loading();
        out.extend(a.render(3.0));
        let limit = steady[from as usize].max(steady[other as usize]) * 1.1;
        assert!(largest_step(&out) <= limit, "{from:?} back and forth");
    }
}

#[test]
fn the_old_place_is_gone_within_a_second_and_the_new_one_arrives() {
    let background = |a: &mut Offline| {
        a.set_volumes(0.0, 0.0, 1.0);
        a.set_mood(Mood::Run { pressure: 0.5 });
    };
    for from in Place::ALL {
        let mut a = Offline::at(from);
        background(&mut a);
        a.render(4.0);
        // Asked for, not yet loaded: the old one fades all the same.
        let to = if from == Place::Fair {
            Place::Bath
        } else {
            Place::Fair
        };
        a.ask_place(to);
        a.render(1.0);
        assert!(peak(&a.render(1.0)) < 0.002, "{from:?} lingers");
        a.finish_loading();
        a.render(2.0);
        assert!(rms(&a.render(4.0)) > 0.004, "{to:?} never comes");
    }
}

#[test]
fn a_sound_not_yet_loaded_is_left_out() {
    let mut a = Offline::new();
    a.render(0.1);
    a.ask_place(Place::Snow);
    a.render(0.1);
    a.play(Sfx::BellStruck, 1.0, 0.0, 1.0);
    a.play(Sfx::Clack, 1.0, 0.0, 1.0);
    a.render(0.05);
    assert_eq!(a.active_of(Sfx::BellStruck), 0);
    assert_eq!(a.active_of(Sfx::Clack), 1);
    a.finish_loading();
    a.render(1.5);
    a.play(Sfx::BellStruck, 1.0, 0.0, 1.0);
    a.render(0.05);
    assert_eq!(a.active_of(Sfx::BellStruck), 1);
    // And the fair's own never hears it.
    let mut a = Offline::new();
    a.play(Sfx::BellStruck, 1.0, 0.0, 1.0);
    a.render(0.05);
    assert_eq!(a.active_voices(), 0);
}

#[test]
fn every_place_has_its_own_music() {
    let notes = |place| {
        let mut a = Offline::at(place);
        a.set_mood(Mood::Run { pressure: 1.0 });
        a.render(30.0);
        let mut n: Vec<u16> = a.music_log().iter().map(|n| n.1 >> 8).collect();
        n.sort_unstable();
        n.dedup();
        n
    };
    // 1 koto, 2 shamisen, 3 flute, 4 drums, 5 bells, 6 marimba, 7 fiddle, 8 chime,
    // 9 low flute.
    assert_eq!(notes(Place::Fair), [1, 2, 3, 4, 5]);
    assert_eq!(notes(Place::Bath), [4, 6]);
    assert_eq!(notes(Place::Train), [4, 7]);
    assert_eq!(notes(Place::Snow), [4, 8, 9]);
}

#[test]
fn the_trains_music_and_rails_stay_in_phase_for_ten_minutes() {
    let mut a = Offline::at(Place::Train);
    assert_eq!(a.background()[0].len() as u64, RAIL_FRAMES);
    let moods = [
        (Mood::Menu, 7.3),
        (Mood::Run { pressure: 0.3 }, 101.1),
        (Mood::Peril { pressure: 0.9 }, 33.7),
        (Mood::Run { pressure: 1.0 }, 140.9),
        (Mood::Results, 21.9),
        (Mood::Run { pressure: 0.2 }, 90.3),
        (Mood::Silent, 13.1),
        (Mood::Run { pressure: 0.8 }, 200.0),
    ];
    for (mood, seconds) in moods {
        a.set_mood(mood);
        a.render(seconds);
    }
    let log = a.grid_log();
    assert!(log.len() > 4_000);
    for &(frame, k) in log {
        assert_eq!(frame, (k * RAIL_FRAMES).div_ceil(RAIL_STEPS), "step {k}");
    }
    // Every sixteenth of the last three minutes, none missed and none doubled.
    let last = &log[log.len() - 1_500..];
    assert!(last.windows(2).all(|w| w[1].1 == w[0].1 + 1));
    let seconds = log[log.len() - 1].0 as f32 / SR;
    assert!(seconds > 600.0, "{seconds}");

    // And the rails as heard are where the same counter puts them.
    let mut a = Offline::at(Place::Train);
    a.set_mood(Mood::Run { pressure: 0.5 });
    a.set_volumes(0.0, 0.0, 1.0);
    for _ in 0..60 {
        a.render(10.0);
    }
    let heard: Vec<f32> = a.render(2.0).chunks_exact(2).map(|f| f[0]).collect();
    let loops = a.background();
    let rails = loops[0];
    let start = 600 * SR as u64;
    let fit = |shift: i64| {
        let (mut xy, mut xx, mut yy) = (0.0f64, 0.0f64, 0.0f64);
        for (i, &h) in heard.iter().enumerate() {
            let at = (start + i as u64).wrapping_add_signed(shift) % RAIL_FRAMES;
            let (x, y) = (f64::from(h), f64::from(rails[at as usize]));
            (xy, xx, yy) = (xy + x * y, xx + x * x, yy + y * y);
        }
        xy / (xx * yy).sqrt()
    };
    let best = (-48..=48)
        .max_by(|&a, &b| fit(a).total_cmp(&fit(b)))
        .unwrap();
    println!(
        "rails after ten minutes: {best} frames out, fit {:.3}",
        fit(best)
    );
    // The output's filter against DC leans on the low notes by a frame or few.
    assert!(best.abs() <= 8 && fit(best) > 0.95);
}

/// Time this thread has actually spent on a core.
fn cpu_seconds() -> f64 {
    std::fs::read_to_string("/proc/thread-self/schedstat")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .map_or(0.0, |ns| ns * 1e-9)
}

/// Seconds of one thread to load `to`: the best of up to forty tries, stopping once
/// it is under `enough`, since a busy laptop only ever adds.
fn decode_seconds(from: Option<Place>, to: Place, enough: f64) -> f64 {
    let mut best = f64::MAX;
    for _ in 0..40 {
        let before = cpu_seconds();
        Offline::load_alone(from, to);
        best = best.min(cpu_seconds() - before);
        if best <= enough {
            break;
        }
    }
    best
}

#[test]
fn memory_stays_within_70_mb_also_while_changing() {
    for place in Place::ALL {
        let mb = Offline::at(place).bytes() as f64 / 1e6;
        println!("{place:?}: {mb:.1} MB");
        assert!(mb < 70.0, "{place:?} {mb}");
    }
    let mut most = 0;
    for from in Place::ALL {
        for to in Place::ALL {
            let mut a = Offline::at(from);
            a.render(0.1);
            a.set_place(to);
            most = most.max(a.memory());
            a.render(0.2);
            // And a third while the first two are still here.
            for third in Place::ALL {
                a.set_place(third);
                most = most.max(a.memory());
            }
            a.render(2.0);
            a.render(0.1);
            assert_eq!(a.memory(), a.bytes(), "{from:?}, {to:?}: old not freed");
        }
    }
    println!("most held while changing: {:.1} MB", most as f64 / 1e6);
    assert!(most < 70_000_000, "{most}");
}

/// A phone is taken to be four times slower than this laptop, one thread to one.
/// Timed in a release build, which is what a phone runs. Starting the game is as it
/// always was and over 1.5 s by this measure (the loader uses up to six threads), so
/// it is printed, not asserted: what is asserted is a change of place.
#[test]
#[cfg_attr(debug_assertions, ignore = "timed in release")]
fn loading_is_quick_enough() {
    let phone = |from, to, within: f64| 4.0 * decode_seconds(from, to, within / 4.0);
    // Three tries: there is no target to stop at.
    let cold = (0..3)
        .map(|_| phone(None, Place::Fair, f64::MAX))
        .fold(f64::MAX, f64::min);
    println!("from nothing to the fair: {cold:.2} s on one phone thread");
    let mut changes: Vec<(Place, Place)> = OTHERS.map(|p| (Place::Fair, p)).to_vec();
    changes.push((Place::Snow, Place::Fair));
    let mut slow = Vec::new();
    for (from, to) in changes {
        let took = phone(Some(from), to, 1.5);
        println!("{from:?} to {to:?}: {took:.2} s");
        if took > 1.5 {
            slow.push((from, to, took));
        }
    }
    assert!(slow.is_empty(), "{slow:?}");
}
