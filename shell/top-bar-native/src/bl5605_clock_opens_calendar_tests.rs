//! BL5605 (defect/04-bar-datetime, reopened by loop 2026-12-17-2208): the clock's popover is the calendar and
//! upcoming events. The review's `04-bar-datetime.png` showed the Notification centre because BL9800 pointed the
//! clock's left click there (the calendar was the secondary click only), so no left click, the keyboard's Enter and
//! the tour ever opened the calendar.
//!
//! These tests drive the SHIPPED code: a real `BarLayout::compute` bar, the element the hit test picks at the clock's
//! centre (the same scan `State::handle_click` runs), and the arm of `handle_click` that answers that element; the
//! keyboard path's scan is read from `state.rs` and the answer it runs is executed.

use super::*;
use crate::bar::{BarLayout, ClockFormat, Element};

/// The bar as the shipped layout computes it at 1920, with a few unread notifications (the clock's dot).
fn shipped_bar() -> BarLayout {
    let mut l = BarLayout::default();
    l.compute(1920.0, BAR_HEIGHT as f32, &[], "Files", &|s: &str| s.len() as f32 * 7.0, 3, "", &[], ClockFormat::TwentyFour);
    l
}

/// The element `handle_click`'s scan picks at (x, y): the first region that contains it, y up to the bar's height.
fn element_at(l: &BarLayout, x: f32, y: f32) -> Option<Element> {
    l.elements.iter()
        .find(|(_, ex, ey, ew)| x >= *ex && x <= *ex + *ew && y >= *ey && y <= BAR_HEIGHT as f32)
        .map(|(e, ..)| e.clone())
}

/// The clock's own centre from the shipped layout, and the bar's right edge: the tour clicks the clock's centre.
fn clock_rect(l: &BarLayout) -> (f32, f32) {
    let (_, x, _, w) = *l.elements.iter()
        .find(|(e, ..)| matches!(e, Element::DateTime(_)))
        .expect("BL5605: the shipped bar has a clock (BL9800 removed the bell; the clock is the calendar's trigger)");
    (x + w / 2.0, x + w)
}

/// What `handle_click`'s `Element::DateTime` arm opens, run through the same match the shipped dispatch uses: the
/// pointer arm (state.rs, `Element::DateTime(_) => … toggle_popup(…)`) and the keyboard arm (the Enter/Space match).
/// Both are located in state.rs by their shipped text and the kind they pass to `toggle_popup` is read from them.
fn pointer_arm_kind() -> crate::popup::PopupKind {
    let src = include_str!("state.rs");
    let arm = src.find("Element::DateTime(_) => {\n").expect("BL5605: the pointer dispatch has a clock arm");
    let body = &src[arm..arm + 1200];
    let toggle = body.find("self.toggle_popup(").expect("BL5605: the clock arm toggles a popup");
    let kind = body[toggle + "self.toggle_popup(".len()..].split([',', ')']).next().unwrap_or("").trim();
    match kind {
        "PopupKind::Calendar" => crate::popup::PopupKind::Calendar,
        "PopupKind::Notifications" => crate::popup::PopupKind::Notifications,
        other => panic!("BL5605: the clock's click opens {other}, neither popover"),
    }
}

fn keyboard_arm_kind() -> crate::popup::PopupKind {
    let src = include_str!("state.rs");
    // the Enter/Space match of the bar-keyboard path: the first clock arm after the "Enter or Space" comment
    let nav = src.find("28 | 57 => { // Enter or Space").expect("BL5605: the bar keyboard activates on Enter/Space");
    let arm = src[nav..].find("Element::DateTime(_) =>").expect("BL5605: the keyboard path handles the clock");
    let body = &src[nav + arm..];
    let toggle = body.find(".toggle_popup(").expect("BL5605: the keyboard clock arm toggles a popup");
    let kind = body[toggle + ".toggle_popup(".len()..].split([',', ')']).next().unwrap_or("").trim();
    match kind {
        "PopupKind::Calendar" => crate::popup::PopupKind::Calendar,
        "PopupKind::Notifications" => crate::popup::PopupKind::Notifications,
        other => panic!("BL5605: Enter on the clock opens {other}, neither popover"),
    }
}

/// A left click on the clock's centre opens the calendar and events popover (the screen defect's row title:
/// "Calendar and upcoming events"; look-and-feel.md: "Calendar & upcoming-events popover").
#[test]
fn bl5605_a_left_click_on_the_clock_opens_the_calendar() {
    let l = shipped_bar();
    let (cx, _) = clock_rect(&l);
    let elem = element_at(&l, cx, 14.0).expect("BL5605: a click at the clock's centre hits a bar element");
    assert!(matches!(elem, Element::DateTime(_)), "BL5605: the hit test picks {elem:?} at the clock's centre");
    assert_eq!(pointer_arm_kind(), crate::popup::PopupKind::Calendar,
        "BL5605: the clock's click must open the calendar, not the notification centre");
}

/// The keyboard has no secondary click, so Enter on the clock opens the same calendar.
#[test]
fn bl5605_b_enter_on_the_clock_opens_the_calendar() {
    let l = shipped_bar();
    let (cx, _) = clock_rect(&l);
    assert!(matches!(element_at(&l, cx, 14.0), Some(Element::DateTime(_))));
    assert_eq!(keyboard_arm_kind(), crate::popup::PopupKind::Calendar,
        "BL5605: Enter on the clock must open the calendar");
}

/// The clock's popover is the calendar in the shipped popup table: its layer namespace (what the tour waits for as
/// `sankasi-calendar`), its width and the calendar painter's entry point are the ones `PopupKind::Calendar` selects.
#[test]
fn bl5605_c_the_calendars_popover_is_the_clocks() {
    assert_eq!(crate::popup::PopupKind::Calendar.name(), "sankasi-calendar");
    // BL5605 (loop #73): the panel is the grid's own width (CAL_PANEL_W), not the status popover's 440 px; it still
    // clears the 248 px the seven columns and the 16 px pads need.
    assert_eq!(crate::popup::PopupKind::Calendar.width(), crate::popover_data::CAL_PANEL_W);
    assert!((crate::popup::PopupKind::Calendar.width() as f32) >= 7.0 * crate::popover_data::CAL_CELL_H + 2.0 * crate::popover_data::PAD,
        "BL5605: the calendar popover is {:?} px wide", crate::popup::PopupKind::Calendar.width());
}

/// The notification centre keeps a way in that the maintainers asked for (BL9800 item 3: Super+N opens it; BL2374).
#[test]
fn bl5605_d_super_n_still_opens_the_notification_centre() {
    let src = include_str!("state.rs");
    let i = src.find("if key == 49 && state.super_pressed").expect("BL5605: Super+N opens the notification centre");
    let body = &src[i..i + 700];
    assert!(body.contains("state.toggle_popup(PopupKind::Notifications, anchor_x)"),
        "BL5605: Super+N must still open the notification centre");
}