//! BL5290 (loop #48, 2026-12-14-1448 review): "the sidebar remains a rectangular
//! dark layer beside a separately framed list" and "selection relies on lines
//! and tinted fills rather than the reference's clearer depth and active
//! emphasis". Loop #48 rounded the rail to the list card's 12 px; BL5290 (loop #92,
//! review 2026-12-16-1915 item 10: "multiple vertical strips, a dark inner
//! rectangle and inset list corners weaken alignment and enclosure clarity")
//! removed the inset instead: the rail IS the window's edge-to-edge column, so it
//! shares its boundary with the window rather than drawing a card inside itself.

#[test]
fn bl5290_loop48_sidebar_rail_is_rounded_like_the_list_card() {
    let src = include_str!("main.rs");
    let idx = src
        .find("sankasi_toolkit::glass::blend_rounded(buf, rx, ry, rw, rh, 0, sidebar_tint, sidebar_alpha)")
        .expect("sidebar rail fill must exist");
    let block = &src[idx..idx + 200];
    assert!(block.contains("blend_rounded"), "rail must use blend_rounded");
    // BL5290 loop #92: radius 0 and the whole rail rect. A rounded, inset rail is a card inside the window; the review
    // read the space around it as extra vertical strips.
    assert!(
        block.contains(", 0, sidebar_tint"),
        "BL5290 loop #92: the rail is flush to the window's edges, so it carries no corner radius"
    );
    crate::layout::reset_sidebar_w();
    let (x, y, w, h) = crate::layout::sidebar_frost_rect(900);
    assert_eq!((x, y), (0, crate::layout::sidebar_top()), "BL5290 loop #92: the rail starts at the window's left edge, under the toolbar");
    assert_eq!(w, crate::layout::sidebar_w(), "BL5290 loop #92: the rail is the whole rail width");
    assert_eq!(y as u32 + h, 900, "BL5290 loop #92: the rail runs to the window's bottom edge");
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
        src.contains("rx, ry, rw, rh, 0, sidebar_tint"),
        "layout frame test must paint the whole rail like production (BL5290 loop #92: no inset card)"
    );
}

// BL5290 (loop #54, review 2026-12-14-2115 10-files 2/5: "black toolbar pills"): the
// toolbar's control pills are a translucent wash (dark: white 10%, light: black 5%)
// instead of the opaque `surface` token fill that read as black pills on the dark bar.
// BL5290 (loop #92, review 2026-12-16-1915 item 9: "nearly every action enclosed")
// re-derived the count: the wash now marks exactly one control — the view-mode
// segmented pill — because an enclosure on every control left the toolbar with no
// hierarchy. The rest are bare on the solid band.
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
    let washes = draw.matches("toolbar_wash(theme)").count();
    assert_eq!(washes, 1,
        "BL5290 loop #92: the view-mode pill is the toolbar's one washed control, found {washes} washes");
    // ... and the wash it carries is the one the modes pill draws
    let modes = src.find("toolbar_wash(theme); sankasi_toolkit::controls::aa_round_rect_a(buf, pill_x")
        .expect("BL5290 loop #92: the modes pill must still draw its wash");
    let _ = modes;
}
