//! BL3415: Photos multi-image print dialog — grid layout, paper size selector,
//! one-per-page toggle, 220 ms base-token re-render gate.

use crate::model::*;
use crate::ui::*;

/// Helper: create a minimal PhotosUi with no photos for testing defaults and controls.
fn make_ui() -> PhotosUi {
    PhotosUi::new(
        Box::new(FixtureSource { entries: vec![], ..Default::default() }),
        Box::new(FixtureViewer::default()),
        Box::new(FixtureStore::default()),
    )
}

/// BL3415: paper size options are A4 and Letter.
#[test]
fn bl3415_paper_sizes_are_a4_and_letter() {
    assert_eq!(PRINT_PAPER_SIZES, &["A4", "Letter"], "BL3415: paper sizes must be A4 and Letter");
}

/// BL3415: default grid columns is 2 (2×2 layout).
#[test]
fn bl3415_grid_cols_default_is_2() {
    assert_eq!(PRINT_GRID_COLS, 2, "BL3415: grid must default to 2 columns (2×2)");
}

/// BL3415: preview re-render duration is 220 ms (base token).
#[test]
fn bl3415_preview_rerender_is_220ms() {
    assert!(
        (PRINT_PREVIEW_RERENDER_MS - 220.0).abs() < f64::EPSILON,
        "BL3415: preview re-render must be 220 ms (base token), got {}",
        PRINT_PREVIEW_RERENDER_MS
    );
}

/// BL3415: print dialog starts closed.
#[test]
fn bl3415_print_dialog_starts_closed() {
    let ui = make_ui();
    assert!(!ui.print_dialog_open, "BL3415: print dialog must start closed");
}

/// BL3415: one-per-page defaults to false (grid layout).
#[test]
fn bl3415_one_per_page_defaults_off() {
    let ui = make_ui();
    assert!(!ui.print_one_per_page, "BL3415: one-per-page must default to off (grid)");
}

/// BL3415: paper index defaults to 0 (A4).
#[test]
fn bl3415_paper_index_defaults_to_a4() {
    let ui = make_ui();
    assert_eq!(ui.print_paper_index, 0, "BL3415: paper must default to index 0 (A4)");
    assert_eq!(PRINT_PAPER_SIZES[ui.print_paper_index], "A4");
}

/// BL3415: toggling one-per-page stamps the changed timestamp for re-render gate.
#[test]
fn bl3415_opp_toggle_stamps_rerender_time() {
    let mut ui = make_ui();
    ui.now_ms = 5000.0;
    assert_eq!(ui.print_changed_ms, 0.0);
    ui.activate("print:opp");
    assert!(ui.print_one_per_page, "BL3415: one-per-page must toggle on");
    assert!(
        (ui.print_changed_ms - 5000.0).abs() < f64::EPSILON,
        "BL3415: re-render timestamp must be stamped"
    );
}

/// BL3415: selecting a paper size updates the index and stamps re-render time.
#[test]
fn bl3415_paper_selection_updates_index_and_timestamp() {
    let mut ui = make_ui();
    ui.now_ms = 8000.0;
    ui.activate("print:paper:1");
    assert_eq!(ui.print_paper_index, 1, "BL3415: paper index must update to 1 (Letter)");
    assert!(
        (ui.print_changed_ms - 8000.0).abs() < f64::EPSILON,
        "BL3415: re-render timestamp must be stamped"
    );
    assert_eq!(PRINT_PAPER_SIZES[ui.print_paper_index], "Letter");
}

/// BL3415: cancel closes the print dialog.
#[test]
fn bl3415_cancel_closes_dialog() {
    let mut ui = make_ui();
    ui.print_dialog_open = true;
    ui.activate("print:cancel");
    assert!(!ui.print_dialog_open, "BL3415: cancel must close the dialog");
}

/// BL3415: confirm closes the print dialog.
#[test]
fn bl3415_confirm_closes_dialog() {
    let mut ui = make_ui();
    ui.print_dialog_open = true;
    ui.activate("print:confirm");
    assert!(!ui.print_dialog_open, "BL3415: confirm must close the dialog");
}