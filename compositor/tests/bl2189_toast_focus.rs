//! BL2189: Super+Shift+N is the documented shortcut that focuses the newest notification toast. The compositor claims the chord (no
//! client sees it), asks for the toast surface's keyboard and writes the request the notification daemon reads.

use sankasi_compositor::input::{InputSeat, KeyModifiers};
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId};
use sankasi_compositor::windows;
use sankasi_shortcuts::SHORTCUTS;

fn state() -> CompositorState {
    let out = OutputConfig {
        name: "BL2189".to_string(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut s = CompositorState::new(out);
    sankasi_compositor::shell::add_shell_surface(&mut s, ShellSurfaceId(1), ShellKind::TopBar, Rect { x: 0, y: 0, width: 1920, height: 32 }, 10);
    windows::add_window(&mut s, WindowId(1), "Editor".into(), Rect { x: 100, y: 100, width: 800, height: 600 }, "com.test.editor".into());
    windows::set_focus(&mut s, Some(WindowId(1)));
    s
}

#[test]
fn bl2189_super_shift_n_asks_for_the_newest_toast_and_no_window_sees_it() {
    let mut s = state();
    let seat = InputSeat::new_test(1920, 1080);
    let m = KeyModifiers { super_key: true, ctrl: false, alt: false, shift: true };
    let r = seat.simulate_key_with_modifiers(49, m, &mut s);
    assert!(s.pending_toast_focus, "the toast keyboard is asked for");
    assert!(format!("{r:?}").contains("WindowId(0)"), "the compositor claims the chord: {r:?}");
    assert_eq!(s.focused_window, Some(WindowId(1)), "the window keeps its place until the toast surface has the keys");
    assert!(!s.pending_top_bar_keys && !s.pending_ondemand_focus, "and no other surface is asked");
}

#[test]
fn bl2189_the_shortcut_is_documented_in_the_shared_table() {
    assert!(SHORTCUTS.iter().any(|e| e.chord == "Super+Shift+N" && e.action.contains("notification")));
}

#[test]
fn bl2189_the_request_the_daemon_reads_is_written_under_the_runtime_dir() {
    let dir = std::env::temp_dir().join(format!("bl2189-{}", std::process::id()));
    sankasi_compositor::input::write_toast_focus_request(&dir).unwrap();
    assert!(dir.join("sankasi/toast-focus").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
