//! Sankasi OS Weather (docs/design/photos-weather-maps.md Part 2): the window over the forecast, units and location models.
//!
//!   sankasi-weather            the window
//!   sankasi-weather --version
//!
//! The forecast comes from Open-Meteo through `curl` (no key); the person's answer about the location is kept in
//! `$XDG_STATE_HOME/sankasi/weather-location.json` until the consent service answers for the app. There is no location service wired yet
//! (geoclue2), so "Allow" has no automatic place to show: the person chooses a city.

mod app;
mod glyphs;
mod locations;
mod model;
mod ui;
#[cfg(test)]
mod ui_tests;
#[cfg(test)]
#[path = "bl3504_tests.rs"]
mod bl3504_tests;
#[cfg(test)]
mod bl3158_tests;
#[cfg(test)]
mod bl3157_tests;
#[cfg(test)]
mod bl4174_tests;
#[cfg(test)]
mod bl4519_tests;
mod bl3503_provider_validate;
#[cfg(test)]
mod bl4581_tests;
#[cfg(test)]
mod bl9666_tests;

fn main() {
    env_logger::init();
    match std::env::args().nth(1).as_deref() {
        Some("--version") => println!("sankasi-weather {}", env!("CARGO_PKG_VERSION")),
        Some("--help") | Some("-h") => println!("usage: sankasi-weather [--version]"),
        _ => app::run(),
    }
}
