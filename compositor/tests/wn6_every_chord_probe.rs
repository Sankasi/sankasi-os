//! WN6: every chord in the shared shortcuts table does something in the compositor.
//!
//! The table (`crates/sankasi-shortcuts`) is what Settings lists. For each of its chords
//! (ranges like Super+1…9 expanded) this test presses the chord through the compositor's
//! key path in a fresh headless state and requires that the compositor handled it: either
//! the state changed (focus, workspace, snap/close queues, switcher, minimised flags,
//! geometry, show-desktop ...) or the compositor claimed the key itself (it returns
//! `Dispatched(WindowId(0))`, the "no client" marker, instead of passing it to the focused
//! window). A listed chord that is neither is a phantom binding and fails the test by name.

use sankasi_compositor::input::{InputSeat, KeyAction, KeyModifiers};
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId};
use sankasi_compositor::windows;
use sankasi_shortcuts::{evdev_code, expand_chord, parse_chord, SHORTCUTS};

fn setup() -> CompositorState {
    let out = OutputConfig {
        name: "WN6-PROBE".to_string(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);
    sankasi_compositor::shell::add_shell_surface(
        &mut state,
        ShellSurfaceId(1),
        ShellKind::TopBar,
        Rect { x: 0, y: 0, width: 1920, height: 32 },
        10,
    );
    windows::add_window(&mut state, WindowId(1), "Win A".into(), Rect { x: 100, y: 100, width: 800, height: 600 }, "com.test.a".into());
    windows::add_window(&mut state, WindowId(2), "Win B".into(), Rect { x: 200, y: 200, width: 800, height: 600 }, "com.test.b".into());
    windows::add_workspace(&mut state);
    windows::set_focus(&mut state, Some(WindowId(1)));
    state
}

/// Everything a chord can visibly change, as one comparable value.
fn fingerprint(s: &CompositorState) -> String {
    let mut wins: Vec<_> = s.windows.iter().map(|(id, w)| (id.0, w.geometry.x, w.geometry.y, w.geometry.width, w.geometry.height, w.minimized)).collect();
    wins.sort();
    format!(
        "{:?}|ws={}/{}|focus={:?}|snap={}|close={}|max={}|sw={}|tl={}|app={:?}|tb={}|pkg={}|sd={}|shot={}|tab={:?}|odf={}|picker={:?}|cfg={}|menu={}|tabs={:?}",
        wins,
        s.pane.active_workspace(),
        s.pane.workspaces().len(),
        s.focused_window,
        s.pending_snap.len(),
        s.pending_close_windows.len(),
        s.pending_maximize_toggle.len(),
        s.switcher.is_some(),
        s.pending_terminal_launch,
        s.pending_app_launch,
        s.pending_top_bar_keys,
        s.last_package_toggle.is_some(),
        s.show_desktop,
        s.pending_screenshot,
        s.pending_new_tab_app,
        s.pending_ondemand_focus,
        s.tile_picker,
        s.pending_toolbar_activations.len(),
        s.toolbar_menu.is_some(),
        s.pane.tab_groups().groups().iter().map(|g| (g.active, g.members.len())).collect::<Vec<_>>(),
    )
}

/// Put the state in the situation the chord acts on: nine workspaces; two tabbed windows for the
/// tab keys; a toolbar on the focused window for Super+Alt+N; the window on workspace 2 for Super+Shift+1.
fn prepare(state: &mut CompositorState, chord: &str) {
    for _ in 0..8 {
        windows::add_workspace(state);
    }
    if chord.contains("Tab") && chord != "Alt+Tab" && chord != "Alt+Shift+Tab" && chord != "Super+Tab" || chord == "Ctrl+T" || chord == "Super+Shift+U" || chord.starts_with("Super+Ctrl+Pg") {
        windows::tab_windows(state, WindowId(1), WindowId(2));
        windows::set_focus(state, Some(WindowId(1)));
    }
    if chord.starts_with("Super+Alt+") {
        use sankasi_pane::toolbar::Action;
        state.windows.get_mut(&WindowId(1)).unwrap().toolbar =
            (0..9).map(|i| Action::sanitised(10 + i, &format!("Action {i}"), "", 0).unwrap()).collect();
    }
    if chord == "Super+Shift+1" {
        windows::move_window_to_workspace(state, WindowId(1), 1);
        windows::switch_workspace(state, 1);
        windows::set_focus(state, Some(WindowId(1)));
    }
}

/// Chords whose effect needs the live session, not a headless state; each says what the
/// real-input the test machine check (`tools/pc3/check-wn6-shortcuts.sh`) asserts instead.
fn exempt(chord: &str) -> Option<&'static str> {
    Some(match chord {
        "Super+L" => "locks the session (the test machine check: not pressed, it would lock the screen it runs on; covered by wn6_super_l_locks_session)",
        "Ctrl+Alt+T" => "handled in the live key path (input/mod.rs, 'Ctrl+Alt+T: launch the Terminal') which this headless seat does not run (the test machine check: a new Terminal window appears)",
        "Ctrl+T" | "Ctrl+Tab" => "handled in the live key path (input/mod.rs 'Ctrl+T / Ctrl+Tab' for a Chat or tabbed window), not the headless seat (the test machine check: not asserted, needs a tabbed window)",
        "Print" => "capture bar (the test machine check: a new screenshot or the capture UI appears)",
        _ => return None,
    })
}

#[test]
fn wn6_every_table_chord_is_handled_by_the_compositor() {
    let seat = InputSeat::new_test(1920, 1080);
    let mut phantom = Vec::new();
    let mut checked = 0;
    for sc in SHORTCUTS {
        for chord in expand_chord(sc.chord) {
            let Some(c) = parse_chord(&chord) else { continue };
            if exempt(&chord).is_some() {
                continue;
            }
            let code = evdev_code(&c.key).unwrap_or_else(|| panic!("no evdev code for {chord}"));
            let mods = KeyModifiers { super_key: c.super_key, ctrl: c.ctrl, alt: c.alt, shift: c.shift };
            let mut state = setup();
            prepare(&mut state, &chord);
            let before = fingerprint(&state);
            let r = seat.simulate_key_with_modifiers(code, mods, &mut state);
            let changed = fingerprint(&state) != before;
            let claimed = matches!(r, KeyAction::Dispatched(WindowId(0))) || matches!(r, KeyAction::LauncherToggled(_)) || matches!(r, KeyAction::WindowClosed(_));
            if !changed && !claimed {
                phantom.push(format!("{chord} ({})", sc.action));
            }
            checked += 1;
        }
    }
    assert!(checked >= 40, "only {checked} chords exercised");
    assert!(
        phantom.is_empty(),
        "chords listed in Settings that the compositor does not handle: {phantom:?}"
    );
}
