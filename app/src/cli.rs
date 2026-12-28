//! Command line, and the same flags from the Android intent's "args" extra.

use sev_sim::{Place, Scenario};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Options {
    pub shot: Option<String>,
    pub out: Option<PathBuf>,
    pub size: (u32, u32),
    pub ppp: f32,
    pub at: f32,
    pub scenario: Option<Scenario>,
    pub place: Option<Place>,
    /// Be the Try-out: an app of its own, for one player. Always so in a build with that feature.
    pub tryout: bool,
    /// Read and write the test save, as a scripted player does.
    pub test_save: bool,
    pub seed: Option<u64>,
    pub bot: bool,
    pub host: bool,
    pub join_first: bool,
    /// Host or join over Bluetooth instead of Wi-Fi.
    pub bluetooth: bool,
    pub fps: bool,
    /// Play and draw this many seconds without a window, as fast as it goes. Desktop only.
    pub soak: Option<f32>,
    /// Whoever plays then cannot fall.
    pub steady: bool,
    /// Hold one picture quality: a tier and a render scale.
    pub quality: Option<(sev_render::Tier, f32)>,
    pub log_perf: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub quit_after: Option<f32>,
    pub swap_hands: bool,
    /// Text size for screenshots: 0, 1 or 2.
    pub text_size: u8,
    /// Safe-area insets for screenshots, in points: left, top, right, bottom.
    pub insets: [f32; 4],
}

impl Default for Options {
    fn default() -> Self {
        Options {
            shot: None,
            out: None,
            size: (2400, 1080),
            ppp: 2.625,
            at: 1.5,
            scenario: None,
            place: None,
            tryout: false,
            test_save: false,
            seed: None,
            bot: false,
            host: false,
            join_first: false,
            bluetooth: false,
            fps: false,
            soak: None,
            steady: false,
            quality: None,
            log_perf: None,
            data_dir: None,
            quit_after: None,
            swap_hands: false,
            text_size: 0,
            insets: [0.0; 4],
        }
    }
}

pub const HELP: &str = "severending [--shot SCREEN --out f.png [--size 2400x1080] [--ppp 2.625] [--at SECONDS] [--swap-hands] [--insets L,T,R,B] [--text 100|115|130]]
  [--scenario night|run|minute|stress|quiet] [--place fair|bath|train|snow] [--tryout] [--night] [--endless] [--stress] [--seed N] [--bot] [--host] [--join-first] [--bluetooth] [--fps] [--quality low|medium|high@SCALE]
  [--log-perf frames.csv] [--data-dir DIR] [--quit-after SECONDS]
  [--soak SECONDS --out table.csv [--cannot-fall]]";

impl Options {
    /// What this app is when nobody asks for anything.
    pub fn own() -> Options {
        Options {
            tryout: cfg!(feature = "tryout"),
            ..Options::default()
        }
    }

    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Options, String> {
        let mut o = Options::own();
        let mut it = args.into_iter();
        while let Some(a) = it.next() {
            let mut value = || it.next().ok_or_else(|| format!("{a} needs a value"));
            let num = |v: String| v.parse::<f32>().map_err(|_| format!("not a number: {v}"));
            match a.as_str() {
                "--shot" => o.shot = Some(value()?),
                "--out" => o.out = Some(value()?.into()),
                "--size" => {
                    let v = value()?;
                    let (w, h) = v.split_once('x').ok_or("--size is WIDTHxHEIGHT")?;
                    o.size = (
                        w.parse().map_err(|_| "bad width")?,
                        h.parse().map_err(|_| "bad height")?,
                    );
                    if o.size.0 < 64 || o.size.1 < 64 {
                        return Err("--size is too small".into());
                    }
                }
                "--ppp" => o.ppp = num(value()?)?.clamp(0.5, 6.0),
                "--at" => o.at = num(value()?)?.max(0.0),
                "--scenario" => {
                    o.scenario = Some(match value()?.as_str() {
                        "night" => Scenario::Night,
                        "run" => Scenario::Run,
                        "minute" => Scenario::FirstMinute,
                        "stress" => Scenario::Stress,
                        "quiet" => Scenario::Quiet,
                        other => return Err(format!("unknown scenario {other}")),
                    })
                }
                "--place" => {
                    o.place = Some(match value()?.as_str() {
                        "fair" => Place::Fair,
                        "bath" => Place::Bath,
                        "train" => Place::Train,
                        "snow" => Place::Snow,
                        other => return Err(format!("unknown place {other}")),
                    })
                }
                "--tryout" => o.tryout = true,
                "--stress" => o.scenario = Some(Scenario::Stress),
                "--night" => o.scenario = Some(Scenario::Night),
                "--endless" => o.scenario = Some(Scenario::Run),
                "--insets" => {
                    let v = value()?;
                    let n: Vec<f32> = v.split(',').filter_map(|p| p.parse().ok()).collect();
                    o.insets = n.try_into().map_err(|_| "--insets is L,T,R,B")?;
                }
                "--seed" => o.seed = Some(value()?.parse().map_err(|_| "bad seed")?),
                "--bot" => o.bot = true,
                "--host" => o.host = true,
                "--join-first" => o.join_first = true,
                "--bluetooth" => o.bluetooth = true,
                "--fps" => o.fps = true,
                "--soak" => o.soak = Some(num(value()?)?.max(1.0)),
                "--cannot-fall" => o.steady = true,
                "--quality" => {
                    let v = value()?;
                    let (tier, scale) = v.split_once('@').ok_or("--quality is TIER@SCALE")?;
                    let tier = match tier {
                        "low" => sev_render::Tier::Low,
                        "medium" => sev_render::Tier::Medium,
                        "high" => sev_render::Tier::High,
                        other => return Err(format!("unknown tier {other}")),
                    };
                    o.quality = Some((tier, num(scale.into())?.clamp(0.3, 1.0)));
                }
                "--log-perf" => o.log_perf = Some(value()?.into()),
                "--data-dir" => o.data_dir = Some(value()?.into()),
                "--quit-after" => o.quit_after = Some(num(value()?)?),
                "--swap-hands" => o.swap_hands = true,
                "--text" => {
                    o.text_size = match value()?.as_str() {
                        "100" => 0,
                        "115" => 1,
                        "130" => 2,
                        other => return Err(format!("unknown text size {other}")),
                    }
                }
                "--help" | "-h" => return Err(HELP.into()),
                other => return Err(format!("unknown argument {other}\n{HELP}")),
            }
        }
        if o.tryout {
            // It has one place, and rules of its own.
            (o.place, o.scenario) = (None, None);
        }
        Ok(o)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a build makes of a scenario or a place that is asked for: the Try-out has its own, whatever anybody says.
    fn heard<T>(asked: T) -> Option<T> {
        (!cfg!(feature = "tryout")).then_some(asked)
    }

    #[test]
    fn parses_the_test_flags() {
        let o = Options::parse(
            "--stress --seed 7 --bot --log-perf a.csv --size 1600x720"
                .split(' ')
                .map(String::from),
        )
        .unwrap();
        assert_eq!(
            (o.scenario, o.seed, o.bot, o.size),
            (heard(Scenario::Stress), Some(7), true, (1600, 720))
        );
        let o = Options::parse(["--host", "--bluetooth"].map(String::from)).unwrap();
        assert!(o.host && o.bluetooth && !o.join_first);
        let mode = |a: &str| Options::parse([a.to_string()]).unwrap().scenario;
        assert_eq!(mode("--night"), heard(Scenario::Night));
        assert_eq!(mode("--endless"), heard(Scenario::Run));
        assert!(Options::parse(["--nope".to_string()]).is_err());
        let o = Options::parse(["--place", "train"].map(String::from)).unwrap();
        assert_eq!(o.place, heard(Place::Train));
        let o = Options::parse(["--tryout", "--night", "--place", "bath"].map(String::from));
        let o = o.unwrap();
        assert_eq!((o.tryout, o.scenario, o.place), (true, None, None));
        assert_eq!(
            Options::parse([]).unwrap().tryout,
            cfg!(feature = "tryout"),
            "nothing but the switch makes a build the Try-out"
        );
        assert!(Options::parse(["--place", "moon"].map(String::from)).is_err());
    }
}
