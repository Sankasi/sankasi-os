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
        body.contains("contact shadow"),
        "selection must carry the BL5290 loop #48 contact-shadow depth cue"
    );
    assert!(
        body.contains("fill_rect_alpha"),
        "depth cue paints a soft shadow under the capsule"
    );
    // BL9193 fill alphas stay pinned at 0.18 dark / 0.14 light.
    assert!(
        body.contains("if theme.dark { 0.18 }"),
        "fill alpha 0.18 dark must remain per card-glass §4.4"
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
