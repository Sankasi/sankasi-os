//! BL4112: Terminal tab drag-to-reorder with 4 px slop threshold, 2 px accent
//! drop-preview line, and tear-off-to-new-window on drag release outside the bar.
//! Source assertions verifying the shipped implementation matches the spec.

/// BL4112: DRAG_SLOP_PX is 4.0 per terminal-redesign.md §2 "Drag to reorder".
#[test]
fn bl4112_drag_slop_is_4_px() {
    let src = include_str!("../src/tabs.rs");
    assert!(
        src.contains("pub const DRAG_SLOP_PX: f64 = 4.0"),
        "BL4112: DRAG_SLOP_PX must be 4.0 per spec"
    );
}

/// BL4112: drop_indicator_x returns Option<i32> for the 2 px accent line position.
#[test]
fn bl4112_drop_indicator_x_exists() {
    let src = include_str!("../src/tabs.rs");
    assert!(
        src.contains("pub fn drop_indicator_x(&self, width: u32) -> Option<i32>"),
        "BL4112: drop_indicator_x must exist for computing drop preview line position"
    );
}

/// BL4112: drop indicator is gated by dragging threshold (not shown below slop).
#[test]
fn bl4112_drop_indicator_gated_by_dragging() {
    let src = include_str!("../src/tabs.rs");
    let fn_start = src.find("pub fn drop_indicator_x").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n    }").unwrap_or(500) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("!drag.dragging") && fn_body.contains("return None"),
        "BL4112: drop_indicator_x must return None when drag threshold not crossed"
    );
}

/// BL4112: 2 px accent drop-preview line is rendered in titlerow.rs draw_bar_in.
#[test]
fn bl4112_drop_line_rendered_in_titlerow() {
    let src = include_str!("../src/titlerow.rs");
    assert!(
        src.contains("drop_indicator_x") && src.contains("fill_rect") && src.contains("ink.accent"),
        "BL4112: titlerow.rs must render 2 px accent drop-preview line using drop_indicator_x"
    );
}

/// BL4112: drop line is 2 px wide (accent vertical insertion indicator).
#[test]
fn bl4112_drop_line_is_2_px_wide() {
    let src = include_str!("../src/titlerow.rs");
    // Find the drop indicator rendering block
    let marker = src.find("drop_indicator_x").unwrap_or(0);
    let block = &src[marker..marker.min(src.len()).saturating_add(200)];
    assert!(
        block.contains(", 2,") || block.contains(", 2,"),
        "BL4112: drop-preview line must be 2 px wide per spec"
    );
}

/// BL4112: detach_tab exists for tear-off-to-new-window functionality.
#[test]
fn bl4112_detach_tab_exists() {
    let src = include_str!("../src/tabs.rs");
    assert!(
        src.contains("pub fn detach_tab(&mut self, index: usize)"),
        "BL4112: detach_tab must exist for tear-off-to-new-window"
    );
}

/// BL4112: tear-off is wired in main.rs via drag_detach → detach_tab path.
#[test]
fn bl4112_tearoff_wired_in_main() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("drag_detach.take()") && src.contains("detach_tab"),
        "BL4112: tear-off must be wired in main.rs via drag_detach → detach_tab"
    );
}

/// BL4112: DragTabState tracks dragging threshold crossing.
#[test]
fn bl4112_drag_tab_state_tracks_threshold() {
    let src = include_str!("../src/tabs.rs");
    assert!(
        src.contains("pub dragging: bool") && src.contains("DRAG_SLOP_PX"),
        "BL4112: DragTabState must track whether drag threshold has been crossed"
    );
}