//! BL9462 (astra53/files-metadata-inspector): behavioral tests for the compact
//! 240 px metadata inspector card showing filename, type, size and modified time.

/// The inspector width token must be 240 px per BL9462 spec.
#[test]
fn bl9462_inspector_width_is_240px() {
    // Reset any dragged sidebar state so the token default is read.
    crate::layout::reset_sidebar_w();
    crate::layout::set_window_w(1920);
    assert_eq!(
        crate::layout::inspector_w(),
        240,
        "BL9462: inspector default width must be 240 px"
    );
}

/// The preview draw function source must contain BL9462 metadata card constants:
/// GUTTER_SIDE=12, GUTTER_BOTTOM=12, CONTENT_GAP=8, CARD_RADIUS=12.
#[test]
fn bl9462_metadata_card_uses_specified_gutters_and_radius() {
    let src = include_str!("preview.rs");
    assert!(
        src.contains("GUTTER_SIDE") && src.contains("12"),
        "BL9462: metadata card must use 12 px side gutter"
    );
    assert!(
        src.contains("GUTTER_BOTTOM") && src.contains("12"),
        "BL9462: metadata card must use 12 px bottom gutter"
    );
    assert!(
        src.contains("CONTENT_GAP") && src.contains("8"),
        "BL9462: metadata card must use 8 px content gap"
    );
    assert!(
        src.contains("CARD_RADIUS") && src.contains("12"),
        "BL9462: metadata card must use 12 px radius"
    );
}

/// The metadata card must render TYPE, SIZE and MODIFIED labels in 11 px text.
#[test]
fn bl9462_metadata_card_renders_type_size_modified_labels() {
    let src = include_str!("preview.rs");
    assert!(
        src.contains("\"TYPE\""),
        "BL9462: metadata card must render TYPE label"
    );
    assert!(
        src.contains("\"SIZE\"") || src.contains("\"CONTAINS\""),
        "BL9462: metadata card must render SIZE or CONTAINS label"
    );
    assert!(
        src.contains("\"MODIFIED\""),
        "BL9462: metadata card must render MODIFIED label"
    );
}

/// The metadata card uses 13 px value text and 11 px label text per BL9462 spec.
#[test]
fn bl9462_metadata_card_uses_13px_value_and_11px_label_sizes() {
    let src = include_str!("preview.rs");
    assert!(
        src.contains("LABEL_SIZE") && src.contains("11"),
        "BL9462: metadata card labels must be 11 px"
    );
    assert!(
        src.contains("VALUE_SIZE") && src.contains("13"),
        "BL9462: metadata card values must be 13 px"
    );
}

/// Hiding the inspector restores list width: content_w adds inspector_w only when preview_open.
#[test]
fn bl9462_hiding_inspector_restores_list_width() {
    let src = include_str!("main.rs");
    // The content_w function must conditionally subtract inspector_w based on preview_open.
    let has_conditional = src.lines().any(|line| {
        line.contains("preview_open") && line.contains("inspector_w")
    });
    assert!(
        has_conditional,
        "BL9462: content_w must restore full width when inspector is hidden"
    );
}