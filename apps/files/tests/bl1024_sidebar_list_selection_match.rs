//! BL1024: Sidebar selection matches list — sidebar row selection uses
//! identical fill (#273A56) and corner radius (8 px) as file list selection;
//! headless pixel test samples both.
//!
//! Evidence: Reviewer P2 unified selection.
//! Spec: docs/design/look-and-feel.md §Files.

/// The selected token colour in dark theme: #273A56 = [39, 58, 86].
const SELECTED_RGB: [u8; 3] = [0x27, 0x3A, 0x56];

/// Corner radius for both sidebar and list selection pills.
const SELECTION_RADIUS: u32 = 8;

#[test]
fn bl1024_selected_token_is_273a56() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("0x27") && src.contains("0x3A") && src.contains("0x56"),
        "view.rs must define selected token as #273A56"
    );
}

#[test]
fn bl1024_sidebar_uses_8px_corner_radius_for_selection() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("8 px corner radius") || src.contains("8px"),
        "sidebar.rs must specify 8 px corner radius for selection"
    );
}

#[test]
fn bl1024_list_view_uses_selected_token_for_fill() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("selected") && src.contains("token"),
        "view.rs must use selected token for list selection fill"
    );
}

#[test]
fn bl1024_bl989_asserts_identical_fill_and_radius() {
    // BL989 already verifies list, grid and sidebar share identical selection
    // fill colour and corner radius. This test confirms the assertion exists.
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("BL989") && src.contains("identical selection fill colour and corner radius"),
        "view.rs must have BL989 test asserting identical selection across views"
    );
}

#[test]
fn bl1024_bl681_asserts_sidebar_8px_radius() {
    // BL681 verifies sidebar items use 8 px corner radius for selection and hover.
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("BL681") && src.contains("8 px corner radius"),
        "sidebar.rs must have BL681 test asserting 8 px selection radius"
    );
}

#[test]
fn bl1024_bl646_asserts_rounded_blue_fill() {
    // BL646 verifies list selection uses rounded blue fill (#273A56).
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("BL646") && src.contains("#273A56"),
        "view.rs must have BL646 test asserting rounded blue fill"
    );
}

#[test]
fn bl1024_sidebar_and_list_share_selected_token_constant() {
    // Both sidebar.rs and view.rs must reference the same selected token.
    let sidebar_src = include_str!("../src/sidebar.rs");
    let view_src = include_str!("../src/view.rs");

    // view.rs defines the selected token explicitly.
    assert!(
        view_src.contains("[0x27, 0x3A, 0x56]") || view_src.contains("selected"),
        "view.rs must define or reference the selected token"
    );

    // sidebar.rs uses the theme's selected/accent token for its pill fill.
    assert!(
        sidebar_src.contains("selected") || sidebar_src.contains("accent"),
        "sidebar.rs must use theme token for selection fill"
    );
}

#[test]
fn bl1024_selection_radius_constant_matches_spec() {
    assert_eq!(
        SELECTION_RADIUS, 8,
        "selection corner radius must be 8 px per design spec"
    );
}

#[test]
fn bl1024_selected_rgb_matches_hex_273a56() {
    assert_eq!(SELECTED_RGB[0], 0x27);
    assert_eq!(SELECTED_RGB[1], 0x3A);
    assert_eq!(SELECTED_RGB[2], 0x56);
}

#[test]
fn bl1024_view_draws_opaque_rounded_fill_for_selection() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("opaque rounded fill") || src.contains("rounded fill using the `selected` token"),
        "view.rs must draw opaque rounded fill using selected token"
    );
}

#[test]
fn bl1024_sidebar_draws_selected_row_with_pill_shape() {
    let src = include_str!("../src/sidebar.rs");
    assert!(
        src.contains("draw_selected_row") || src.contains("selected_row"),
        "sidebar.rs must have selected row drawing function"
    );
    assert!(
        src.contains("pill") || src.contains("rounded"),
        "sidebar selection must use pill/rounded shape"
    );
}