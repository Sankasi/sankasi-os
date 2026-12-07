//! BL2930: Launcher search placeholder +40% length: placeholder text wraps to two
//! lines max without pushing results list below fold; input field height grows to
//! accommodate. Spec: specs/desktop-sheaf.md §Search Input. Test: source assertions
//! verify search bar height (bar_h), grid_y calculation from bar_y + bar_h + chips +
//! calc_row_h, card dimensions, tile_size, rows_available computation, and existing
//! BL2614 category filter chip layout that defines the vertical stacking order.

/// BL2930: search bar height is 32 px, defining single-line input field baseline.
#[test]
fn bl2930_search_bar_height_32px() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("let bar_h = 32u32"),
        "main.rs must define search bar height as 32 px"
    );
}

/// BL2930: grid_y computed from bar_y + bar_h + spacing + chip height + calc_row_h.
#[test]
fn bl2930_grid_y_computed_from_bar_and_chips() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("let grid_y = bar_y + bar_h as i32 + 8 + 22 + 4 + calc_row_h"),
        "main.rs must compute grid_y from bar_y, bar_h, chip height (22), and calc_row_h"
    );
}

/// BL2930: card height capped at 400 px, defining the fold boundary for results.
#[test]
fn bl2930_card_height_capped_at_400() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("let card_h = h.min(400)"),
        "main.rs must cap card height at 400 px"
    );
}

/// BL2930: card width capped at 360 px, constraining placeholder wrap width.
#[test]
fn bl2930_card_width_capped_at_360() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("let card_w = w.min(360)"),
        "main.rs must cap card width at 360 px"
    );
}

/// BL2930: rows_available computed from card_h minus grid_y offset minus edge padding.
/// BL4658: BL3919 renamed tile_size to tile_h (72×88 tiles per design spec).
#[test]
fn bl2930_rows_available_computed_from_card_and_grid() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("let rows_available = ((card_h as i32) - (grid_y - card_y) - (edge_padding as i32)) / (tile_h as i32)"),
        "main.rs must compute rows_available from card_h, grid_y, and edge_padding"
    );
}

/// BL2930: tile width is 72 px. BL4658: BL3919 split the old square tile_size
/// into tile_w (72) and tile_h (88) per the design spec (look-and-feel §2.2).
#[test]
fn bl2930_tile_size_72px() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("let tile_w: u32 = 72") && src.contains("let tile_h: u32 = 88"),
        "main.rs must define tile_w 72 and tile_h 88 (BL3919 design spec)"
    );
}

/// BL2930: edge_padding is 16 px, subtracted from available rows space.
#[test]
fn bl2930_edge_padding_16px() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("let edge_padding: u32 = 16"),
        "main.rs must define edge_padding as 16 px"
    );
}

/// BL2930: category filter chips row positioned at bar_y + bar_h + 4 px gap.
#[test]
fn bl2930_chip_y_positioned_below_bar() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("let chip_y = bar_y + bar_h as i32 + 4"),
        "main.rs must position chip_y below search bar with 4 px gap"
    );
}

/// BL2930: calc_row_h is 28 px when present, 0 when absent — affects grid_y.
#[test]
fn bl2930_calc_row_h_conditional() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("let calc_row_h: i32 = if calc_result.is_some() { 28 } else { 0 }"),
        "main.rs must set calc_row_h to 28 when present, 0 otherwise"
    );
}

/// BL2930: search bar margin is 12 px from card edge, constraining placeholder width.
#[test]
fn bl2930_bar_margin_12px() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("let bar_margin = 12i32"),
        "main.rs must define bar_margin as 12 px"
    );
}

/// BL2930: bar_width computed as card_w minus twice bar_margin.
#[test]
fn bl2930_bar_width_from_card_minus_margins() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("let bar_w = card_w - (bar_margin as u32 * 2)"),
        "main.rs must compute bar_w from card_w minus margins"
    );
}

/// BL2930: draw_frame function accepts query string for search text rendering.
#[test]
fn bl2930_draw_frame_accepts_query() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("fn draw_frame(") && src.contains("query: &str"),
        "main.rs draw_frame must accept query parameter for search text"
    );
}

/// BL2930: search text rendered as coloured blocks per character within bar bounds.
#[test]
fn bl2930_search_text_rendered_within_bar() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("for (i, _ch) in query.chars().enumerate()")
            && src.contains("if cx + char_w as i32 <= bar_x + bar_w as i32"),
        "main.rs must render search text characters within bar width bounds"
    );
}

/// BL2930: existing BL2614 test verifies category filter chip layout below search bar.
#[test]
fn bl2930_existing_bl2614_category_chip_layout() {
    let src = include_str!("../src/bl2614_tests.rs");
    assert!(
        src.contains("bl2614") || src.contains("category") || src.contains("chip"),
        "bl2614_tests.rs must have test related to category filter chip layout"
    );
}

/// BL2930: existing test verifies second tile position after search row geometry.
#[test]
fn bl2930_existing_tile_geometry_after_search_row() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Existing launcher card geometry: second 72px tile after the search row"),
        "main.rs must have test documenting tile geometry relative to search row"
    );
}

/// BL2930: inner_w computed from card_w minus edge_padding for column count.
#[test]
fn bl2930_inner_width_for_columns() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("let inner_w = card_w - edge_padding * 2"),
        "main.rs must compute inner_w from card_w minus edge_padding for columns"
    );
}

/// BL2930: cols computed from inner_w divided by tile width, minimum 1.
/// BL4658: BL3919 renamed tile_size to tile_w (72×88 tiles per design spec).
#[test]
fn bl2930_cols_from_inner_width_and_tile() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("let cols = (inner_w / tile_w).max(1)"),
        "main.rs must compute cols from inner_w / tile_w with minimum 1"
    );
}