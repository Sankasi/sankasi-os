//! BL4248: Files list metadata columns use text_secondary (not text_muted),
//! enforce minimum widths (Size 90, Type 140, Modified 170), and distribute
//! remainder proportionally so metadata fills available width with no void.

/// BL4248: view.rs has BL4248 comment documenting column width changes.
#[test]
fn bl4248_comment_present() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("BL4248") && src.contains("minimums"),
        "view.rs must have BL4248 comment about enforced minimum column widths"
    );
}

/// BL4248: Size minimum is 90 px.
#[test]
fn bl4248_size_min_is_90() {
    let src = include_str!("../src/view.rs");
    // BL4425 superseded BL4248's proportional share with fixed widths, so the first BL4248
    // comment no longer carries the constants: anchor on the MINS/WIDTHS tables themselves.
    let pos = src.find("const MINS").or_else(|| src.find("const WIDTHS")).unwrap_or(0);
    let block = &src[pos.saturating_sub(200)..pos.min(src.len()).saturating_add(400)];
    assert!(
        block.contains("[90, 140, 170]"),
        "BL4248: Size column minimum must be 90 px"
    );
}

/// BL4248: Type minimum is 140 px.
#[test]
fn bl4248_type_min_is_140() {
    let src = include_str!("../src/view.rs");
    // BL4425 superseded BL4248's proportional share with fixed widths, so the first BL4248
    // comment no longer carries the constants: anchor on the MINS/WIDTHS tables themselves.
    let pos = src.find("const MINS").or_else(|| src.find("const WIDTHS")).unwrap_or(0);
    let block = &src[pos.saturating_sub(200)..pos.min(src.len()).saturating_add(400)];
    assert!(
        block.contains("[90, 140, 170]"),
        "BL4248: Type column minimum must be 140 px"
    );
}

/// BL4248: Modified minimum is 170 px.
#[test]
fn bl4248_mod_min_is_170() {
    let src = include_str!("../src/view.rs");
    // BL4425 superseded BL4248's proportional share with fixed widths, so the first BL4248
    // comment no longer carries the constants: anchor on the MINS/WIDTHS tables themselves.
    let pos = src.find("const MINS").or_else(|| src.find("const WIDTHS")).unwrap_or(0);
    let block = &src[pos.saturating_sub(200)..pos.min(src.len()).saturating_add(400)];
    assert!(
        block.contains("[90, 140, 170]"),
        "BL4248: Modified column minimum must be 170 px"
    );
}

/// BL4248: remainder is distributed proportionally among visible columns.
#[test]
fn bl4248_remainder_distributed_proportionally() {
    let src = include_str!("../src/view.rs");
    let pos = src.find("BL4248").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(1200)];
    assert!(
        block.contains("remainder") && block.contains("share"),
        "BL4248: remainder must be distributed proportionally via share calculation"
    );
}

/// BL4248: cell_fg uses secondary_text() (text_secondary), not muted.
#[test]
fn bl4248_cell_fg_uses_secondary_text() {
    let src = include_str!("../src/view.rs");
    // Anchor on the list drawing code where cell_fg is defined.
    let pos = src.find("let cell_fg = secondary_text(theme)").unwrap_or(0);
    assert!(
        pos > 0,
        "BL4248: cell_fg must use secondary_text(theme) for metadata column text"
    );
}

/// BL4248: secondary_text function returns theme.token("secondary").
#[test]
fn bl4248_secondary_text_returns_secondary_token() {
    let src = include_str!("../src/view.rs");
    let pos = src.find("pub fn secondary_text(").unwrap_or(0);
    // BL9045 (re-derived): the function carries a long BL5313/BL5562 comment before its body, so the whole function is searched, not 300 bytes
    let end = src[pos..].find("\n}\n").map(|e| pos + e).unwrap_or(src.len());
    let block = &src[pos..end];
    assert!(
        block.contains(r#"theme.token("secondary")"#),
        "BL4248: secondary_text must return theme.token(\"secondary\")"
    );
}

/// BL4248: design redesign documents the column width requirement.
#[test]
fn bl4248_astra_redesign_documents_requirement() {
    let spec = include_str!("../../../docs/design/low-screens-5of5.md");
    assert!(
        spec.contains("column") || spec.contains("metadata") || spec.contains("Size"),
        "BL4248: low-screens-5of5.md must document list column width requirement"
    );
}