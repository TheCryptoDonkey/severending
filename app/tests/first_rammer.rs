//! A shared night of two phones, each a whole game with a save of its own on the disk, over the net and played to the results by scripted thumbs. Rammers
//! come, run and slam as the rules have it, and nothing is written in by hand but the thumbs: whatever ends the night ends it.

use sev_net::{Guest, Phase, Room, Session, View};
use sev_sim::bot::Bot;
use sev_sim::{AttackKind, Event, Mind, Place, PlayerInput, RunConfig, Scenario};
use severending::audio_glue::Audio;
use severending::cli::Options;
use severending::game::{FrameIn, Game, Insets};
use severending::net_glue::Run;
use severending::platform::Desktop;
use severending::render_glue::library;
use severending::settings::{place_key, Save};
use severending::ui::tip::Tip;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

const DT: f32 = 1.0 / 60.0;

/// What went by on one phone.
#[derive(Default, Clone)]
struct Seen {
    runs: u32,
    slams: u32,
    /// Every hurt that counts, in the order it was told: who, what is left of their balance, which piece, of what kind, by which attack.
    hurts: Vec<(u8, u8, u32, String, String)>,
    /// What each piece last wound up.
    wound: HashMap<u32, AttackKind>,
}

/// A real session. Only the thumbs are not a person's.
struct Thumbs(Session, Bot, Rc<RefCell<Seen>>);

impl Run for Thumbs {
    fn update(&mut self, dt: f32, _: PlayerInput) {
        let view = self.0.view();
        let input = if view.phase == Phase::Playing {
            self.1.input(&view.world)
        } else {
            PlayerInput::default()
        };
        self.0.update(dt, input);
    }
    fn view(&self) -> &View {
        self.0.view()
    }
    fn drain_events(&mut self) -> Vec<Event> {
        let events = self.0.drain_events();
        let mut seen = self.2.borrow_mut();
        let pieces = &self.0.view().world.pieces;
        for e in &events {
            if let Event::WindUp { piece, attack } = *e {
                seen.wound.insert(piece, attack);
            }
            if let Event::Hurt {
                player,
                piece,
                balance,
            } = *e
            {
                let kind = pieces.iter().find(|p| p.id == piece).map(|p| p.kind);
                let by = (format!("{kind:?}"), format!("{:?}", seen.wound.get(&piece)));
                seen.hurts.push((player, balance, piece, by.0, by.1));
            }
            match e {
                Event::WindUp { attack, .. } if *attack == AttackKind::Ram => seen.runs += 1,
                Event::WindUp { attack, .. } if *attack == AttackKind::Slam => seen.slams += 1,
                _ => {}
            }
        }
        events
    }
    fn set_ready(&mut self, ready: bool) {
        self.0.set_ready(ready);
    }
    fn start_now(&mut self) {}
    fn pause(&mut self) {}
    fn resume(&mut self) {}
    fn play_again(&mut self) {
        self.0.play_again();
    }
    fn leave(&mut self) {
        self.0.leave();
    }
}

struct Phone {
    game: Game,
    dir: PathBuf,
    seen: Rc<RefCell<Seen>>,
    /// What it has said about Rammers, and in which tick of the night.
    tips: Vec<(String, u32)>,
    calls: u32,
    before: Save,
}

impl Phone {
    /// With settings and records from earlier evenings, written to the disk and read by the game from there.
    fn new(name: &str, me: usize, seed: u64, session: Session) -> Phone {
        let dir = std::env::temp_dir().join(format!("first_rammer-{}-{name}", std::process::id()));
        let mut save = Save::load(&dir);
        (save.name, save.crest) = (name.into(), 1 + me as u8);
        save.settings.captions = true;
        save.settings.text_size = 1 + me as u8;
        save.settings.blue_orange = me == 1;
        save.settings.music = 0.25;
        save.record_night(place_key(Place::Bath), 0b011, 1234);
        save.record_night(place_key(Place::Fair), 0, 10);
        save.record(Place::Bath, 77, 654);
        save.store_to(&dir, Save::FILE);
        let (models, _) = library(Place::Fair);
        let mut game = Game::new(
            Options::default(),
            Some(dir.clone()),
            &models,
            Box::new(Desktop),
            Audio::silent(),
        );
        assert_eq!(game.save, save, "read as it was written");
        let seen = Rc::new(RefCell::new(Seen::default()));
        let bot = Bot::new(me, seed ^ me as u64, 20);
        game.run = Some(Box::new(Thumbs(session, bot, seen.clone())));
        Phone {
            game,
            dir,
            seen,
            tips: Vec::new(),
            calls: 0,
            before: save,
        }
    }
    fn frame(&mut self) {
        self.game.frame(&FrameIn {
            dt: DT,
            size_px: (2400, 1080),
            native_ppp: 2.625,
            mm_per_px: 0.06,
            insets: Insets::default(),
        });
        let tick = self.view().world.tick;
        if let (Some(tip), Some(_)) = (self.game.tips.now(), self.game.tip_plate()) {
            let line = tip.line().to_string();
            if self.tips.last().is_none_or(|t| t.0 != line) {
                self.tips.push((line, tick));
            }
        }
        // The call of a run, not that of a slam.
        let calls =
            |s: &&sev_stage::Sound| s.sfx == sev_audio::Sfx::DrumHup && s.warns && s.pitch < 1.2;
        self.calls += self.game.stage.sounds().iter().filter(calls).count() as u32;
    }
    fn view(&self) -> &View {
        self.game.run.as_ref().expect("a run").view()
    }
}

#[test]
fn two_phones_meet_a_rammer_and_keep_what_they_have_won() {
    let seed = std::env::var("SEV_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    let config = RunConfig {
        scenario: Scenario::Night,
        seed,
        ..RunConfig::default()
    };
    let person = |name: &str, crest| Guest {
        name: name.into(),
        crest,
    };
    let host = Session::host_wifi_on(person("Heron", 1), config, 41_371).expect("a room");
    let port = host.local_addr().expect("an address").port();
    let guest = Session::join_wifi(person("Otter", 2), &Room::at(([127, 0, 0, 1], port).into()));
    let mut phones = [
        Phone::new("Heron", 0, seed, host),
        Phone::new("Otter", 1, seed, guest),
    ];
    let step = |phones: &mut [Phone; 2]| {
        phones.iter_mut().for_each(Phone::frame);
        std::thread::sleep(Duration::from_micros(200));
    };
    let phases = |p: &[Phone; 2]| [p[0].view().phase, p[1].view().phase];
    let mut n = 0;
    while phases(&phones) != [Phase::Lobby; 2] || phones[0].view().seats.len() < 2 {
        step(&mut phones);
        n += 1;
        assert!(n < 3000, "{:?}", phases(&phones));
    }
    for p in &mut phones {
        p.game.run.as_mut().expect("a run").set_ready(true);
    }
    let mut n = 0;
    let mut wound = [0; 2];
    while phases(&phones) != [Phase::Results; 2] {
        step(&mut phones);
        let winds = |w: &sev_sim::World, a: AttackKind| {
            let at = |m: &Mind| matches!(m, Mind::WindUp { attack, .. } if *attack == a);
            w.pieces.iter().any(|p| at(&p.mind)) as u32
        };
        let world = &phones[0].view().world;
        wound[0] += winds(world, AttackKind::Ram);
        wound[1] += winds(world, AttackKind::Slam);
        n += 1;
        assert!(n < 25_000, "{:?}", phases(&phones));
    }
    (0..120).for_each(|_| step(&mut phones));
    for p in &phones {
        let (w, seen) = (&p.view().world, p.seen.borrow());
        println!(
            "seed {seed}, {}: over in tick {}, {:?}, {:?}, {} rescues; {} runs and {} slams begun by the rules, {} calls, said {:?}",
            p.before.name, w.tick, w.over, w.score, w.rescues, seen.runs, seen.slams, p.calls, p.tips
        );
    }
    for p in &phones {
        let (seen, name) = (p.seen.borrow(), &p.before.name);
        assert!(seen.runs > 0 && p.calls > 0, "{name}: no Rammer ran");
        let said = |tip: Tip| p.tips.iter().filter(|t| t.0 == tip.line()).count();
        assert_eq!(said(Tip::Run), 1, "{name}: once, whatever comes later");
        // In this night there are slams near both of them as well.
        assert!(
            seed != 1 || (seen.slams > 0 && said(Tip::Slam) == 1),
            "{name}"
        );
    }
    println!(
        "pictures with a run wound up {}, with a slam {}",
        wound[0], wound[1]
    );
    // One by one, for each samurai in the order they came.
    let of = |i: usize, who: u8| -> Vec<_> {
        let seen = phones[i].seen.borrow();
        seen.hurts.iter().filter(|h| h.0 == who).cloned().collect()
    };
    let (mut compared, mut differ) = (0, Vec::new());
    for who in 0..2 {
        let (host, guest) = (of(0, who), of(1, who));
        for n in 0..host.len().max(guest.len()) {
            compared += 1;
            if host.get(n) != guest.get(n) {
                differ.push((n, host.get(n).cloned(), guest.get(n).cloned()));
            }
        }
    }
    println!(
        "{compared} hurts compared one by one, {} differ: {differ:?}",
        differ.len()
    );
    println!("on the host: {:?}", phones[0].seen.borrow().hurts);
    assert!(compared > 0 && differ.is_empty(), "{differ:?}");
    let [a, b] = [0, 1].map(|i| &phones[i].view().world);
    assert_eq!(
        (a.over, a.score, a.rescues),
        (b.over, b.score, b.rescues),
        "both show the same end"
    );
    assert!(a.over.is_some());
    let (total, passages) = (a.score.total(config.passages), a.score.passages);
    for p in &phones {
        let (was, name) = (&p.before, &p.before.name);
        // Read again as after a restart.
        let read = Save::load(&p.dir);
        assert_eq!(read, p.game.save, "{name}");
        let (fair, bath) = (place_key(Place::Fair), place_key(Place::Bath));
        let won = sev_sim::lanterns(&p.view().world, &p.view().config);
        println!(
            "{name}: {total} points, {passages} passages, lanterns {won:03b}; the save: {:?}",
            read.bests
        );
        assert_eq!(
            read.lanterns_at(fair),
            won,
            "{name}: the lanterns of this night"
        );
        assert_eq!(
            read.best(Place::Fair).night,
            total.max(10),
            "{name}: the score of this night"
        );
        assert_ne!(read.bests, was.bests, "{name}: nothing new was written");
        assert_eq!(read.lanterns_at(bath), was.lanterns_at(bath), "{name}");
        assert_eq!(read.best(Place::Bath), was.best(Place::Bath), "{name}");
        assert_eq!(read.settings, was.settings, "{name}");
        assert_eq!((&read.name, read.crest), (&was.name, was.crest));
    }
}
