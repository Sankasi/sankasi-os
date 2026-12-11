//! BL5416 (astra28/settings-display-cards): structural tests verifying that
//! draw_display uses 8 px card-to-card vertical gutters per card-glass.md §2.1.

/// Verify that inter-card gutters in draw_display use 8 px (not 12) after
/// settings card, looks_like blocks, night_light, and bar_toggle.
#[test]
fn bl5416_inter_card_gutters_are_8px() {
    let full_src = include_str!("mod.rs");
    // Slice to exclude test modules themselves from the search.
    let test_mod_start = full_src.find("\nmod bl5416_tests")
        .unwrap_or(full_src.len());
    let src = &full_src[..test_mod_start];

    // Find the draw_display function body.
    let fn_start = src.find("fn draw_display(").expect("draw_display function must exist");
    let fn_body = &src[fn_start..];

    // After settings_h card: should be + 8, not + 12.
    assert!(
        fn_body.contains("settings_h as i32 + 8"),
        "Settings card gutter must be 8 px per card-glass.md §2.1"
    );
    assert!(
        !fn_body.contains("settings_h as i32 + 12"),
        "Settings card gutter must NOT be 12 px (was changed to 8 for BL5416)"
    );

    // looks_like blocks: should end with + 8, not + 12.
    let looks_like_count = fn_body.matches("mon_scale) + 8").count();
    assert!(
        looks_like_count >= 2,
        "At least 2 looks_like block gutters must be 8 px (found {})", looks_like_count
    );
    assert!(
        !fn_body.contains("mon_scale) + 12"),
        "looks_like block gutters must NOT be 12 px (changed to 8 for BL5416)"
    );

    // Night light card gutter: should be + 8.
    assert!(
        fn_body.contains("nl_h as i32) + 8"),
        "Night Light card gutter must be 8 px per card-glass.md §2.1"
    );

    // Bar toggle card gutter: should be + 8.
    assert!(
        fn_body.contains("card_w, name) + 8"),
        "Bar toggle card gutter must be 8 px per card-glass.md §2.1"
    );
}

/// Verify trailing-edge value anchoring uses consistent offset (card_w - 12 - dw).
#[test]
fn bl5416_trailing_edge_values_consistently_anchored() {
    let full_src = include_str!("mod.rs");
    let test_mod_start = full_src.find("\nmod bl5416_tests")
        .unwrap_or(full_src.len());
    let src = &full_src[..test_mod_start];

    let fn_start = src.find("fn draw_display(").expect("draw_display function must exist");
    let fn_body = &src[fn_start..];

    // Orientation/Refresh Rate dropdowns use dx = x + card_w - 12 - dw pattern.
    assert!(
        fn_body.contains("card_w as i32 - 12 - dw"),
        "Trailing-edge dropdown anchor must use card_w - 12 - dw for consistent right margin"
    );
}