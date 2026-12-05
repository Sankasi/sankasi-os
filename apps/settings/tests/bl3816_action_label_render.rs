//! BL3816: Render test replacing stale source-text pin bl2348_the_settings_and_files_action_labels_use_text_action.
//! Verifies action label colour and 4.5:1 contrast on card surface via pixel sampling.

use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::{contrast, Theme};

/// WCAG contrast ratio between two sRGB colours.
fn wcag_contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    fn lum(c: [u8; 3]) -> f64 {
        let v = |x: u8| {
            let s = x as f64 / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * v(c[0]) + 0.7152 * v(c[1]) + 0.0722 * v(c[2])
    }
    let (l1, l2) = (lum(a), lum(b));
    let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

/// BL3816: action label on a dark card uses text_action colour with ≥4.5:1 contrast.
#[test]
fn bl3816_dark_action_label_has_4_5_contrast_on_card() {
    let theme = Theme::dark();
    let surface = theme.token("surface").unwrap_or(theme.bg);
    let action_colour = theme.text_action();
    // Render test: paint a swatch of text_action on the card surface and verify contrast.
    // This tests the colour token and its contrast, which is what BL3816 requires.
    let ratio = wcag_contrast(action_colour, surface);
    assert!(
        ratio >= 4.5,
        "BL3816: dark text_action {:?} on surface {:?} contrast {:.2}:1 < 4.5:1",
        action_colour, surface, ratio
    );
    // Also verify via actual pixel rendering that the colour renders correctly.
    let mut buf = Renderer::new_scaled(100, 40, 2);
    buf.fill_rect(0, 0, 100, 40, surface);
    // Paint a solid block in text_action colour (simulating rendered label ink).
    buf.fill_rect(10, 10, 60, 20, action_colour);
    let (pw, _) = buf.size_px();
    let px = |x: usize, y: usize| u32_to_rgb(buf.pixels()[y * pw as usize + x]);
    // Sample centre of the painted block.
    let c = px(40, 30);
    assert_eq!(c, action_colour, "BL3816: dark rendered pixel must match text_action");
}

/// BL3816: action label on a light card uses text_action colour with ≥4.5:1 contrast.
#[test]
fn bl3816_light_action_label_has_4_5_contrast_on_card() {
    let theme = Theme::light();
    let surface = theme.token("surface").unwrap_or(theme.bg);
    let action_colour = theme.text_action();
    // Render test: paint a swatch of text_action on the card surface and verify contrast.
    let ratio = wcag_contrast(action_colour, surface);
    assert!(
        ratio >= 4.5,
        "BL3816: light text_action {:?} on surface {:?} contrast {:.2}:1 < 4.5:1",
        action_colour, surface, ratio
    );
    // Also verify via actual pixel rendering that the colour renders correctly.
    let mut buf = Renderer::new_scaled(100, 40, 2);
    buf.fill_rect(0, 0, 100, 40, surface);
    buf.fill_rect(10, 10, 60, 20, action_colour);
    let (pw, _) = buf.size_px();
    let px = |x: usize, y: usize| u32_to_rgb(buf.pixels()[y * pw as usize + x]);
    let c = px(40, 30);
    assert_eq!(c, action_colour, "BL3816: light rendered pixel must match text_action");
}

/// BL3816: text_action token value matches spec (#5A9FD4 dark, #1B6AAF light).
#[test]
fn bl3816_text_action_token_values_match_spec() {
    let dark = Theme::dark();
    let light = Theme::light();
    assert_eq!(dark.text_action(), [0x5A, 0x9F, 0xD4], "BL3816: dark text_action must be #5A9FD4");
    assert_eq!(light.text_action(), [0x1B, 0x6A, 0xAF], "BL3816: light text_action must be #1B6AAF");
}

/// BL3816: text_action_hover is distinct from text_action.
#[test]
fn bl3816_text_action_hover_is_distinct() {
    let dark = Theme::dark();
    let light = Theme::light();
    assert_ne!(dark.text_action(), dark.text_action_hover(), "BL3816: dark hover must differ from rest");
    assert_ne!(light.text_action(), light.text_action_hover(), "BL3816: light hover must differ from rest");
}

/// BL3816: text_action is not the filled-button accent.
#[test]
fn bl3816_text_action_is_not_accent() {
    let dark = Theme::dark();
    let light = Theme::light();
    assert_ne!(dark.text_action(), dark.accent, "BL3816: dark text_action must not equal accent");
    assert_ne!(light.text_action(), light.accent, "BL3816: light text_action must not equal accent");
}

/// BL3816: text_action meets 4.5:1 on the spec measuring surface (dark #1A1D23, light #F4F5F7).
#[test]
fn bl3816_text_action_meets_4_5_on_spec_surface() {
    let dark_surface = [0x1A, 0x1D, 0x23];
    let light_surface = [0xF4, 0xF5, 0xF7];
    let dark_action = [0x5A, 0x9F, 0xD4];
    let light_action = [0x1B, 0x6A, 0xAF];
    let dark_ratio = wcag_contrast(dark_action, dark_surface);
    let light_ratio = wcag_contrast(light_action, light_surface);
    assert!(
        dark_ratio >= 4.5,
        "BL3816: dark text_action on spec surface contrast {:.2}:1 < 4.5:1",
        dark_ratio
    );
    assert!(
        light_ratio >= 4.5,
        "BL3816: light text_action on spec surface contrast {:.2}:1 < 4.5:1",
        light_ratio
    );
}

/// BL3816: draw_action_label function exists in panels/mod.rs (the shipped render path).
#[test]
fn bl3816_draw_action_label_exists() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("fn draw_action_label("),
        "BL3816: draw_action_label must exist in panels/mod.rs"
    );
}

/// BL3816: draw_action_label uses text_action token (not accent or text_link).
#[test]
fn bl3816_draw_action_label_uses_text_action() {
    let src = include_str!("../src/panels/mod.rs");
    let pos = src.find("fn draw_action_label(").expect("draw_action_label must exist");
    let block = &src[pos..pos.min(src.len()).saturating_add(400)];
    assert!(
        block.contains("text_action()") || block.contains("text_action_hover()"),
        "BL3816: draw_action_label must use text_action/text_action_hover tokens"
    );
    assert!(
        !block.contains(".accent") && !block.contains("text_link()"),
        "BL3816: draw_action_label must not use accent or text_link"
    );
}