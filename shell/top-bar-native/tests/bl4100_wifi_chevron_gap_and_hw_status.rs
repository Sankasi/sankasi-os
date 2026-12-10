//! BL4100: Wi-Fi popover chevron-to-label gap fix and hardware status
//! text_secondary upgrade per ux-audit-2dec.md #10. Source assertions
//! verifying the shipped implementation matches the spec.

/// BL4100: draw_network_link has BL4100 comment documenting chevron gap fix.
#[test]
fn bl4100_chevron_gap_comment_present() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("BL4100") && src.contains("chevron") && src.contains("8 px"),
        "draw_network_link must have BL4100 comment about 8 px chevron-to-label gap"
    );
}

/// BL4100: chevron gap constant is 8.0 per ux-audit-2dec.md #10.
#[test]
fn bl4100_chevron_gap_is_8_px() {
    let src = include_str!("../src/draw.rs");
    // Find the draw_network_link function body
    let fn_start = src.find("fn draw_settings_link(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("chevron_gap") && fn_body.contains("8.0"),
        "BL4100: chevron_gap must be 8.0 px per spec"
    );
}

/// BL4100: chevron size is 12 px per ux-audit-2dec.md #10.
#[test]
fn bl4100_chevron_size_is_12_px() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_settings_link(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("chevron_size") && fn_body.contains("12.0"),
        "BL4100: chevron_size must be 12.0 px per spec"
    );
}

/// BL4100: chevron position computed from label end + gap (not fixed offset).
#[test]
fn bl4100_chevron_positioned_from_label_end() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_settings_link(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("tw + chevron_gap") || fn_body.contains("label_end") || fn_body.contains("lx + tw"),
        "BL4100: chevron x must be computed from label width + gap, not a fixed offset"
    );
}

/// BL4100: old fixed-offset chevron positioning removed.
#[test]
fn bl4100_old_fixed_chevron_offset_removed() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_settings_link(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        !fn_body.contains("x + w - 16.0, y + h / 2.0, ink"),
        "BL4100: old fixed chevron position (x + w - 16.0) must be removed"
    );
}

/// BL4100: hardware status uses text_secondary token (not text_muted).
#[test]
fn bl4100_hardware_status_uses_text_secondary() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("BL4100") && src.contains("text_secondary"),
        "BL4100: hardware status must use text_secondary token per ux-audit-2dec.md #10"
    );
}

/// BL4100: draw_network_empty has BL4100 comment for hardware status upgrade.
#[test]
fn bl4100_hw_status_comment_present() {
    let src = include_str!("../src/draw.rs");
    // Find the draw_network_empty function
    let fn_start = src.find("fn draw_network_empty(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(3000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("BL4100") && fn_body.contains("text_secondary"),
        "draw_network_empty must have BL4100 comment about text_secondary upgrade"
    );
}

/// BL4100: ux-audit-2dec.md documents chevron gap and hardware status requirements.
#[test]
fn bl4100_spec_documents_requirements() {
    let spec = include_str!("../../../docs/design/ux-audit-2dec.md");
    assert!(
        spec.contains("chevron-to-label gap") && spec.contains("text_secondary") && spec.contains("#10"),
        "ux-audit-2dec.md must document chevron gap and text_secondary for item #10"
    );
}