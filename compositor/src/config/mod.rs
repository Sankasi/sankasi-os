//! Desktop-on-platform configuration (row 813).
//!
//! Re-exports the platform file loader for theme.json and layout.json.

pub mod platform_files;

#[cfg(test)]
mod bl557_brightness_test;

#[allow(unused_imports)]
pub use platform_files::{load_layout, load_theme, LayoutConfig, ThemeConfig};
