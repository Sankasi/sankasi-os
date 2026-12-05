//! BL3411: Ctrl+F focuses the event search field in Calendar.

use crate::ui::CalendarUi;
use chrono::{Local, NaiveDate};
use sankasi_calendar::Store;

fn make_ui() -> CalendarUi {
    let now = Local::now().naive_local();
    CalendarUi::new(Store::default(), now.date(), now.time())
}

/// BL3411: Ctrl+F (evdev 33) via chord() sets search_focused to true.
#[test]
fn bl3411_ctrl_f_focuses_search_field() {
    let mut ui = make_ui();
    assert!(!ui.search_focused, "BL3411: search must start unfocused");
    assert!(ui.chord(33), "BL3411: chord(33) must return true");
    assert!(ui.search_focused, "BL3411: Ctrl+F must set search_focused");
}

/// BL3411: other Ctrl chords do not affect search focus.
#[test]
fn bl3411_other_chords_do_not_focus_search() {
    let mut ui = make_ui();
    // Ctrl+N (49) opens new event dialog, should not touch search_focused.
    let _ = ui.chord(49);
    assert!(!ui.search_focused, "BL3411: Ctrl+N must not focus search");
}

/// BL3411: search_focused is initialised to false.
#[test]
fn bl3411_search_focused_defaults_false() {
    let ui = make_ui();
    assert!(!ui.search_focused, "BL3411: default must be unfocused");
}