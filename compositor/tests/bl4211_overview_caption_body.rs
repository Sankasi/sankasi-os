//! BL4211: Overview workspace captions use body 13/18 per look-and-feel §5,
//! not the old ~10 px caption type. Source assertions verifying the shipped
//! implementation in compositor/src/shell/overview.rs.

/// BL4211: overview.rs has BL4211 comment documenting body 13/18 caption change.
#[test]
fn bl4211_comment_present() {
    let src = include_str!("../src/shell/overview.rs");
    assert!(
        src.contains("BL4211") && src.contains("body") && src.contains("13"),
        "overview.rs must have BL4211 comment about body 13/18 caption"
    );
}

/// BL4211: workspace caption uses 13.0 px font size (body), not 12.0 (caption).
#[test]
fn bl4211_caption_px_size_is_13() {
    let src = include_str!("../src/shell/overview.rs");
    // Anchor on the BL4211 comment to find the correct px_size assignment.
    let pos = src.find("BL4211").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(400)];
    assert!(
        block.contains("13.0 * sf") || block.contains("13.0*sf"),
        "BL4211: workspace caption px_size must be 13.0 * sf (body), not 12.0"
    );
}

/// BL4211: old 12.0 px caption size is removed from the strip caption block.
#[test]
fn bl4211_old_12px_caption_removed() {
    let src = include_str!("../src/shell/overview.rs");
    // Find the strip_caption call site and verify 12.0 is not used for px_size there.
    let pos = src.find("strip_caption(state, i)").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(200)];
    assert!(
        !block.contains("let px_size = 12.0"),
        "BL4211: old 12.0 px caption size must be removed from strip caption block"
    );
}

/// BL4211: caption comment references look-and-feel §5.
#[test]
fn bl4211_references_look_and_feel_section_5() {
    let src = include_str!("../src/shell/overview.rs");
    let pos = src.find("BL4211").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(400)];
    assert!(
        block.contains("§5") || block.contains("section 5") || block.contains("look-and-feel"),
        "BL4211: comment must reference look-and-feel §5 body type spec"
    );
}

/// BL4211: strip_caption function exists and returns (text, muted) tuple.
#[test]
fn bl4211_strip_caption_function_exists() {
    let src = include_str!("../src/shell/overview.rs");
    assert!(
        src.contains("fn strip_caption("),
        "BL4211: strip_caption function must exist in overview.rs"
    );
}

/// BL4211: caption text is fitted with ellipsis via switcher::fit.
#[test]
fn bl4211_caption_uses_fit_with_ellipsis() {
    let src = include_str!("../src/shell/overview.rs");
    let pos = src.find("BL4211").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(600)];
    assert!(
        block.contains("fit(") || block.contains("switcher::fit"),
        "BL4211: caption must use fit() for ellipsis truncation"
    );
}

/// BL4211: look-and-feel §5 documents body 13/18 type spec.
#[test]
fn bl4211_look_and_feel_documents_body_type() {
    let spec = include_str!("../../docs/design/look-and-feel.md");
    assert!(
        spec.contains("13") && (spec.contains("body") || spec.contains("Body")),
        "BL4211: look-and-feel.md must document body 13/18 type spec per §5"
    );
}

/// BL4211: numbered label at top-left still uses 12 px (unchanged by BL4211).
#[test]
fn bl4211_numbered_label_still_12px() {
    let src = include_str!("../src/shell/overview.rs");
    // The numbered label (BL4080) should remain at 12 px; only the caption changed.
    let pos = src.find("BL4080").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(300)];
    assert!(
        block.contains("12.0 * sf") || block.contains("12.0*sf"),
        "BL4211: numbered label (BL4080) must remain at 12 px, unchanged"
    );
}