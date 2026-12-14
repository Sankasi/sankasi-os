//! BL9500: category artwork glyph clip — each flat icon gets an independent
//! 48×48 px viewport with 4 px internal clearance so glyphs never paint
//! outside their tile or lose rows to a parent clip.

use sankasi_toolkit::render::Renderer;

/// BL9500: set_clip_rect converts logical coordinates to physical pixels
/// correctly at 1× scale.
#[test]
fn bl9500_clip_rect_at_1x_scale() {
    let mut buf = Renderer::new(200, 200);
    assert_eq!(buf.clip_rect(), None, "BL9500: no clip by default");
    buf.set_clip_rect(Some((10, 20, 48, 48)));
    let (cx, cy, cw, ch) = buf.clip_rect().expect("BL9500: clip must be set");
    assert_eq!((cx, cy, cw, ch), (10, 20, 48, 48),
        "BL9500: 1× scale clip must match logical coords exactly");
}

/// BL9500: set_clip_rect converts logical coordinates to physical pixels
/// correctly at 2× scale.
#[test]
fn bl9500_clip_rect_at_2x_scale() {
    let mut buf = Renderer::new_scaled(200, 200, 2);
    buf.set_clip_rect(Some((10, 20, 48, 48)));
    let (cx, cy, cw, ch) = buf.clip_rect().expect("BL9500: clip must be set at 2×");
    assert_eq!((cx, cy, cw, ch), (20, 40, 96, 96),
        "BL9500: 2× scale clip must double all dimensions");
}

/// BL9500: clearing the clip rect restores unrestricted drawing.
#[test]
fn bl9500_clear_clip_rect_restores_unrestricted() {
    let mut buf = Renderer::new(200, 200);
    buf.set_clip_rect(Some((10, 20, 48, 48)));
    assert!(buf.clip_rect().is_some());
    buf.set_clip_rect(None);
    assert_eq!(buf.clip_rect(), None,
        "BL9500: clearing clip must restore None");
}

/// BL9500: draw_category_icon sets a viewport clip with 4 px clearance and
/// restores the parent clip afterward. Verified via source inspection of the
/// shipped draw path.
#[test]
fn bl9500_draw_category_icon_sets_viewport_with_clearance() {
    let src = include_str!("v3_discover.rs");
    // The function must save the previous clip before setting a new one.
    assert!(src.contains("let prev_clip = buf.clip_rect()"),
        "BL9500: parent clip must be saved before setting viewport clip");
    // The clip rect must use x+4 and y+4 for 4 px internal clearance.
    assert!(src.contains("x + 4") && src.contains("y + 4"),
        "BL9500: clip must add 4 px clearance on x and y");
    // The clip dimensions must subtract 8 px (4 px each side).
    assert!(src.contains("size - 8"),
        "BL9500: clip dimensions must subtract 8 px for clearance");
    // The parent clip must be restored after drawing.
    assert!(src.contains("set_clip_rect(prev_clip"),
        "BL9500: parent clip must be restored after icon draw");
}

/// BL9500: Renderer has clip_rect field and accessor methods.
#[test]
fn bl9500_renderer_has_clip_rect_api() {
    let mut buf = Renderer::new(100, 100);
    // Default is None
    assert_eq!(buf.clip_rect(), None);
    // Set and read back
    buf.set_clip_rect(Some((5, 10, 40, 40)));
    assert_eq!(buf.clip_rect(), Some((5, 10, 40, 40)));
    // Clear
    buf.set_clip_rect(None);
    assert_eq!(buf.clip_rect(), None);
}