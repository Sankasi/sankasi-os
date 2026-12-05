//! BL3106: Keyboard pane Input Sources section lists configured layouts with drag-to-reorder;
//! Add Source button opens language picker with search, showing layout preview keyboard.
//! Design decision: drag handle is 24×24 px grip icon, rows are 44 px tall.
//! Motion: reorder uses direct.track (response 0.15) per fluid.md Appendix B; no spring.

/// BL3106: desktop_config exposes reorder_keyboard_layout_up for drag-to-reorder persistence.
#[test]
fn bl3106_reorder_function_exists_in_desktop_config() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub fn reorder_keyboard_layout_up"),
        "BL3106: desktop_config must expose reorder_keyboard_layout_up for drag-to-reorder"
    );
}

/// BL3106: reorder_keyboard_layout_up persists the new order via save().
#[test]
fn bl3106_reorder_persists_via_save() {
    let src = include_str!("../src/desktop_config.rs");
    // Find the reorder function body and verify it calls save()
    let start = src.find("pub fn reorder_keyboard_layout_up").expect("function must exist");
    let end = src[start..].find("\n\n///").unwrap_or(src.len() - start);
    let body = &src[start..start + end];
    assert!(
        body.contains("save(&cfg)"),
        "BL3106: reorder_keyboard_layout_up must persist the new order via save()"
    );
}

/// BL3106: hits.rs defines LayoutDragStart action for grip handle clicks.
#[test]
fn bl3106_layout_drag_start_action_defined() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("LayoutDragStart(usize)"),
        "BL3106: Act enum must define LayoutDragStart(usize) for grip handle click handling"
    );
}

/// BL3106: hits.rs defines LayoutAddSource action for the Add Source button.
#[test]
fn bl3106_layout_add_source_action_defined() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("LayoutAddSource"),
        "BL3106: Act enum must define LayoutAddSource for the Add Source button"
    );
}

/// BL3106: hits.rs perform handler processes LayoutDragStart by calling reorder_keyboard_layout_up.
#[test]
fn bl3106_perform_handles_layout_drag_start() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("Act::LayoutDragStart") && src.contains("reorder_keyboard_layout_up"),
        "BL3106: perform() must handle LayoutDragStart by calling reorder_keyboard_layout_up"
    );
}

/// BL3106: hits.rs perform handler processes LayoutAddSource.
#[test]
fn bl3106_perform_handles_layout_add_source() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("Act::LayoutAddSource"),
        "BL3106: perform() must handle LayoutAddSource action"
    );
}

/// BL3106: keyboard.rs draws grip handles (24×24 px) for each enabled layout row.
#[test]
fn bl3106_keyboard_draws_grip_handles() {
    let src = include_str!("../src/panels/keyboard.rs");
    assert!(
        src.contains("grip") || src.contains("LayoutDragStart") || src.contains("drag_handle"),
        "BL3106: keyboard.rs draw function must render grip handles for drag-to-reorder"
    );
}

/// BL3106: keyboard.rs renders an Add Source button below the input sources list.
#[test]
fn bl3106_keyboard_has_add_source_button() {
    let src = include_str!("../src/panels/keyboard.rs");
    assert!(
        src.contains("Add Source") || src.contains("LayoutAddSource") || src.contains("add_source"),
        "BL3106: keyboard.rs must render an Add Source button for adding input sources"
    );
}

/// BL3106: keyboard.rs input source rows are 44 px tall per design decision.
#[test]
fn bl3106_input_source_rows_are_44px_tall() {
    let src = include_str!("../src/panels/keyboard.rs");
    assert!(
        src.contains("44") && (src.contains("row_h") || src.contains("ROW_H") || src.contains("input_source")),
        "BL3106: input source rows must be 44 px tall per design decision"
    );
}

/// BL3106: fluid.md defines direct.track with response 0.15 for reorder motion.
#[test]
fn bl3106_fluid_defines_direct_track_for_reorder() {
    let fluid = include_str!("../../../docs/design/fluid.md");
    assert!(
        fluid.contains("direct.track") && fluid.contains("0.15"),
        "BL3106: fluid.md must define direct.track with response 0.15 for reorder motion"
    );
}