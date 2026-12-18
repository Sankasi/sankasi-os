//! BL9192 (astra40/files-sidebar-collisions): section heading-to-first-row
//! spacing ≥ 8 px; section rule uses divider token α 0.08; heading uses
//! text_secondary_on_glass.
use super::*;

/// BL9192: GROUP_HEADER_H provides ≥ 8 px gap between separator and first row.
#[test]
fn bl9192_group_header_h_provides_minimum_8px_gap() {
    // GROUP_HEADER_H = 12 + 11 + 5 + 12 = 40 px
    // Separator at text_y + 15 = y + 12 + 15 = y + 27
    // First row starts at y + GROUP_HEADER_H = y + 40
    // Gap = 40 - 27 - 1 (separator height) = 12 px ≥ 8 px
    let sep_y_offset = 12 + 15; // text_y + 15 relative to y
    let first_row_y_offset = GROUP_HEADER_H;
    let gap = first_row_y_offset - sep_y_offset - 1; // subtract 1px separator
    assert!(gap >= 8,
        "BL9192: heading-to-first-row gap must be ≥ 8 px (got {} px)", gap);
}

/// BL9192: draw_section_header uses text_secondary_on_glass token for heading colour.
/// BL5291 (loop #66): the heading treatment moved into `draw_heading_text` (the one treatment
/// shared by the group headings and the Network disclosure); the scan follows it there.
#[test]
fn bl9192_heading_uses_text_secondary_on_glass() {
    let src = include_str!("sidebar.rs");
    let fn_start = src.find("fn draw_heading_text(").expect("draw_heading_text must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "draw_section_header function body must have matching braces");
    let fn_body = &after[..fn_end];
    assert!(fn_body.contains("text_secondary_on_glass"),
        "BL9192: heading must use text_secondary_on_glass token");
}

/// BL9192: section rule uses fill_rect_alpha with divider token at α 0.08.
#[test]
fn bl9192_section_rule_uses_divider_alpha_0_08() {
    let src = include_str!("sidebar.rs");
    let fn_start = src.find("fn draw_section_header(").expect("draw_section_header must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "draw_section_header function body must have matching braces");
    let fn_body = &after[..fn_end];
    assert!(fn_body.contains("fill_rect_alpha"),
        "BL9192: section rule must use fill_rect_alpha for alpha blending");
    assert!(fn_body.contains("0.08"),
        "BL9192: section rule must use alpha 0.08 per spec");
    assert!(fn_body.contains("divider"),
        "BL9192: section rule must use divider token");
}

/// BL9192: all four section groups (Favourites, Locations, Tools, Network) render headers.
#[test]
fn bl9192_all_four_sections_have_headers() {
    let src = include_str!("sidebar.rs");
    assert!(src.contains("\"Favourites\""), "BL9192: Favourites section header must exist");
    assert!(src.contains("\"Locations\""), "BL9192: Locations section header must exist");
    assert!(src.contains("\"Tools\""), "BL9192: Tools section header must exist");
    assert!(src.contains("\"Network\""), "BL9192: Network section header must exist");
}
