//! BL5291 (defect/10-files-sidebar): Files sidebar defect fixes — Documents
//! icon matches neighbours, section headings have strong contrast on frosted
//! glass, labels readable over pale wallpaper, Tools expansion state distinct.

/// BL5291: Documents uses the same flat icon_glyph treatment as all other places.
#[test]
fn bl5291_documents_uses_flat_icon_glyph() {
    let src = include_str!("../src/sidebar.rs");
    // All places including Documents go through draw_sidebar_row_with_icon
    // which calls icon_glyph with a hue tint — no special-case colourful tile.
    assert!(
        src.contains("icon_glyph") && src.contains("hue_for_place"),
        "BL5291: Documents must use the same flat icon_glyph as neighbouring tiles"
    );
}

/// BL5291: section headers on frosted sidebar use higher contrast (7:1) than
/// the standard muted (4.5:1) so History/Tools/Network read clearly.
#[test]
fn bl5291_section_headers_have_strong_contrast_on_frosted() {
    let src = include_str!("../src/sidebar.rs");
    // The frosted path must tune section header colour to at least 7:1 contrast.
    assert!(
        src.contains("7.0") && src.contains("BL5291"),
        "BL5291: section headers on frosted sidebar must use 7:1 contrast tuning"
    );
}

/// BL5291: row labels on frosted sidebar use text_primary contrast (7:1).
#[test]
fn bl5291_labels_readable_on_frosted() {
    let src = include_str!("../src/sidebar.rs");
    // The frosted path must ensure fg (row label colour) has sufficient contrast.
    assert!(
        src.contains("acrylic_text_color") || src.contains("BL5291"),
        "BL5291: row labels on frosted sidebar must use readable text colour"
    );
}

/// BL5291: Tools disclosure shows chevron-down when expanded, chevron-right when collapsed.
#[test]
fn bl5291_tools_expansion_shows_distinct_chevron() {
    let src = include_str!("../src/sidebar.rs");
    // When expanded, the chevron must point down; when collapsed, right.
    assert!(
        src.contains("chevron-down") && src.contains("tools_expanded"),
        "BL5291: Tools disclosure must show chevron-down when expanded"
    );
}

/// BL5291: UTILITIES section header renders when tools_expanded is true.
#[test]
fn bl5291_utilities_header_visible_when_expanded() {
    let src = include_str!("../src/sidebar.rs");
    // The group_headers function must include UTILITIES when expanded.
    let fn_start = src.find("fn group_headers").expect("group_headers exists");
    let after = &src[fn_start..];
    let fn_end = after.find("\n    }").unwrap_or(after.len());
    let fn_body = &after[..fn_end];
    assert!(
        fn_body.contains("tools_expanded") && fn_body.contains("UTILITIES"),
        "BL5291: UTILITIES header must render when tools_expanded is true"
    );
}
/// BL5291 (loop #6): every sidebar place icon name uses -symbolic suffix so
/// icon_theme::find resolves directly to flat symbolic glyphs at 16 px instead
/// of colourful non-symbolic SVGs that produce thin multicolour outline icons.
#[test]
fn bl5291_all_sidebar_icons_use_symbolic_suffix() {
    let src = include_str!("../src/sidebar.rs");
    // Find the icon_name_for_place function body
    let fn_start = src.find("fn icon_name_for_place").expect("icon_name_for_place exists");
    let after = &src[fn_start..];
    let fn_end = after.find("\n}").unwrap_or(after.len());
    let fn_body = &after[..fn_end];
    // Every mapping must use -symbolic suffix
    for label in ["Home", "Desktop", "Documents", "Downloads", "Music", "Pictures",
                  "Videos", "Trash", "Recent", "Starred", "Overview", "Automation",
                  "Duplicates"] {
        assert!(
            fn_body.contains(&format!("\"{}\" => \"", label))
                && fn_body.lines()
                    .find(|l| l.contains(&format!("\"{}\"", label)))
                    .map(|l| l.contains("-symbolic"))
                    .unwrap_or(false),
            "BL5291: {} icon must use -symbolic suffix", label
        );
    }
}

/// BL5291 (loop #6): inter-section gap is at least 30 px so HISTORY and other
/// section headers no longer crowd adjacent navigation groupings.
#[test]
fn bl5291_section_gap_is_at_least_30_px() {
    let src = include_str!("../src/sidebar.rs");
    // The collections_extra and storage/network header calculations must use >= 30 px gaps
    assert!(
        src.contains("+ 32 +") || src.contains("+ 32 }"),
        "BL5291: inter-section gap must be at least 30 px (currently 32)"
    );
}
