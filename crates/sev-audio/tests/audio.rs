mod common;

use sev_audio::{Audio, Mood, Offline, Sfx, MAX_VOICES, SR};

fn peak(d: &[f32]) -> f32 {
    d.iter().fold(0.0f32, |m, s| m.max(s.abs()))
}

/// Largest jump between neighbouring samples of one channel.
fn largest_step(d: &[f32]) -> f32 {
    (2..d.len()).fold(0.0f32, |m, i| m.max((d[i] - d[i - 2]).abs()))
}

#[test]
fn every_effect_is_audible_bounded_and_ends_quietly() {
    for (i, sfx) in Sfx::ALL.into_iter().enumerate() {
        assert_eq!(sfx as usize, i, "Sfx::ALL is out of order");
        let place = common::home(sfx);
        let all = Offline::at(place);
        // Variants are matched for loudness, so only the sharpest of a set reaches 1.
        let loudest = all.variants(sfx).into_iter().map(peak).fold(0.0, f32::max);
        assert!(loudest > 0.99 && loudest <= 1.0, "{sfx:?} {loudest}");
        for raw in all.variants(sfx) {
            assert!(raw.iter().all(|s| s.is_finite()), "{sfx:?}");
            assert!(peak(raw) > 0.4, "{sfx:?} {}", peak(raw));
            let rms = (raw.iter().map(|s| s * s).sum::<f32>() / raw.len() as f32).sqrt();
            assert!(rms > 0.02, "{sfx:?} is nearly empty: {rms}");
            assert!(peak(&raw[raw.len() - 48..]) < 0.01, "{sfx:?} ends abruptly");
            let dc = raw.iter().sum::<f32>() / raw.len() as f32;
            assert!(dc.abs() < 0.01, "{sfx:?} dc {dc}");
        }
        let mut a = Offline::at(place);
        a.play(sfx, 2.0, -1.0, 1.0);
        let longest = all.variants(sfx).iter().map(|v| v.len()).max().unwrap();
        let seconds = longest as f32 / SR * 1.2 + 1.0;
        let out = a.render(seconds);
        assert!(out.iter().all(|s| s.is_finite()), "{sfx:?}");
        assert!(peak(&out) > 0.03 && peak(&out) < 0.891, "{sfx:?}");
        assert!(peak(&out[out.len() - 9_600..]) < 0.005, "{sfx:?} rings on");
    }
}

#[test]
fn odd_arguments_are_harmless() {
    let mut a = Offline::new();
    a.play(Sfx::Clack, f32::NAN, f32::INFINITY, f32::NAN);
    a.play(Sfx::Bat, 1.0, f32::NAN, -3.0);
    a.duck(f32::NAN, f32::INFINITY);
    a.set_volumes(f32::NAN, 7.0, f32::NEG_INFINITY);
    a.set_mood(Mood::Run { pressure: f32::NAN });
    let out = a.render(1.0);
    assert!(out.iter().all(|s| s.is_finite() && s.abs() < 0.891));
}

#[test]
fn voices_are_capped() {
    let mut a = Offline::new();
    for frame in 0..120 {
        for k in 0..50 {
            a.play(Sfx::ALL[(frame + k) % Sfx::ALL.len()], 1.0, 0.0, 1.0);
        }
        a.render(1.0 / 60.0);
        assert!(a.active_voices() <= MAX_VOICES, "{}", a.active_voices());
    }
    for _ in 0..40 {
        a.play(Sfx::Clack, 1.0, 0.0, 1.0);
        a.render(0.03);
    }
    assert!(a.active_of(Sfx::Clack) <= 6);
}

#[test]
fn flooding_one_effect_neither_clips_nor_clicks() {
    let mut one = Offline::new();
    one.play(Sfx::Clack, 2.0, 0.0, 1.0);
    let single = largest_step(&one.render(1.0));
    let mut a = Offline::new();
    let mut out = Vec::new();
    for _ in 0..120 {
        for _ in 0..50 {
            a.play(Sfx::Clack, 2.0, 0.0, 1.0);
        }
        out.extend(a.render(1.0 / 60.0));
    }
    assert!(peak(&out) < 0.891);
    let flood = largest_step(&out);
    println!("largest step: one clack {single:.3}, flood {flood:.3}");
    assert!(flood < single * 2.0, "{flood} against {single}");
}

#[test]
fn mood_switches_do_not_click() {
    let moods = [
        Mood::Menu,
        Mood::Run { pressure: 1.0 },
        Mood::Peril { pressure: 1.0 },
        Mood::Run { pressure: 0.1 },
        Mood::Results,
        Mood::Silent,
        Mood::Menu,
    ];
    let mut a = Offline::new();
    let mut steady = 0.0f32;
    let mut switching = 0.0f32;
    for (i, mood) in moods.into_iter().enumerate() {
        a.set_mood(mood);
        // The change lands within a beat, plus the crossfade.
        let around = a.render(1.3);
        let after = a.render(6.0);
        if i > 0 {
            switching = switching.max(largest_step(&around));
        }
        steady = steady.max(largest_step(&after));
    }
    println!("largest step: playing {steady:.3}, switching {switching:.3}");
    assert!(switching <= steady * 1.1, "{switching} against {steady}");
    assert!(steady < 0.3);
}

#[test]
fn silent_mood_falls_silent() {
    let mut a = Offline::new();
    a.set_mood(Mood::Run { pressure: 1.0 });
    assert!(peak(&a.render(4.0)) > 0.05);
    a.set_mood(Mood::Silent);
    a.render(5.0);
    assert!(peak(&a.render(1.0)) < 0.002);
}

#[test]
fn ducking_and_volumes_lower_the_music() {
    let rms = |d: &[f32]| (d.iter().map(|s| s * s).sum::<f32>() / d.len() as f32).sqrt();
    let level = |duck: bool, music: f32| {
        let mut a = Offline::new();
        a.set_mood(Mood::Run { pressure: 0.5 });
        a.set_volumes(music, 1.0, 0.0);
        a.render(2.0);
        if duck {
            a.duck(0.8, 4.0);
        }
        a.render(0.5);
        rms(&a.render(3.0))
    };
    assert!(level(true, 1.0) < level(false, 1.0) * 0.45);
    assert!(level(false, 0.0) < 0.001);
}

/// The notes of each bar, so bars can be compared.
fn bars(a: &Offline) -> Vec<Vec<(u64, u16)>> {
    let mut out: Vec<Vec<(u64, u16)>> = Vec::new();
    for &(step, id) in a.music_log() {
        let bar = (step / 16) as usize;
        if out.len() <= bar {
            out.resize(bar + 1, Vec::new());
        }
        out[bar].push((step % 16, id));
    }
    out
}

#[test]
fn music_does_not_repeat_within_ninety_seconds() {
    for (mood, bpm) in [(Mood::Menu, 96.0), (Mood::Run { pressure: 1.0 }, 132.0)] {
        let mut a = Offline::new();
        a.set_mood(mood);
        a.render(200.0);
        let bars = bars(&a);
        let bar_seconds = 240.0 / bpm;
        let limit = (90.0 / bar_seconds) as usize;
        for period in 1..=limit {
            assert_ne!(
                bars[..period],
                bars[period..period * 2],
                "{mood:?} repeats every {period} bars"
            );
        }
    }
}

#[test]
fn suspend_is_quiet_and_play_is_harmless() {
    let audio = Audio::silent();
    audio.set_mood(Mood::Menu);
    audio.suspend();
    audio.suspend();
    for _ in 0..10_000 {
        audio.play(Sfx::Clack, 1.0, 0.0, 1.0);
    }
    audio.duck(0.5, 1.0);
    audio.resume();
    audio.resume();
    audio.play(Sfx::UiTap, 1.0, 0.0, 1.0);

    let mut a = Offline::new();
    a.set_mood(Mood::Run { pressure: 1.0 });
    a.render(2.0);
    a.set_suspended(true);
    a.play(Sfx::BellOpen, 1.0, 0.0, 1.0);
    let out = a.render(1.0);
    assert!(peak(&out[out.len() / 2..]) == 0.0);
}

/// A warning goes before everything that is none: it takes a voice where all are taken, waits for nobody's copy of the same sound and is not cut off.
#[test]
fn a_warning_plays_however_much_there_is_and_to_its_end() {
    let mut a = Offline::new();
    a.set_volumes(0.0, 1.0, 1.0);
    a.watch();
    // More than there are voices for, twice over, and a groan among them.
    let crowd = |a: &mut Offline| {
        for (k, &sfx) in Sfx::ALL.iter().enumerate() {
            for n in 0..4 {
                a.play(sfx, 1.0, 0.0, 0.8 + 0.1 * (k + n) as f32 % 0.5);
            }
        }
    };
    crowd(&mut a);
    a.play(Sfx::Groan, 1.0, 0.0, 1.0);
    a.render(0.03);
    let warnings = [
        Sfx::Groan,
        Sfx::Groan,
        Sfx::Squeak,
        Sfx::GloveTap,
        Sfx::DrumHup,
        Sfx::Scuttle,
        Sfx::Tick,
    ];
    for sfx in warnings {
        a.warn(sfx, 0.3, 0.0, 1.0, 1.0);
    }
    a.render(0.01);
    assert_eq!((a.watched().asked, a.watched().begun.len()), (7, 7));
    for _ in 0..30 {
        crowd(&mut a);
        a.render(0.02);
    }
    assert_eq!(a.watched().stolen, 0);
    // Only from more of their own than can be told apart.
    for _ in 0..12 {
        a.warn(Sfx::Squeak, 1.0, 0.0, 1.0, 1.0);
    }
    a.render(0.01);
    // Each of them plays or is the quietest there would be.
    assert_eq!(a.watched().begun.len() + a.watched().left_out, 19);
    assert!(a.watched().stolen > 0);
}

/// Of more fresh warnings of one kind than play at once, all of blows that come equally soon, the quietest is left out, also if it is the new one: one far off
/// cuts off none that is nearer by.
#[test]
fn a_faint_warning_cuts_off_no_louder_one() {
    let mut a = Offline::new();
    a.set_volumes(0.0, 1.0, 1.0);
    a.watch();
    for _ in 0..8 {
        a.warn(Sfx::Groan, 1.0, 0.0, 1.0, 1.0);
    }
    a.render(0.03);
    a.warn(Sfx::Groan, 0.2, 0.0, 1.0, 0.97);
    a.render(0.03);
    let w = a.watched();
    assert_eq!((w.begun.len(), w.stolen, w.left_out), (8, 0, 1));
    // A louder one takes the place of the quietest.
    a.warn(Sfx::Groan, 2.0, 0.0, 1.0, 0.94);
    a.render(0.03);
    let w = a.watched();
    assert_eq!((w.begun.len(), w.stolen, w.left_out), (9, 1, 1));
}

/// What became of all that was asked for: begun, cut off, left out.
fn became(a: &Offline) -> (usize, usize, usize) {
    let w = a.watched();
    (w.begun.len(), w.stolen, w.left_out)
}

/// Effects only, and written down.
fn listening() -> Offline {
    let mut a = Offline::new();
    a.set_volumes(0.0, 1.0, 1.0);
    a.watch();
    a
}

/// Four that have only just begun are no reason to leave out a fifth, faint or loud, nor to cut off one of them for it.
#[test]
fn a_fifth_warning_begins_and_cuts_off_none_of_four_fresh_ones() {
    let mut a = listening();
    for _ in 0..4 {
        a.warn(Sfx::Groan, 1.0, 0.0, 1.0, 1.0);
    }
    a.render(0.03);
    a.warn(Sfx::Groan, 0.2, 0.0, 1.0, 0.97);
    a.render(0.03);
    assert_eq!(became(&a), (5, 0, 0));
    a.warn(Sfx::Groan, 2.0, 0.0, 1.0, 0.94);
    a.render(0.03);
    assert_eq!(became(&a), (6, 0, 0));
}

/// Eight fresh ones of a kind and one more: whose blow comes last gives way, however loud it is, and none that sounds does for one that comes later, however
/// faint it is. A new one that is fainter has to be over 0.1 s sooner: see `a_new_one_that_is_fainter_and_only_a_little_sooner_is_left_out`.
#[test]
fn a_more_urgent_warning_goes_before_a_louder_one() {
    let mut a = listening();
    // The fourth is the last to strike.
    for due in [1.0, 1.1, 1.05, 1.5, 0.9, 1.2, 1.3, 1.0] {
        a.warn(Sfx::Squeak, 2.0, 0.0, 1.0, due);
    }
    a.render(0.03);
    a.warn(Sfx::Squeak, 0.1, 0.0, 1.0, 0.4);
    a.render(0.03);
    assert_eq!(became(&a), (9, 1, 0), "a faint one that is urgent begins");
    let cut = a.watched().cuts[0];
    assert_eq!(
        (cut.which, cut.by),
        (3, 8),
        "and the last to strike makes room"
    );

    let mut a = listening();
    for _ in 0..8 {
        a.warn(Sfx::Squeak, 0.1, 0.0, 1.0, 0.4);
    }
    a.render(0.03);
    a.warn(Sfx::Squeak, 2.0, 0.0, 1.0, 1.2);
    a.render(0.03);
    assert_eq!(
        became(&a),
        (8, 0, 1),
        "a loud one that has time cuts off none"
    );

    // Nor does a loud one cut off a faint one that strikes only a little sooner; the other way round the fainter of the two gives way.
    let mut a = listening();
    for _ in 0..8 {
        a.warn(Sfx::Squeak, 0.1, 0.0, 1.0, 0.50);
    }
    a.warn(Sfx::Squeak, 2.0, 0.0, 1.0, 0.55);
    a.render(0.03);
    assert_eq!(became(&a), (8, 0, 1));
}

/// How long the shortest and the longest squeak there is takes at this pitch, in seconds.
fn squeaks(a: &Offline, pitch: f32) -> (f32, f32) {
    let long = a.warnings(Sfx::Squeak, pitch);
    let long = long.iter().map(|d| d.len() as f32 / SR / pitch);
    long.fold((f32::MAX, 0.0), |m, l| (m.0.min(l), m.1.max(l)))
}

/// As long as there are places nobody makes room: not one that has been heard, whether its blow is about to come or far off, and not a zombie's first squeak
/// for its own second one, which to the mixer is one more like any other.
#[test]
fn where_there_are_places_every_warning_plays_whole() {
    // Four that are past their half and urgent, and a fifth that has time.
    let mut a = listening();
    for _ in 0..4 {
        a.warn(Sfx::Squeak, 1.0, 0.0, 1.0, 0.5);
    }
    a.render(0.32);
    assert!(squeaks(&a, 1.0).1 < 0.6);
    a.warn(Sfx::Squeak, 1.0, 0.0, 1.0, 2.0);
    a.render(1.0);
    assert_eq!(became(&a), (5, 0, 0), "four urgent ones and a later one");

    // The other way round, and up to eight: those that have been heard strike long after the new ones.
    let mut a = listening();
    for n in 0..8 {
        a.warn(Sfx::Squeak, 1.0, 0.0, 0.8, 2.0 - 0.1 * n as f32);
        if n == 3 {
            a.render(0.36);
        }
    }
    a.render(0.01);
    assert_eq!(a.active_of(Sfx::Squeak), 8);
    a.render(1.0);
    assert_eq!(became(&a), (8, 0, 0), "eight at once");

    // Two hops of three squeaks each, as `sev-stage` asks for them: of one blow each, the next before the last is over.
    let mut a = listening();
    for (n, pitch) in [(0, 0.75), (1, 1.0), (2, 1.35)] {
        for _ in 0..2 {
            a.warn(Sfx::Squeak, 0.8, 0.0, pitch, 1.0 - 0.33 * n as f32);
        }
        a.render(0.33);
    }
    a.render(1.0);
    assert_eq!(
        became(&a),
        (6, 0, 0),
        "two of the same kind, three times each"
    );
}

/// Eight squeaks of which the first strikes in `first` seconds and has sounded for `heard` as the ninth comes, all others in three seconds and only just begun.
/// Which of them gives way to one that strikes at once.
fn who_makes_room(pitch: f32, first: f32, heard: impl Fn(f32) -> f32) -> (usize, f32) {
    let mut a = listening();
    a.warn(Sfx::Squeak, 1.0, 0.0, pitch, first);
    a.render(0.01);
    let long = a.long(&a.watched().begun[0]);
    let heard = heard(long);
    a.render(heard - 0.02);
    for _ in 0..7 {
        a.warn(Sfx::Squeak, 1.0, 0.0, pitch, 3.0);
    }
    a.render(0.01);
    assert_eq!(a.active_of(Sfx::Squeak), 8);
    a.warn(Sfx::Squeak, 0.1, 0.0, pitch, 0.1);
    a.render(0.01);
    assert_eq!(became(&a), (9, 1, 0));
    let cut = a.watched().cuts[0];
    assert!(cut.by == 8 && cut.later > AS_SOON, "{cut:?}");
    (cut.which, long)
}

/// Blows within this long of each other come equally soon.
const AS_SOON: f32 = 0.1;

/// Where there is no place left, whoever has been heard makes room before anybody who has not, although others strike later: heard is 0.2 s and half of itself.
#[test]
fn a_full_kind_gives_up_one_that_has_been_heard_first() {
    // So high that half of it is over well before 0.2 s.
    let (which, long) = who_makes_room(1.7, 1.0, |_| 0.19);
    assert!(long * 0.5 < 0.18, "{long}");
    assert_ne!(which, 0, "0.19 s are not enough");
    assert_eq!(who_makes_room(1.7, 1.0, |_| 0.21).0, 0, "0.21 s are");
    // So low that half of it is over well after 0.2 s.
    let (which, long) = who_makes_room(0.7, 1.0, |long| 0.49 * long);
    assert!(long * 0.48 > 0.21, "{long}");
    assert_ne!(which, 0, "less than half of it is not enough");
    assert_eq!(who_makes_room(0.7, 1.0, |long| 0.51 * long).0, 0, "more is");
}

/// However loud it is: seven faint ones that have only just begun, of the same blow, stay.
#[test]
fn a_loud_one_that_has_been_heard_goes_before_faint_fresh_ones() {
    let mut a = listening();
    a.warn(Sfx::Squeak, 2.0, 0.0, 1.0, 2.0);
    a.render(0.32);
    assert!(squeaks(&a, 1.0).1 * 0.5 < 0.31);
    for _ in 0..7 {
        a.warn(Sfx::Squeak, 0.1, 0.0, 1.0, 1.68);
    }
    a.render(0.01);
    assert_eq!(a.active_of(Sfx::Squeak), 8);
    a.warn(Sfx::Squeak, 0.5, 0.0, 1.0, 0.5);
    a.render(0.01);
    assert_eq!((became(&a), a.watched().cuts[0].which), ((9, 1, 0), 0));
}

/// A warning whose blow has come already is of no more use to anybody: it makes room first, before one that has been heard as well and strikes long after all
/// others, and among fresh ones too.
#[test]
fn a_full_kind_gives_up_one_whose_blow_has_come_first() {
    let mut a = listening();
    a.warn(Sfx::Squeak, 2.0, 0.0, 1.0, 0.2);
    a.warn(Sfx::Squeak, 0.1, 0.0, 1.0, 3.0);
    a.render(0.32);
    assert!(squeaks(&a, 1.0).1 * 0.5 < 0.31);
    for _ in 0..6 {
        a.warn(Sfx::Squeak, 0.1, 0.0, 1.0, 2.0);
    }
    a.render(0.01);
    assert_eq!(a.active_of(Sfx::Squeak), 8);
    // Fainter than the one it takes the place of, and in no hurry.
    a.warn(Sfx::Squeak, 0.5, 0.0, 1.0, 2.0);
    a.render(0.01);
    assert_eq!((became(&a), a.watched().cuts[0].which), ((9, 1, 0), 0));

    let mut a = listening();
    for n in 0..8 {
        a.warn(Sfx::Squeak, 1.0, 0.0, 1.0, if n == 3 { 0.02 } else { 2.0 });
    }
    a.render(0.03);
    a.warn(Sfx::Squeak, 0.1, 0.0, 1.0, 1.0);
    a.render(0.01);
    assert_eq!((became(&a), a.watched().cuts[0].which), ((9, 1, 0), 3));
}

/// Of several that have been heard, or of several that have not, the last to strike makes room, however far on the others are.
#[test]
fn a_full_kind_gives_up_the_last_to_strike_of_those_heard() {
    let mut a = listening();
    // The second has been heard as well, is less far on, and strikes last of the two.
    a.warn(Sfx::Squeak, 1.0, 0.0, 1.0, 0.9);
    a.render(0.03);
    a.warn(Sfx::Squeak, 1.0, 0.0, 1.0, 1.5);
    a.render(0.31);
    for due in [2.0, 2.0, 2.6, 2.0, 2.0, 2.0] {
        a.warn(Sfx::Squeak, 1.0, 0.0, 1.0, due);
    }
    a.render(0.01);
    assert_eq!(a.active_of(Sfx::Squeak), 8);
    a.warn(Sfx::Squeak, 0.1, 0.0, 1.0, 0.1);
    a.render(0.01);
    // Now the first is the only one heard that strikes later than the next one; then none is, and it goes by the last of the fresh ones.
    a.warn(Sfx::Squeak, 0.1, 0.0, 1.0, 0.2);
    a.render(0.01);
    a.warn(Sfx::Squeak, 0.1, 0.0, 1.0, 0.7);
    a.render(0.01);
    let went: Vec<usize> = a.watched().cuts.iter().map(|c| c.which).collect();
    assert_eq!((became(&a), went), ((11, 3, 0), vec![1, 0, 4]));
}

/// Where there is no place left and none strikes later, the new one is left out, however loud it is and however long the others have been heard; and that is
/// written down.
#[test]
fn a_full_kind_leaves_out_the_new_one_if_it_strikes_last() {
    let mut a = listening();
    for _ in 0..8 {
        a.warn(Sfx::Squeak, 0.1, 0.0, 1.0, 0.6);
    }
    a.render(0.32);
    assert_eq!(a.active_of(Sfx::Squeak), 8);
    a.warn(Sfx::Squeak, 2.0, 0.0, 1.0, 1.0);
    a.render(1.0);
    assert_eq!(became(&a), (8, 0, 1));
    let w = a.watched();
    assert_eq!(
        (&w.given_up[..], &w.out[..]),
        (&[Sfx::Squeak][..], &[8][..])
    );
    assert!((w.out_later[0] - 0.72).abs() < 0.01, "{:?}", w.out_later);

    // One that has been heard but strikes sooner stays, and a fresh one that strikes later goes.
    let mut a = listening();
    a.warn(Sfx::Squeak, 0.1, 0.0, 1.0, 0.6);
    a.render(0.32);
    for _ in 0..7 {
        a.warn(Sfx::Squeak, 2.0, 0.0, 1.0, 2.0);
    }
    a.render(0.01);
    a.warn(Sfx::Squeak, 0.5, 0.0, 1.0, 1.0);
    a.render(0.01);
    assert_eq!(became(&a), (9, 1, 0));
    assert_ne!(a.watched().cuts[0].which, 0);
}

/// Where there is no place left and the blows come equally soon the fainter gives way, and of two that are alike in all the new one.
#[test]
fn among_equally_urgent_ones_the_fainter_gives_way() {
    let full = |sfx: Sfx, gain: f32| {
        let mut a = listening();
        for n in 0..8 {
            a.warn(sfx, if n == 5 { gain } else { 1.0 }, 0.0, 1.0, 1.0);
        }
        a
    };
    let mut a = full(Sfx::Squeak, 0.3);
    a.warn(Sfx::Squeak, 0.6, 0.0, 1.0, 1.0);
    a.warn(Sfx::Squeak, 0.1, 0.0, 1.0, 1.0);
    a.render(0.01);
    assert_eq!(became(&a), (9, 1, 1));
    assert_eq!(a.watched().cuts[0].which, 5);
    // A tick is always as loud as it is asked for.
    let mut a = full(Sfx::Tick, 1.0);
    a.warn(Sfx::Tick, 1.0, 0.0, 1.0, 1.0);
    a.render(0.01);
    assert_eq!(became(&a), (8, 0, 1));
}

/// Eight squeaks of one loudness and one blow in 0.6 s, and a picture later a ninth whose blow comes so many seconds after theirs. What became of all.
fn a_ninth(loud: f32, its: f32, after: f32) -> (usize, usize, usize) {
    a_ninth_of(0.6, 1, loud, its, after)
}

/// The same with a blow in `due` seconds and the ninth so many pictures later.
fn a_ninth_of(due: f32, waits: u32, loud: f32, its: f32, after: f32) -> (usize, usize, usize) {
    let mut a = listening();
    for _ in 0..8 {
        a.warn(Sfx::Squeak, loud, 0.0, 1.0, due);
    }
    for _ in 0..waits {
        a.render(TICK);
    }
    let left = due - waits as f32 * TICK + after;
    a.warn(Sfx::Squeak, its, 0.0, 1.0, left);
    a.render(0.01);
    let w = a.watched();
    let told = (w.cuts.iter().map(|c| -c.later)).chain(w.out_later.iter().copied());
    for later in told {
        assert!((later - after).abs() < 0.001, "{later} for {after}");
    }
    became(&a)
}

/// Warnings are asked for once in so many seconds.
const TICK: f32 = 1.0 / 60.0;

/// The one exception to the more urgent going first: in a full house a new one that is fainter and strikes no more than 0.1 s sooner is left out, and counted.
/// From there on it begins, however faint, and a louder one does so before.
#[test]
fn a_new_one_that_is_fainter_and_only_a_little_sooner_is_left_out() {
    let (left_out, begins) = ((8, 0, 1), (9, 1, 0));
    assert_eq!(a_ninth(1.0, 0.3, -0.09), left_out, "fainter, 0.09 s sooner");
    assert_eq!(a_ninth(1.0, 0.3, -0.11), begins, "fainter, 0.11 s sooner");
    assert_eq!(a_ninth(0.3, 1.0, -0.09), begins, "louder, 0.09 s sooner");
    assert_eq!(a_ninth(0.3, 1.0, -0.11), begins, "louder, 0.11 s sooner");
}

/// One that sounds already and strikes sooner is kept, even if that is by a single tick and the new one is louder. Only in the same tick the fainter goes.
#[test]
fn one_that_sounds_and_strikes_a_tick_sooner_is_kept() {
    let (left_out, begins) = ((8, 0, 1), (9, 1, 0));
    assert_eq!(a_ninth(0.3, 1.0, 0.0), begins, "in the same tick");
    assert_eq!(
        a_ninth(1.0, 0.3, 0.0),
        left_out,
        "in the same tick, fainter"
    );
    for after in [2.0 * TICK, 0.09, 0.11] {
        assert_eq!(a_ninth(0.3, 1.0, after), left_out, "{after} s later");
        assert_eq!(a_ninth(1.0, 0.3, after), left_out, "{after} s, fainter");
    }
    // Every squeak there is before a blow, and the ninth up to a third of a second behind: by rounding one tick is now a little more, now a little less.
    let mut wrong = Vec::new();
    for due in [0.9, 0.45, 1.0, 0.67, 0.34] {
        for waits in 0..20 {
            let (same, next) = (
                a_ninth_of(due, waits, 0.3, 1.0, 0.0),
                a_ninth_of(due, waits, 0.3, 1.0, TICK),
            );
            if (same, next) != (begins, left_out) {
                wrong.push((due, waits, same, next));
            }
        }
    }
    assert!(wrong.is_empty(), "{} of 100: {wrong:?}", wrong.len());
}

/// More usual sounds than there are places.
fn crowd(a: &mut Offline) {
    for (k, &sfx) in Sfx::ALL.iter().enumerate() {
        for n in 0..4 {
            a.play(sfx, 1.0, 0.0, 0.8 + 0.1 * (k + n) as f32 % 0.5);
        }
    }
}

/// How a run is called: see `sev-stage`.
const CALL: (Sfx, f32, f32) = (Sfx::DrumHup, 0.5, 1.12);

/// Every place taken, and eight each of three kinds of warning: the call of a run begins and sounds to its end, and so does each of them.
#[test]
fn the_call_of_a_run_is_heard_whole_in_a_full_house() {
    let mut a = listening();
    crowd(&mut a);
    a.render(0.03);
    for sfx in [Sfx::Squeak, Sfx::Kick, Sfx::GloveTap] {
        for _ in 0..8 {
            a.warn(sfx, 1.0, 0.0, 1.0, 0.5);
        }
    }
    a.warn(CALL.0, CALL.1, 0.0, CALL.2, 0.5);
    let mut loudest = 0.0f32;
    for _ in 0..100 {
        loudest = loudest.max(peak(&a.render(0.02)));
        crowd(&mut a);
        assert!(a.active_voices() <= MAX_VOICES);
    }
    assert_eq!(became(&a), (25, 0, 0));
    let before = a.watched().all.iter().fold(0.0f32, |m, s| m.max(peak(s)));
    println!("25 warnings and a crowd: peak {before:.2} before the limiter, {loudest:.3} after it");
    assert!(loudest < 0.891);
}

/// Nothing but warnings, as many as there are places, and more to come: the most urgent of them is the call, and nothing cuts it off. If it is the least
/// urgent, it takes nobody's place.
#[test]
fn among_nothing_but_warnings_the_most_urgent_one_is_heard_whole() {
    let kinds = [Sfx::Squeak, Sfx::Kick, Sfx::GloveTap, Sfx::Groan];
    let full = |due: f32| {
        let mut a = listening();
        for sfx in kinds {
            for _ in 0..8 {
                a.warn(sfx, 1.0, 0.0, 1.0, due);
            }
        }
        a.render(0.01);
        assert_eq!((a.active_voices(), became(&a)), (MAX_VOICES, (32, 0, 0)));
        a
    };
    let mut a = full(1.2);
    a.warn(CALL.0, CALL.1, 0.0, CALL.2, 0.5);
    for n in 0..100 {
        a.render(0.02);
        assert!(a.active_voices() <= MAX_VOICES);
        // As loud as can be, and later.
        a.warn(kinds[n % 4], 2.0, 0.0, 1.0, 1.2);
    }
    let w = a.watched();
    assert_eq!((w.begun[32].sfx, w.begun[32].asked), (CALL.0, 32));
    assert!(
        w.cuts[0].by == 32 && w.cuts.iter().all(|c| c.which != 32),
        "{:?}",
        w.cuts
    );

    let mut a = full(0.4);
    a.warn(CALL.0, 2.0, 0.0, CALL.2, 1.0);
    a.render(0.01);
    assert_eq!(became(&a), (32, 0, 1));
}

/// Time this thread has actually spent on a core, so a busy machine does not
/// inflate the figure. Wall time where the kernel does not say.
fn cpu_seconds(since: std::time::Instant) -> f64 {
    std::fs::read_to_string("/proc/thread-self/schedstat")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .map_or_else(|| since.elapsed().as_secs_f64(), |ns| ns * 1e-9)
}

#[test]
fn mixer_cost() {
    let mut a = Offline::new();
    a.set_mood(Mood::Run { pressure: 1.0 });
    a.render(1.0);
    let frames = 20 * 60;
    let started = std::time::Instant::now();
    let before = cpu_seconds(started);
    for i in 0..frames {
        for k in 0..6 {
            a.play(Sfx::ALL[(i + k * 5) % Sfx::ALL.len()], 1.0, 0.0, 1.0);
        }
        std::hint::black_box(a.render(1.0 / 60.0));
    }
    let spent = cpu_seconds(started) - before;
    let audio = frames as f64 / 60.0;
    println!(
        "mixer: {:.2}% of one core at full intensity ({:.0} ns per stereo frame)",
        100.0 * spent / audio,
        spent * 1e9 / (audio * f64::from(SR))
    );
    assert!(spent / audio < 0.25, "far over budget");

    // A muted channel must not cost more than a sounding one.
    a.set_volumes(0.0, 1.0, 1.0);
    a.render(3.0);
    let started = std::time::Instant::now();
    let before = cpu_seconds(started);
    std::hint::black_box(a.render(10.0));
    let muted = (cpu_seconds(started) - before) / 10.0;
    println!("mixer: {:.2}% with the music muted", 100.0 * muted);
    assert!(muted < 0.25);
}
