//! Every way through the Try-out: first button by button, then at random. It has its own screens and never shows one of the normal game's.

use crate::audio_glue::Audio;
use crate::cli::Options;
use crate::game::{Game, Screen, TouchPhase};
use crate::layout_tests::{frame, press, words_of};
use crate::platform::{bt, Platform};
use crate::ui::hud::pause_rect;
use egui::{pos2, Pos2};
use sev_net::Phase;
use sev_render::Library;
use sev_sim::{Place, Scenario};
use std::collections::BTreeSet;

/// A phone on which nobody may touch a radio.
struct NoRadio;

impl Platform for NoRadio {
    fn nearby(&mut self, _: bool) {
        panic!("the Try-out has no business with the network");
    }
    fn bluetooth(&mut self) -> Option<&mut dyn bt::Radio> {
        panic!("the Try-out has no business with Bluetooth");
    }
    fn has_vibrator(&self) -> bool {
        true
    }
}

/// What only the normal game says.
const NOT_HERE: [&str; 14] = [
    "Play nearby",
    "Practice alone",
    "Where to?",
    "Lantern Fair",
    "Bathhouse",
    "Night Train",
    "Host",
    "Search",
    "Ready",
    "Start",
    "Night",
    "Endless",
    "Team score",
    "Horde matches your skill",
];

fn start(seed: u64) -> Game {
    let opts = Options {
        seed: Some(seed),
        tryout: true,
        ..Options::default()
    };
    Game::new(
        opts,
        None,
        &Library::default(),
        Box::new(NoRadio),
        Audio::silent(),
    )
}

/// Draw a frame, make sure it belongs to the Try-out, and say which screen it is.
fn step(g: &mut Game) -> String {
    let words = words_of(&frame(g, 0));
    for w in &words {
        assert!(
            !NOT_HERE.contains(&w.as_str()),
            "{w:?} is on screen: {words:?}"
        );
    }
    assert!(!g.choosing);
    assert_eq!(g.place(), Place::Fair);
    let settings = words.iter().any(|w| w == "Text size");
    let Some(run) = &g.run else {
        assert!(
            matches!(
                g.screen,
                Screen::Title | Screen::Settings | Screen::Credits | Screen::Licences
            ),
            "{:?} without a run",
            g.screen
        );
        return format!("{:?}", g.screen);
    };
    let (view, config) = (run.view(), run.view().config);
    assert_eq!((config.scenario, config.players), (Scenario::Tryout, 1));
    let name = match view.phase {
        Phase::Countdown(_) => "Countdown",
        Phase::Playing => "Playing",
        Phase::Paused { .. } => "Paused",
        Phase::Resuming(_) => "Resuming",
        Phase::Results => "Results",
        ref other => panic!("{other:?} in the Try-out"),
    };
    format!("{name}{}", if settings { " with settings" } else { "" })
}

fn until(g: &mut Game, want: &str, seconds: f32) {
    let mut at = String::new();
    for _ in 0..(seconds * 10.0) as u32 {
        at = step(g);
        if at == want {
            return;
        }
    }
    panic!("still at {at} after {seconds} s, not at {want}");
}

/// Put a finger down and lift it again.
fn tap(g: &mut Game, at: Pos2) {
    let ppp = crate::game::ui_ppp((2400, 1080), 2.625);
    let px = (at.x * ppp, at.y * ppp);
    g.touch(5, TouchPhase::Down, px, 0.0);
    step(g);
    g.touch(5, TouchPhase::Up, px, 0.0);
    step(g);
}

/// Somebody presses Home and comes back, in the order Android tells it.
fn away(g: &mut Game) {
    g.background();
    g.background();
    g.hidden();
    assert!(!g.background_tick(1.0), "alone it simply stops");
    g.foreground();
    g.foreground();
}

#[test]
fn every_button_of_the_tryout_stays_in_the_tryout() {
    let mut g = start(5);
    let now = |g: &mut Game, want: &str| {
        step(g);
        assert_eq!(step(g), want);
    };
    let back = |g: &mut Game| tap(g, g.safe().min + egui::vec2(42.0, 36.0));

    now(&mut g, "Title");
    away(&mut g);
    now(&mut g, "Title");
    for (button, screen) in [("Settings", "Settings"), ("Credits", "Credits")] {
        for by_key in [false, true] {
            press(&mut g, button);
            now(&mut g, screen);
            away(&mut g);
            now(&mut g, screen);
            if by_key {
                g.back();
            } else {
                back(&mut g);
            }
            now(&mut g, "Title");
        }
    }
    press(&mut g, "Credits");
    for by_key in [false, true] {
        press(&mut g, "Licences");
        now(&mut g, "Licences");
        away(&mut g);
        now(&mut g, "Licences");
        if by_key {
            g.back();
        } else {
            back(&mut g);
        }
        now(&mut g, "Credits");
    }
    g.back();
    now(&mut g, "Title");

    // A count in is left alone by Back, and goes on after a look at another app.
    press(&mut g, "Play");
    now(&mut g, "Countdown");
    g.back();
    away(&mut g);
    now(&mut g, "Countdown");
    until(&mut g, "Playing", 5.0);

    // Every way into a pause, and every way out of one.
    for way in 0..3 {
        match way {
            0 => {
                let pause = pause_rect(g.safe()).center();
                tap(&mut g, pause);
            }
            1 => g.back(),
            _ => away(&mut g),
        }
        now(&mut g, "Paused");
        press(&mut g, "Settings");
        now(&mut g, "Paused with settings");
        away(&mut g);
        now(&mut g, "Paused with settings");
        if way == 0 {
            back(&mut g);
        } else {
            g.back();
        }
        now(&mut g, "Paused");
        if way == 1 {
            g.back();
        } else {
            press(&mut g, "Resume");
        }
        now(&mut g, "Resuming");
        if way == 2 {
            away(&mut g);
            now(&mut g, "Paused");
            press(&mut g, "Resume");
        }
        g.back();
        until(&mut g, "Playing", 5.0);
    }
    g.back();
    press(&mut g, "Leave");
    now(&mut g, "Title");

    // Nobody lifts a finger until the samurai is down, three times over.
    press(&mut g, "Play");
    for end in ["Play again", "Leave", "Back"] {
        until(&mut g, "Results", 900.0);
        for _ in 0..30 {
            step(&mut g);
        }
        away(&mut g);
        now(&mut g, "Results");
        match end {
            "Back" => g.back(),
            _ => press(&mut g, end),
        }
        now(
            &mut g,
            if end == "Play again" {
                "Countdown"
            } else {
                "Title"
            },
        );
        if end == "Leave" {
            press(&mut g, "Play");
        }
    }
    assert!(!g.quit);
    g.back();
    assert!(g.quit, "back on the first screen closes the app");
}

/// Fingers that know nothing, on every button there is.
#[test]
fn no_way_out_of_the_tryout_is_found_by_chance() {
    let mut seen = BTreeSet::new();
    let mut presses = 0;
    for seed in 1..=6u64 {
        let mut dice = seed;
        let mut roll = move |n: u64| {
            dice ^= dice << 13;
            dice ^= dice >> 7;
            dice ^= dice << 17;
            dice % n
        };
        let mut g = start(seed);
        seen.insert(step(&mut g));
        for _ in 0..1500 {
            match roll(12) {
                0..=5 => {
                    let hits = g.hits().to_vec();
                    if !hits.is_empty() {
                        presses += 1;
                        tap(&mut g, hits[roll(hits.len() as u64) as usize].center());
                    }
                }
                6 => {
                    let s = g.safe();
                    let at = |a: f32, b: f32, k: u64| a + (b - a) * k as f32 / 1000.0;
                    let (x, y) = (roll(1000), roll(1000));
                    let spot = pos2(at(s.left(), s.right(), x), at(s.top(), s.bottom(), y));
                    tap(&mut g, spot);
                }
                7 => {
                    g.back();
                    if g.quit {
                        g = start(seed + roll(1000));
                    }
                }
                8 => away(&mut g),
                // Now and then somebody puts the phone down until it is over.
                9 if roll(6) == 0 => {
                    for _ in 0..1500 {
                        seen.insert(step(&mut g));
                    }
                }
                _ => {
                    for _ in 0..roll(40) {
                        seen.insert(step(&mut g));
                    }
                }
            }
            seen.insert(step(&mut g));
        }
    }
    let all = [
        "Countdown",
        "Credits",
        "Licences",
        "Paused",
        "Paused with settings",
        "Playing",
        "Results",
        "Resuming",
        "Settings",
        "Title",
    ];
    assert_eq!(seen.iter().map(String::as_str).collect::<Vec<_>>(), all);
    assert!(presses > 2000, "only {presses} buttons were pressed");
}
