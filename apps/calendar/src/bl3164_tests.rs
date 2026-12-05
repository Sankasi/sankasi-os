//! BL3164: Calendar full keyboard operation — arrow key date navigation,
//! Enter opens/saves editor, Ctrl+N creates event, Escape closes sheets.

use crate::ui::*;
use chrono::{Datelike, Duration, NaiveDate};
use sankasi_appui::Fonts;
use sankasi_calendar::Store;
use sankasi_toolkit::focus::{KEY_DOWN, KEY_ENTER, KEY_LEFT, KEY_RIGHT, KEY_UP};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

const W: u32 = 960;
const H: u32 = 720;

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 3, d).unwrap()
}

fn ui() -> CalendarUi {
    CalendarUi::new(Store::new(), day(14), chrono::NaiveTime::from_hms_opt(10, 30, 0).unwrap())
}

fn frame(u: &mut CalendarUi) {
    let theme = Theme::dark();
    let mut r = Renderer::new(W, H);
    u.draw(&mut r, &theme, &mut Fonts::new(), (W, H));
}

/// BL3164: right arrow moves selected date forward by one day.
#[test]
fn bl3164_right_arrow_moves_selected_forward_one_day() {
    let mut u = ui();
    assert_eq!(u.selected, day(14));
    assert!(u.nav_key(KEY_RIGHT));
    assert_eq!(u.selected, day(15), "BL3164: right arrow must advance selected by 1 day");
    assert_eq!(u.cursor, u.selected, "BL3164: cursor must follow selected");
}

/// BL3164: left arrow moves selected date backward by one day.
#[test]
fn bl3164_left_arrow_moves_selected_backward_one_day() {
    let mut u = ui();
    assert!(u.nav_key(KEY_LEFT));
    assert_eq!(u.selected, day(13), "BL3164: left arrow must move selected back 1 day");
}

/// BL3164: down arrow moves selected date forward by one week (7 days).
#[test]
fn bl3164_down_arrow_moves_selected_forward_one_week() {
    let mut u = ui();
    assert!(u.nav_key(KEY_DOWN));
    assert_eq!(u.selected, day(14) + Duration::days(7), "BL3164: down arrow must advance by 7 days");
}

/// BL3164: up arrow moves selected date backward by one week (7 days).
#[test]
fn bl3164_up_arrow_moves_selected_backward_one_week() {
    let mut u = ui();
    assert!(u.nav_key(KEY_UP));
    assert_eq!(u.selected, day(14) - Duration::days(7), "BL3164: up arrow must move back 7 days");
}

/// BL3164: navigating to next week using arrows (7 right arrows or 1 down arrow).
#[test]
fn bl3164_navigate_to_next_week_using_arrows() {
    let mut u = ui();
    let start = u.selected;
    // Navigate forward 7 days using right arrows.
    for _ in 0..7 {
        assert!(u.nav_key(KEY_RIGHT));
    }
    assert_eq!(u.selected, start + Duration::days(7), "BL3164: 7 right arrows = next week");
    frame(&mut u);
}

/// BL3164: Enter with no sheet open opens the event editor on the selected date.
#[test]
fn bl3164_enter_opens_event_editor() {
    let mut u = ui();
    assert!(u.editor.is_none(), "editor must start closed");
    assert!(u.nav_key(KEY_ENTER));
    assert!(u.editor.is_some(), "BL3164: Enter must open the event editor");
    let e = u.editor.as_ref().unwrap();
    assert!(e.start.contains("2026-03-14"), "BL3164: editor start must be on selected date");
}

/// BL3164: Ctrl+N (chord keycode 49) creates a new event — existing behaviour verified.
#[test]
fn bl3164_ctrl_n_creates_event_via_chord() {
    let mut u = ui();
    assert!(u.chord(49), "BL3164: Ctrl+N chord must be handled");
    assert!(u.editor.is_some(), "BL3164: Ctrl+N must open the editor");
}

/// BL3164: full keyboard workflow — navigate, create via Ctrl+N, fill title, save via Enter.
#[test]
fn bl3164_full_keyboard_workflow_without_pointer() {
    let mut u = ui();
    // Navigate to March 21 using arrows (7 right from March 14).
    for _ in 0..7 {
        assert!(u.nav_key(KEY_RIGHT));
    }
    assert_eq!(u.selected, day(21));

    // Create event via Ctrl+N.
    assert!(u.chord(49));
    assert!(u.editor.is_some());

    // Fill the title field.
    u.text_input("Keyboard Test Event");

    // Save via Enter (editor_enter).
    assert!(u.editor_enter(), "BL3164: Enter in editor must save");
    assert!(u.editor.is_none(), "BL3164: editor must close after save");

    // Verify the event was stored.
    assert!(
        u.store.events.iter().any(|e| e.title == "Keyboard Test Event" && e.start.date() == day(21)),
        "BL3164: saved event must appear in store on the navigated date"
    );

    // Render a frame to confirm no crash.
    frame(&mut u);
}

/// BL3164: Escape closes the editor without saving.
#[test]
fn bl3164_escape_closes_editor_without_saving() {
    let mut u = ui();
    u.chord(49); // Open editor via Ctrl+N.
    assert!(u.editor.is_some());
    u.text_input("Unsaved Event");
    assert!(u.escape(), "BL3164: Escape must close the editor");
    assert!(u.editor.is_none(), "BL3164: editor must be closed after Escape");
    assert!(
        !u.store.events.iter().any(|e| e.title == "Unsaved Event"),
        "BL3164: escaped editor must not save the event"
    );
}

/// BL3164: nav_key returns false when a sheet is open (editor, dialog, picker, dropdown).
#[test]
fn bl3164_nav_key_ignored_when_sheet_is_open() {
    let mut u = ui();
    u.chord(49); // Open editor.
    assert!(!u.nav_key(KEY_RIGHT), "BL3164: nav_key must return false when editor is open");
    assert_eq!(u.selected, day(14), "BL3164: selected must not change when sheet is open");
}

/// BL3164: arrow navigation crosses month boundaries correctly.
#[test]
fn bl3164_arrow_navigation_crosses_month_boundary() {
    let mut u = ui();
    // Navigate to March 31.
    for _ in 0..17 {
        u.nav_key(KEY_RIGHT);
    }
    assert_eq!(u.selected, day(31));
    // One more right should go to April 1.
    u.nav_key(KEY_RIGHT);
    assert_eq!(u.selected.month(), 4, "BL3164: right arrow must cross into April");
    assert_eq!(u.selected.day(), 1);
}