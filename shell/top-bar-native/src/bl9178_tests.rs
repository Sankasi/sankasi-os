//! BL9178 (astra40/desktop-bar-control-weight): all bar items normalized to
//! 32×32 px containers with text_primary glyphs; active state uses solid
//! white circle + dark glyph per liquid-glass active-state rule.
use super::*;

/// BL9178: BAR_BTN_H is 24 px for status buttons.
/// BL9365: BAR_BTN_H reduced from 32 to 24 px to fit the 28 px bar.
#[test]
fn bl9178_bar_btn_height_is_24px() {
    assert_eq!(crate::bar::BAR_BTN_H, 24.0,
        "BL9365: BAR_BTN_H must be 24 px (was 32, reduced for 28 px bar)");
}

/// BL9178: BAR_BTN_W is 32 px matching height for uniform bounding boxes.
#[test]
fn bl9178_bar_btn_width_is_32px() {
    assert_eq!(crate::bar::BAR_BTN_W, 32.0,
        "BL9178: BAR_BTN_W must be 32 px matching height");
}

/// BL9178: BAR_BTN_Y centers 24px item in 28px bar (y=2).
/// BL9365: updated centering math for 24px button in 28px bar.
#[test]
fn bl9178_bar_btn_y_centers_item_in_bar() {
    let expected_y = (crate::bar::BAR_HEIGHT as f32 - crate::bar::BAR_BTN_H) / 2.0;
    assert!((crate::bar::BAR_BTN_Y - expected_y).abs() < 1.0,
        "BL9365: BAR_BTN_Y ({}) must center 24px item in {}px bar (expected ~{})",
        crate::bar::BAR_BTN_Y, crate::bar::BAR_HEIGHT, expected_y);
}

/// BL9178: avatar size in draw_user_button is 32 px matching bar button width.
/// BL9365: AVATAR remains 32 px (matches BAR_BTN_W, not BAR_BTN_H).
#[test]
fn bl9178_avatar_size_is_32px() {
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn draw_user_button(").expect("draw_user_button must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "draw_user_button function body must have matching braces");
    let fn_body = &after[..fn_end];
    assert!(fn_body.contains("const AVATAR: f32 = 32.0"),
        "BL9178: avatar size must be 32 px to match bar button width");
}
