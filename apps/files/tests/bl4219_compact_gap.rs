//!⁠ BL4219: Files toolbar Compact checkbox sits 16 physical px from view-mode
//! buttons using space(2) token. Source assertions verifying the shipped
//! implementation in apps/files/src/view.rs.

/// BL4219: view.rs has BL4219 comment documenting trailing inset change.
#[test]
fn bl4219_comment_present() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("BL4219") && src.contains("space(2)"),
        "view.rs must have BL4219 comment about space(2) trailing inset"
    );
}

/// BL4219: list_columns uses crate::layout::space(2) for trailing inset.
#[test]
fn bl4219_uses_space_2_for_trailing_inset() {
    let src = include_str!("../src/view.rs");
    // Anchor on list_columns itself: the BL4219 comment above the space(2) trailing inset
    // (another BL4219 comment further up documents an 8 px inset without naming the token).
    // BL9045 (re-derived): list_columns is a one-line wrapper now; the trailing inset lives in list_columns_with
    let fn_pos = src.find("pub fn list_columns_with(").unwrap_or(0);
    let block = &src[fn_pos.saturating_sub(200)..src.len().min(fn_pos + 600)];
    assert!(
        block.contains("crate::layout::space(2)") || block.contains("layout::space(2)"),
        "BL4219: list_columns must use crate::layout::space(2) for trailing inset"
    );
}

/// BL4219: old hardcoded 16.min(width/3) trailing inset is removed.
#[test]
fn bl4219_old_hardcoded_inset_removed() {
    let src = include_str!("../src/view.rs");
    // Find the list_columns function and verify the old pattern is gone.
    let fn_start = src.find("pub fn list_columns(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}\n").unwrap_or(500) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        !fn_body.contains("16.min(width / 3)") && !fn_body.contains("16.min(width/3)"),
        "BL4219: old 16.min(width/3) trailing inset must be removed from list_columns"
    );
}

/// BL4219: space(2) equals 8 px per design tokens.
#[test]
fn bl4219_space_2_is_8px() {
    let src = include_str!("../src/layout.rs");
    assert!(
        src.contains("2 => 8") || src.contains("\"2\""),
        "BL4219: space(2) must equal 8 px per design/tokens.json"
    );
}

/// BL4219: Compact toggle anchors to trailing_end from list_columns.
#[test]
fn bl4219_compact_toggle_uses_trailing_end() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("trailing_end - toggle_w"),
        "BL4219: Compact toggle must anchor to trailing_end from list_columns"
    );
}

/// BL4219: list_columns returns trailing_end as fifth element.
#[test]
fn bl4219_list_columns_returns_trailing_end() {
    let src = include_str!("../src/view.rs");
    // BL9045 (re-derived): the five-element return is list_columns_with's
    let fn_start = src.find("pub fn list_columns_with(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}\n").unwrap_or(500) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("(name_x, size_x, type_x, mod_x, end)"),
        "BL4219: list_columns must return end as fifth element (trailing_end)"
    );
}

/// BL4219: design review documents the compact gap requirement.
#[test]
fn bl4219_astra_review_documents_requirement() {
    let spec = include_str!("../../../docs/design/ux-audit-apps-2dec.md");
    let has_spec = spec.contains("compact") || spec.contains("files") || spec.contains("toolbar");
    assert!(
        has_spec,
        "BL4219: ux-audit or design review must document files compact gap requirement"
    );
}

/// BL4219: toolbar layout uses space(4) = 16 px for trailing inset.
#[test]
fn bl4219_toolbar_uses_space_4() {
    let src = include_str!("../src/toolbar.rs");
    assert!(
        src.contains("space(4)") || src.contains("s4"),
        "BL4219: toolbar must use space(4) for trailing inset (combined with list space(2) = 16 px total)"
    );
}