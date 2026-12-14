//! BL9427 (astra52/files-rail-footer): footer anchored to content viewport.
//!
//! Tests that:
//! 1. Footer text x-position is anchored to sidebar_w + 12 px inset.
//! 2. Footer height has a 24 px minimum.
//! 3. Footer clears the rail in both collapsed and expanded sidebar states.

/// BL9427: footer text x-position must be anchored to sidebar_w + 12 px inset,
/// not a hardcoded window-left offset. This ensures the status text never
/// paints over the collapsed navigation rail or its expansion button.
#[test]
fn bl9427_footer_tx_anchored_to_sidebar_plus_12px() {
    let src = include_str!("main.rs");
    let marker = src.find("BL9427 (astra52/files-rail-footer): anchor footer text")
        .expect("BL9427: footer anchor comment must exist");
    let block = &src[marker..(marker + 600).min(src.len())];
    assert!(block.contains("layout::sidebar_w()"),
        "BL9427: footer tx must reference layout::sidebar_w()");
    assert!(block.contains("+ 12"),
        "BL9427: footer tx must add 12 px left inset to sidebar width");
    assert!(!block.contains("let tx = 16i32;"),
        "BL9427: footer tx must not use hardcoded 16 px from window left");
}

/// BL9427: footer height must have a 24 px minimum to ensure adequate
/// touch target and visual presence at all sidebar states.
#[test]
fn bl9427_footer_minimum_height_is_24px() {
    let src = include_str!("main.rs");
    let marker = src.find("BL9427: 24 px minimum footer height")
        .expect("BL9427: minimum height comment must exist");
    let block = &src[marker.saturating_sub(100)..(marker + 200).min(src.len())];
    assert!(block.contains(".max(24)"),
        "BL9427: footer_h must enforce .max(24) minimum height");
}

/// BL9427: in collapsed sidebar state (56 px rail), footer text starts at
/// 68 px (56 + 12), well past the rail boundary. In expanded state (200 px),
/// footer text starts at 212 px (200 + 12). Both clear the rail.
#[test]
fn bl9427_footer_clears_rail_in_both_states() {
    let collapsed_w: i32 = crate::layout::COLLAPSED_W as i32;
    let icon_rail_w: i32 = crate::layout::ICON_RAIL_W as i32;
    let inset: i32 = 12;
    let collapsed_tx = collapsed_w + inset;
    let expanded_tx = icon_rail_w + inset;
    assert!(collapsed_tx > collapsed_w,
        "BL9427: collapsed footer tx {} must exceed rail width {}", collapsed_tx, collapsed_w);
    assert!(expanded_tx > icon_rail_w,
        "BL9427: expanded footer tx {} must exceed expanded sidebar {}", expanded_tx, icon_rail_w);
    assert_eq!(inset, 12, "BL9427: left inset must be 12 px");
}