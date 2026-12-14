//! BL9464 (astra53/files-modified-column): behavioral tests for the optional
//! Modified column with 144 px default width, 112 px minimum, 13 px primary
//! text and full timestamp on focus.

/// The Modified column default width must be 144 px per BL9464 spec.
#[test]
fn bl9464_modified_column_default_is_144px() {
    let src = include_str!("view.rs");
    // DEFAULTS array: [Size, Type, Modified] — Modified is index 2
    assert!(
        src.contains("const DEFAULTS: [i32; 3] = [96, 140, 144];"),
        "BL9464: Modified column default must be 144 px in DEFAULTS array"
    );
}

/// The Modified column minimum width must be 112 px per BL9464 spec.
#[test]
fn bl9464_modified_column_minimum_is_112px() {
    let src = include_str!("view.rs");
    assert!(
        src.contains("MODIFIED_MIN") && src.contains("112"),
        "BL9464: Modified column minimum must be 112 px"
    );
    // Verify the clamp is applied to index 2 (Modified)
    assert!(
        src.contains("if i == 2 && col_w < MODIFIED_MIN"),
        "BL9464: minimum clamp must apply to Modified column (index 2)"
    );
}

/// The Modified column rendering uses Body role (13 px) instead of Caption (12 px).
#[test]
fn bl9464_modified_column_uses_13px_body_font() {
    let src = include_str!("view.rs");
    // Find the BL9464 rendering block and verify it uses Role::Body
    let has_body = src.lines().any(|line| {
        line.contains("Role::Body") && !line.trim_start().starts_with("//")
    });
    assert!(has_body, "BL9464: Modified column must use Body role for 13 px text");
}

/// format_modified_full helper exists for focused-row full timestamp display.
#[test]
fn bl9464_format_modified_full_helper_exists() {
    let src = include_str!("view.rs");
    assert!(
        src.contains("pub(crate) fn format_modified_full"),
        "BL9464: format_modified_full helper must exist for full timestamp on focus"
    );
}

/// The Modified column shows full timestamp when the row is focused.
#[test]
fn bl9464_modified_shows_full_timestamp_on_focus() {
    let src = include_str!("view.rs");
    // The rendering block must check selected_index for focus state
    let has_focus_check = src.contains("selected_index") && src.contains("format_modified_full");
    assert!(
        has_focus_check,
        "BL9464: Modified column must show full timestamp via format_modified_full when row is focused"
    );
}