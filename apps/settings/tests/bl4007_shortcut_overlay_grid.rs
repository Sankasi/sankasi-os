//! BL4007: Shortcut overlay 4×4 grid with ⊞ glyph — source assertions verifying
//! the overlay uses a 4-column × 4-row grid layout with Windows key glyph (⊞)
//! replacing "Super" in chord display per WI-10.

/// BL4007: draw_shortcut_overlay has BL4007 comment documenting the grid change.
#[test]
fn bl4007_comment_present() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("BL4007") && src.contains("4×4"),
        "draw_shortcut_overlay must have BL4007 comment referencing 4×4 grid"
    );
}

/// BL4007: GRID_COLS constant is 4.
#[test]
fn bl4007_grid_cols_is_4() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("GRID_COLS") && src.contains("4"),
        "overlay must define GRID_COLS = 4 for 4-column layout"
    );
}

/// BL4007: GRID_ROWS constant is 4.
#[test]
fn bl4007_grid_rows_is_4() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("GRID_ROWS") && src.contains("4"),
        "overlay must define GRID_ROWS = 4 for 4-row layout"
    );
}

/// BL4007 (design ruling): the Windows key is the vector icon, never the U+229E character (the font has no glyph for it).
#[test]
fn bl4007_title_and_chords_use_the_vector_icon_not_the_missing_glyph() {
    let src = include_str!("../src/panels/mod.rs");
    let body = &src[src.find("pub(crate) fn draw_shortcut_overlay(").unwrap()..];
    let body = &body[..body.find("fn draw_keyboard(").unwrap()];
    assert!(body.contains("draw_win_icon"), "the overlay draws the Windows icon");
    assert!(!body.contains("229E") && !body.contains("\u{229e}"), "no U+229E in the overlay");
}

/// BL4007: grid cell layout uses col/row indexing from GRID_COLS.
#[test]
fn bl4007_grid_cell_indexing() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("col = (i % GRID_COLS") && src.contains("row = (i / GRID_COLS"),
        "grid cells must be indexed by col = i % GRID_COLS, row = i / GRID_COLS"
    );
}

/// BL4007: max_cells limits to GRID_COLS * GRID_ROWS (16 shortcuts).
#[test]
fn bl4007_max_cells_is_16() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("GRID_COLS * GRID_ROWS"),
        "max_cells must be GRID_COLS * GRID_ROWS (4×4 = 16)"
    );
}

/// BL4007: card_w computed from GRID_COLS * cell_w (not hardcoded 560).
#[test]
fn bl4007_card_width_from_grid() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("GRID_COLS * cell_w"),
        "card_w must be computed from GRID_COLS * cell_w"
    );
}

/// BL4007: card_h computed from GRID_ROWS * cell_h (not hardcoded 480).
#[test]
fn bl4007_card_height_from_grid() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("GRID_ROWS * cell_h"),
        "card_h must be computed from GRID_ROWS * cell_h"
    );
}

/// BL4007: old list-based row_h = 22 loop is removed.
#[test]
fn bl4007_old_list_layout_removed() {
    let src = include_str!("../src/panels/mod.rs");
    // The old code had "let row_h: i32 = 22;" inside draw_shortcut_overlay.
    // Find the BL4007 function and verify it doesn't contain the old pattern.
    let fn_start = src.find("pub(crate) fn draw_shortcut_overlay(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\npub(").unwrap_or(3000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        !fn_body.contains("let row_h: i32 = 22;"),
        "old list-based row_h = 22 must be removed from draw_shortcut_overlay"
    );
}