//! BL515: verify the high-contrast theme meets WCAG AAA contrast ratios (≥7:1).
//!
//! The test loads the theme.json directly and computes relative luminance per
//! WCAG 2.1 §1.4.3, asserting onSurface/surface and accent/surface both exceed
//! the AAA threshold.

use std::fs;

/// Parse a hex colour string ("#RRGGBB") into (r, g, b) in 0..=255.
fn parse_hex(hex: &str) -> (u8, u8, u8) {
    let h = hex.trim_start_matches('#');
    assert_eq!(h.len(), 6, "hex colour must be 6 digits: {hex}");
    let r = u8::from_str_radix(&h[0..2], 16).expect("invalid red");
    let g = u8::from_str_radix(&h[2..4], 16).expect("invalid green");
    let b = u8::from_str_radix(&h[4..6], 16).expect("invalid blue");
    (r, g, b)
}

/// Compute relative luminance per WCAG 2.1 definition.
/// https://www.w3.org/TR/WCAG21/#dfn-relative-luminance
fn relative_luminance(r: u8, g: u8, b: u8) -> f64 {
    let linearize = |c: u8| -> f64 {
        let s = c as f64 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linearize(r) + 0.7152 * linearize(g) + 0.0722 * linearize(b)
}

/// Contrast ratio between two colours per WCAG 2.1 §1.4.3.
fn contrast_ratio(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
    let la = relative_luminance(a.0, a.1, a.2);
    let lb = relative_luminance(b.0, b.1, b.2);
    let lighter = la.max(lb);
    let darker = la.min(lb);
    (lighter + 0.05) / (darker + 0.05)
}

#[test]
fn high_contrast_theme_meets_wcg_aaa() {
    let theme_json = fs::read_to_string("themes/high-contrast/theme.json")
        .expect("high-contrast/theme.json must exist");
    let theme: serde_json::Value =
        serde_json::from_str(&theme_json).expect("valid JSON");

    let colours = &theme["colours"];
    let surface = parse_hex(colours["surface"].as_str().expect("surface"));
    let on_surface = parse_hex(colours["onSurface"].as_str().expect("onSurface"));
    let accent = parse_hex(colours["accent"].as_str().expect("accent"));
    let outline = parse_hex(colours["outline"].as_str().expect("outline"));

    // WCAG AAA requires ≥7:1 for normal text.
    let aaa_threshold = 7.0;

    let text_contrast = contrast_ratio(on_surface, surface);
    assert!(
        text_contrast >= aaa_threshold,
        "onSurface/surface contrast {text_contrast:.2}:1 < {aaa_threshold}:1 (AAA)"
    );

    let accent_contrast = contrast_ratio(accent, surface);
    assert!(
        accent_contrast >= aaa_threshold,
        "accent/surface contrast {accent_contrast:.2}:1 < {aaa_threshold}:1 (AAA)"
    );

    let outline_contrast = contrast_ratio(outline, surface);
    assert!(
        outline_contrast >= aaa_threshold,
        "outline/surface contrast {outline_contrast:.2}:1 < {aaa_threshold}:1 (AAA)"
    );
}

#[test]
fn high_contrast_theme_has_reduce_motion_enabled() {
    let theme_json = fs::read_to_string("themes/high-contrast/theme.json")
        .expect("high-contrast/theme.json must exist");
    let theme: serde_json::Value =
        serde_json::from_str(&theme_json).expect("valid JSON");

    let reduce = theme["motion"]["reduceMotion"]
        .as_bool()
        .expect("motion.reduceMotion must be a bool");
    assert!(reduce, "high-contrast theme must have reduceMotion=true");
}

#[test]
fn high_contrast_theme_uses_opaque_glass() {
    let theme_json = fs::read_to_string("themes/high-contrast/theme.json")
        .expect("high-contrast/theme.json must exist");
    let theme: serde_json::Value =
        serde_json::from_str(&theme_json).expect("valid JSON");

    let opacity = theme["colours"]["glassOpacity"]
        .as_f64()
        .expect("glassOpacity must be a number");
    assert!(
        (opacity - 1.0).abs() < f64::EPSILON,
        "high-contrast glassOpacity must be 1.0 (opaque), got {opacity}"
    );
}