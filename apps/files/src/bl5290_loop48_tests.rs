//! BL5290 (loop #48, 2026-12-14-1448 review): "the sidebar remains a rectangular
//! dark layer beside a separately framed list" and "selection relies on lines
//! and tinted fills rather than the reference's clearer depth and active
//! emphasis". Fixes: the opaque sidebar rail is rounded to the same 12 px
//! material family as the list card and the sidebar places card (one restrained
//! material boundary), and the selected capsule gains a soft contact shadow so
//! the active row reads as elevation, not just a tinted fill.

#[test]
fn bl5290_loop48_sidebar_rail_is_rounded_like_the_list_card() {
    let src = include_str!("main.rs");
    let idx = src
        .find("let rail_h = h.saturating_sub(sidebar_top).saturating_sub(statusbar_h);")
        .expect("sidebar rail fill must exist");
    let block = &src[idx..idx + 400];
    assert!(block.contains("blend_rounded"), "rail must use blend_rounded");
    // Radius 12: the same rounded material family as the 12 px list card and
    // the 12 px sidebar places card, so sidebar and list read as one boundary
    // system instead of a rectangular slab beside a separately framed list.
    assert!(
        block.contains("12,"),
        "BL5290 loop #48: sidebar rail radius must be 12 to match the list card"
    );
}

/// BL5290 loop #48 asked for a contact shadow under the selected capsule; the review
/// of 2026-12-16-0930 ("Home has excessive selection framing", "multiple rules and the
/// weak Home selection") removed it again: the selection is ONE filled capsule, and the
/// shadow under it read as a second rule along the row's bottom edge. BL5291 (loop #39)
/// re-derived this test to pin the removal and the single fill.
#[test]
fn bl5290_loop48_selected_row_has_contact_shadow_depth() {
    let src = include_str!("sidebar.rs");
    let fn_start = src
        .find("pub(crate) fn draw_selected_row(")
        .expect("draw_selected_row must exist");
    let after = &src[fn_start..];
    let fn_end = after[1..].find("\npub(crate) fn ").unwrap_or(after.len());
    let body = &after[..fn_end];
    assert!(
        !body.contains("fill_rect_alpha") && !body.contains("contact shadow"),
        "BL5291: the selected row must carry no contact shadow (a rule along its bottom edge)"
    );
    // The one fill reads as the active row: 0.62 dark / 0.55 light.
    assert!(
        body.contains("if theme.dark { 0.62 } else { 0.55 }"),
        "BL5291: the single fill alpha 0.62/0.55 must remain"
    );
}

#[test]
fn bl5290_loop48_frame_test_matches_updated_rail() {
    // The pixel-equality layout test paints the sidebar alone to compare
    // against the full frame; it must use the rounded rail like production.
    let src = include_str!("bl5290_layout_tests.rs");
    assert!(
        src.contains("rail_h, 12, sidebar_tint"),
        "layout frame test must paint the rounded rail like production"
    );
}

// BL5290 (loop #54, review 2026-12-14-2115 10-files 2/5: "black toolbar pills"): the
// toolbar's control pills are a translucent glass wash over the bar's chrome glass
// (dark: white 10%, light: black 5%) instead of the opaque `surface` token fill that
// read as black pills on the dark bar.
#[test]
fn bl5290_loop54_toolbar_pills_are_a_translucent_glass_wash() {
    let src = include_str!("toolbar.rs");
    let i = src.find("fn toolbar_wash").expect("toolbar_wash helper must exist");
    let body = &src[i..i + 400];
    assert!(body.contains("0.10") && body.contains("255"),
        "BL5290 loop #54: dark wash must be white 10% (translucent, not opaque black)");
    // The opaque surface pills are gone: no fill_rounded_rect with the surface token
    // remains on the toolbar control paths (the search field's input token and the
    // selected-segment white capsule are separate treatments).
    let d0 = src.find("pub fn draw_in_row").expect("draw_in_row");
    let d1 = src.find("fn draw_text(buf").expect("draw_text");
    let draw = &src[d0..d1];
    assert!(!draw.contains("RADIUS_MD, surface"),
        "BL5290 loop #54: no opaque surface-token pill fills may remain in draw_in_row");
    assert!(draw.matches("toolbar_wash(theme)").count() >= 6,
        "BL5290 loop #54: nav, modes, sort and the other control pills must use the wash");
}
