//! Sankasi OS Maps (docs/design/photos-weather-maps.md Part 3): the window over tile, search, routing and offline-area sources.
//!
//!   sankasi-maps             the window
//!   sankasi-maps --version
//!
//! Tiles are cached in `$XDG_CACHE_HOME/sankasi/maps`. There is no map service configured in the repo yet, so the tile, search and routing
//! sources are the fixtures (model.rs `FixtureSource`, `FixtureSearch`, `FixtureRouter`): the app shows the fixture map until a service is chosen.

mod app;
mod custom_tiles;
mod gfx;
mod glyphs;
mod model;
pub mod provider;
mod ui;
#[cfg(test)]
mod bl3155_tests;
/// BL3305: Maps accessibility — ARIA roles, labels, focus trapping, search results listbox.
#[cfg(test)]
#[path = "bl3305_a11y.rs"]
mod bl3305_a11y;
#[cfg(test)]
mod ui_tests;

#[cfg(test)]
#[path = "bl3156_tests.rs"]
mod bl3156_tests;

fn main() {
    env_logger::init();
    let arg = std::env::args().nth(1);
    match arg.as_deref() {
        Some("--version") => println!("sankasi-maps {}", env!("CARGO_PKG_VERSION")),
        Some("--help") | Some("-h") => println!("usage: sankasi-maps [--version]"),
        _ => app::run(),
    }
}
#[cfg(test)]
mod bl3501_tests;
#[cfg(test)]
#[path = "bl3500_tests.rs"]
mod bl3500_tests;
#[cfg(test)]
#[path = "bl4159_tests.rs"]
mod bl4159_tests;
#[cfg(test)]
#[path = "bl4440_tests.rs"]
mod bl4440_tests;
#[cfg(test)]
mod bl4581_tests;
#[cfg(test)]
#[path = "bl9662_tests.rs"]
mod bl9662_tests;
#[cfg(test)]
#[path = "bl9710_tests.rs"]
mod bl9710_tests;
