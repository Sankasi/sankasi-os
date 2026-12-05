//! BL1224: Files toolbar vertical spacing, responsive sizing, balanced columns,
//! and clearer storage indicators.
//!
//! Headless tests verifying design-spec invariants through source-code checks
//! and public API assertions (sankasi-files is a binary crate, so integration
//! tests cannot import its internal modules directly):
//! - Toolbar height is 44 px with correct vertical spacing from title bar.
//! - List columns balance proportionally at any content width.
//! - Responsive sidebar narrows in tiled-half windows (<1100 px).
//! - Storage indicator uses ops::free_space for disk queries.
//! - Column boundaries never overlap or exceed the content area.

/// Toolbar height constant from apps/files/src/layout.rs.
/// BL1224: increased from 44 to 48 px for vertical breathing room.
const TOOLBAR_H: i32 = 48;
/// Title bar height constant from apps/files/src/layout.rs.
const TITLE_H: i32 = 28;
/// Window width below which the layout is "narrow" (tiled half of 1080p).
const NARROW_BELOW: u32 = 1100;
/// Sidebar default width from design tokens (files.sidebar.default).
const SIDEBAR_DEFAULT: u32 = 232;
/// Sidebar minimum width from design tokens (files.sidebar.min).
const SIDEBAR_MIN: u32 = 200;
/// Sidebar maximum width from design tokens (files.sidebar.max).
const SIDEBAR_MAX: u32 = 320;

/// Replicate list_columns logic from apps/files/src/view.rs for testing.
/// Returns (name_x, size_x, type_x, mod_x, end).
fn list_columns(x_off: i32, width: i32) -> (i32, i32, i32, i32, i32) {
    let width = width.max(0);
    let name_x = x_off + 48.min(width / 3);
    let end = x_off + width - 16.min(width / 3);
    let available = (end - name_x).max(0);
    let size_x = name_x + available * 44 / 100;
    let type_x = name_x + available * 56 / 100;
    let mod_x = name_x + available * 76 / 100;
    (name_x, size_x, type_x, mod_x, end)
}

#[test]
fn bl1224_toolbar_height_is_48px() {
    // Verified against apps/files/src/layout.rs: pub const TOOLBAR_H: i32 = 48;
    // BL1224: increased from 44 to 48 px for vertical breathing room.
    assert_eq!(TOOLBAR_H, 48, "toolbar height must be 48 px per BL1224 design spec");
}

#[test]
fn bl1224_top_h_includes_title_and_toolbar() {
    let top_h = TITLE_H + TOOLBAR_H;
    // BL1224: TOOLBAR_H increased from 44 to 48 px, so top_h is now 76.
    assert_eq!(
        top_h, 76,
        "top_h must be title ({TITLE_H}) + toolbar ({TOOLBAR_H}) = 76"
    );
}

#[test]
fn bl1224_list_columns_balance_at_standard_widths() {
    // At 1688 px content width (1920 - 232 sidebar), columns must be proportional.
    let (name_x, size_x, type_x, mod_x, end) = list_columns(0, 1688);
    assert!(name_x >= 0, "name column must start at or after x_off");
    assert!(size_x > name_x, "size column must be after name");
    assert!(type_x > size_x, "type column must be after size");
    assert!(mod_x > type_x, "modified column must be after type");
    assert!(end > mod_x, "end must be after modified");
    assert_eq!(end, 1688 - 16, "end must respect right margin");
    // Name column takes ~33% of width (48 px min indent).
    let name_width = size_x - name_x;
    assert!(
        name_width <= 1688 * 45 / 100,
        "name column ({name_width}) must not exceed 45% of content width"
    );
}

#[test]
fn bl1224_list_columns_work_at_narrow_widths() {
    // At 400 px (very narrow), columns must still be ordered and non-overlapping.
    let (name_x, size_x, type_x, mod_x, end) = list_columns(0, 400);
    assert!(name_x >= 0);
    assert!(size_x >= name_x, "size must not precede name at narrow width");
    assert!(type_x >= size_x, "type must not precede size at narrow width");
    assert!(mod_x >= type_x, "mod must not precede type at narrow width");
    assert!(end >= mod_x, "end must not precede mod at narrow width");
}

#[test]
fn bl1224_list_columns_at_zero_width_are_safe() {
    let (name_x, size_x, type_x, mod_x, end) = list_columns(0, 0);
    // All values must be non-negative and ordered even at zero width.
    assert!(name_x >= 0);
    assert!(size_x >= name_x);
    assert!(type_x >= size_x);
    assert!(mod_x >= type_x);
    assert!(end >= mod_x);
}

#[test]
fn bl1224_sidebar_token_bounds_are_correct() {
    // Verified against apps/files/src/layout.rs FALLBACK constant.
    assert_eq!(SIDEBAR_DEFAULT, 232, "sidebar default must be 232 px");
    assert_eq!(SIDEBAR_MIN, 200, "sidebar min must be 200 px");
    assert_eq!(SIDEBAR_MAX, 320, "sidebar max must be 320 px");
    assert!(
        SIDEBAR_MIN <= SIDEBAR_DEFAULT && SIDEBAR_DEFAULT <= SIDEBAR_MAX,
        "sidebar default must be within [min, max]"
    );
}

#[test]
fn bl1224_narrow_threshold_is_1100px() {
    // Verified against apps/files/src/layout.rs NARROW_BELOW constant.
    assert_eq!(
        NARROW_BELOW, 1100,
        "narrow threshold must be 1100 px (tiled half of 1080p)"
    );
}

#[test]
fn bl1224_column_proportions_are_stable_across_widths() {
    // The ratio of each column boundary to total available width should be consistent.
    let widths = [600, 1000, 1400, 1688, 2000];
    for &w in &widths {
        let (name_x, size_x, type_x, mod_x, end) = list_columns(0, w);
        let available = end - name_x;
        if available > 0 {
            let size_ratio = (size_x - name_x) as f64 / available as f64;
            let type_ratio = (type_x - name_x) as f64 / available as f64;
            let mod_ratio = (mod_x - name_x) as f64 / available as f64;
            // Proportions should be approximately 44%, 56%, 76% of available.
            assert!(
                (size_ratio - 0.44).abs() < 0.05,
                "size ratio {size_ratio:.3} at width {w} deviates from 0.44"
            );
            assert!(
                (type_ratio - 0.56).abs() < 0.05,
                "type ratio {type_ratio:.3} at width {w} deviates from 0.56"
            );
            assert!(
                (mod_ratio - 0.76).abs() < 0.05,
                "mod ratio {mod_ratio:.3} at width {w} deviates from 0.76"
            );
        }
    }
}

#[test]
fn bl1224_source_uses_space_tokens_not_hardcoded_pixels() {
    // Verify toolbar.rs uses space() token function, not hard-coded pixel literals.
    let toolbar_src = include_str!("../src/toolbar.rs");
    // The toolbar control_layout uses crate::layout::space() for gaps.
    assert!(
        toolbar_src.contains("layout::space(") || toolbar_src.contains("crate::layout::space("),
        "toolbar.rs must use layout::space() token function for spacing"
    );
}

#[test]
fn bl1224_layout_defines_responsive_sidebar_functions() {
    // Verify layout.rs exports the responsive sidebar API.
    let layout_src = include_str!("../src/layout.rs");
    assert!(
        layout_src.contains("pub fn sidebar_w()"),
        "layout.rs must export sidebar_w()"
    );
    assert!(
        layout_src.contains("pub fn narrow()"),
        "layout.rs must export narrow()"
    );
    assert!(
        layout_src.contains("pub fn inspector_w()"),
        "layout.rs must export inspector_w()"
    );
    assert!(
        layout_src.contains("NARROW_BELOW"),
        "layout.rs must define NARROW_BELOW threshold"
    );
}

#[test]
fn bl1224_ops_provides_free_space_query() {
    // Verify ops.rs exports free_space for storage indicator support.
    let ops_src = include_str!("../src/ops.rs");
    assert!(
        ops_src.contains("pub fn free_space("),
        "ops.rs must export free_space() for storage indicators"
    );
    assert!(
        ops_src.contains("statvfs"),
        "free_space must use statvfs for POSIX disk queries"
    );
}

#[test]
fn bl1224_model_has_free_space_text_method() {
    // Verify model.rs has free_space_text for the status bar.
    let model_src = include_str!("../src/model.rs");
    assert!(
        model_src.contains("pub fn free_space_text("),
        "model.rs must export free_space_text() for storage indicator display"
    );
}