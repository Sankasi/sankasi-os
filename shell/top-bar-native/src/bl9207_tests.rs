//! BL9207 (astra41/bar-network-glyph-contrast): network glyph uses text_primary
//! instead of white [255, 255, 255] for ≥4.5:1 contrast against brightest
//! transmitted bar backdrop; optical weight matches adjacent status glyphs.
use super::*;

/// BL9207: inactive network glyph uses text_primary token, not hardcoded white.
#[test]
fn bl9207_inactive_network_glyph_uses_text_primary() {
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn paint_network_button(").expect("paint_network_button must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "paint_network_button function body must have matching braces");
    let fn_body = &after[..fn_end];
    // Must NOT use hardcoded white [255, 255, 255] for inactive glyph
    assert!(!fn_body.contains("Some([255, 255, 255])"),
        "BL9207: inactive network glyph must not use hardcoded white [255, 255, 255]");
    // Must use text_primary token for contrast guarantee
    assert!(fn_body.contains("text_primary"),
        "BL9207: inactive network glyph must use text_primary token for >= 4.5:1 contrast");
}

/// BL9207: active network glyph uses accent_fg (dark on white circle) per liquid-glass rule.
#[test]
fn bl9207_active_network_glyph_uses_accent_fg() {
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn paint_network_button(").expect("paint_network_button must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "paint_network_button function body must have matching braces");
    let fn_body = &after[..fn_end];
    assert!(fn_body.contains("accent_fg"),
        "BL9207: active network glyph must use accent_fg (dark on white circle)");
}

/// BL9207: network glyph stroke width matches adjacent battery/user glyphs.
/// The bar glyph rendering uses a consistent scale factor (1.0) for all status
/// icons, ensuring uniform optical weight across the bar.
#[test]
fn bl9207_network_glyph_uses_consistent_scale() {
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn paint_network_button(").expect("paint_network_button must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "paint_network_button function body must have matching braces");
    let fn_body = &after[..fn_end];
    // Both active and inactive paths use scale factor 1.0 for glyph rendering
    assert!(fn_body.matches(", 1.0, scale)").count() >= 2,
        "BL9207: network glyph must use consistent 1.0 scale factor matching adjacent glyphs");
}
