//! BL2374: Super+N opens the notification centre, which is the top bar's popover under the bell: the compositor hands the bar the keyboard
//! and the chord (as for Super+B) and no window sees it. Super+Shift+N stays the toast focus (BL2189).

use sankasi_compositor::input::{InputSeat, KeyModifiers};
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId};
use sankasi_compositor::windows;
use sankasi_shortcuts::SHORTCUTS;

fn state() -> CompositorState {
    let out = OutputConfig { name: "BL2374".to_string(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal };
    let mut s = CompositorState::new(out);
    sankasi_compositor::shell::add_shell_surface(&mut s, ShellSurfaceId(1), ShellKind::TopBar, Rect { x: 0, y: 0, width: 1920, height: 32 }, 10);
    windows::add_window(&mut s, WindowId(1), "Editor".into(), Rect { x: 100, y: 100, width: 800, height: 600 }, "com.test.editor".into());
    windows::set_focus(&mut s, Some(WindowId(1)));
    s
}

#[test]
fn bl2374_super_n_gives_the_bar_the_keyboard_and_the_chord() {
    let mut s = state();
    let seat = InputSeat::new_test(1920, 1080);
    let m = KeyModifiers { super_key: true, ctrl: false, alt: false, shift: false };
    let r = seat.simulate_key_with_modifiers(49, m, &mut s);
    assert!(format!("{r:?}").contains("WindowId(0)"), "the compositor claims the chord: {r:?}");
    assert!(s.pending_top_bar_keys, "the bar is handed the keyboard");
    let keys: Vec<(u32, bool)> = s.pending_key_events.iter().map(|e| (e.keycode, e.pressed)).collect();
    assert_eq!(keys, vec![(125, true), (49, true), (49, false)], "Super, then N, as the bar's key handler reads them");
    assert!(!s.pending_toast_focus, "and it is not the toast shortcut");
}

#[test]
fn bl2374_super_shift_n_is_still_the_toast_focus() {
    let mut s = state();
    let seat = InputSeat::new_test(1920, 1080);
    let m = KeyModifiers { super_key: true, ctrl: false, alt: false, shift: true };
    seat.simulate_key_with_modifiers(49, m, &mut s);
    assert!(s.pending_toast_focus && !s.pending_top_bar_keys);
}

#[test]
fn bl2374_the_shortcut_is_in_the_shared_table() {
    assert!(SHORTCUTS.iter().any(|e| e.chord == "Super+N" && e.action.contains("notification centre")));
}
