fn main() {
    #[cfg(not(target_os = "android"))]
    std::process::exit(severending::run_desktop());
}
