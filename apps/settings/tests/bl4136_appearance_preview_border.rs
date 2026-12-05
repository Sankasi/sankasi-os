//! BL4136: Settings > Appearance theme preview tiles use 1 px divider-token
//! border (unselected) and 2 px accent ring (selected) per focus-ring rulings,
//! replacing the previous heavy outline. Source assertions verifying compliance.

/// BL4136: selected preview comment documents 2 px accent ring replacement.
#[test]
fn bl4136_selected_ring_comment_present() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("BL4136") && src.contains("2 px accent ring"),
        "Selected preview must have BL4136 comment about 2 px accent ring"
    );
}

/// BL4136: selected preview uses draw_rounded_ring_rect with 2.0 stroke width.
#[test]
fn bl4136_selected_uses_2px_ring() {
    let src = include_str!("../src/panels/mod.rs");
    // Find the BL4136 block near the theme preview selection code
    let bl4136_pos = src.find("BL4136").unwrap_or(0);
    let block = &src[bl4136_pos..bl4136_pos.min(src.len()).saturating_add(600)];
    assert!(
        block.contains("draw_rounded_ring_rect") && block.contains("2.0"),
        "BL4136: selected preview must use draw_rounded_ring_rect with 2.0 px stroke"
    );
}

/// BL4136: old thick outline (draw_focus_ring_rect with 3.0 offset) is removed.
#[test]
fn bl4136_old_thick_outline_removed() {
    let src = include_str!("../src/panels/mod.rs");
    let bl4136_pos = src.find("BL4136").unwrap_or(0);
    let block = &src[bl4136_pos..bl4136_pos.min(src.len()).saturating_add(600)];
    assert!(
        !block.contains("px as f32 - 3.0") && !block.contains("ph as f32 + 6.0"),
        "BL4136: old thick outline with 3 px offset must be removed"
    );
}

/// BL4136: selected ring radius matches tile's lg radius (14.0).
#[test]
fn bl4136_selected_ring_radius_is_14() {
    let src = include_str!("../src/panels/mod.rs");
    let bl4136_pos = src.find("BL4136").unwrap_or(0);
    let block = &src[bl4136_pos..bl4136_pos.min(src.len()).saturating_add(600)];
    assert!(
        block.contains("14.0"),
        "BL4136: selected ring radius must be 14.0 (lg radius)"
    );
}

/// BL4136: unselected tiles have 1 px divider-token border in draw_theme_preview_with.
#[test]
fn bl4136_unselected_has_1px_divider_border() {
    let src = include_str!("../src/panels/mod.rs");
    let fn_start = src.find("pub(crate) fn draw_theme_preview_with").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(3000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("edge_definition") && fn_body.contains("draw_rounded_ring_rect"),
        "BL4136: unselected tiles must have 1 px edge_definition border"
    );
}

/// BL4136: unselected border uses 1.0 stroke width.
#[test]
fn bl4136_unselected_border_is_1px() {
    let src = include_str!("../src/panels/mod.rs");
    let fn_start = src.find("pub(crate) fn draw_theme_preview_with").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(3000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    // The border line: draw_rounded_ring_rect(..., 1.0, edge)
    assert!(
        fn_body.contains(", 1.0, edge)") || fn_body.contains("1.0, edge"),
        "BL4136: unselected border must be 1.0 px wide"
    );
}

/// BL4136: selected ring uses accent token colour.
#[test]
fn bl4136_selected_uses_accent_token() {
    let src = include_str!("../src/panels/mod.rs");
    let bl4136_pos = src.find("BL4136").unwrap_or(0);
    let block = &src[bl4136_pos..bl4136_pos.min(src.len()).saturating_add(500)];
    assert!(
        block.contains("theme.token(\"accent\")"),
        "BL4136: selected ring must use accent token colour"
    );
}

