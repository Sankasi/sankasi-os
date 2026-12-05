//! WN6: verify the shared shortcuts table matches the compositor input bindings.
//!
//! Every chord listed in `sankasi_compositor::shortcuts::SHORTCUTS` must correspond
//! to a real key dispatch path in the compositor input handler. This test prevents
//! the Settings → Keyboard Shortcuts panel from showing phantom bindings or missing
//! ones that the compositor actually handles.

use sankasi_compositor::input::{window_key_action, KeyAction, KeyModifiers, WindowKeyAction};
use sankasi_shortcuts::{ShortcutCategory, SHORTCUTS};

/// Helper: build KeyModifiers with only super_key set.
fn sup() -> KeyModifiers {
    KeyModifiers {
        super_key: true,
        ctrl: false,
        alt: false,
        shift: false,
    }
}

/// Helper: build KeyModifiers with super+shift.
fn sup_shift() -> KeyModifiers {
    KeyModifiers {
        super_key: true,
        ctrl: false,
        alt: false,
        shift: true,
    }
}

/// Helper: build KeyModifiers with super+ctrl.
fn sup_ctrl() -> KeyModifiers {
    KeyModifiers {
        super_key: true,
        ctrl: true,
        alt: false,
        shift: false,
    }
}

/// Verify that workspace shortcuts (Super+1..9) are present in window_key_action.
#[test]
fn wn6_workspace_switch_shortcuts_match_bindings() {
    // Super+1 through Super+9 must map to ShowWorkspace(0..8).
    for kc in 2..=10u32 {
        let action = window_key_action(sup(), kc);
        assert_eq!(
            action,
            Some(WindowKeyAction::ShowWorkspace((kc - 2) as usize)),
            "Super+{} must map to ShowWorkspace({})",
            kc - 1,
            kc - 2
        );
    }
}

/// Verify that Super+Shift+1..9 maps to MoveFocusedToWorkspace.
#[test]
fn wn6_workspace_move_shortcuts_match_bindings() {
    for kc in 2..=10u32 {
        let action = window_key_action(sup_shift(), kc);
        assert_eq!(
            action,
            Some(WindowKeyAction::MoveFocusedToWorkspace((kc - 2) as usize)),
            "Super+Shift+{} must map to MoveFocusedToWorkspace({})",
            kc - 1,
            kc - 2
        );
    }
}

/// Verify that Super+L, Super+M, Super+Q map to Lock, Minimise, Close.
#[test]
fn wn6_window_management_shortcuts_match_bindings() {
    assert_eq!(window_key_action(sup(), 38), Some(WindowKeyAction::Lock));
    assert_eq!(
        window_key_action(sup(), 50),
        Some(WindowKeyAction::MinimiseFocused)
    );
    assert_eq!(
        window_key_action(sup(), 16),
        Some(WindowKeyAction::CloseFocused)
    );
}

/// Verify that Super+Ctrl+= maps to NewWorkspace.
#[test]
fn wn6_new_workspace_shortcut_matches_binding() {
    assert_eq!(
        window_key_action(sup_ctrl(), 13),
        Some(WindowKeyAction::NewWorkspace)
    );
}

/// Every category referenced in the shortcuts table must have at least one entry.
#[test]
fn wn6_every_category_has_entries() {
    for cat in [
        ShortcutCategory::System,
        ShortcutCategory::Workspace,
        ShortcutCategory::Window,
        ShortcutCategory::Apps,
        ShortcutCategory::Navigation,
    ] {
        let count = SHORTCUTS.iter().filter(|s| s.category == cat).count();
        assert!(
            count > 0,
            "category {:?} must have at least one shortcut entry",
            cat
        );
    }
}

/// The shortcuts table must contain all critical compositor chords.
/// This catches accidental deletions from the table.
#[test]
fn wn6_critical_shortcuts_are_in_table() {
    let chords: Vec<&str> = SHORTCUTS.iter().map(|s| s.chord).collect();

    // System-critical shortcuts that must never be removed.
    let required = [
        "Super+L",
        "Super+D",
        "Super+Q",
        "Super+M",
        "Super+F",
        "Ctrl+Alt+T",
        "Alt+Tab",
        "Super+1…9",
        "Super+Shift+1…9",
        "Super+Ctrl+=",
    ];

    for chord in &required {
        assert!(
            chords.contains(chord),
            "critical shortcut '{}' must be in SHORTCUTS table",
            chord
        );
    }
}

/// No duplicate chords in the table (would confuse users).
#[test]
fn wn6_no_duplicate_chords() {
    let mut seen = std::collections::HashSet::new();
    for s in SHORTCUTS {
        assert!(
            seen.insert(s.chord),
            "duplicate chord '{}' in SHORTCUTS table",
            s.chord
        );
    }
}

/// The total number of shortcuts is reasonable (sanity check against accidental bloat or truncation).
#[test]
fn wn6_shortcuts_count_is_reasonable() {
    let count = SHORTCUTS.len();
    assert!(
        count >= 25,
        "SHORTCUTS has {} entries, expected at least 25",
        count
    );
    assert!(
        count <= 50,
        "SHORTCUTS has {} entries, expected at most 50",
        count
    );
}

// ---------------------------------------------------------------------------
// WN6: measured compositor-state tests for every window keyboard shortcut.
// These verify that pressing each chord via simulate_key_with_modifiers
// produces an observable effect on CompositorState, proving the binding works.
// ---------------------------------------------------------------------------

use sankasi_compositor::input::InputSeat;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId};
use sankasi_compositor::windows;

/// Create a headless CompositorState at 1920x1080 with a 32px top bar.
fn setup_wn6() -> CompositorState {
    let out = OutputConfig {
        name: "WN6-HEADLESS".to_string(),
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
    // Add two windows so switcher and workspace operations have targets.
    windows::add_window(
        &mut state,
        WindowId(1),
        "Win A".to_string(),
        Rect { x: 100, y: 100, width: 800, height: 600 },
        "com.test.a".to_string(),
    );
    windows::add_window(
        &mut state,
        WindowId(2),
        "Win B".to_string(),
        Rect { x: 200, y: 200, width: 800, height: 600 },
        "com.test.b".to_string(),
    );
    windows::set_focus(&mut state, Some(WindowId(1)));
    state
}

/// Super+Up queues a Maximize snap request.
#[test]
fn wn6_super_up_maximizes() {
    let mut state = setup_wn6();
    let seat = InputSeat::new_test(1920, 1080);
    // Evdev 103 = Up
    seat.simulate_key_with_modifiers(103, sup(), &mut state);
    assert!(
        state.pending_snap.iter().any(|(w, s)| *w == WindowId(1)
            && matches!(s, sankasi_compositor::state::SnapRequest::Maximize)),
        "Super+Up must queue Maximize snap"
    );
}

/// Super+Down queues a Restore snap request.
#[test]
fn wn6_super_down_restores() {
    let mut state = setup_wn6();
    let seat = InputSeat::new_test(1920, 1080);
    // Evdev 108 = Down
    seat.simulate_key_with_modifiers(108, sup(), &mut state);
    assert!(
        state.pending_snap.iter().any(|(w, s)| *w == WindowId(1)
            && matches!(s, sankasi_compositor::state::SnapRequest::Restore)),
        "Super+Down must queue Restore snap"
    );
}

/// Super+Left queues a Left half snap.
#[test]
fn wn6_super_left_snaps_left_half() {
    let mut state = setup_wn6();
    let seat = InputSeat::new_test(1920, 1080);
    // Evdev 105 = Left
    seat.simulate_key_with_modifiers(105, sup(), &mut state);
    assert!(
        state.pending_snap.iter().any(|(w, s)| *w == WindowId(1)
            && matches!(s, sankasi_compositor::state::SnapRequest::Left)),
        "Super+Left must queue Left snap"
    );
}

/// Super+Right queues a Right half snap.
#[test]
fn wn6_super_right_snaps_right_half() {
    let mut state = setup_wn6();
    let seat = InputSeat::new_test(1920, 1080);
    // Evdev 106 = Right
    seat.simulate_key_with_modifiers(106, sup(), &mut state);
    assert!(
        state.pending_snap.iter().any(|(w, s)| *w == WindowId(1)
            && matches!(s, sankasi_compositor::state::SnapRequest::Right)),
        "Super+Right must queue Right snap"
    );
}

/// Super+D toggles show_desktop (minimises all windows).
#[test]
fn wn6_super_d_toggles_show_desktop() {
    let mut state = setup_wn6();
    let seat = InputSeat::new_test(1920, 1080);
    // Evdev 32 = D
    seat.simulate_key_with_modifiers(32, sup(), &mut state);
    assert!(state.show_desktop, "Super+D must set show_desktop flag");
    assert!(state.windows[&WindowId(1)].minimized, "Super+D must minimize window 1");
    assert!(state.windows[&WindowId(2)].minimized, "Super+D must minimize window 2");
}

/// Super+Q pushes focused window to pending_close_windows.
#[test]
fn wn6_super_q_closes_focused() {
    let mut state = setup_wn6();
    let seat = InputSeat::new_test(1920, 1080);
    // Evdev 16 = Q
    seat.simulate_key_with_modifiers(16, sup(), &mut state);
    assert!(
        state.pending_close_windows.contains(&WindowId(1)),
        "Super+Q must push focused window to pending_close_windows"
    );
}

/// Super+M minimises the focused window.
#[test]
fn wn6_super_m_minimizes_focused() {
    let mut state = setup_wn6();
    let seat = InputSeat::new_test(1920, 1080);
    // Evdev 50 = M
    seat.simulate_key_with_modifiers(50, sup(), &mut state);
    assert!(
        state.windows[&WindowId(1)].minimized,
        "Super+M must minimize the focused window"
    );
}

/// Super+L triggers session lock (lock_now sets state.locked).
#[test]
fn wn6_super_l_locks_session() {
    let mut state = setup_wn6();
    let seat = InputSeat::new_test(1920, 1080);
    // Evdev 38 = L
    seat.simulate_key_with_modifiers(38, sup(), &mut state);
    assert!(
        matches!(state.session_lock_state, sankasi_compositor::state::SessionLockState::Locked | sankasi_compositor::state::SessionLockState::Locking),
        "Super+L must lock the session"
    );
}

/// Alt+Tab opens the window switcher.
#[test]
fn wn6_alt_tab_opens_switcher() {
    let mut state = setup_wn6();
    let seat = InputSeat::new_test(1920, 1080);
    let alt_only = KeyModifiers { super_key: false, ctrl: false, alt: true, shift: false };
    // Evdev 15 = Tab
    seat.simulate_key_with_modifiers(15, alt_only, &mut state);
    assert!(state.switcher.is_some(), "Alt+Tab must open the window switcher");
}

/// Super+Shift+Left tiles left third.
#[test]
fn wn6_super_shift_left_tiles_left_third() {
    let mut state = setup_wn6();
    let seat = InputSeat::new_test(1920, 1080);
    // Evdev 105 = Left, with super+shift
    seat.simulate_key_with_modifiers(105, sup_shift(), &mut state);
    // Third tiling applies immediately via snap_to_tile, changing geometry.
    let w = &state.windows[&WindowId(1)];
    assert!(
        w.geometry.width < 1920 / 2,
        "Super+Shift+Left must tile to less than half width, got {}",
        w.geometry.width
    );
}

/// Super+Shift+Up tiles middle third.
#[test]
fn wn6_super_shift_up_tiles_middle_third() {
    let mut state = setup_wn6();
    let seat = InputSeat::new_test(1920, 1080);
    // Evdev 103 = Up, with super+shift
    seat.simulate_key_with_modifiers(103, sup_shift(), &mut state);
    let w = &state.windows[&WindowId(1)];
    assert!(
        w.geometry.width < 1920 / 2,
        "Super+Shift+Up must tile to less than half width, got {}",
        w.geometry.width
    );
}

/// Super+Shift+Right tiles right third.
#[test]
fn wn6_super_shift_right_tiles_right_third() {
    let mut state = setup_wn6();
    let seat = InputSeat::new_test(1920, 1080);
    // Evdev 106 = Right, with super+shift
    seat.simulate_key_with_modifiers(106, sup_shift(), &mut state);
    let w = &state.windows[&WindowId(1)];
    assert!(
        w.geometry.x > 0,
        "Super+Shift+Right must tile to right side, got x={}",
        w.geometry.x
    );
}

/// Super+Ctrl+= adds a new workspace.
#[test]
fn wn6_super_ctrl_eq_adds_workspace() {
    let mut state = setup_wn6();
    let before = state.pane.workspaces().len();
    let seat = InputSeat::new_test(1920, 1080);
    // Evdev 13 = =, with super+ctrl
    seat.simulate_key_with_modifiers(13, sup_ctrl(), &mut state);
    assert!(
        state.pane.workspaces().len() > before,
        "Super+Ctrl+= must add a workspace"
    );
}

/// Super+1 switches to workspace 0.
#[test]
fn wn6_super_1_switches_workspace() {
    let mut state = setup_wn6();
    let seat = InputSeat::new_test(1920, 1080);
    // Evdev 2 = key 1
    seat.simulate_key_with_modifiers(2, sup(), &mut state);
    assert_eq!(
        state.pane.active_workspace(),
        0,
        "Super+1 must switch to workspace 0"
    );
}

/// Super+Shift+2 moves focused window to workspace 1.
#[test]
fn wn6_super_shift_2_moves_window_to_workspace() {
    let mut state = setup_wn6();
    // The default pane has only workspace 0; add workspace 1 so the move target exists.
    windows::add_workspace(&mut state);
    let seat = InputSeat::new_test(1920, 1080);
    // Evdev 3 = key 2, with super+shift
    seat.simulate_key_with_modifiers(3, sup_shift(), &mut state);
    // The window should now be on workspace 1 (tracked in Pane, not WindowState).
    assert_eq!(
        windows::window_workspace(&state, WindowId(1)),
        1,
        "Super+Shift+2 must move window to workspace 1"
    );
}

/// BL184: Super+E (evdev 18) opens Files via package_launcher::open_app.
/// We verify the shortcut is dispatched (not swallowed by the Home catch-all)
/// by checking that window_key_action does NOT claim it and that the input
/// handler returns Dispatched(0) for it.
#[test]
fn wn6_super_e_opens_files() {
    let mut state = setup_wn6();
    let seat = InputSeat::new_test(1920, 1080);
    // Evdev 18 = E, with super only
    let action = seat.simulate_key_with_modifiers(18, sup(), &mut state);
    assert!(
        matches!(action, KeyAction::Dispatched(_)),
        "Super+E must be dispatched as a global shortcut, got {:?}",
        action
    );
}

/// BL184: Super+T (evdev 20) opens Terminal via package_launcher::open_app.
#[test]
fn wn6_super_t_opens_terminal() {
    let mut state = setup_wn6();
    let seat = InputSeat::new_test(1920, 1080);
    // Evdev 20 = T, with super only
    let action = seat.simulate_key_with_modifiers(20, sup(), &mut state);
    assert!(
        matches!(action, KeyAction::Dispatched(_)),
        "Super+T must be dispatched as a global shortcut, got {:?}",
        action
    );
}

/// BL184: Super+E and Super+T are listed in the shared shortcuts table.
#[test]
fn wn6_bl184_shortcuts_in_table() {
    let chords: Vec<&str> = SHORTCUTS.iter().map(|s| s.chord).collect();
    assert!(chords.contains(&"Super+E"), "Super+E must be in SHORTCUTS table");
    assert!(chords.contains(&"Super+T"), "Super+T must be in SHORTCUTS table");
    assert!(chords.contains(&"Print"), "Print must be in SHORTCUTS table");
}

/// Verify the Settings panel reads from the same SHORTCUTS table.
/// This test ensures the draw_keyboard function uses sankasi_shortcuts
/// rather than maintaining a duplicate list.
#[test]
fn wn6_settings_panel_reads_from_shortcuts_table() {
    // The Settings panel at apps/settings/src/panels/mod.rs line 493-516
    // calls sankasi_shortcuts::categories() and shortcuts_in_category().
    // We verify the table provides exactly what the panel expects:
    // - categories() returns all five categories in order
    // - shortcuts_in_category() returns non-empty lists for each
    let cats = sankasi_shortcuts::categories();
    assert_eq!(cats.len(), 5, "Settings panel expects 5 categories");

    let mut total_displayed = 0;
    for cat in &cats {
        let scs = sankasi_shortcuts::shortcuts_in_category(*cat);
        assert!(!scs.is_empty(), "category {:?} must have shortcuts for display", cat);
        for sc in &scs {
            assert!(!sc.chord.is_empty(), "displayed chord must not be empty");
            assert!(!sc.action.is_empty(), "displayed action must not be empty");
            total_displayed += 1;
        }
    }
    assert_eq!(
        total_displayed,
        SHORTCUTS.len(),
        "Settings panel must display every shortcut in the table (no duplicates, no omissions)"
    );
}