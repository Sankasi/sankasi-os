//! Sankasi OS Photos (docs/design/photos-weather-maps.md Part 1): the library window.
//!
//!   sankasi-photos            the window over ~/Pictures (and ~/Pictures/Photos/<YYYY-MM>/)
//!   sankasi-photos --version
//!
//! A double-click on a thumbnail hands the picture to the Image Viewer through its own command line:
//! `sankasi-image-viewer FILE --origin X,Y,W,H` (the thumbnail's rectangle, for the zoom-from-thumbnail open).

mod app;
mod edit;
mod glyphs;
mod model;
mod music_link;
mod ui;
#[cfg(test)]
mod ui_tests;
#[cfg(test)]
mod bl3319_tests;
#[cfg(test)]
mod bl4092_tests;
#[cfg(test)]
mod bl4581_tests;

fn main() {
    env_logger::init();
    match std::env::args().nth(1).as_deref() {
        Some("--version") => println!("sankasi-photos {}", env!("CARGO_PKG_VERSION")),
        _ => app::run(),
    }
}
