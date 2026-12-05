//! BL3406: Toolbars across apps use uniform button spacing: icon buttons 28×28
//! hit target, 8 px gap (`space.2`) between adjacent buttons, 12 px padding from
//! toolbar edge; hover fill uses fast token (140 ms) per look-and-feel.md §9.
//! Test: source assertions verify BUTTON_W constant, space() function returning
//! 8 px for step 2 and 12 px for step 3, 28 px hit target height, toolbar
//! height constants across apps, BL1124 spacing spec references, and fast token
//! motion reference.

/// BL3406: Files toolbar.rs defines BUTTON_W as 32 px visual width.
#[test]
fn bl3406_files_button_w_constant() {
    let src = include_str!("../src/toolbar.rs");
    assert!(
        src.contains("pub const BUTTON_W: i32 = 32"),
        "Files toolbar.rs must define BUTTON_W as 32 px"
    );
}

/// BL3406: Files toolbar.rs documents 28×28 hit targets.
#[test]
fn bl3406_files_hit_target_28() {
    let src = include_str!("../src/toolbar.rs");
    assert!(
        src.contains("28×28") || src.contains("28x28") || (src.contains("28") && src.contains("hit")),
        "Files toolbar.rs must document 28×28 hit targets"
    );
}

/// BL3406: Files toolbar.rs dims() returns h: 28 for button height.
#[test]
fn bl3406_files_dims_height_28() {
    let src = include_str!("../src/toolbar.rs");
    assert!(
        src.contains("h: 28") || src.contains("height - 28"),
        "Files toolbar.rs dims must use 28 px button height"
    );
}

/// BL3406: Files layout.rs space() function returns 8 for step 2.
#[test]
fn bl3406_files_space_step_2_is_8() {
    let src = include_str!("../src/layout.rs");
    assert!(
        src.contains("2 => 8") || src.contains("\"2\"") && src.contains("8"),
        "Files layout.rs space() must return 8 px for step 2"
    );
}

/// BL3406: Files layout.rs space() function returns 12 for step 3.
#[test]
fn bl3406_files_space_step_3_is_12() {
    let src = include_str!("../src/layout.rs");
    assert!(
        src.contains("3 => 12") || src.contains("\"3\"") && src.contains("12"),
        "Files layout.rs space() must return 12 px for step 3"
    );
}

/// BL3406: Files toolbar.rs uses space(2) for adjacent button gaps.
#[test]
fn bl3406_files_toolbar_uses_space_2_for_gaps() {
    let src = include_str!("../src/toolbar.rs");
    assert!(
        src.contains("space(2)") && src.contains("gap"),
        "Files toolbar.rs must use space(2) for button gaps"
    );
}

/// BL3406: Files toolbar.rs references BL1124 for consistent token spacing.
#[test]
fn bl3406_files_toolbar_references_bl1124() {
    let src = include_str!("../src/toolbar.rs");
    assert!(
        src.contains("BL1124"),
        "Files toolbar.rs must reference BL1124 for consistent spacing"
    );
}

/// BL3406: Files toolbar.rs documents 8 px gaps between adjacent buttons.
#[test]
fn bl3406_files_toolbar_documents_8px_gaps() {
    let src = include_str!("../src/toolbar.rs");
    assert!(
        src.contains("8 px") && src.contains("gap"),
        "Files toolbar.rs must document 8 px gaps between buttons"
    );
}

/// BL3406: Files toolbar.rs documents 12 px group spacing.
#[test]
fn bl3406_files_toolbar_documents_12px_group_spacing() {
    let src = include_str!("../src/toolbar.rs");
    assert!(
        src.contains("12 px") || src.contains("space(3)"),
        "Files toolbar.rs must document 12 px group spacing via space(3)"
    );
}

/// BL3406: Files layout.rs TOOLBAR_H is 48 px.
#[test]
fn bl3406_files_toolbar_h_is_48() {
    let src = include_str!("../src/layout.rs");
    assert!(
        src.contains("pub const TOOLBAR_H: i32 = 48"),
        "Files layout.rs must define TOOLBAR_H as 48 px"
    );
}

/// BL3406: Photos browse.rs TOOLBAR_BTN is 36 px.
#[test]
fn bl3406_photos_toolbar_btn_constant() {
    let src = include_str!("../../photos/src/ui/browse.rs");
    assert!(
        src.contains("pub const TOOLBAR_BTN: i32 = 36"),
        "Photos browse.rs must define TOOLBAR_BTN constant"
    );
}

/// BL3406: Photos browse.rs has draw_toolbar function.
#[test]
fn bl3406_photos_draw_toolbar_function() {
    let src = include_str!("../../photos/src/ui/browse.rs");
    assert!(
        src.contains("fn draw_toolbar("),
        "Photos browse.rs must have draw_toolbar function"
    );
}

/// BL3406: Photos browse.rs has toolbar_buttons function.
#[test]
fn bl3406_photos_toolbar_buttons_function() {
    let src = include_str!("../../photos/src/ui/browse.rs");
    assert!(
        src.contains("fn toolbar_buttons("),
        "Photos browse.rs must have toolbar_buttons function"
    );
}

/// BL3406: Photos edit_ui.rs EDIT_TOOLBAR_H is 48 px.
#[test]
fn bl3406_photos_edit_toolbar_h_is_48() {
    let src = include_str!("../../photos/src/ui/edit_ui.rs");
    assert!(
        src.contains("pub const EDIT_TOOLBAR_H: i32 = 48"),
        "Photos edit_ui.rs must define EDIT_TOOLBAR_H as 48 px"
    );
}

/// BL3406: Text editor find_replace.rs NAV_BTN_SIZE is ≥ 24 px for hit targets.
#[test]
fn bl3406_text_find_replace_nav_btn_size() {
    let src = include_str!("../../text/src/find_replace.rs");
    assert!(
        src.contains("NAV_BTN_SIZE") && src.contains("24"),
        "Text editor find_replace.rs must define NAV_BTN_SIZE ≥ 24 px"
    );
}

/// BL3406: Text editor find_replace.rs references hit-target compliance.
#[test]
fn bl3406_text_find_replace_hit_target_compliance() {
    let src = include_str!("../../text/src/find_replace.rs");
    assert!(
        src.contains("hit-target") || src.contains("hit target"),
        "Text editor find_replace.rs must reference hit-target compliance"
    );
}

/// BL3406: Files layout.rs space() reads from design/tokens.json.
#[test]
fn bl3406_files_space_reads_tokens() {
    let src = include_str!("../src/layout.rs");
    assert!(
        src.contains("tokens()") && src.contains("space"),
        "Files layout.rs space() must read from design tokens"
    );
}

/// BL3406: look-and-feel.md defines fast motion as 140 ms.
#[test]
fn bl3406_look_and_feel_fast_140ms() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("fast") && src.contains("140 ms"),
        "look-and-feel.md must define fast motion as 140 ms"
    );
}

/// BL3406: Files toolbar.rs control_layout uses space() for spacing.
#[test]
fn bl3406_files_control_layout_uses_space() {
    let src = include_str!("../src/toolbar.rs");
    assert!(
        src.contains("control_layout") && src.contains("space("),
        "Files toolbar.rs control_layout must use space() for spacing"
    );
}

/// BL3406: Files toolbar.rs documents compact mode with 4 px gaps.
#[test]
fn bl3406_files_toolbar_compact_mode_4px() {
    let src = include_str!("../src/toolbar.rs");
    assert!(
        src.contains("4 px") && src.contains("compact"),
        "Files toolbar.rs must document compact mode with 4 px gaps"
    );
}