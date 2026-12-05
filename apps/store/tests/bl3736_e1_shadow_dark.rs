//! BL3736 (store/card-e1-dark, P2): the carousel's e1 shadow must use the theme-driven
//! elevation layers via design::draw_shadow, not a hardcoded 5% alpha black blend that
//! rounds to zero on near-black dark pages ([9,11,15]). Source assertions on the shipped
//! ui_gallery.rs verify the fix.

/// BL3736: the old custom shadow_e1 function with hardcoded [0,0,0] 0.05 blend is removed.
#[test]
fn bl3736_no_custom_shadow_e1_function() {
    let src = include_str!("../src/ui_gallery.rs");
    assert!(
        !src.contains("fn shadow_e1("),
        "BL3736: custom shadow_e1 function must be removed"
    );
}

/// BL3736: no hardcoded 5% alpha black blend remains in the file.
#[test]
fn bl3736_no_hardcoded_5_percent_black_blend() {
    let src = include_str!("../src/ui_gallery.rs");
    // The old pattern was: blend_rounded(..., [0, 0, 0], 0.05)
    assert!(
        !src.contains("[0, 0, 0], 0.05"),
        "BL3736: hardcoded [0,0,0] 0.05 blend must be removed"
    );
}

/// BL3736: the carousel frame uses design::draw_shadow with elevation level 1.
#[test]
fn bl3736_carousel_uses_design_draw_shadow() {
    let src = include_str!("../src/ui_gallery.rs");
    assert!(
        src.contains("crate::design::draw_shadow(buf, theme, 1,"),
        "BL3736: carousel must use design::draw_shadow with e1 level"
    );
}

/// BL3736: the comment references BL3736 and explains why the old approach failed.
#[test]
fn bl3736_comment_documents_the_fix() {
    let src = include_str!("../src/ui_gallery.rs");
    assert!(
        src.contains("BL3736"),
        "BL3736: comment must reference the ticket"
    );
    assert!(
        src.contains("dark") || src.contains("Dark"),
        "BL3736: comment must explain the dark-page rendering issue"
    );
}

/// BL3736: draw_shadow call passes theme (not a hardcoded colour).
#[test]
fn bl3736_draw_shadow_receives_theme() {
    let src = include_str!("../src/ui_gallery.rs");
    // Find the draw_shadow call and verify it receives `theme` as second argument.
    let lines: Vec<&str> = src.lines().collect();
    let found = lines.iter().any(|l| {
        l.contains("design::draw_shadow") && l.contains("theme")
    });
    assert!(found, "BL3736: draw_shadow must receive theme parameter");
}

/// BL3736: the shadow radius matches the card's lg (14 px) rounding.
#[test]
fn bl3736_shadow_radius_is_14() {
    let src = include_str!("../src/ui_gallery.rs");
    // The draw_shadow call should use 14.0 for the radius parameter.
    let lines: Vec<&str> = src.lines().collect();
    let found = lines.iter().any(|l| {
        l.contains("design::draw_shadow") && l.contains("14.0")
    });
    assert!(found, "BL3736: shadow radius must be 14.0 (lg corners)");
}