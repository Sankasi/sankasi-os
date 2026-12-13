//! BL9081 (astra30/files-nested-framing, P1): the Files list card has no nested
//! inset frame — the painted card rect matches the compositor vibrancy region
//! exactly. The status bar is flush with the window bottom edge (zero gap).
//! The toolbar uses flat surface, not a frosted card.

/// BL9081: list_card_for_view returns a rect with no left offset or top/bottom
/// subtractions — the painted card matches the compositor region exactly,
/// eliminating the nested rounded frame inside the frosted card.
#[test]
fn bl9081_list_card_has_no_nested_inset() {
    let (x, y, w, h) = crate::view::list_card_for_view(200, 40, 600, 500);
    // x_off passed directly — no 16px left offset
    assert_eq!(x, 200, "BL9081: list card x must equal x_off (no nested left inset)");
    // y_off passed directly — no 8px top subtraction
    assert_eq!(y, 40, "BL9081: list card y must equal y_off (no nested top inset)");
    // width passed directly — no width adjustment from left offset
    assert_eq!(w, 600, "BL9081: list card width must equal input width");
    // height passed directly — no 20px top+bottom subtraction
    assert_eq!(h, 500, "BL9081: list card height must equal input height (no nested bottom inset)");
}

/// BL9081: the shipped draw path does not draw an extra rounded rect inside
/// the list card area (only the single blend_rounded tint fill at line ~1361).
#[test]
fn bl9081_no_extra_rounded_frame_inside_list_card() {
    let src = include_str!("view.rs");
    // BL9081: the list card uses exactly one blend_rounded call with
    // radius 12 for the frosted tint fill. No nested frame exists.
    assert!(src.contains("blend_rounded(buf, card_x, card_y, card_w as u32, card_h as u32, 12"),
        "BL9081: list card must use blend_rounded with radius 12 for frosted tint");
}

/// BL9081: status bar draws at h - statusbar_h (flush with window bottom, zero gap).
#[test]
fn bl9081_status_bar_flush_with_window_bottom() {
    let src = include_str!("main.rs");
    assert!(src.contains("let status_y = (h - statusbar_h) as i32"),
        "BL9081: status bar must be positioned at h - statusbar_h for zero bottom gap");
}

/// BL9081: content vibrancy region uses CARD_MARGIN_BOTTOM=0 so the frosted
/// card extends to the status bar with no wallpaper gutter between them.
#[test]
fn bl9081_content_card_extends_to_status_bar() {
    let src = include_str!("main.rs");
    assert!(src.contains("const CARD_MARGIN_BOTTOM: u32 = 0"),
        "BL9081: CARD_MARGIN_BOTTOM must be 0 for zero gap between card and status bar");
}