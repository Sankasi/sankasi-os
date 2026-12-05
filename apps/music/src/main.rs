//! Sankasi OS Music: the window (docs/design/music.md) over the library, the queue and the MPRIS2 object of `crates/sankasi-music`.
//!
//!   sankasi-music                       the window
//!   sankasi-music --service             no window: the MPRIS2 object only (media keys and playerctl work before the window is open)
//!   sankasi-music --music-dir DIR       a library other than `~/Music`
//!   sankasi-music --bus-address ADDR    serve MPRIS on another bus (tests)
//!
//! The queue is kept in `$XDG_STATE_HOME/sankasi-music/queue.json`.

mod app;
mod gfx;
mod glyphs;
mod portal;
mod service;
mod ui;
#[cfg(test)]
mod ui_tests;
#[cfg(test)]
#[path = "bl3135_tests.rs"]
mod bl3135_tests;

#[cfg(test)]
mod bl3396_open_from_files;
#[cfg(test)]
#[path = "bl3318_smooth_scroll.rs"]
mod bl3318_smooth_scroll;

fn main() {
    env_logger::init();
    let mut args = std::env::args().skip(1);
    let mut dir = service::music_dir();
    let mut address: Option<String> = None;
    let mut headless = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--help" | "-h" => {
                println!("usage: sankasi-music [--service] [--music-dir DIR] [--bus-address ADDRESS]\n\nThe Music window; --service serves org.mpris.MediaPlayer2.sankasi-music on the session bus (or ADDRESS) without one.");
                return;
            }
            "--version" => {
                println!("sankasi-music {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--service" => headless = true,
            "--music-dir" => dir = args.next().map(Into::into).unwrap_or(dir),
            "--bus-address" => address = args.next(),
            other => {
                eprintln!("sankasi-music: unknown option {other}");
                std::process::exit(2);
            }
        }
    }
    if headless {
        service::run(dir, address);
    } else {
        app::run(dir, address);
    }
}
