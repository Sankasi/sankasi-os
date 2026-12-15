#![allow(clippy::too_many_arguments)]
//! Sankasi Toolkit — shared lightweight Wayland UI toolkit for native Sankasi OS apps.
//!
//! Provides: xdg-shell window management, software-buffer rendering via softbuffer,
//! font rasterization via fontdue, theme tokens from sankasi-ui, and minimal widget
//! primitives (text, buttons, lists, scroll). All colours come from design tokens;
//! never use literal hex in app code.
//!
//! This crate is the single shared toolkit. Apps (sk-bar, sk-store, sk-term, sk-install) depend
//! on it rather than forking their own UI layers. Do not fork a second toolkit; extend this
//! crate instead and announce additions in your commit message so sibling teams pick them up.
//!
//! NOTE: Wayland windowing (xdg-shell + softbuffer) is deferred — the SCTK v0.19 API surface
//! needs a dedicated integration pass. Apps that need a window today should use raw wayland-client
//! or wait for the `window` module to land. The render/text/widget layers are stable and usable
//! for headless PNG tests and off-screen composition right now.

/// BL3289: `memory_pressure::register(|level| freed_bytes)`: release caches when the system runs short of RAM.
pub use sankasi_memory_pressure as memory_pressure;
pub mod anim;
pub mod window_focus;
pub mod icon_tile;
pub mod brand;
pub mod glass;
pub mod solid;
pub mod login_glass;
pub mod elevation;
pub mod shadow;
pub mod error_dialog;
pub mod bl3407_dialog_enter_motion;
pub mod ctrl_n_new_window;
pub mod window;
pub mod touch;
pub mod transition;
pub mod vibrancy;
pub mod titlebar;
pub mod theme_gen;
pub mod render;
pub mod text;
pub mod fractional_text;
pub mod typography;
pub mod icons;
pub mod icon_theme;
pub mod files_icons;
/// The cursor theme loader lives in its own crate (the compositor uses it without the toolkit); re-exported here for the apps.
pub use sankasi_cursor as cursor_theme;
/// The sound theme and `play_event` live in the `sankasi-sound` crate (no wayland dependencies, so the compositor can use it too).
pub use sankasi_sound as sound_theme;
pub mod widgets;
pub mod focus;
pub mod link;
pub mod controls;
/// BL4446: the standard control tokens (buttons, field, switch, the neutral disabled treatment).
pub mod standard;
/// Shared primary/secondary button states and contrast-safe labels.
pub mod interaction;
// BL4410: the one pointer-feedback component for every interactive element (control fill,
// row highlight, hover chip); colours through the look-and-feel tokens, fade via shell.hover.
pub mod hover;
#[cfg(test)]
mod bl4410_widget_tests;
#[cfg(test)]
mod bl4520_tests;
#[cfg(test)]
mod bl9791_tests;
/// Immediate per-renderer pressed-state capture shared by native applications.
pub mod press;
/// Shared desktop pointer-target sizing and overlap resolution (§6).
pub use sankasi_ui::pointer;
pub mod controls_skia;

/// Re-export theme tokens so apps never depend on sankasi-ui directly for colour lookups.
pub use sankasi_ui::theme::{self, Theme, Rgb};
pub use sankasi_ui::node::Rect;

/// Body text size in px (look-and-feel §0: 13 px logical, compact density).
pub const BODY_SIZE: f32 = 13.0;
/// Standard control row height (look-and-feel §6: row = 28 px logical).
pub const ROW_HEIGHT: f32 = spacing::ROW as f32;
/// Compact density row height (look-and-feel §6: row_compact = 26 px).
pub const ROW_COMPACT_HEIGHT: f32 = spacing::ROW_COMPACT as f32;
pub mod parent;

/// Logical spacing generated from design/tokens.json §6, shared by app geometry and hit tests.
pub mod spacing { include!(concat!(env!("OUT_DIR"), "/spacing.rs")); }

#[cfg(test)]
mod bl1413_tests {
    use super::spacing;

    /// BL1413: app menu rows are 32 px high with 12 px left padding: `space.menu_row` and `space.card_pad` in design/tokens.json
    /// (compiled into `spacing::MENU_ROW` and `spacing::CARD_PAD` by build.rs). The standard control row stays `space.row`, 28 px
    /// (look-and-feel section 6): the first reading of BL1413 changed `space.row` itself to 32 and put every Settings row out of step.
    #[test]
    fn bl1413_app_menu_row_height_is_32_and_left_padding_is_12() {
        assert_eq!(spacing::MENU_ROW, 32, "BL1413: space.menu_row must be 32 px for the app menu's rows, got {}", spacing::MENU_ROW);
        assert_eq!(spacing::ROW, 28, "space.row is the standard 28 px control row, got {}", spacing::ROW);
        assert_eq!(spacing::CARD_PAD, 12, "BL1413: space.card_pad must be 12 px for app menu left padding, got {}", spacing::CARD_PAD);
    }
}

// ---------------------------------------------------------------------------
// BL9672 (pc5audit/global-card-gutters): enforce minimum logical card gutters
// of 12 px sides/bottom and 8 px top across all apps.
// ---------------------------------------------------------------------------
#[cfg(test)]
mod bl9672_tests {
    use super::spacing;

    /// BL9672: CARD_PAD (sides/bottom) must be at least 12 px.
    #[test]
    fn bl9672_card_pad_sides_bottom_at_least_12() {
        assert!(
            spacing::CARD_PAD >= 12,
            "BL9672: CARD_PAD must be ≥ 12 px for sides/bottom gutters, got {}",
            spacing::CARD_PAD
        );
    }

    /// BL9672: CARD_PAD_TOP must be exactly 8 px.
    #[test]
    fn bl9672_card_pad_top_is_8() {
        assert_eq!(
            spacing::CARD_PAD_TOP, 8,
            "BL9672: CARD_PAD_TOP must be 8 px for top gutter, got {}",
            spacing::CARD_PAD_TOP
        );
    }

    /// BL9672: design tokens contain both card_pad and card_pad_top entries.
    #[test]
    fn bl9672_tokens_define_both_gutters() {
        let src = include_str!("../build.rs");
        assert!(
            src.contains("\"card_pad\"") && src.contains("\"card_pad_top\""),
            "BL9672: build.rs must map both card_pad and card_pad_top tokens"
        );
    }
}
