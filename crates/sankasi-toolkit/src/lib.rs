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
/// BL9928: whether and how a key may be named in an app's own debug log.
pub use sankasi_env::keylog;
pub mod anim;
pub mod window_focus;
pub mod icon_tile;
pub mod brand;
pub mod glass;
pub mod solid;
pub mod login_glass;
pub mod login_mac;
pub mod elevation;
pub mod shadow;
pub mod error_dialog;
pub mod bl3407_dialog_enter_motion;
pub mod ctrl_n_new_window;
pub mod window;
/// Full-screen layer-shell surface used by transient system overlays such as Spotlight.
/// Kept shared so those surfaces never fall back to decorated xdg windows.
pub mod layer_window {
    use crate as sankasi_toolkit;
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/hub/src/layer.rs"));
}
pub mod touch;
pub mod transition;
pub mod vibrancy;
pub mod titlebar;
/// BL9958: one title bar + toolbar for every Sankasi app.
pub mod titlebar_toolbar;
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
/// BL10030: the shared macOS text field, search field, pop-up button, stepper, progress bar and 12-spoke spinner.
pub mod fields;
/// BL10031: fields with text, stepper, progress bar, spinner, disclosure row, section header, group box.
pub mod controls_kit;
/// BL10031: the Controls Gallery: every shared control in every state, Light and Dark.
pub mod gallery;
/// BL9917: the speaker of the bar, the Sound popover and the volume display.
pub mod speaker;
/// BL10042: the one battery glyph of the desktop (bar, Control Centre tile, Settings Battery pane).
pub mod battery;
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
#[cfg(test)]
mod bl9849_tests;
#[cfg(test)]
mod bl5301_tests;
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

/// BL9848 (design-gap/typography-spacing-icons): the shared design contract the
/// owner asked to pin — one 13 pt body / 11 pt secondary caption scale, a 4 pt
/// spacing grid, and the three standard control heights, all measured in logical
/// pixels. These constants ARE the shipped path: every app's FontCache, row
/// geometry and hit tests consume them (BODY_SIZE -> text.rs roles, spacing::* ->
/// app layouts, controls::spec::control_height -> buttons/fields/segments). A
/// drift in any of them is what produced the mixed typography and spacing the
/// captures flagged.
#[cfg(test)]
mod bl9848_tests {
    /// BL9848: body is 13 pt weight 400 and the secondary caption role is pinned
    /// (top-bar painters draw captions at 11 px, the toolkit's caption token is
    /// 12 px — both derive from the shared scale, never ad-hoc sizes).
    #[test]
    fn bl9848_body_and_secondary_typography_are_pinned() {
        assert_eq!(crate::BODY_SIZE, 13.0, "BL9848: body must be 13 pt");
        let body = &sankasi_ui::theme::tokens()["type"]["scale"]["body"];
        assert_eq!(body["size"].as_f64(), Some(13.0), "BL9848: the body token is 13 pt");
        assert_eq!(body["weight"].as_u64(), Some(400), "BL9848: the body token is weight 400");
        let caption = &sankasi_ui::theme::tokens()["type"]["scale"]["caption"];
        assert_eq!(caption["size"].as_f64(), Some(12.0), "BL9848: the caption token is 12 pt secondary");
        assert_eq!(crate::text::FontCache::BODY_LINE_HEIGHT, 18.0, "BL9848: body line height is the token's 18 px");
        // the shared Role machinery resolves body/caption from these tokens
        let r = crate::typography::Role::matching(13.0, 400).expect("body role");
        assert_eq!(r, crate::typography::Role::Body, "BL9848: 13/400 resolves to the Body role");
    }

    /// BL9848: the spacing grid is the token 4 pt unit and standard rows are its
    /// multiples; the three control heights are the pinned 28/32/40.
    #[test]
    fn bl9848_four_point_grid_and_control_heights_are_pinned() {
        let t = &sankasi_ui::theme::tokens();
        assert_eq!(t["grid"]["unit"].as_u64(), Some(4), "BL9848: spacing grid unit is 4 pt");
        for v in ["0", "1", "2", "3", "4", "6", "12", "16", "20"] {
            let px = t["space"][v].as_u64().expect("space token");
            assert_eq!(px % 4, 0, "BL9848: space.{v} = {px} must sit on the 4 pt grid");
        }
        assert_eq!(crate::ROW_HEIGHT, 28.0, "BL9848: the standard control row is 28 px");
        assert_eq!(crate::ROW_COMPACT_HEIGHT, 26.0, "BL9848: compact row is 26 px");
        for (size, want) in [("compact", 28.0), ("default", 32.0), ("large", 40.0)] {
            let got = crate::controls::spec::control_height(size);
            assert_eq!(got, want, "BL9848: control_height.{size} must be {want}");
        }
    }
}
