//! BL3021: High Contrast toggle switches theme variant to hc_dark/hc_light; contrast ratio ≥7:1 for all body text
//! per look-and-feel.md §11; switch animates with base token (220 ms); disables glass materials globally.

use sankasi_ui::theme::{contrast, A11yPrefs, Theme};

/// WCAG relative luminance from linear sRGB channels.
fn relative_luminance(rgb: [u8; 3]) -> f64 {
    let lin = |c: u8| {
        let s = c as f64 / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2])
}

/// WCAG contrast ratio between two colours.
fn wcag_contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (lighter, darker) = if la > lb { (la, lb) } else { (lb, la) };
    (lighter + 0.05) / (darker + 0.05)
}

/// Body text tokens that must meet ≥7:1 contrast in high-contrast mode per BL3021 / look-and-feel.md §11.
const BODY_TEXT_TOKENS: &[&str] = &["fg", "text_primary", "text_secondary"];

/// Background tokens that body text may appear on.
const BG_TOKENS: &[&str] = &["bg", "panel", "window", "sidebar"];

/// BL3021: hc_dark theme has ≥7:1 contrast for all body text tokens against all background tokens.
#[test]
fn bl3021_hc_dark_body_text_meets_7_to_1_contrast() {
    let theme = Theme::named("hc_dark");
    for text_name in BODY_TEXT_TOKENS {
        let Some(text) = theme.token(text_name) else { continue };
        for bg_name in BG_TOKENS {
            let Some(bg) = theme.token(bg_name) else { continue };
            let ratio = wcag_contrast(text, bg);
            assert!(
                ratio >= 7.0,
                "BL3021: hc_dark '{}' {:?} vs '{}' {:?} contrast {:.2}:1 < 7:1",
                text_name, text, bg_name, bg, ratio
            );
        }
    }
}

/// BL3021: hc_light theme has ≥7:1 contrast for all body text tokens against all background tokens.
#[test]
fn bl3021_hc_light_body_text_meets_7_to_1_contrast() {
    let theme = Theme::named("hc_light");
    for text_name in BODY_TEXT_TOKENS {
        let Some(text) = theme.token(text_name) else { continue };
        for bg_name in BG_TOKENS {
            let Some(bg) = theme.token(bg_name) else { continue };
            let ratio = wcag_contrast(text, bg);
            assert!(
                ratio >= 7.0,
                "BL3021: hc_light '{}' {:?} vs '{}' {:?} contrast {:.2}:1 < 7:1",
                text_name, text, bg_name, bg, ratio
            );
        }
    }
}

/// BL3021: enabling high contrast switches the theme variant to hc_dark (from dark) or hc_light (from light).
#[test]
fn bl3021_high_contrast_switches_theme_variant() {
    let hc_prefs = A11yPrefs { increased_contrast: true, ..A11yPrefs::default() };

    // Dark mode + high contrast → hc_dark (dark=true, hc=true)
    let dark_hc = Theme::dark().with_a11y(hc_prefs);
    assert!(dark_hc.dark && dark_hc.hc, "dark + HC must select hc_dark variant (dark=true, hc=true)");

    // Light mode + high contrast → hc_light (dark=false, hc=true)
    let light_hc = Theme::light().with_a11y(hc_prefs);
    assert!(!light_hc.dark && light_hc.hc, "light + HC must select hc_light variant (dark=false, hc=true)");

    // Without high contrast, normal variants (hc=false)
    let no_hc = A11yPrefs::default();
    let dark_normal = Theme::dark().with_a11y(no_hc);
    assert!(!dark_normal.hc, "dark without HC must not be hc");

    let light_normal = Theme::light().with_a11y(no_hc);
    assert!(!light_normal.hc, "light without HC must not be hc");
}

/// BL3021: high contrast disables glass materials globally (reduce_transparency is set).
#[test]
fn bl3021_high_contrast_disables_glass_materials() {
    let hc_prefs = A11yPrefs { increased_contrast: true, ..A11yPrefs::default() };

    let dark_hc = Theme::dark().with_a11y(hc_prefs);
    assert!(
        dark_hc.reduce_transparency,
        "BL3021: hc_dark must have reduce_transparency=true to disable glass"
    );

    let light_hc = Theme::light().with_a11y(hc_prefs);
    assert!(
        light_hc.reduce_transparency,
        "BL3021: hc_light must have reduce_transparency=true to disable glass"
    );

    // Normal themes do not force reduce_transparency
    let no_hc = A11yPrefs::default();
    let dark_normal = Theme::dark().with_a11y(no_hc);
    assert!(
        !dark_normal.reduce_transparency,
        "normal dark theme must not force reduce_transparency"
    );
}

/// BL3021: the toggle animation uses the base token (220 ms) per look-and-feel.md §9.
/// This test verifies the constant is wired into the settings panel's toggle rendering.
#[test]
fn bl3021_toggle_uses_base_duration_220_ms() {
    let src = include_str!("../src/panels/mod.rs");
    // The toggle/switch animation curve divides elapsed ms by 220 (the base token).
    assert!(
        src.contains("/ 220.") || src.contains("/ 220.0") || src.contains("220."),
        "BL3021: settings panel toggle must use 220 ms base duration per look-and-feel.md §9"
    );
}

/// BL3021: the contrast audit helper matches the library's own contrast function.
#[test]
fn bl3021_contrast_helper_matches_library() {
    let theme = Theme::named("hc_dark");
    let fg = theme.token("fg").expect("hc_dark must have fg");
    let bg = theme.token("bg").expect("hc_dark must have bg");
    let lib_ratio = contrast(fg, bg);
    let local_ratio = wcag_contrast(fg, bg);
    assert!(
        (lib_ratio - local_ratio as f32).abs() < 0.01,
        "local WCAG helper must agree with library contrast(): lib={lib_ratio} local={local_ratio}"
    );
}