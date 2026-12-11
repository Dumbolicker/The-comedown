//! Borrowed Time on our own engine. Satire for adults (18+).
//!
//! `borrowed_time` opens the game in a window. `borrowed_time --bot <out-dir> [--secs N] [--size WxH] [--seed N]
//! [--no-render]` lets the review bot play headlessly and write screenshots, metrics and a report.

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(i) = args.iter().position(|a| a == "--bot") {
        bt_game::bot::main(&args[i + 1..]);
        return;
    }
    bt_game::platform::run_native();
}

#[cfg(target_arch = "wasm32")]
fn main() {}
