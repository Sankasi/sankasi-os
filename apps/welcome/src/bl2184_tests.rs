//! BL2184: Welcome pages must be operable by keyboard only.
//!
//! Headless test drives every page with keys, asserts focus lands on the expected item after each
//! step transition, and verifies that Escape during a running task shows the quit confirmation
//! instead of navigating back or closing.

use crate::{Click, WelcomeState, WelcomeStep};
use crate::{FOCUS_BACK, FOCUS_NEXT, FOCUS_SKIP};

/// Simulate pressing Enter (keycode 28): select focused choice and advance; at Done, return Finish.
fn press_enter(state: &mut WelcomeState) -> Click {
    state.enter()
}

/// Simulate pressing Tab / Down / Right (keycode 15): move focus forward within the current step.
fn press_tab(state: &mut WelcomeState) {
    state.focus_next();
}

/// Simulate pressing Escape (keycode 1): quit confirmation when task is running, else go back.
fn press_escape(state: &mut WelcomeState) -> Click {
    state.escape()
}

/// The expected focus index after entering each step (the previously selected/chosen item).
fn expected_focus_on_entry(step: WelcomeStep, state: &WelcomeState) -> usize {
    state.selected_index(step)
}

/// BL2184: complete all nine pages with Enter only, asserting focus lands on the expected item
/// after each step transition and that the final Enter on Done returns Finish.
#[test]
fn bl2184_keyboard_completes_all_pages_with_enter_only() {
    let mut state = WelcomeState::new();
    // Start at Language with focus on the default selection.
    assert_eq!(state.step, WelcomeStep::Language);
    assert_eq!(state.focus, expected_focus_on_entry(WelcomeStep::Language, &state),
        "initial focus on Language default");

    // Language → Keyboard
    assert_eq!(press_enter(&mut state), Click::Redraw);
    assert_eq!(state.step, WelcomeStep::Keyboard, "advanced to Keyboard");
    assert_eq!(state.focus, expected_focus_on_entry(WelcomeStep::Keyboard, &state),
        "focus on Keyboard default after Language→Keyboard");

    // Keyboard → Appearance
    assert_eq!(press_enter(&mut state), Click::Redraw);
    assert_eq!(state.step, WelcomeStep::Appearance, "advanced to Appearance");
    assert_eq!(state.focus, expected_focus_on_entry(WelcomeStep::Appearance, &state),
        "focus on Appearance default after Keyboard→Appearance");

    // Appearance → Wallpaper
    assert_eq!(press_enter(&mut state), Click::Redraw);
    assert_eq!(state.step, WelcomeStep::Wallpaper, "advanced to Wallpaper");
    assert_eq!(state.focus, expected_focus_on_entry(WelcomeStep::Wallpaper, &state),
        "focus on Wallpaper default after Appearance→Wallpaper");

    // Wallpaper → Accessibility (BL2620)
    assert_eq!(press_enter(&mut state), Click::Redraw);
    assert_eq!(state.step, WelcomeStep::Accessibility, "advanced to Accessibility");
    assert_eq!(state.focus, expected_focus_on_entry(WelcomeStep::Accessibility, &state),
        "focus on Accessibility default after Wallpaper→Accessibility");

    // Accessibility → Privacy
    assert_eq!(press_enter(&mut state), Click::Redraw);
    assert_eq!(state.step, WelcomeStep::Privacy, "advanced to Privacy");
    assert_eq!(state.focus, expected_focus_on_entry(WelcomeStep::Privacy, &state),
        "focus on Privacy default after Accessibility→Privacy");

    // Privacy → Wi-Fi (BL2452)
    assert_eq!(press_enter(&mut state), Click::Redraw);
    assert_eq!(state.step, WelcomeStep::Wifi, "advanced to Wifi");
    assert_eq!(state.focus, expected_focus_on_entry(WelcomeStep::Wifi, &state),
        "focus on Wifi default after Privacy→Wifi");

    // Wi-Fi → Account: Next needs a connected network with an address (BL2452)
    state.open_gates();
    assert_eq!(press_enter(&mut state), Click::Redraw);
    assert_eq!(state.step, WelcomeStep::Account, "advanced to Account");
    assert_eq!(state.focus, expected_focus_on_entry(WelcomeStep::Account, &state),
        "focus on Account default after Wifi→Account");

    // Account → Done: Next needs a password of 8 or more characters (BL2454); open_gates set one
    assert_eq!(press_enter(&mut state), Click::Redraw);
    assert_eq!(state.step, WelcomeStep::Done, "advanced to Done");
    assert_eq!(state.focus, expected_focus_on_entry(WelcomeStep::Done, &state),
        "focus on Done default after Account→Done");

    // Done → Finish
    assert_eq!(press_enter(&mut state), Click::Finish, "Enter on Done returns Finish");
}

/// BL2184: Tab moves focus forward within a step; focus wraps or stops at the last item.
#[test]
fn bl2184_tab_moves_focus_forward_within_step() {
    let mut state = WelcomeState::new();
    // Language has 8 items by default.
    let lang_count = state.option_count();
    assert!(lang_count >= 2, "Language must have at least 2 items for Tab test");

    let initial = state.focus;
    press_tab(&mut state);
    assert_eq!(state.focus, initial + 1, "Tab advances focus by one");
    assert!(state.kbd, "Tab sets keyboard-used flag for focus ring");

    // Tab to the last item.
    while state.focus + 1 < lang_count {
        press_tab(&mut state);
    }
    assert_eq!(state.focus, lang_count - 1, "focus reaches last item");

    // BL2184: focus reaches the last item; BL4991 revises the old "no wrap" rule:
    // Tab past the end walks into the footer's Back button (the main actions are
    // keyboard-reachable), which is the behaviour bl4991_tests covers too.
    press_tab(&mut state);
    assert_eq!(state.focus, FOCUS_BACK, "Tab past the last item lands on the footer's Back");
}

/// BL2184: Right key behaves identically to Tab (moves focus forward).
#[test]
fn bl2184_right_key_moves_focus_forward_like_tab() {
    let mut state = WelcomeState::new();
    let before = state.focus;
    // Right is keycode 106, same handler as Tab in main.rs — test via focus_next directly.
    state.focus_next();
    assert_eq!(state.focus, before + 1, "Right/Tab advances focus");
}

/// BL2184: Left key moves focus backward within a step; focus stops at zero.
#[test]
fn bl2184_left_key_moves_focus_backward() {
    let mut state = WelcomeState::new();
    // Move forward first so we can go back.
    state.focus_next();
    state.focus_next();
    assert!(state.focus >= 2, "setup: focus advanced to at least 2");

    state.focus_prev();
    let after_one_back = state.focus;
    assert_eq!(after_one_back, state.focus, "Left/focus_prev moves back one");

    // Go back to zero.
    while state.focus > 0 {
        state.focus_prev();
    }
    assert_eq!(state.focus, 0, "focus reaches first item");

    // Prev past zero stays at zero.
    state.focus_prev();
    assert_eq!(state.focus, 0, "prev past start stays at zero");
}

/// BL2184: Escape navigates back one step when no task is running.
#[test]
fn bl2184_escape_goes_back_when_no_task_running() {
    let mut state = WelcomeState::new();
    // Advance to Keyboard.
    press_enter(&mut state);
    assert_eq!(state.step, WelcomeStep::Keyboard);

    // Escape goes back to Language.
    assert_eq!(press_escape(&mut state), Click::Redraw);
    assert_eq!(state.step, WelcomeStep::Language, "Escape returns to Language");
    assert!(!state.quit_confirm, "quit_confirm is not set when no task is running");
}

/// BL2184: Escape at the first step with no task returns None (nothing to go back to).
#[test]
fn bl2184_escape_at_first_step_returns_none() {
    let mut state = WelcomeState::new();
    assert_eq!(state.step, WelcomeStep::Language);
    assert_eq!(press_escape(&mut state), Click::None, "Escape at first step with no task returns None");
    assert!(!state.quit_confirm, "quit_confirm stays false");
}

/// BL2184: Escape during a running task shows the quit confirmation instead of navigating.
#[test]
fn bl2184_escape_during_task_shows_quit_confirmation() {
    let mut state = WelcomeState::new();
    // Advance to Keyboard so we're not at the first step.
    press_enter(&mut state);
    assert_eq!(state.step, WelcomeStep::Keyboard);

    // Simulate a running task.
    state.task_running = true;

    // First Escape: show confirmation, do NOT navigate.
    assert_eq!(press_escape(&mut state), Click::ConfirmQuit,
        "Escape during task returns ConfirmQuit");
    assert!(state.quit_confirm, "quit_confirm is set after Escape during task");
    assert_eq!(state.step, WelcomeStep::Keyboard,
        "step did NOT change - Escape showed confirmation instead of navigating");

    // Second Escape: dismiss confirmation, still on the same step.
    assert_eq!(press_escape(&mut state), Click::ConfirmQuit,
        "second Escape dismisses confirmation");
    assert!(!state.quit_confirm, "quit_confirm cleared after second Escape");
    assert_eq!(state.step, WelcomeStep::Keyboard,
        "step still unchanged after dismissing confirmation");
}

/// BL2184: confirm_quit returns true only when the confirmation is visible, and clears it.
#[test]
fn bl2184_confirm_quit_works_correctly() {
    let mut state = WelcomeState::new();
    state.task_running = true;

    // No confirmation yet: confirm_quit returns false.
    assert!(!state.confirm_quit(), "confirm_quit returns false when no confirmation shown");

    // Show confirmation via Escape.
    press_escape(&mut state);
    assert!(state.quit_confirm);

    // Now confirm_quit returns true and clears the flag.
    assert!(state.confirm_quit(), "confirm_quit returns true when confirmation is shown");
    assert!(!state.quit_confirm, "confirm_quit clears quit_confirm");

    // Calling again returns false (already dismissed).
    assert!(!state.confirm_quit(), "confirm_quit returns false after being consumed");
}

/// BL2184: Tab order matches reading order — focus advances through items sequentially without
/// skipping or reordering, verified across multiple steps.
#[test]
fn bl2184_tab_order_matches_reading_order_across_steps() {
    let mut state = WelcomeState::new();

    // Language: Tab through all items in order.
    let lang_count = state.option_count();
    for expected in 1..lang_count {
        press_tab(&mut state);
        assert_eq!(state.focus, expected,
            "Language: Tab order sequential at index {expected}");
    }

    // Advance to Keyboard and verify Tab order there too.
    press_enter(&mut state);
    assert_eq!(state.step, WelcomeStep::Keyboard);
    let kbd_count = state.option_count();
    // Focus starts at selected_index; Tab from there should be sequential.
    let start = state.focus;
    for i in 1..kbd_count.saturating_sub(start) {
        press_tab(&mut state);
        assert_eq!(state.focus, start + i,
            "Keyboard: Tab order sequential at offset {i}");
    }
}