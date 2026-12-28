//! The recordings: budgets, edits, the loops, and the licence ledger.

use sev_audio::{Audio, Mood, Offline, Place, Sfx, CREDITS, SR};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const LEDGER: &str = include_str!("../assets/SOURCES.tsv");

fn peak(d: &[f32]) -> f32 {
    d.iter().fold(0.0f32, |m, s| m.max(s.abs()))
}

fn rms(d: &[f32]) -> f32 {
    (d.iter().map(|s| s * s).sum::<f32>() / d.len().max(1) as f32).sqrt()
}

#[test]
fn budgets_hold() {
    let clips = Offline::clips();
    let embedded: usize = clips.iter().map(|c| c.1).sum();
    let memory = Offline::new().bytes();
    println!(
        "{} clips, {:.2} MB embedded, {:.1} MB in memory, built in {:?}",
        clips.len(),
        embedded as f64 / 1e6,
        memory as f64 / 1e6,
        Offline::build_time()
    );
    assert!(embedded < 14_000_000, "{embedded}");
    assert!(memory < 60_000_000, "{memory}");
}

#[test]
fn every_clip_decodes_clean() {
    for (name, _, data) in Offline::clips() {
        let data = data.unwrap_or_else(|| panic!("{name} does not decode"));
        assert!(data.iter().all(|s| s.is_finite()), "{name}");
        // The codec may overshoot a little; more would mean the edit was clipped.
        assert!((0.3..1.2).contains(&peak(&data)), "{name} {}", peak(&data));
        let dc = data.iter().sum::<f32>() / data.len() as f32;
        assert!(dc.abs() < 0.005, "{name} dc {dc}");
        // The loops have no start and no end.
        let loops = ["fair_", "bath_room", "train_rails", "snow_wind"];
        if loops.iter().any(|l| name.starts_with(l)) {
            continue;
        }
        assert!(data[0].abs() < 0.03, "{name} starts with a click");
        assert!(peak(&data[data.len() - 24..]) < 0.01, "{name} ends in one");
    }
}

/// Milliseconds until a sound is properly under way.
fn attack(d: &[f32]) -> f32 {
    let head = peak(&d[..d.len().min(SR as usize / 4)]);
    d.iter().position(|s| s.abs() > head * 0.25).unwrap_or(0) as f32 / SR * 1000.0
}

#[test]
fn hits_and_plucks_land_at_once() {
    use Sfx::*;
    let a = Offline::new();
    let mut late = Vec::new();
    for sfx in [
        Slice, Clack, Snick, Bat, Punch, Kick, Snap, Hurt, Land, StepSoft, GloveTap, StallCrack,
        StallCrash, DrumCall, NightBell, Go, Tick, UiTap, UiBack, UiReady, BellOpen, BellCross,
        BellDone,
    ] {
        for raw in a.variants(sfx) {
            late.push((format!("{sfx:?}"), attack(raw)));
        }
    }
    // A slow stroke would drag behind the beat.
    let struck = [
        "koto_",
        "shamisen_",
        "odaiko_",
        "chu_",
        "shime_",
        "rim_",
        "block",
        "kane_",
        "chiki_",
        "marimba_",
        "chime_",
        "tok",
    ];
    for (name, _, data) in Offline::clips() {
        if struck.iter().any(|s| name.starts_with(s)) {
            late.push((name.into(), attack(&data.unwrap())));
        }
    }
    late.retain(|l| l.1 > 5.0);
    assert!(late.is_empty(), "late, in ms: {late:?}");
}

#[test]
fn common_sounds_do_not_repeat() {
    use Sfx::*;
    let a = Offline::new();
    for sfx in [Swing, Slice, Clack, Snick, Bat, StepSoft] {
        assert!(a.variants(sfx).len() >= 6, "{sfx:?}");
    }
    for (sfx, place) in [
        (Join, Place::Fair),
        (StepSnow, Place::Snow),
        (StepPath, Place::Snow),
        (RollWet, Place::Bath),
    ] {
        assert!(Offline::at(place).variants(sfx).len() >= 6, "{sfx:?}");
    }
    let synthesised: Vec<Sfx> = Sfx::ALL
        .into_iter()
        .filter(|&s| !Offline::recorded(s))
        .collect();
    assert_eq!(synthesised, [Squeak, HelpCall]);
}

#[test]
fn the_fair_goes_round_without_a_seam() {
    let a = Offline::new();
    let loops = a.background();
    assert_eq!(loops.len(), 3);
    for (i, d) in loops.iter().enumerate() {
        let n = d.len();
        let step = |k: usize| (d[(k + 1) % n] - d[k % n]).abs();
        let usual = (0..n - 1).map(step).fold(0.0, f32::max);
        assert!(step(n - 1) <= usual, "loop {i} jumps at the seam");
        // A tenth of a second across the seam against every other tenth.
        let w = SR as usize / 10;
        let across: Vec<f32> = (n - w / 2..n + w / 2).map(|k| d[k % n]).collect();
        let mut all: Vec<f32> = d.chunks_exact(w).map(rms).collect();
        all.sort_by(f32::total_cmp);
        let (low, high) = (all[0], all[all.len() - 1]);
        let r = rms(&across);
        assert!(r >= low && r <= high, "loop {i}: {r} not in {low}..{high}");
        assert!(r > all[all.len() / 2] * 0.6, "loop {i} dips at the seam");
    }
    // Different lengths, so the whole does not come round again within an hour.
    let secs: Vec<usize> = loops.iter().map(|d| d.len() / SR as usize).collect();
    let gcd = |mut a: usize, mut b: usize| {
        while b > 0 {
            (a, b) = (b, a % b);
        }
        a
    };
    let together = secs.iter().fold(1, |l, &s| l * s / gcd(l, s));
    assert!(together > 3_600, "{secs:?}");
}

#[test]
fn background_has_its_own_volume_and_belongs_to_the_run() {
    let level = |mood: Mood, background: f32| {
        let mut a = Offline::new();
        a.set_volumes(0.0, 0.0, background);
        a.set_mood(mood);
        a.duck(1.0, 20.0);
        a.render(6.0);
        rms(&a.render(6.0))
    };
    let full = level(Mood::Run { pressure: 0.5 }, 1.0);
    println!("the fair: {:.1} dBFS", 20.0 * full.log10());
    assert!(full > 0.002 && full < 0.05, "{full}");
    let half = level(Mood::Peril { pressure: 0.5 }, 0.5);
    assert!((half / full - 0.5).abs() < 0.1, "{half} against {full}");
    assert!(level(Mood::Run { pressure: 0.5 }, 0.0) < 1.0e-4);
    assert!(level(Mood::Menu, 1.0) < 1.0e-4);
    Audio::silent().set_volumes(1.0, 1.0, 0.7);
}

type Rows = BTreeMap<&'static str, Vec<&'static str>>;

/// Ledger rows by file, split into the downloads and what was made here.
fn ledger() -> (Rows, Rows) {
    let mut lines = LEDGER.lines();
    let columns = lines.next().unwrap().split('\t').count();
    let (mut got, mut made) = (BTreeMap::new(), BTreeMap::new());
    for line in lines {
        let row: Vec<&str> = line.split('\t').collect();
        assert_eq!(row.len(), columns, "{line}");
        let to = match row[1] {
            "downloaded" => &mut got,
            "original" => &mut made,
            other => panic!("{other}"),
        };
        assert!(to.insert(row[0], row).is_none(), "listed twice: {line}");
    }
    (got, made)
}

#[test]
fn every_clip_is_in_the_ledger_and_the_other_way_round() {
    let (_, made) = ledger();
    let listed: BTreeSet<String> = made.keys().map(|f| f.to_string()).collect();
    let embedded: BTreeSet<String> = Offline::clips()
        .iter()
        .map(|c| format!("clips/{}.ogg", c.0))
        .collect();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/clips");
    let on_disk: BTreeSet<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|f| format!("clips/{}", f.unwrap().file_name().to_string_lossy()))
        .collect();
    assert_eq!(embedded, listed);
    assert_eq!(on_disk, listed);
}

#[test]
fn every_recording_used_is_cc0_and_recorded_as_such() {
    let (got, made) = ledger();
    let mut used = BTreeSet::new();
    for (file, row) in &made {
        assert_eq!((row[2], row[5]), ("Decented", "CC BY 4.0"), "{file}");
        if row[9] == "synthesised" {
            continue;
        }
        for part in row[9].split("; ") {
            let download = part.split('!').next().unwrap();
            assert!(got.contains_key(download), "{file} uses unlisted {part}");
            used.insert(download);
        }
    }
    for (file, row) in &got {
        assert_eq!(row[5], "CC0 1.0", "{file}");
        assert!(!row[2].is_empty() && !row[6].is_empty(), "{file}");
        assert!(row[3].starts_with("https://") && row[4].starts_with("https://"));
        assert!(row[8].len() == 64 && row[8].bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(row[9] == "not used", !used.contains(file), "{file}");
        if used.contains(file) {
            assert!(CREDITS.contains(row[2]), "{} is not credited", row[2]);
        }
    }
    assert!(CREDITS.lines().all(|l| l.chars().count() <= 70));
}

#[test]
fn the_licence_is_complete() {
    let licence = include_str!("../assets/LICENCE.md");
    for must in [
        "by Decented",
        "https://creativecommons.org/licenses/by/4.0/",
        "MIT",
        "CC0 1.0",
    ] {
        assert!(licence.contains(must), "{must}");
    }
    let text = include_str!("../assets/CC-BY-4.0.txt");
    assert!(text.starts_with("Attribution 4.0 International"));
    assert!(text.contains("Section 8 -- Interpretation."));
}
