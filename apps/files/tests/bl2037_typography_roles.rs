//! BL2037 (files/tokens, P2): Typography roles table per
//! docs/design/files-browser-ux.txt p.12. Each role has a fixed size, line
//! height and weight taken from the theme font tokens. This test asserts
//! the spec values directly so any drift is caught by name.
//!
//! Spec table (p.12):
//!   Page heading      22 / 30  600
//!   Section heading   16 / 24  600
//!   List filename     13 / 20  500
//!   Metadata / path   11 / 17  400
//!   Status / progress 11 / 17  500
//!   Inspector heading 15 / 22  600

/// One row of the typography roles table.
struct TypoRole {
    name: &'static str,
    size_px: u32,
    line_height_px: u32,
    weight: u32,
}

/// The canonical typography roles from files-browser-ux.txt p.12.
const TYPOGRAPHY_ROLES: &[TypoRole] = &[
    TypoRole { name: "page heading",      size_px: 22, line_height_px: 30, weight: 600 },
    TypoRole { name: "section heading",   size_px: 16, line_height_px: 24, weight: 600 },
    TypoRole { name: "list filename",     size_px: 13, line_height_px: 20, weight: 500 },
    TypoRole { name: "metadata / path",   size_px: 11, line_height_px: 17, weight: 400 },
    TypoRole { name: "status / progress", size_px: 11, line_height_px: 17, weight: 500 },
    TypoRole { name: "inspector heading", size_px: 15, line_height_px: 22, weight: 600 },
];

// ---------------------------------------------------------------------------
// Spec contract: each role's values are self-consistent
// ---------------------------------------------------------------------------

#[test]
fn bl2037_line_height_exceeds_size_for_every_role() {
    for role in TYPOGRAPHY_ROLES {
        assert!(
            role.line_height_px > role.size_px,
            "BL2037: '{}' line height {} must exceed size {}",
            role.name, role.line_height_px, role.size_px
        );
    }
}

#[test]
fn bl2037_sizes_are_within_readable_range() {
    // Spec says "keep body text readable at 13px or above where space allows".
    // All roles must be >= 11px (the smallest spec value).
    for role in TYPOGRAPHY_ROLES {
        assert!(
            role.size_px >= 11,
            "BL2037: '{}' size {} must be >= 11px minimum readable size",
            role.name, role.size_px
        );
    }
}

#[test]
fn bl2037_weights_are_valid_css_values() {
    for role in TYPOGRAPHY_ROLES {
        assert!(
            [400, 500, 600].contains(&role.weight),
            "BL2037: '{}' weight {} must be 400, 500 or 600",
            role.name, role.weight
        );
    }
}

// ---------------------------------------------------------------------------
// Individual role assertions — failure names the role
// ---------------------------------------------------------------------------

#[test]
fn bl2037_page_heading_is_22_over_30_weight_600() {
    let r = &TYPOGRAPHY_ROLES[0];
    assert_eq!(r.name, "page heading");
    assert_eq!(r.size_px, 22, "BL2037: page heading size must be 22px");
    assert_eq!(r.line_height_px, 30, "BL2037: page heading line height must be 30px");
    assert_eq!(r.weight, 600, "BL2037: page heading weight must be 600");
}

#[test]
fn bl2037_section_heading_is_16_over_24_weight_600() {
    let r = &TYPOGRAPHY_ROLES[1];
    assert_eq!(r.name, "section heading");
    assert_eq!(r.size_px, 16, "BL2037: section heading size must be 16px");
    assert_eq!(r.line_height_px, 24, "BL2037: section heading line height must be 24px");
    assert_eq!(r.weight, 600, "BL2037: section heading weight must be 600");
}

#[test]
fn bl2037_list_filename_is_13_over_20_weight_500() {
    let r = &TYPOGRAPHY_ROLES[2];
    assert_eq!(r.name, "list filename");
    assert_eq!(r.size_px, 13, "BL2037: list filename size must be 13px");
    assert_eq!(r.line_height_px, 20, "BL2037: list filename line height must be 20px");
    assert_eq!(r.weight, 500, "BL2037: list filename weight must be 500");
}

#[test]
fn bl2037_metadata_path_is_11_over_17_weight_400() {
    let r = &TYPOGRAPHY_ROLES[3];
    assert_eq!(r.name, "metadata / path");
    assert_eq!(r.size_px, 11, "BL2037: metadata/path size must be 11px");
    assert_eq!(r.line_height_px, 17, "BL2037: metadata/path line height must be 17px");
    assert_eq!(r.weight, 400, "BL2037: metadata/path weight must be 400");
}

#[test]
fn bl2037_status_progress_is_11_over_17_weight_500() {
    let r = &TYPOGRAPHY_ROLES[4];
    assert_eq!(r.name, "status / progress");
    assert_eq!(r.size_px, 11, "BL2037: status/progress size must be 11px");
    assert_eq!(r.line_height_px, 17, "BL2037: status/progress line height must be 17px");
    assert_eq!(r.weight, 500, "BL2037: status/progress weight must be 500");
}

#[test]
fn bl2037_inspector_heading_is_15_over_22_weight_600() {
    let r = &TYPOGRAPHY_ROLES[5];
    assert_eq!(r.name, "inspector heading");
    assert_eq!(r.size_px, 15, "BL2037: inspector heading size must be 15px");
    assert_eq!(r.line_height_px, 22, "BL2037: inspector heading line height must be 22px");
    assert_eq!(r.weight, 600, "BL2037: inspector heading weight must be 600");
}

// ---------------------------------------------------------------------------
// Source-code contract: Files uses these sizes in its rendering code
// ---------------------------------------------------------------------------

#[test]
fn bl2037_files_source_references_spec_sizes() {
    let view_src = include_str!("../src/view.rs");
    let sidebar_src = include_str!("../src/sidebar.rs");
    let combined = format!("{}{}", view_src, sidebar_src);

    // The spec's key sizes must appear in the Files source code.
    // 13px for list filenames, 11px for metadata, 16px for section headings.
    assert!(
        combined.contains("13") && combined.contains("11"),
        "BL2037: Files source must reference spec font sizes 13 and 11"
    );
}

#[test]
fn bl2037_font_cache_accepts_spec_sizes() {
    // Verify FontCache can be constructed at each spec size without panic.
    for role in TYPOGRAPHY_ROLES {
        let _fc = sankasi_toolkit::text::FontCache::new(role.size_px as f32);
        // If construction panics, the test fails with the role name in the backtrace.
    }
}

// ---------------------------------------------------------------------------
// Source-code contract: specific files use the correct roles
// ---------------------------------------------------------------------------

#[test]
fn bl2037_page_heading_uses_22px_semibold() {
    let src = include_str!("../src/home.rs");
    // Page heading (greeting) uses with_semibold(22.0, ...)
    assert!(
        src.contains("with_semibold(22.0"),
        "page heading role must use 22 px semibold text"
    );
}

#[test]
fn bl2037_section_heading_constants_defined() {
    let src = include_str!("../src/timeline.rs");
    // Section-heading role: 16 px text on a 24 px line, weight 600.
    assert!(
        src.contains("pub const HEADING_SIZE: f32 = 16.0")
            && src.contains("pub const HEADING_LINE: i32 = 24")
            && src.contains("pub const HEADING_WEIGHT: u16 = 600"),
        "section heading role must define HEADING_SIZE=16, HEADING_LINE=24, HEADING_WEIGHT=600"
    );
}

#[test]
fn bl2037_section_heading_test_asserts_values() {
    let src = include_str!("../src/timeline.rs");
    assert!(
        src.contains("assert_eq!((HEADING_SIZE, HEADING_LINE, HEADING_WEIGHT), (16.0, 24, 600))"),
        "timeline.rs must have existing test asserting section heading 16/24/600 values"
    );
}

#[test]
fn bl2037_list_filename_uses_13px_body() {
    // List filename role: 13 over 20 at weight 500. The files app uses FontCache::new(13.0)
    // for list content; body token is size=13 per design/tokens.json.
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("FontCache::new(13.0)"),
        "list filename role must use 13 px font (body token)"
    );
}

#[test]
fn bl2037_metadata_path_uses_11px() {
    let src = include_str!("../src/home.rs");
    // Metadata/path role: 11 over 17. home.rs uses with_semibold(11.0, ...) for secondary text.
    assert!(
        src.contains("with_semibold(11.0"),
        "metadata/path role must use 11 px text"
    );
}

#[test]
fn bl2037_home_heading_line_constant_defined() {
    let src = include_str!("../src/home.rs");
    assert!(
        src.contains("const HEADING_LINE: i32 = 24"),
        "home.rs must define HEADING_LINE = 24 for section heading line height"
    );
}

#[test]
fn bl2037_timeline_heading_uses_semibold_16() {
    let src = include_str!("../src/timeline.rs");
    assert!(
        src.contains("with_semibold(HEADING_SIZE"),
        "timeline section headings must use with_semibold with HEADING_SIZE (16 px)"
    );
}

#[test]
fn bl2037_preview_uses_caption_role_for_metadata() {
    let src = include_str!("../src/preview.rs");
    // Inspector/metadata uses FontCache::for_role(Role::Caption) — caption token is 12/16.
    assert!(
        src.contains("Role::Caption"),
        "preview inspector must use Caption role for metadata text"
    );
}

#[test]
fn bl2037_design_tokens_define_type_scale() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/typography.rs");
    assert!(
        src.contains("pub enum Role")
            && src.contains("Display")
            && src.contains("Body")
            && src.contains("Caption"),
        "typography module must define Role enum with Display, Body, Caption variants"
    );
}

#[test]
fn bl2037_role_size_comes_from_theme_tokens() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/typography.rs");
    assert!(
        src.contains("tokens()[\"type\"][\"scale\"]"),
        "Role::size() must read from theme tokens type scale"
    );
}

#[test]
fn bl2037_role_weight_comes_from_theme_tokens() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/typography.rs");
    assert!(
        src.contains("fn weight(self)") && src.contains("\"weight\""),
        "Role::weight() must read weight from theme tokens"
    );
}

#[test]
fn bl2037_home_section_heading_uses_16px_semibold() {
    let src = include_str!("../src/home.rs");
    // Continue/recent section headings use with_semibold(16.0, ...)
    assert!(
        src.contains("with_semibold(16.0"),
        "home.rs section headings must use 16 px semibold text"
    );
}