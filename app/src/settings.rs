//! What is kept between launches: settings, best time and best score, and the last guest name and crest.

use serde::{Deserialize, Serialize};
use sev_net::Guest;
use sev_sim::{Place, Scenario};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Graphics {
    #[default]
    Auto,
    Low,
    High,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub swap_hands: bool,
    pub stick_mm: f32,
    pub reduced_motion: bool,
    pub reduced_shake: bool,
    pub vibration: bool,
    pub music: f32,
    pub effects: f32,
    pub background: f32,
    pub graphics: Graphics,
    pub aim_help: bool,
    pub passages: bool,
    pub adaptive: bool,
    pub show_fps: bool,
    /// Text at 100, 115 or 130 %: 0, 1 or 2.
    pub text_size: u8,
    pub captions: bool,
    /// Attack marks in blue and orange.
    pub blue_orange: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            swap_hands: false,
            stick_mm: 11.0,
            reduced_motion: false,
            reduced_shake: false,
            vibration: true,
            music: 0.7,
            effects: 0.9,
            background: 0.8,
            graphics: Graphics::Auto,
            aim_help: true,
            passages: true,
            adaptive: true,
            show_fps: false,
            text_size: 0,
            captions: false,
            blue_orange: false,
        }
    }
}

pub const STICK_MM: [f32; 3] = [8.5, 11.0, 14.0];
pub const TEXT_SCALES: [f32; 3] = [1.0, 1.15, 1.3];

/// What the save looks like now. A file without a number is from before places had their own records.
pub const VERSION: u32 = 2;

/// The records of one place.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Best {
    /// Longest Endless run in seconds.
    pub time: u32,
    pub score: u32,
    /// Kept apart from the Endless records: a night is a fixed length.
    pub night: u32,
}

/// Lanterns needed before a place opens, by `Place::index`.
pub const NEEDED: [u32; 4] = [0, 1, 2, 4];

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Save {
    pub version: u32,
    pub settings: Settings,
    /// Records by place.
    pub bests: BTreeMap<String, Best>,
    /// The old save's records, which were the fair's. Read, carried over, never written.
    #[serde(skip_serializing)]
    best_time: u32,
    #[serde(skip_serializing)]
    best_score: u32,
    #[serde(skip_serializing)]
    night_score: u32,
    /// Lantern bits earned, by place.
    pub lanterns: BTreeMap<String, u8>,
    /// The place last chosen, by `Place::index`.
    pub last_place: u8,
    /// Endless was the last choice made. It only counts once Endless is open.
    pub endless: bool,
    pub name: String,
    pub crest: u8,
}

impl Default for Save {
    fn default() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1);
        let guest = random_guest(seed);
        Save {
            version: VERSION,
            settings: Settings::default(),
            bests: BTreeMap::new(),
            best_time: 0,
            best_score: 0,
            lanterns: BTreeMap::new(),
            night_score: 0,
            last_place: 0,
            endless: false,
            name: guest.name,
            crest: guest.crest,
        }
    }
}

impl Save {
    pub const FILE: &str = "severending.json";
    /// Where scripted players and test runs keep theirs, never the player's own.
    pub const TEST_FILE: &str = "severending-test.json";

    pub fn path(dir: &Path) -> PathBuf {
        dir.join(Save::FILE)
    }

    pub fn load(dir: &Path) -> Save {
        Save::load_from(dir, Save::FILE)
    }

    /// The save, or if it is broken or half written the last good one: what was about to be swapped in, then
    /// the one before.
    pub fn load_from(dir: &Path, file: &str) -> Save {
        let mut s = Save::candidates(dir, file)
            .iter()
            .find_map(|p| Save::read(p))
            .unwrap_or_default();
        s.sanitise();
        s
    }

    fn candidates(dir: &Path, file: &str) -> [PathBuf; 3] {
        [
            dir.join(file),
            dir.join(format!("{file}.new")),
            dir.join(format!("{file}.bak")),
        ]
    }

    fn read(path: &Path) -> Option<Save> {
        let bytes = std::fs::read(path).ok()?;
        // Without a number a file is the old kind, whatever `Default` says.
        let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        let version = value.as_object()?.get("version").and_then(|v| v.as_u64());
        let mut s: Save = serde_json::from_value(value).ok()?;
        s.version = version.unwrap_or(1) as u32;
        Some(s)
    }

    fn sanitise(&mut self) {
        let t = &mut self.settings;
        t.stick_mm = if t.stick_mm.is_finite() {
            t.stick_mm.clamp(6.0, 20.0)
        } else {
            11.0
        };
        t.text_size = t.text_size.min(TEXT_SCALES.len() as u8 - 1);
        t.music = t.music.clamp(0.0, 1.0);
        t.effects = t.effects.clamp(0.0, 1.0);
        t.background = t.background.clamp(0.0, 1.0);
        if self.version < 2 {
            let old = Best {
                time: self.best_time,
                score: self.best_score,
                night: self.night_score,
            };
            if old != Best::default() {
                self.bests.insert(PLACE.to_string(), old);
            }
        }
        (self.best_time, self.best_score, self.night_score) = (0, 0, 0);
        self.version = VERSION;
        self.last_place = self.last_place.min(3);
        self.crest %= CRESTS;
        if self.name.is_empty() || self.name.chars().count() > 16 {
            self.name = guest_name(0, 0);
        }
    }

    /// Written beside the old file and swapped in, so that a dead battery cannot lose it.
    pub fn store(&self, dir: &Path) {
        self.store_to(dir, Save::FILE);
    }

    pub fn store_to(&self, dir: &Path, file: &str) {
        let [path, new, bak] = Save::candidates(dir, file);
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(dir)?;
            let mut f = std::fs::File::create(&new)?;
            f.write_all(&serde_json::to_vec_pretty(self)?)?;
            f.sync_all()?;
            // Only a good file becomes the one to fall back on.
            if Save::read(&path).is_some() {
                std::fs::rename(&path, &bak)?;
            }
            std::fs::rename(&new, &path)?;
            // So that the names are on the disk as well.
            if let Ok(d) = std::fs::File::open(dir) {
                let _ = d.sync_all();
            }
            Ok(())
        };
        if let Err(e) = write() {
            log::warn!("could not save: {e}");
        }
    }

    pub fn guest(&self) -> Guest {
        Guest {
            name: self.name.clone(),
            crest: self.crest,
        }
    }

    pub fn lanterns_at(&self, place: &str) -> u8 {
        self.lanterns.get(place).copied().unwrap_or(0)
    }

    pub fn best(&self, place: Place) -> Best {
        self.bests
            .get(place_key(place))
            .copied()
            .unwrap_or_default()
    }

    /// The Try-out's records, apart from everybody else's.
    pub fn tryout_best(&self) -> Best {
        self.bests.get(TRYOUT).copied().unwrap_or_default()
    }

    /// Every lantern won, anywhere. Twelve in all.
    pub fn lantern_count(&self) -> u32 {
        Place::ALL
            .iter()
            .map(|&p| (self.lanterns_at(place_key(p)) & 7).count_ones())
            .sum()
    }

    /// Whether this phone may choose a place. It says nothing about whether the place is built.
    pub fn open(&self, place: Place) -> bool {
        self.lantern_count() >= NEEDED[place.index()]
    }

    /// Endless in a place opens once its night has been lasted.
    pub fn endless_open(&self, place: Place) -> bool {
        self.lanterns_at(place_key(place)) & 1 != 0
    }

    pub fn scenario(&self, place: Place) -> Scenario {
        if self.endless && self.endless_open(place) {
            Scenario::Run
        } else {
            Scenario::Night
        }
    }

    /// Record a finished night. A worse night never takes a lantern away.
    pub fn record_night(&mut self, place: &str, bits: u8, score: u32) {
        if bits != 0 {
            *self.lanterns.entry(place.to_string()).or_insert(0) |= bits & 7;
        }
        if score > 0 {
            let best = self.bests.entry(place.to_string()).or_default();
            best.night = best.night.max(score);
        }
    }

    /// Record a finished run. Time and score are kept separately.
    pub fn record(&mut self, place: Place, seconds: u32, score: u32) {
        self.record_as(place_key(place), seconds, score);
    }

    pub fn record_tryout(&mut self, seconds: u32, score: u32) {
        self.record_as(TRYOUT, seconds, score);
    }

    fn record_as(&mut self, key: &str, seconds: u32, score: u32) {
        let best = self.bests.entry(key.to_string()).or_default();
        best.time = best.time.max(seconds);
        best.score = best.score.max(score);
    }
}

pub const CRESTS: u8 = 8;

/// What the Try-out's records are kept under.
const TRYOUT: &str = "try-out";

/// The fair's name in the save.
pub const PLACE: &str = "lantern-fair";

/// The name a place's lanterns are kept under.
pub fn place_key(place: Place) -> &'static str {
    [PLACE, "bathhouse", "night-train", "snow-bell"][place.index()]
}

const FIRST: [&str; 32] = [
    "Brisk", "Merry", "Plucky", "Sly", "Jolly", "Nimble", "Dapper", "Bold", "Quiet", "Lucky",
    "Sunny", "Wily", "Spry", "Gentle", "Rowdy", "Zesty", "Mellow", "Dashing", "Cheery", "Sturdy",
    "Witty", "Breezy", "Canny", "Snappy", "Bonny", "Daring", "Humble", "Peppy", "Rosy", "Swift",
    "Tidy", "Chirpy",
];
const SECOND: [&str; 32] = [
    "Heron", "Badger", "Otter", "Plum", "Lantern", "Magpie", "Turnip", "Kettle", "Fox", "Newt",
    "Pepper", "Bramble", "Sparrow", "Dumpling", "Teapot", "Walrus", "Acorn", "Puffin", "Radish",
    "Moth", "Ferret", "Conker", "Pickle", "Wren", "Bun", "Gecko", "Thistle", "Stoat", "Toad",
    "Biscuit", "Marmot", "Rook",
];

pub fn guest_name(a: u8, b: u8) -> String {
    format!(
        "{} {}",
        FIRST[a as usize % FIRST.len()],
        SECOND[b as usize % SECOND.len()]
    )
}

/// The word indices of a generated name, so a Bluetooth advert can carry it in two bytes.
pub fn name_indices(name: &str) -> Option<(u8, u8)> {
    let (a, b) = name.split_once(' ')?;
    Some((
        FIRST.iter().position(|w| *w == a)? as u8,
        SECOND.iter().position(|w| *w == b)? as u8,
    ))
}

pub fn random_guest(seed: u64) -> Guest {
    // splitmix64
    let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    Guest {
        name: guest_name(z as u8, (z >> 8) as u8),
        crest: ((z >> 16) % CRESTS as u64) as u8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_short_and_round_trip() {
        for a in 0..32 {
            for b in 0..32 {
                let n = guest_name(a, b);
                assert!(n.len() <= 16, "{n}");
                assert_eq!(name_indices(&n), Some((a, b)));
            }
        }
    }

    #[test]
    fn an_old_save_loads_and_nothing_is_lost() {
        let dir = std::env::temp_dir().join(format!("severending-old-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            Save::path(&dir),
            br#"{"settings":{"swap_hands":true,"music":0.4,"effects":0.5},"best_time":94,"best_score":1020,"name":"Brisk Fox","crest":3}"#,
        )
        .unwrap();
        let s = Save::load(&dir);
        let fair = s.best(Place::Fair);
        assert_eq!((fair.time, fair.score, s.crest), (94, 1020, 3));
        assert_eq!((s.settings.music, s.settings.background), (0.4, 0.8));
        assert_eq!((fair.night, s.lanterns_at(PLACE)), (0, 0));
        assert!(s.settings.swap_hands && !s.endless_open(Place::Fair));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lanterns_are_only_ever_added() {
        let mut s = Save {
            endless: true,
            ..Save::default()
        };
        assert_eq!(
            s.scenario(Place::Fair),
            Scenario::Night,
            "closed until a night is lasted"
        );
        s.record_night(PLACE, 0, 500);
        assert!(!s.endless_open(Place::Fair));
        s.record_night(PLACE, 0b101, 3300);
        s.record_night(PLACE, 0b011, 900);
        s.record_night(PLACE, 0, 100);
        let fair = s.best(Place::Fair);
        assert_eq!((s.lanterns_at(PLACE), fair.night), (0b111, 3300));
        assert_eq!((fair.time, fair.score), (0, 0), "Endless records untouched");
        assert!(s.endless_open(Place::Fair));
        assert_eq!(s.scenario(Place::Fair), Scenario::Run);
        s.endless = false;
        assert_eq!(s.scenario(Place::Fair), Scenario::Night);
    }

    #[test]
    fn save_round_trips_and_keeps_bests_apart() {
        let dir = std::env::temp_dir().join(format!("severending-test-{}", std::process::id()));
        let mut s = Save::load(&dir);
        s.record(Place::Fair, 90, 900);
        s.record(Place::Fair, 70, 1200);
        s.settings.swap_hands = true;
        s.store(&dir);
        let back = Save::load(&dir);
        let fair = back.best(Place::Fair);
        assert_eq!((fair.time, fair.score), (90, 1200));
        assert_eq!(back, s);
        std::fs::write(Save::path(&dir), b"{\"stick").unwrap();
        assert_eq!(
            Save::load(&dir).best(Place::Fair).score,
            0,
            "nothing older to fall back on"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("severending-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn with(bits: &[(Place, u8)]) -> Save {
        let mut s = Save::default();
        for &(p, b) in bits {
            s.record_night(place_key(p), b, 0);
        }
        s
    }

    #[test]
    fn every_place_opens_at_its_count() {
        let open = |s: &Save| Place::ALL.map(|p| s.open(p));
        assert_eq!(open(&with(&[])), [true, false, false, false]);
        assert_eq!(open(&with(&[(Place::Fair, 1)])), [true, true, false, false]);
        assert_eq!(open(&with(&[(Place::Fair, 3)])), [true, true, true, false]);
        assert_eq!(open(&with(&[(Place::Fair, 7)])), [true, true, true, false]);
        assert_eq!(
            open(&with(&[(Place::Fair, 7), (Place::Bath, 1)])),
            [true; 4]
        );
        let all = with(&Place::ALL.map(|p| (p, 7)));
        assert_eq!(all.lantern_count(), 12);
    }

    #[test]
    fn endless_opens_place_by_place() {
        let s = with(&[(Place::Bath, 1), (Place::Fair, 2)]);
        assert_eq!(
            Place::ALL.map(|p| s.endless_open(p)),
            [false, true, false, false]
        );
    }

    #[test]
    fn todays_records_become_the_fairs_and_stay_so() {
        let dir = temp("carry");
        let old = br#"{"best_time":94,"best_score":1020,"night_score":2140,"lanterns":{"lantern-fair":5},"name":"Brisk Fox","crest":3}"#;
        std::fs::write(Save::path(&dir), old).unwrap();
        let s = Save::load(&dir);
        let want = Best {
            time: 94,
            score: 1020,
            night: 2140,
        };
        assert_eq!((s.best(Place::Fair), s.lantern_count()), (want, 2));
        assert_eq!(s.best(Place::Bath), Best::default());
        s.store(&dir);
        let kept = std::fs::read(dir.join(format!("{}.bak", Save::FILE))).unwrap();
        assert_eq!(kept, old, "today's file is the first to fall back on");
        assert_eq!(Save::load(&dir), s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_file_falls_back_to_the_last_good_one() {
        let dir = temp("broken");
        let first = with(&[(Place::Fair, 1)]);
        first.store(&dir);
        let mut second = first.clone();
        second.record_night(PLACE, 2, 500);
        second.store(&dir);
        for broken in [
            &b""[..],
            b"{\"version\":2,\"lant",
            b"[1,2]",
            b"\0\0\0\0",
            br#"{"lanterns":7}"#,
        ] {
            std::fs::write(Save::path(&dir), broken).unwrap();
            assert_eq!(Save::load(&dir), first, "{broken:?}");
        }
        // Saving over a broken file does not spoil the good one behind it.
        second.store(&dir);
        std::fs::write(Save::path(&dir), b"{").unwrap();
        assert_eq!(Save::load(&dir), first);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn power_may_be_cut_between_any_two_writes() {
        let dir = temp("power");
        let [main, new, bak] = Save::candidates(&dir, Save::FILE);
        let old = with(&[(Place::Fair, 1)]);
        let next = with(&[(Place::Fair, 3)]);
        let bytes = |s: &Save| serde_json::to_vec_pretty(s).unwrap();
        // Half the new file written.
        std::fs::write(&main, bytes(&old)).unwrap();
        std::fs::write(&new, &bytes(&next)[..20]).unwrap();
        assert_eq!(Save::load(&dir), old);
        // All of it written, nothing swapped.
        std::fs::write(&new, bytes(&next)).unwrap();
        assert_eq!(Save::load(&dir), old);
        // The old one moved aside, the new one not yet in its place.
        std::fs::rename(&main, &bak).unwrap();
        assert_eq!(Save::load(&dir), next);
        // The very first save of all, cut before the swap.
        std::fs::remove_file(&bak).unwrap();
        assert_eq!(Save::load(&dir), next);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
