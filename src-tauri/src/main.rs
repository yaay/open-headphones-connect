// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `--probe` prints what the headset reports and changes nothing.
    // `--probe-write` also re-sends the noise mode it is already in.
    // `--probe-pairing [seconds]` prints which headphones nearby say they are
    // in pairing mode, and what a search for unpaired devices finds.
    // (`--demo [model]`, handled by the app itself, shows made-up headphones.)
    let args: Vec<String> = std::env::args().collect();
    let has = |flag: &str| args.iter().any(|arg| arg == flag);
    if has("--probe") || has("--probe-write") {
        open_headphones_connect_lib::bluetooth::probe::run(has("--probe-write"));
        return;
    }
    if let Some(at) = args.iter().position(|arg| arg == "--probe-pairing") {
        let seconds = args.get(at + 1).and_then(|given| given.parse().ok()).unwrap_or(20);
        open_headphones_connect_lib::pairing::probe(seconds);
        return;
    }
    open_headphones_connect_lib::run()
}
