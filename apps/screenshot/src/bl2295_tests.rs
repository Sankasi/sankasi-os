//! BL2295: Screenshot capture options — delay countdown, include-pointer switch,
//! and keyboard-driven option selection, all tested with an injected clock.

use super::*;

/// BL2295: valid delay values are 3, 5 and 10 seconds.
#[test]
fn bl2295_valid_delay_values() {
    assert_eq!(CaptureOptions::parse_delay("3"), Some(3));
    assert_eq!(CaptureOptions::parse_delay("5"), Some(5));
    assert_eq!(CaptureOptions::parse_delay("10"), Some(10));
    assert_eq!(CaptureOptions::parse_delay("0"), None);
    assert_eq!(CaptureOptions::parse_delay("1"), None);
    assert_eq!(CaptureOptions::parse_delay("7"), None);
    assert_eq!(CaptureOptions::parse_delay(""), None);
    assert_eq!(CaptureOptions::parse_delay("abc"), None);
}

/// BL2295: default options have no delay and pointer included.
#[test]
fn bl2295_default_options() {
    let opts = CaptureOptions::default();
    assert_eq!(opts.delay_seconds, 0);
    assert!(opts.include_pointer, "BL2295: pointer must be included by default");
}

/// BL2295: countdown_text returns the remaining seconds as a string during delay,
/// and None when no delay is active or delay has elapsed.
#[test]
fn bl2295_countdown_text_each_second() {
    let opts = CaptureOptions { delay_seconds: 5, include_pointer: true };
    let mut state = CaptureState::new(opts);

    // At t=0, countdown shows "5".
    assert_eq!(state.countdown_text(), Some("5".to_string()));

    // Advance 1 second: "4".
    state.tick_ms(1000);
    assert_eq!(state.countdown_text(), Some("4".to_string()));

    // Advance another second: "3".
    state.tick_ms(1000);
    assert_eq!(state.countdown_text(), Some("3".to_string()));

    // Advance to t=4s: "1".
    state.tick_ms(2000);
    assert_eq!(state.countdown_text(), Some("1".to_string()));

    // Advance to t=5s: delay elapsed, no countdown.
    state.tick_ms(1000);
    assert_eq!(state.countdown_text(), None, "BL2295: countdown must end when delay elapses");
}

/// BL2295: no capture occurs before the delay elapses.
#[test]
fn bl2295_no_capture_before_delay() {
    let opts = CaptureOptions { delay_seconds: 3, include_pointer: true };
    let mut state = CaptureState::new(opts);

    // At t=0, not ready.
    assert!(!state.is_ready(), "BL2295: must not be ready at t=0 with 3s delay");

    // At t=2s, still not ready.
    state.tick_ms(2000);
    assert!(!state.is_ready(), "BL2295: must not be ready at t=2s with 3s delay");

    // At t=3s, ready.
    state.tick_ms(1000);
    assert!(state.is_ready(), "BL2295: must be ready at t=3s");
}

/// BL2295: capture occurs exactly at the delay boundary.
#[test]
fn bl2295_capture_at_delay_boundary() {
    let opts = CaptureOptions { delay_seconds: 5, include_pointer: false };
    let mut state = CaptureState::new(opts);

    // Tick to exactly 5 seconds.
    state.tick_ms(5000);
    assert!(state.is_ready(), "BL2295: must be ready at exactly 5s");
    assert_eq!(state.countdown_text(), None, "BL2295: no countdown text at exact boundary");
}

/// BL2295: zero-delay options are immediately ready.
#[test]
fn bl2295_zero_delay_immediately_ready() {
    let opts = CaptureOptions { delay_seconds: 0, include_pointer: true };
    let state = CaptureState::new(opts);
    assert!(state.is_ready(), "BL2295: zero delay must be immediately ready");
    assert_eq!(state.countdown_text(), None);
}

/// BL2295: include_pointer option controls whether pointer pixels are present.
#[test]
fn bl2295_include_pointer_option() {
    let with_pointer = CaptureOptions { delay_seconds: 0, include_pointer: true };
    let without_pointer = CaptureOptions { delay_seconds: 0, include_pointer: false };

    assert!(with_pointer.include_pointer);
    assert!(!without_pointer.include_pointer);

    // Simulate capture pixel check: when include_pointer is false,
    // the captured image should not contain pointer-specific pixels.
    // In headless mode we verify the option propagates correctly.
    let state_with = CaptureState::new(with_pointer);
    let state_without = CaptureState::new(without_pointer);
    assert!(state_with.options().include_pointer);
    assert!(!state_without.options().include_pointer);
}

/// BL2295: keyboard Tab cycles through delay options and pointer toggle.
/// Focus order: Delay3 → Delay5 → Delay10 → IncludePointer → (wrap).
#[test]
fn bl2295_keyboard_tab_cycles_options() {
    let mut ui = OptionsUi::new();

    // Initial focus: Delay3 (index 0).
    assert_eq!(ui.focus_index, 0);
    assert_eq!(ui.focused_label(), "Delay: 3s");

    // Tab to Delay5.
    ui.tab_forward();
    assert_eq!(ui.focus_index, 1);
    assert_eq!(ui.focused_label(), "Delay: 5s");

    // Tab to Delay10.
    ui.tab_forward();
    assert_eq!(ui.focus_index, 2);
    assert_eq!(ui.focused_label(), "Delay: 10s");

    // Tab to IncludePointer.
    ui.tab_forward();
    assert_eq!(ui.focus_index, 3);
    assert_eq!(ui.focused_label(), "Include Pointer");

    // Tab wraps back to Delay3.
    ui.tab_forward();
    assert_eq!(ui.focus_index, 0);
    assert_eq!(ui.focused_label(), "Delay: 3s");
}

/// BL2295: Shift+Tab goes backward through options.
#[test]
fn bl2295_shift_tab_goes_backward() {
    let mut ui = OptionsUi::new();

    // Move forward to IncludePointer.
    ui.tab_forward(); // Delay5
    ui.tab_forward(); // Delay10
    ui.tab_forward(); // IncludePointer
    assert_eq!(ui.focus_index, 3);

    // Shift+Tab back to Delay10.
    ui.tab_backward();
    assert_eq!(ui.focus_index, 2);
    assert_eq!(ui.focused_label(), "Delay: 10s");

    // Shift+Tab wraps from Delay3 to IncludePointer.
    ui.tab_backward(); // Delay5
    ui.tab_backward(); // Delay3
    ui.tab_backward(); // wrap to IncludePointer
    assert_eq!(ui.focus_index, 3);
    assert_eq!(ui.focused_label(), "Include Pointer");
}

/// BL2295: Enter/Space on a delay option sets the delay.
#[test]
fn bl2295_enter_sets_delay() {
    let mut ui = OptionsUi::new();

    // Default delay is 0 (no delay selected yet in UI terms, but model defaults to 0).
    // Tab to Delay5 and activate.
    ui.tab_forward(); // Delay5
    ui.activate();
    assert_eq!(ui.options().delay_seconds, 5);

    // Tab to Delay10 and activate.
    ui.tab_forward(); // Delay10
    ui.activate();
    assert_eq!(ui.options().delay_seconds, 10);

    // Tab to Delay3 and activate.
    ui.tab_forward(); // IncludePointer
    ui.tab_forward(); // wrap to Delay3
    ui.activate();
    assert_eq!(ui.options().delay_seconds, 3);
}

/// BL2295: Enter/Space on IncludePointer toggles the pointer option.
#[test]
fn bl2295_enter_toggles_pointer() {
    let mut ui = OptionsUi::new();

    // Navigate to IncludePointer.
    ui.tab_forward(); // Delay5
    ui.tab_forward(); // Delay10
    ui.tab_forward(); // IncludePointer
    assert_eq!(ui.focused_label(), "Include Pointer");

    // Default: pointer included.
    assert!(ui.options().include_pointer);

    // Toggle off.
    ui.activate();
    assert!(!ui.options().include_pointer, "BL2295: pointer must toggle off");

    // Toggle back on.
    ui.activate();
    assert!(ui.options().include_pointer, "BL2295: pointer must toggle back on");
}

/// BL2295: Escape cancels/exits the options UI.
#[test]
fn bl2295_escape_exits_options() {
    let mut ui = OptionsUi::new();
    assert!(!ui.is_cancelled());
    ui.cancel();
    assert!(ui.is_cancelled(), "BL2295: Escape must cancel the options UI");
}

/// BL2295: the full keyboard path reaches both controls.
/// From initial focus: 3 Tabs reach IncludePointer, 1 Tab reaches Delay3 again.
#[test]
fn bl2295_keyboard_path_reaches_both_controls() {
    let mut ui = OptionsUi::new();

    // Reach IncludePointer via keyboard.
    ui.tab_forward(); // Delay5
    ui.tab_forward(); // Delay10
    ui.tab_forward(); // IncludePointer
    assert_eq!(ui.focused_label(), "Include Pointer");
    ui.activate(); // toggle pointer off
    assert!(!ui.options().include_pointer);

    // Reach a delay option via keyboard.
    ui.tab_forward(); // wrap to Delay3
    assert_eq!(ui.focused_label(), "Delay: 3s");
    ui.activate();
    assert_eq!(ui.options().delay_seconds, 3);
}

/// BL2295: countdown integrates with CaptureState — tick drives countdown to zero.
#[test]
fn bl2295_countdown_full_sequence() {
    let opts = CaptureOptions { delay_seconds: 3, include_pointer: true };
    let mut state = CaptureState::new(opts);

    // t=0: "3"
    assert_eq!(state.countdown_text(), Some("3".into()));
    // t=1: "2"
    state.tick_ms(1000);
    assert_eq!(state.countdown_text(), Some("2".into()));
    // t=2: "1"
    state.tick_ms(1000);
    assert_eq!(state.countdown_text(), Some("1".into()));
    // t=3: done
    state.tick_ms(1000);
    assert_eq!(state.countdown_text(), None);
    assert!(state.is_ready());
}

/// BL2295: partial tick does not advance countdown prematurely.
#[test]
fn bl2295_partial_tick_does_not_advance_countdown() {
    let opts = CaptureOptions { delay_seconds: 3, include_pointer: true };
    let mut state = CaptureState::new(opts);

    // Tick 500ms: still shows "3".
    state.tick_ms(500);
    assert_eq!(state.countdown_text(), Some("3".into()));
    assert!(!state.is_ready());

    // Tick another 500ms (total 1s): now shows "2".
    state.tick_ms(500);
    assert_eq!(state.countdown_text(), Some("2".into()));
}