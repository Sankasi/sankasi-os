//! BL5195 (loop47/settings-network): four layout fixes from review 2026-12-10-2039:
//! Configure at row end, no trailing dot on "Not run", diagnostics and airplane mode
//! as separate groups with section headers, values readable on pale backdrops.

/// BL5195: Configure is right-aligned at the card's trailing edge, not crowding
/// the connection heading at the leading edge.
#[test]
fn bl5195_configure_is_at_row_end() {
    let src = include_str!("mod.rs");
    assert!(src.contains("x + card_w as i32 - lw - 12"),
        "BL5195: Configure is positioned at card_w - lw - 12 (row end)");
}

/// BL5195: the "Not run" state has no trailing dot glyph — the mark string is empty.
#[test]
fn bl5195_not_run_has_no_trailing_dot() {
    let src = include_str!("mod.rs");
    // Find the match arm for the default (not-pass, not-fail) case
    let diag_match = &src[src.find("_ => (\"\"").expect("BL5195: Not run mark is empty string")..];
    let arm_end = diag_match.find(')').unwrap();
    let arm = &diag_match[..arm_end];
    assert!(arm.starts_with("_ => (\"\""),
        "BL5195: the Not-run mark must be an empty string, got: {}", arm);
}

/// BL5195: diagnostics and airplane mode each have their own section header,
/// separating them into distinct groups.
#[test]
fn bl5195_diagnostics_and_airplane_have_section_headers() {
    let src = include_str!("mod.rs");
    assert!(src.contains("\"Diagnostics\", theme"),
        "BL5195: diagnostics group has a section header");
    assert!(src.contains("\"Airplane Mode\", theme"),
        "BL5195: airplane mode group has a section header");
}

/// BL5195: fact rows render values in theme.fg (not muted) so they stay readable
/// on pale backdrops. The draw_card_row_ink function uses theme.fg when fact=true.
#[test]
fn bl5195_values_use_fg_on_pale_backdrops() {
    let src = include_str!("mod.rs");
    let fn_body = &src[src.find("fn draw_card_row_ink").expect("draw_card_row_ink exists")..];
    let fn_end = fn_body.find("\nfn ").unwrap_or(fn_body.len());
    let body = &fn_body[..fn_end];
    // When fact=true, value ink is theme.fg; when fact=false, value ink is muted.
    assert!(body.contains("if fact { theme.fg } else { muted }"),
        "BL5195: fact rows render values in theme.fg for readability on pale backdrops");
}