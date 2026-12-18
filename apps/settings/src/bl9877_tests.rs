//! BL9877: macOS sidebar geometry and labels.

#[test]
fn macos_sidebar_uses_compact_rows_tiles_and_renamed_labels() {
    let src = include_str!("main.rs");
    // BL10003: the compact 32 px row is the shared layout constant now — the paint, the click hit-test and
    // the reveal-all must read the one geometry, so main.rs derives its row height from layout::SB_ROW_H.
    assert!(src.contains("let row_h: u32 = layout::SB_ROW_H as u32"));
    let layout_src = include_str!("layout.rs");
    assert!(layout_src.contains("SB_ROW_H: i32 = 32"), "the shared sidebar row height stays the compact 32 px");
    let icons = include_str!("tile_icons.rs");
    assert!(icons.contains("TILE_PX: u32 = 22"));
    let panels = include_str!("panels/mod.rs");
    for label in ["Displays", "Battery", "Users & Groups", "Mouse & Trackpad"] {
        assert!(panels.contains(&format!("=> \"{label}\"")), "missing macOS sidebar label {label}");
    }
    assert!(src.contains("draw_selected_row_surface"), "selection must be a filled accent row, not a left bar");
}
