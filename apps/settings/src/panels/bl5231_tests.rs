//! BL5231: Settings Appearance preview tiles use frosted card material with
//! theme-appropriate tint, palette swatches are glass capsules with rim,
//! and selected accent gets white inner ring 2 px.

use super::*;
use sankasi_toolkit::render::{Renderer, u32_to_rgb};
use sankasi_ui::theme::Theme;

/// BL5231: dark theme preview interior uses frosted tint [18,18,24] at 0.42
/// blended over the theme bg, producing a genuinely dark interior — not the
/// pale surface colour the old code used.
#[test]
fn bl5231_dark_preview_uses_frosted_tint() {
    let dark = Theme::dark();
    let mut buf = Renderer::new(96, 54);
    buf.clear(dark.bg);
    draw_theme_preview_with(&mut buf, "dark", [53, 105, 189], 0, 0, 96, 54, false, &dark, &Theme::light());
    // Sample centre pixel of the preview interior (away from accent strip and text lines).
    let px = u32_to_rgb(buf.pixels()[27 * 96 + 60]);
    let bg = dark.bg;
    // The frosted tint shifts pixels; verify at least one channel differs.
    let shifted = (0..3).any(|c| (px[c] as i32 - bg[c] as i32).abs() > 2);
    assert!(shifted, "BL5231: dark preview interior is tinted ({px:?} vs bg {bg:?})");
    // And it must stay dark (luminance < 80), not pale.
    let lum = px[0] as i32 + px[1] as i32 + px[2] as i32;
    assert!(lum < 240, "BL5231: dark preview interior is dark (lum {lum})");
}

/// BL5231: light theme preview interior uses frosted tint [240,242,246] at 0.48
/// blended over the theme bg, producing a genuinely light interior.
#[test]
fn bl5231_light_preview_uses_frosted_tint() {
    let light = Theme::light();
    let mut buf = Renderer::new(96, 54);
    buf.clear(light.bg);
    draw_theme_preview_with(&mut buf, "light", [53, 105, 189], 0, 0, 96, 54, false, &Theme::dark(), &light);
    let px = u32_to_rgb(buf.pixels()[27 * 96 + 60]);
    let bg = light.bg;
    let shifted = (0..3).any(|c| (px[c] as i32 - bg[c] as i32).abs() > 2);
    assert!(shifted, "BL5231: light preview interior is tinted ({px:?} vs bg {bg:?})");
    // Must stay light (high luminance).
    let lum = px[0] as i32 + px[1] as i32 + px[2] as i32;
    assert!(lum > 500, "BL5231: light preview interior is light (lum {lum})");
}

/// BL5231: accent swatches use glass_control (glass capsule with rim) instead
/// of flat fill_circle. Verified structurally: the source calls glass_control
/// for swatch rendering.
#[test]
fn bl5231_swatch_uses_glass_capsule() {
    let src = include_str!("mod.rs");
    // Find the swatch rendering block (between "palette swatches" comment and hits::add for Accent).
    let swatch_block = src.find("BL5231: palette swatches rendered as glass capsules")
        .expect("BL5231: glass capsule swatch code must exist");
    let after = &src[swatch_block..swatch_block + 300];
    assert!(after.contains("glass_control"), "BL5231: swatch must use glass_control for capsule rendering");
}

/// BL5194: selected accent swatch uses the blue focus_ring token instead of
/// a hardcoded white ring, so the focus indicator matches the rest of Settings
/// and does not read as a heavy white perimeter. Verified structurally.
#[test]
fn bl5194_selected_accent_uses_focus_ring_token_not_white() {
    let src = include_str!("mod.rs");
    let selected_block = src.find("BL5194: selected accent uses the blue focus_ring token")
        .expect("BL5194: focus_ring token code must exist in accent swatch selection");
    let after = &src[selected_block..selected_block + 500];
    assert!(after.contains("focus_ring"), "BL5194: selected ring must use focus_ring token, not hardcoded white");
    assert!(!after.contains("[255, 255, 255]"), "BL5194: selected ring must NOT be hardcoded white [255,255,255]");
    assert!(after.contains("half + 2.0") || after.contains("half - 2.0"), "BL5194: ring must be inset (inner), not outer");
}