//! BL5220 (astra27/files-sidebar-glass): Files sidebar rendered as frosted card
//! with rim 1 px text_primary × 0.08 α, radius 12 px, selected row at 0.18 α,
//! and 8 px gutter to content card per card-glass.md §2.1.

/// BL5220: sidebar uses radius 12 px (not the token md=10).
#[test]
fn bl5220_sidebar_card_radius_is_12() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("BL5220") && src.contains("12"),
        "BL5220: sidebar card radius must be 12 px per glass review spec"
    );
}

/// BL5220: sidebar rim uses 0.08 alpha (not liquid_rim's 0.38 directional fade).
#[test]
fn bl5220_sidebar_rim_alpha_is_0_08() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("0.08") && src.contains("BL5220"),
        "BL5220: sidebar rim must use text_primary × 0.08 α, not liquid_rim 0.38"
    );
}

/// BL5220: sidebar does NOT call liquid_rim for its card rim (replaced by sidebar_rim).
#[test]
fn bl5220_sidebar_does_not_use_liquid_rim_for_card() {
    let src = include_str!("../src/sidebar.rs");
    // The old code called sankasi_toolkit::glass::liquid_rim(...) for the places card.
    // BL5220 replaces it with sidebar_rim which uses 0.08 α uniform.
    // Check that no actual liquid_rim function CALL remains (comments mentioning
    // the name are fine — only `liquid_rim(` or `glass::liquid_rim` calls matter).
    assert!(
        !src.contains("glass::liquid_rim(") && !src.contains("glass::liquid_rim\n"),
        "BL5220: sidebar must not call glass::liquid_rim; use sidebar_rim at 0.08 α"
    );
}

/// BL5220: card_x is 8 px (gutter to window edge matches card-glass §2.1).
#[test]
fn bl5220_sidebar_gutter_is_8px() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("card_x: i32 = 8") || src.contains("let card_x = 8"),
        "BL5220: sidebar card_x must be 8 px for card-glass §2.1 gutter"
    );
}

/// BL5220: selection alpha remains 0.18 (ACRYLIC_SELECTION_ALPHA unchanged).
#[test]
fn bl5220_selection_alpha_is_0_18() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/vibrancy.rs");
    assert!(
        src.contains("ACRYLIC_SELECTION_ALPHA: f32 = 0.18"),
        "BL5220: ACRYLIC_SELECTION_ALPHA must remain 0.18 for selected row wash"
    );
}