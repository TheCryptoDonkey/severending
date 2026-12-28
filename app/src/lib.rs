//! Severending: the app shell for desktop Linux and Android.
//!
//! * [`gesture`] two-thumb recognition, [`control`] from screen to world.
//! * [`game`] screens and the run, window-free; [`shell`] the window; [`shot`] headless screenshots.
//! * [`ui`] the painted widgets, menus and HUD; [`gfx`] the device and frame path.
//! * `*_glue` the thin seams to the other crates.

pub mod audio_glue;
pub mod bot;
pub mod cli;
pub mod control;
pub mod demo;
pub mod game;
pub mod gesture;
pub mod gfx;
#[cfg(test)]
mod layout_tests;
pub mod net_glue;
pub mod platform;
pub mod render_glue;
pub mod settings;
pub mod shell;
pub mod shot;
#[cfg(not(target_os = "android"))]
pub mod soak;
pub mod stage_glue;
pub mod text;
#[cfg(test)]
mod tryout_tests;
pub mod ui;

use winit::event_loop::EventLoop;

/// Only in the Try-out's library. `tools/build-apk.sh` looks for it.
#[cfg(feature = "tryout")]
#[used]
#[no_mangle]
pub static SEVERENDING_TRYOUT: u8 = 1;

/// A name with no directory in it, so it cannot lead anywhere else.
pub fn is_bare_file_name(path: &std::path::Path) -> bool {
    path.file_name() == Some(path.as_os_str())
}

/// Where the desktop keeps what is saved: the Try-out is an app of its own. On a phone the system sees to that.
#[cfg(not(target_os = "android"))]
fn folder(tryout: bool) -> &'static str {
    if tryout {
        ".local/share/severending-tryout"
    } else {
        ".local/share/severending"
    }
}

/// Desktop entry point; returns the exit code.
#[cfg(not(target_os = "android"))]
pub fn run_desktop() -> i32 {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn,naga=warn"),
    )
    .init();
    if std::env::args().skip(1).any(|a| a == "--help" || a == "-h") {
        println!("{}", cli::HELP);
        return 0;
    }
    let opts = match cli::Options::parse(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    if opts.shot.is_some() {
        return match shot::run(opts) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("screenshot failed: {e}");
                1
            }
        };
    }
    if opts.soak.is_some() {
        return match soak::run(opts) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("soak: {e}");
                1
            }
        };
    }
    let data_dir = opts.data_dir.clone().or_else(|| {
        std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(folder(opts.tryout)))
    });
    let (library, _) = render_glue::library(opts.place.unwrap_or_default());
    let game = game::Game::new(
        opts,
        data_dir,
        &library,
        Box::new(platform::Desktop),
        audio_glue::Audio::new(),
    );
    let run = EventLoop::new().and_then(|el| {
        el.set_control_flow(winit::event_loop::ControlFlow::Poll);
        el.run_app(&mut shell::Shell::new(game))
    });
    match run {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("event loop: {e}");
            1
        }
    }
}

/// Android entry point. The game loop runs once per process (see `platform::lifecycle`).
#[cfg(target_os = "android")]
#[no_mangle]
pub fn android_main(app: android_activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("severending"),
    );
    std::panic::set_hook(Box::new(|info| {
        log::error!(
            "panic: {info}\n{}",
            std::backtrace::Backtrace::force_capture()
        )
    }));
    if !platform::lifecycle::claim_event_loop() {
        log::warn!("android_main again in a process that already ran the game: ending it");
        std::process::exit(0);
    }
    platform::android::init(&app);
    let data_dir = app.internal_data_path();
    let args = platform::android::launch_args();
    let opts = cli::Options::parse(args.split_whitespace().map(String::from)).unwrap_or_else(|e| {
        log::warn!("args {args:?}: {e}");
        cli::Options::own()
    });
    // --log-perf writes into the app's own data directory and nowhere else.
    let mut opts = opts;
    // Only a diagnostic build hands arguments over, and what it does with them stays out of the player's own save.
    opts.test_save = !args.trim().is_empty();
    opts.log_perf = opts.log_perf.take().and_then(|p| {
        if !is_bare_file_name(&p) {
            log::warn!("--log-perf takes a file name only, not {}", p.display());
            return None;
        }
        data_dir.as_ref().map(|d| d.join(p))
    });
    let (library, _) = render_glue::library(opts.place.unwrap_or_default());
    let platform = Box::new(platform::android::Android::new());
    let game = game::Game::new(opts, data_dir, &library, platform, audio_glue::Audio::new());
    match EventLoop::builder().with_android_app(app).build() {
        Ok(el) => {
            if let Err(e) = el.run_app(&mut shell::Shell::new(game)) {
                log::error!("event loop: {e}");
            }
        }
        Err(e) => log::error!("event loop: {e}"),
    }
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::is_bare_file_name;

    #[test]
    fn log_perf_takes_a_file_name_and_nothing_else() {
        assert!(is_bare_file_name("perf.csv".as_ref()));
        for bad in [
            "",
            ".",
            "..",
            "/data/x",
            "../x",
            "a/b",
            "./x",
            "x/",
            "files/../x",
        ] {
            assert!(!is_bare_file_name(bad.as_ref()), "{bad:?}");
        }
    }
}
