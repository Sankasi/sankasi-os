//! The Sankasi desktop icon layer: icons on a grid, the desktop sheaf, the desktop context menu (BL1716).
//!
//! `model` is the desktop with no drawing and no Wayland; `paint` draws it; `wl` is the layer-shell client around both.

pub mod layout;
pub mod model;
pub mod open;
pub mod paint;
pub mod shell;
pub mod store;
pub mod thumb;
pub mod widgets;
pub mod wl;

#[cfg(test)]
#[path = "bl2187_tests.rs"]
mod bl2187_tests;
#[cfg(test)]
#[path = "bl2335_tests.rs"]
mod bl2335_tests;

#[cfg(test)]
#[path = "bl2336_tests.rs"]
mod bl2336_tests;
#[cfg(test)]
#[path = "bl4206_tests.rs"]
mod bl4206_tests;

#[cfg(test)]
#[path = "bl4928_tests.rs"]
mod bl4928_tests;

#[cfg(test)]
#[path = "bl5049_tests.rs"]
mod bl5049_tests;

#[cfg(test)]
#[path = "bl5086_tests.rs"]
mod bl5086_tests;

#[cfg(test)]
mod a11y;

use std::path::PathBuf;

/// The folder whose entries the desktop shows: `$XDG_DESKTOP_DIR`, else `XDG_DESKTOP_DIR` of `user-dirs.dirs`, else `~/Desktop`.
pub fn desktop_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("XDG_DESKTOP_DIR") {
        return PathBuf::from(d);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
    let cfg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    if let Ok(text) = std::fs::read_to_string(cfg.join("user-dirs.dirs")) {
        for line in text.lines() {
            if let Some(v) = line.trim().strip_prefix("XDG_DESKTOP_DIR=") {
                let v = v.trim().trim_matches('"').replace("$HOME", &home.to_string_lossy());
                if !v.is_empty() {
                    return PathBuf::from(v);
                }
            }
        }
    }
    home.join("Desktop")
}
