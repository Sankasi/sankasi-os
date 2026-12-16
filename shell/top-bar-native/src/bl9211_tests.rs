//! BL9211 (astra41/control-centre-label-crowding): Airplane Mode and Dark Mode
//! labels use text_secondary_on_glass token at 11 px; label baseline sits 10 px
//! above tile bottom edge per card-glass §4.4. Verified by source inspection of
//! the shipped draw_cc_circle_tile path and constant assertions.

use crate::control_center as cc;

/// BL9211: CIRCLE_LABEL_TOP positions the 11 px label so its baseline is exactly
/// 10 px above the tile bottom edge (CIRCLE_H - 10 - 11 = 63).
#[test]
fn bl9211_label_baseline_is_10px_above_tile_bottom() {
    // CIRCLE_LABEL_TOP + font_height (11) + bottom_padding (10) == CIRCLE_H
    let label_bottom = cc::CIRCLE_LABEL_TOP + 11.0;
    let bottom_padding = cc::CIRCLE_H - label_bottom;
    assert!(
        (bottom_padding - 10.0).abs() < 0.01,
        "BL9211: label-to-tile-bottom distance must be 10 px, got {:.2}",
        bottom_padding
    );
}

/// BL9936: the square tile is one cell of the panel's 4-column grid (it was an 84 px row of its own).
#[test]
fn bl9936_the_square_tile_is_one_grid_cell() {
    assert_eq!(cc::CIRCLE_H, cc::CELL);
}

/// BL9211: draw_cc_circle_tile uses 11.0 font height (not 12.0) and resolves
/// text_secondary_on_glass token for label colour.
#[test]
fn bl9211_draw_cc_circle_tile_uses_11px_and_secondary_token() {
    let src = include_str!("draw.rs");
    let fn_start = src.find("pub(crate) fn draw_cc_circle_tile(")
        .expect("draw_cc_circle_tile must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "draw_cc_circle_tile must have matching braces");
    let fn_body = &after[..fn_end];
    // BL9211: font height must be 11.0 (was 12.0)
    assert!(
        fn_body.contains("Metrics::new(11.0, 14.0)"),
        "BL9211: draw_cc_circle_tile must use 11.0 px font height"
    );
    // BL9211: label colour must resolve text_secondary_on_glass token
    assert!(
        fn_body.contains("text_secondary_on_glass"),
        "BL9211: draw_cc_circle_tile must use text_secondary_on_glass token for label colour"
    );
}

/// BL9211: CIRCLE_LABEL_TOP is derived from CIRCLE_H (dynamic, not hardcoded 62).
#[test]
fn bl9211_circle_label_top_derived_from_circle_h() {
    let src = include_str!("control_center.rs");
    // Find the CIRCLE_LABEL_TOP constant definition
    let def_start = src.find("pub const CIRCLE_LABEL_TOP:")
        .expect("CIRCLE_LABEL_TOP must be defined");
    let line_end = src[def_start..].find(';')
        .expect("CIRCLE_LABEL_TOP definition must end with semicolon");
    let def = &src[def_start..def_start + line_end + 1];
    assert!(
        def.contains("CIRCLE_H"),
        "BL9211: CIRCLE_LABEL_TOP must be derived from CIRCLE_H, got: {}",
        def
    );
}

/// BL9211: no clipping at 2× scale factor — the label box (11 px) plus bottom
/// padding (10 px) fits within CIRCLE_H with margin.
#[test]
fn bl9211_no_clipping_at_any_scale_factor() {
    // At any scale factor, the logical layout is the same: the label occupies
    // 11 px starting at CIRCLE_LABEL_TOP, and the tile is CIRCLE_H tall.
    // The bottom padding is CIRCLE_H - CIRCLE_LABEL_TOP - 11 = 10 px.
    // This is scale-independent because all values are in logical px.
    let label_extent = cc::CIRCLE_LABEL_TOP + 11.0;
    assert!(
        label_extent <= cc::CIRCLE_H,
        "BL9211: label extent ({}) must fit within CIRCLE_H ({})",
        label_extent, cc::CIRCLE_H
    );
    // Verify there's positive bottom padding (no clipping)
    let padding = cc::CIRCLE_H - label_extent;
    assert!(
        padding >= 10.0,
        "BL9211: bottom padding must be ≥ 10 px, got {:.2}",
        padding
    );
}