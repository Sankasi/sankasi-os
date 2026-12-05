/// BL2528: Multi-workspace keyboard flows — Super+[1-9] switches to workspace N,
/// Super+Shift+[1-9] moves focused window to workspace N and focus follows.
use super::*;
use crate::{
    state::{CompositorState, OutputConfig, Rect, WindowId},
    windows,
};

fn test_output() -> OutputConfig {
    OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    }
}

fn desk() -> CompositorState {
    let mut state = CompositorState::new(test_output());
    state.display_modes.reduced_motion = true;
    for id in 1..=3 {
        windows::add_window(
            &mut state,
            WindowId(id),
            format!("BL2528-w{id}"),
            Rect {
                x: 40 * id as i32,
                y: 80,
                width: 400,
                height: 300,
            },
            format!("com.test.bl2528-{id}"),
        );
    }
    state
}

/// BL2528: pressing Super+3 (evdev keycode 4) must switch the active workspace to index 2.
#[test]
fn bl2528_super_3_switches_to_workspace_2() {
    let mut state = desk();
    // Ensure at least 4 workspaces exist (default is 4).
    assert!(state.pane.workspaces().len() >= 4);
    assert_eq!(state.pane.active_workspace(), 0);

    let seat = InputSeat::new_test(1920, 1080);
    let sup = KeyModifiers { super_key: true, ..KeyModifiers::default() };
    // Evdev keycode 4 = digit 3 → workspace index 2.
    seat.simulate_key_with_modifiers(4, sup, &mut state);
    assert_eq!(
        state.pane.active_workspace(),
        2,
        "BL2528: Super+3 must switch to workspace index 2"
    );
}

/// BL2528: pressing Super+Shift+3 (evdev keycode 4) must move the focused window to
/// workspace index 2 and focus must follow to another window on the active workspace.
#[test]
fn bl2528_super_shift_3_moves_window_and_focus_follows() {
    let mut state = desk();
    assert!(state.pane.workspaces().len() >= 3);

    windows::set_focus(&mut state, Some(WindowId(1)));
    assert_eq!(state.focused_window, Some(WindowId(1)));
    assert_eq!(windows::window_workspace(&state, WindowId(1)), 0);

    let seat = InputSeat::new_test(1920, 1080);
    let sup_shift = KeyModifiers { super_key: true, shift: true, ..KeyModifiers::default() };
    // Evdev keycode 4 = digit 3 → workspace index 2.
    seat.simulate_key_with_modifiers(4, sup_shift, &mut state);

    assert_eq!(
        windows::window_workspace(&state, WindowId(1)),
        2,
        "BL2528: Super+Shift+3 must move focused window to workspace index 2"
    );
    // The moved window is no longer on the active workspace (0), so it should not be focused.
    assert_ne!(
        state.focused_window,
        Some(WindowId(1)),
        "BL2528: moved window must lose focus when it leaves the active workspace"
    );
    // Another window on workspace 0 should now have focus.
    assert!(
        state.focused_window.is_some(),
        "BL2528: focus must follow to an eligible window on the active workspace"
    );
}

/// BL2528: Super+Shift+N with no focused window must be a no-op (no crash, no workspace change).
#[test]
fn bl2528_super_shift_n_without_focus_is_noop() {
    let mut state = desk();
    // Clear focus so nothing is focused.
    windows::set_focus(&mut state, None);
    assert!(state.focused_window.is_none());
    let before = state.pane.active_workspace();

    let seat = InputSeat::new_test(1920, 1080);
    let sup_shift = KeyModifiers { super_key: true, shift: true, ..KeyModifiers::default() };
    seat.simulate_key_with_modifiers(4, sup_shift, &mut state);

    assert_eq!(
        state.pane.active_workspace(),
        before,
        "BL2528: Super+Shift+N without focus must not change workspace"
    );
}
/// BL4006: Alt+F5 no longer toggles always-on-top (removed per WI-9; Ctrl+Super+T still works).
#[test]
fn bl4006_alt_f5_does_not_toggle_always_on_top() {
    let mut state = desk();
    windows::set_focus(&mut state, Some(WindowId(1)));
    let before = crate::windows::is_always_on_top(&state, WindowId(1));

    let seat = InputSeat::new_test(1920, 1080);
    let alt = KeyModifiers { alt: true, ..KeyModifiers::default() };
    // Evdev 63 = KEY_F5.
    seat.simulate_key_with_modifiers(63, alt, &mut state);

    assert_eq!(
        crate::windows::is_always_on_top(&state, WindowId(1)),
        before,
        "BL4006: Alt+F5 must NOT toggle always-on-top"
    );
}

/// BL4006: Win+B (Super+B, evdev 48) focuses the top bar / system tray.
#[test]
fn bl4006_win_b_focuses_top_bar() {
    use crate::input::CollectedEvent;
    let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
    let mut state = desk();
    windows::set_focus(&mut state, Some(WindowId(1)));

    let mut seat = InputSeat::new_test(1920, 1080);
    // Evdev 125 = KEY_LEFTMETA (Super), 48 = KEY_B.
    seat.handle_events(vec![key(125, true), key(48, true), key(48, false), key(125, false)], &mut state);

    assert!(
        state.pending_top_bar_keys,
        "BL4006: Win+B must set pending_top_bar_keys to focus the top bar"
    );
}

/// BL4006: Super+Space is no longer forwarded to the top bar (it remains the layout switcher).
#[test]
fn bl4006_super_space_does_not_focus_top_bar() {
    let mut state = desk();
    windows::set_focus(&mut state, Some(WindowId(1)));
    let mut seat = InputSeat::new_test(1920, 1080);
    seat.keymap.layouts = vec!["us".into(), "de".into()];

    let sup = KeyModifiers { super_key: true, ..KeyModifiers::default() };
    // Evdev 57 = KEY_SPACE.
    seat.simulate_key_with_modifiers(57, sup, &mut state);

    assert!(
        !state.pending_top_bar_keys,
        "BL4006: Super+Space must NOT forward to the top bar"
    );
    assert_eq!(
        state.pending_layout_request,
        Some(false),
        "BL4006: Super+Space must still trigger layout switch"
    );
}

