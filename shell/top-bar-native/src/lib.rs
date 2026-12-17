//! Library target for sankasi-top-bar-native, exposing public types for integration tests.

pub mod bar;
/// BL9890: the menu bar choices of Settings > Appearance (background, recent items) the bar itself applies.
pub mod menu_bar_prefs;
pub mod privacy;
pub mod audio_devices;
pub mod inspect_a11y;
pub mod glyphs;
pub mod app_icons;
pub use sankasi_app_discovery::pins;
pub mod dbus;
pub mod resume;
pub mod debug;
pub mod motion;
pub mod calendar_motion;
pub mod sni;
pub mod sni_host;
pub mod workspace_thumbnail;

pub mod workspace_thumbnails;

pub mod calendar_data;

pub mod activation;
pub mod attention;

pub mod text;
pub mod network_tooltip;

pub mod status_menu;
pub mod volume_slider;
/// BL2765: launcher tile reorder persistence (launcher_order in desktop.json).
pub mod launcher_layout;
/// BL2935: Dock icon add/remove stress test — 50 favourites at 200 ms interval.
pub mod bl2935_dock_stress;

/// BL2768: search provider registry for launcher results.
pub mod search_providers;
/// BL3276: Arabic locale mirrors entire shell layout — RTL direction wiring and 220 ms transition.
pub mod bl3276_rtl_shell;

#[cfg(test)]
mod bl3322_tests;
