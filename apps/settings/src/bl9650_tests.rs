//! BL9650 (toolkit/touch-tap-activates): tapping the Settings SIDEBAR with the
//! touchscreen must open that pane. Since BL9605 added wl_touch drag-to-scroll,
//! a touch down+up within 8 logical px and 300 ms is a click at that point;
//! scrolling starts only past the 8 px slop and then continues on every motion.
//!
//! These tests drive the SHIPPED gesture recogniser (sankasi_toolkit::touch,
//! the same code the toolkit's wl_touch dispatch calls) and feed its events
//! through the same handlers the Settings main loop uses (pointer_down /
//! pointer_up on BTN_LEFT, sidebar_scroll_by / scroll_by on Scroll), asserting
//! the pane changes on a tap and the list scrolls on a drag.

use super::*;
use sankasi_toolkit::touch::TouchGesture;
use std::time::{Duration, Instant};

/// Feed gesture events to the Settings state exactly as the main loop does:
/// PointerMotion tracks the pointer, a BTN_LEFT press is pointer_down (in app
/// coordinates, offset_y below the title row), its release pointer_up, and a
/// Scroll over the sidebar scrolls the list while one over the pane scrolls
/// the pane content (both at the main loop's 3x wheel/touch factor).
/// Returns whether a click (press+release) was delivered.
fn feed(state: &mut SettingsState, events: &[WindowEvent]) -> bool {
    let (mut px, mut py) = (0i32, 0i32);
    let mut clicked = false;
    for e in events {
        match e {
            WindowEvent::PointerMotion { x, y } => {
                px = *x as i32;
                py = *y as i32;
            }
            WindowEvent::PointerButton { button: 0x110, pressed: true } => {
                state.pointer_down(px, py - layout::offset_y());
                clicked = true;
            }
            WindowEvent::PointerButton { button: 0x110, pressed: false } => {
                state.pointer_up();
            }
            WindowEvent::Scroll { dy, .. } => {
                if px < layout::sidebar_w() && py >= layout::offset_y() {
                    layout::sidebar_scroll_by((*dy * 3.0).round() as i32, state.panel_labels().len(), Instant::now());
                } else if !state.is_searching() {
                    state.scroll_by((*dy * 3.0).round() as i32);
                }
            }
            other => panic!("BL9650: the touch gesture must only emit motion/button/scroll, got {other:?} (a tap's button must be BTN_LEFT 0x110, which every app matches)"),
        }
    }
    clicked
}

/// The sidebar layout the shipped unified window uses, with a viewport the
/// pane list overflows so drag-to-scroll has somewhere to go.
fn sidebar_layout() {
    layout::set_unified(true);
    layout::set_sidebar_collapsed(false);
    layout::sidebar_scroll_reset();
    layout::sidebar_note_view_h(300);
}

/// Window coordinates of the centre of sidebar row `row`.
fn row_point(row: usize) -> (f64, f64) {
    let x = (layout::sidebar_w() / 2) as f64;
    let y = (layout::offset_y() + layout::sidebar_top() + row as i32 * layout::SB_ROW_H + layout::SB_ROW_H / 2) as f64;
    (x, y)
}

/// BL9650 headline: a quick touch tap on a sidebar row opens that pane.
/// Before the fix the tap emitted `button: 1` (no app handles it) and the
/// sidebar stayed dead on touch.
#[test]
fn bl9650_tap_on_a_sidebar_row_opens_that_pane() {
    sidebar_layout();
    let mut state = SettingsState::new();
    let n = state.panel_labels().len();
    let row = (state.active_panel_index() + 3) % n;
    let (x, y) = row_point(row);

    let mut g = TouchGesture::default();
    let start = Instant::now();
    let mut events = g.down(0, x, y, start);
    events.extend(g.up(0, start + Duration::from_millis(120)));

    assert!(feed(&mut state, &events), "a tap must deliver a BTN_LEFT click");
    assert_eq!(state.active_panel_index(), row, "tapping sidebar row {row} must open that pane");
}

/// BL9650: a tap still activates when the finger wandered a few px (< 8 slop).
#[test]
fn bl9650_tap_with_slop_movement_opens_the_pane() {
    sidebar_layout();
    let mut state = SettingsState::new();
    let n = state.panel_labels().len();
    let row = (state.active_panel_index() + 5) % n;
    let (x, y) = row_point(row);

    let mut g = TouchGesture::default();
    let start = Instant::now();
    let mut events = g.down(0, x, y, start);
    events.extend(g.motion(0, x + 3.0, y + 4.0)); // 5 px: within the slop
    events.extend(g.up(0, start + Duration::from_millis(250)));

    assert!(feed(&mut state, &events));
    assert_eq!(state.active_panel_index(), row, "a 5 px tap still opens the row it started on");
}

/// BL9650 + BL9605: a touch drag over the sidebar scrolls the list on EVERY
/// motion past the slop (the first BL9650 attempt stopped after one delta),
/// and never clicks: the pane must not change.
#[test]
fn bl9650_drag_over_the_sidebar_scrolls_and_never_clicks() {
    sidebar_layout();
    let mut state = SettingsState::new();
    let before = state.active_panel_index();
    let n = state.panel_labels().len();
    let (x, y) = (120.0, (layout::offset_y() + 100) as f64);

    let mut g = TouchGesture::default();
    let start = Instant::now();
    let mut events = g.down(0, x, y, start);
    // 10 motions of 8 px upwards: the first is exactly at the slop (no
    // scroll yet), the remaining 9 are a drag and each scrolls 8 px.
    for i in 1..=10 {
        events.extend(g.motion(0, x, y - 8.0 * i as f64));
    }
    events.extend(g.up(0, start + Duration::from_millis(400)));

    assert!(!events.iter().any(|e| matches!(e, WindowEvent::PointerButton { .. })), "a drag must never press a button: {events:?}");
    assert!(!feed(&mut state, &events), "a drag is not a click");
    // 9 scroll deltas of 8 px at the main loop's 3x factor, clamped to the overflow.
    let expected = (9 * 24).min(layout::sidebar_max_scroll(n));
    assert!(expected >= 48, "the test viewport must overflow by more than one scroll delta");
    assert_eq!(layout::sidebar_scroll(), expected, "every motion past the slop must keep scrolling, not just the first");
    assert_eq!(state.active_panel_index(), before, "a drag must not change the pane");
}

/// BL9650 + BL9605: a touch drag over the pane content scrolls the pane
/// (the shared scroll_by path), without clicking anything.
#[test]
fn bl9650_drag_over_the_pane_scrolls_the_content() {
    sidebar_layout();
    let mut state = SettingsState::new();
    let before = state.active_panel_index();
    state.set_max_scroll_for_test(600);
    let (x, y) = ((layout::sidebar_w() + 200) as f64, (layout::offset_y() + 200) as f64);

    let mut g = TouchGesture::default();
    let start = Instant::now();
    let mut events = g.down(0, x, y, start);
    for i in 1..=5 {
        events.extend(g.motion(0, x, y - 10.0 * i as f64));
    }
    events.extend(g.up(0, start + Duration::from_millis(300)));

    assert!(!feed(&mut state, &events), "a drag is not a click");
    assert_eq!(state.scroll_offset(), 5 * 30, "5 drag motions of 10 px at the 3x factor scroll the pane 150 px");
    assert_eq!(state.active_panel_index(), before);
}

/// BL9650: a finger held longer than 300 ms is not a tap — it must not
/// activate the row (a hold is the start of a drag or a long-press).
#[test]
fn bl9650_a_slow_press_on_a_row_does_not_activate() {
    sidebar_layout();
    let mut state = SettingsState::new();
    let before = state.active_panel_index();
    let n = state.panel_labels().len();
    let row = (before + 3) % n;
    let (x, y) = row_point(row);

    let mut g = TouchGesture::default();
    let start = Instant::now();
    let mut events = g.down(0, x, y, start);
    events.extend(g.up(0, start + Duration::from_millis(400)));

    assert!(!feed(&mut state, &events), "a 400 ms press is not a click");
    assert_eq!(state.active_panel_index(), before, "a slow press must not open the pane");
}

/// BL9650: after a drag ends, the next tap activates normally (no stale
/// drag state swallows the click).
#[test]
fn bl9650_tap_after_a_drag_opens_the_pane() {
    sidebar_layout();
    let mut state = SettingsState::new();
    let n = state.panel_labels().len();
    let row = (state.active_panel_index() + 4) % n;

    let mut g = TouchGesture::default();
    let start = Instant::now();
    // a drag over the pane content
    let (dx, dy) = ((layout::sidebar_w() + 150) as f64, (layout::offset_y() + 150) as f64);
    let mut events = g.down(0, dx, dy, start);
    events.extend(g.motion(0, dx, dy - 40.0));
    events.extend(g.up(0, start + Duration::from_millis(350)));
    feed(&mut state, &events);

    // then a tap on a sidebar row
    let (x, y) = row_point(row);
    let start2 = start + Duration::from_millis(500);
    let mut events = g.down(0, x, y, start2);
    events.extend(g.up(0, start2 + Duration::from_millis(100)));
    assert!(feed(&mut state, &events), "the tap after a drag must click");
    assert_eq!(state.active_panel_index(), row, "the tap after a drag opens its pane");
}
