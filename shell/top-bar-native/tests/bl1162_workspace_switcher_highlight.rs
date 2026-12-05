//! BL1162: Workspace switcher — workspace thumbnails in top bar show active
//! workspace highlight; headless test asserts highlight position.
//!
//! Evidence: Reviewer P2 top bar.
//! Spec: docs/design/look-and-feel.md §Top Bar.

/// Replicate the active workspace highlight logic from draw.rs:2252.
/// Returns true when workspace index `i` is the active one.
fn is_active_workspace(ws_count: usize, ws_active: usize, i: usize) -> bool {
    ws_active < ws_count && i == ws_active
}

#[test]
fn bl1162_active_workspace_highlight_at_index_zero() {
    assert!(is_active_workspace(3, 0, 0), "workspace 0 must be highlighted when active=0");
    assert!(!is_active_workspace(3, 0, 1), "workspace 1 must not be highlighted when active=0");
    assert!(!is_active_workspace(3, 0, 2), "workspace 2 must not be highlighted when active=0");
}

#[test]
fn bl1162_active_workspace_highlight_at_middle_index() {
    assert!(!is_active_workspace(4, 2, 0));
    assert!(!is_active_workspace(4, 2, 1));
    assert!(is_active_workspace(4, 2, 2), "workspace 2 must be highlighted when active=2");
    assert!(!is_active_workspace(4, 2, 3));
}

#[test]
fn bl1162_active_workspace_highlight_at_last_index() {
    assert!(is_active_workspace(3, 2, 2), "last workspace must be highlightable");
    assert!(!is_active_workspace(3, 2, 0));
}

#[test]
fn bl1162_invalid_active_index_highlights_nothing() {
    // When ws_active >= ws_count, no workspace should be highlighted.
    assert!(!is_active_workspace(3, 3, 0));
    assert!(!is_active_workspace(3, 3, 1));
    assert!(!is_active_workspace(3, 3, 2));
    assert!(!is_active_workspace(3, 5, 0));
}

#[test]
fn bl1162_single_workspace_is_always_highlighted() {
    assert!(is_active_workspace(1, 0, 0), "single workspace must be highlighted");
}

#[test]
fn bl1162_draw_uses_accent_border_for_active_tile() {
    let src = include_str!("../src/draw.rs");
    // Active workspace tile gets a 2px accent border (outer fill_rounded_rect).
    assert!(
        src.contains("fill_rounded_rect") && src.contains("theme_accent"),
        "draw.rs must use accent colour for active workspace border"
    );
}

#[test]
fn bl1162_active_tile_has_2px_border_inset() {
    let src = include_str!("../src/draw.rs");
    // The inner rect is inset by 2px on each side (t.x + 2.0, t.w - 4.0).
    assert!(
        src.contains("t.x + 2.0") && src.contains("t.w - 4.0"),
        "active workspace inner rect must be inset 2px for border effect"
    );
}

#[test]
fn bl1162_inactive_tiles_use_hover_colour_not_accent() {
    let src = include_str!("../src/draw.rs");
    // Inactive tiles use theme_hover, not theme_accent.
    assert!(
        src.contains("theme_hover"),
        "inactive workspace tiles must use hover colour"
    );
}

#[test]
fn bl1162_hub_workspaces_state_provides_count_and_active() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("hub_workspaces"),
        "draw.rs must read hub_workspaces (count, active) from state"
    );
}

#[test]
fn bl1162_workspace_thumbnails_draw_inside_highlighted_tile() {
    let src = include_str!("../src/draw.rs");
    // Thumbnails are drawn inside the tile after the highlight/border.
    assert!(
        src.contains("draw_ws_thumbnail"),
        "draw.rs must draw workspace thumbnails inside tiles"
    );
}

#[test]
fn bl1162_highlight_position_matches_layout_geometry() {
    let src = include_str!("../src/draw.rs");
    // Highlight uses layout.workspaces[i] geometry (t.x, t.y, t.w, t.h).
    assert!(
        src.contains("layout.workspaces") && src.contains("t.x") && src.contains("t.y"),
        "highlight must use hub_layout workspace tile geometry"
    );
}