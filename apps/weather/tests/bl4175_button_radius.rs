//! BL4175 (ux-apps/weather, P2): retry and add-location buttons use radius sm (6 px)
//! per design audit docs/design/ux-audit-apps-2dec.md. Source assertions verify the
//! shipped button() calls in apps/weather/src/ui.rs.

/// BL4175: retry button uses radius 6.0 (sm).
#[test]
fn bl4175_retry_button_radius_is_6() {
    let src = include_str!("../src/ui.rs");
    // Find the retry button call site.
    let retry_idx = src.find("\"Retry\", Kind::Primary")
        .expect("BL4175: retry button call must exist");
    let line_start = src[..retry_idx].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line_end = src[retry_idx..].find('\n').map(|i| retry_idx + i).unwrap_or(src.len());
    let line = &src[line_start..line_end];

    assert!(
        line.contains(", 6.0,"),
        "BL4175: retry button must use radius 6.0, got: {line}"
    );
    assert!(
        !line.contains(", 8.0,"),
        "BL4175: retry button must not use old radius 8.0"
    );
}

/// BL4175: add-location button uses radius 6.0 (sm).
#[test]
fn bl4175_add_location_button_radius_is_6() {
    let src = include_str!("../src/ui.rs");
    // Find the add-location button call site.
    let add_idx = src.find("\"Add a location\", Kind::Primary")
        .expect("BL4175: add-location button call must exist");
    let line_start = src[..add_idx].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line_end = src[add_idx..].find('\n').map(|i| add_idx + i).unwrap_or(src.len());
    let line = &src[line_start..line_end];

    assert!(
        line.contains(", 6.0,"),
        "BL4175: add-location button must use radius 6.0, got: {line}"
    );
    assert!(
        !line.contains(", 8.0,"),
        "BL4175: add-location button must not use old radius 8.0"
    );
}

/// BL4175: accessibility registration for retry uses matching radius 6.0.
#[test]
fn bl4175_retry_reg_radius_matches_button() {
    let src = include_str!("../src/ui.rs");
    let reg_idx = src.find("\"retry\", \"Retry\", FRole::Button")
        .expect("BL4175: retry accessibility registration must exist");
    let line_start = src[..reg_idx].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line_end = src[reg_idx..].find('\n').map(|i| reg_idx + i).unwrap_or(src.len());
    let line = &src[line_start..line_end];

    assert!(
        line.contains(", 6.0)"),
        "BL4175: retry reg must use radius 6.0 to match button, got: {line}"
    );
}

/// BL4175: accessibility registration for add-location uses matching radius 6.0.
#[test]
fn bl4175_add_location_reg_radius_matches_button() {
    let src = include_str!("../src/ui.rs");
    let reg_idx = src.find("\"add_location\", \"Add a location\", FRole::Button")
        .expect("BL4175: add-location accessibility registration must exist");
    let line_start = src[..reg_idx].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line_end = src[reg_idx..].find('\n').map(|i| reg_idx + i).unwrap_or(src.len());
    let line = &src[line_start..line_end];

    assert!(
        line.contains(", 6.0)"),
        "BL4175: add-location reg must use radius 6.0 to match button, got: {line}"
    );
}

/// BL4175: comment references design audit spec.
#[test]
fn bl4175_comment_references_astra_audit() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("BL4175") && src.contains("radius sm (6 px)"),
        "BL4175: code must have BL4175 comment documenting radius change"
    );
}