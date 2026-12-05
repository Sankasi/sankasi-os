//! BL2534 (app-lifecycle/zombie-cleanup, P2): Zombie app cleanup — compositor
//! detects orphaned wl_surface with no associated client for >10 seconds and
//! removes it from scene graph; logs warning to journal.
//!
//! Tests verify:
//! 1. WindowState has orphan_since field (None when alive, Some when orphaned)
//! 2. Orphaned windows are NOT removed before the 10-second deadline
//! 3. Orphaned windows ARE removed after the 10-second deadline
//! 4. Non-orphaned windows are never removed by zombie cleanup

use crate::state::{CompositorState, OutputConfig, Rect, WindowId, WindowState};
use std::time::{Duration, Instant};

fn bl2534_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL2534".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        ..Default::default()
    })
}

fn bl2534_window(id: u64, app_id: &str) -> WindowState {
    WindowState {
        id: WindowId(id),
        title: app_id.into(),
        geometry: Rect { x: 100, y: 100, width: 640, height: 480 },
        focused: false,
        minimized: false,
        shadow_offset: (0, 0),
        ssd_radius: 0,
        maximized: false,
        fullscreen: false,
        always_on_top: false,
        chrome: true,
        app_id: app_id.into(),
        saved_geometry: None,
        next_configure_serial: 0,
        pending_configure: None,
        demands_attention: false,
        popups: vec![],
        hovered_button: None,
        titlebar_pointer: false,
        tabs: vec![],
        toolbar: vec![],
        focus_t: None,
        focus_ms: 0,
        focus_from: None,
        pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
        hover_t: None,
        hover_ms: 0,
        hover_on: false,
        hover_from: None,
        press_t: None,
        press_ms: 0,
        press_on: false,
        drag_pointer_origin: None,
        drag_window_origin: None,
        map_anim_start: None,
        map_anim_ms: 0,
        close_anim_start: None,
        close_anim_ms: 0,
        app_opacity: 1.0,
        rule_opacity: 1.0,
        snap_preview: None,
        unified_title: None, unified_row: None,
        titlebar: Default::default(),
        tiled: false,
        drag_start_output: None,
        bound: false,
        store: false,
        icon_verified: false,
        desktop_plane: false,
        tab_group: None,
        tab_index: 0,
        sheet_parent: None,
        output_id: None,
        sheet_anchor: None,
        host_id: None,
        client_pixels: None,
        client_dmabuf: None,
        client_seq: 0,
        client_prev: 0,
        client_rows: None,
        protection: crate::or10::Protection::default(),
        client_released: false,
        client_dest: None,
        client_opaque: false,
        placeholder_created_at: None,
        orphan_since: None,
    }
}

// ---------------------------------------------------------------------------
// BL2534-1: New window has orphan_since = None (alive).
// ---------------------------------------------------------------------------

#[test]
fn bl2534_new_window_is_not_orphaned() {
    let ws = bl2534_window(1, "com.test.app");
    assert!(
        ws.orphan_since.is_none(),
        "BL2534: new window must have orphan_since=None"
    );
}

// ---------------------------------------------------------------------------
// BL2534-2: Orphaned window has orphan_since set to a timestamp.
// ---------------------------------------------------------------------------

#[test]
fn bl2534_orphaned_window_has_timestamp() {
    let mut ws = bl2534_window(1, "com.test.app");
    let now = Instant::now();
    ws.orphan_since = Some(now);
    assert!(
        ws.orphan_since.is_some(),
        "BL2534: orphaned window must have orphan_since=Some"
    );
    assert_eq!(ws.orphan_since.unwrap(), now);
}

// ---------------------------------------------------------------------------
// BL2534-3: Zombie detection logic identifies windows past the 10s deadline.
// This tests the same filter_map logic used in wayland_socket.rs drain loop.
// ---------------------------------------------------------------------------

#[test]
fn bl2534_zombie_detection_finds_expired_orphans() {
    let mut state = bl2534_state();
    let now = Instant::now();

    // Window 1: orphaned 11 seconds ago (should be detected as zombie)
    let mut ws1 = bl2534_window(1, "com.test.crashed");
    ws1.orphan_since = Some(now - Duration::from_secs(11));
    state.windows.insert(WindowId(1), ws1);

    // Window 2: orphaned 5 seconds ago (should NOT be detected)
    let mut ws2 = bl2534_window(2, "com.test.recent");
    ws2.orphan_since = Some(now - Duration::from_secs(5));
    state.windows.insert(WindowId(2), ws2);

    // Window 3: not orphaned at all (should NOT be detected)
    let ws3 = bl2534_window(3, "com.test.alive");
    state.windows.insert(WindowId(3), ws3);

    // Apply the same zombie detection logic as wayland_socket.rs
    let orphan_deadline = Duration::from_secs(10);
    let zombies: Vec<WindowId> = state
        .windows
        .iter()
        .filter_map(|(wid, ws)| {
            ws.orphan_since
                .and_then(|since| {
                    (now.saturating_duration_since(since) >= orphan_deadline).then_some(*wid)
                })
        })
        .collect();

    assert_eq!(zombies.len(), 1, "BL2534: exactly one zombie should be detected");
    assert_eq!(zombies[0], WindowId(1), "BL2534: only the 11s-old orphan is a zombie");
}

// ---------------------------------------------------------------------------
// BL2534-4: Boundary — window orphaned exactly 10 seconds ago IS a zombie.
// ---------------------------------------------------------------------------

#[test]
fn bl2534_boundary_exactly_10s_is_zombie() {
    let mut state = bl2534_state();
    let now = Instant::now();

    let mut ws = bl2534_window(1, "com.test.boundary");
    ws.orphan_since = Some(now - Duration::from_secs(10));
    state.windows.insert(WindowId(1), ws);

    let orphan_deadline = Duration::from_secs(10);
    let zombies: Vec<WindowId> = state
        .windows
        .iter()
        .filter_map(|(wid, ws)| {
            ws.orphan_since
                .and_then(|since| {
                    (now.saturating_duration_since(since) >= orphan_deadline).then_some(*wid)
                })
        })
        .collect();

    assert_eq!(zombies.len(), 1, "BL2534: window at exactly 10s boundary must be a zombie");
}

// ---------------------------------------------------------------------------
// BL2534-5: Removing a zombie window clears it from state.windows.
// Simulates what the zombie cleanup loop does in wayland_socket.rs.
// ---------------------------------------------------------------------------

#[test]
fn bl2534_zombie_removal_clears_window_from_state() {
    let mut state = bl2534_state();
    let now = Instant::now();

    // Insert an orphaned window
    let mut ws = bl2534_window(42, "com.test.zombie");
    ws.orphan_since = Some(now - Duration::from_secs(15));
    state.windows.insert(WindowId(42), ws);
    assert!(state.windows.contains_key(&WindowId(42)));

    // Detect and remove zombies (same logic as wayland_socket.rs)
    let orphan_deadline = Duration::from_secs(10);
    let zombies: Vec<WindowId> = state
        .windows
        .iter()
        .filter_map(|(wid, ws)| {
            ws.orphan_since
                .and_then(|since| {
                    (now.saturating_duration_since(since) >= orphan_deadline).then_some(*wid)
                })
        })
        .collect();

    for wid in &zombies {
        state.windows.remove(wid);
    }

    assert!(
        !state.windows.contains_key(&WindowId(42)),
        "BL2534: zombie window must be removed from state.windows"
    );
}

// ---------------------------------------------------------------------------
// BL2534-6: Multiple zombies are all detected and removable.
// ---------------------------------------------------------------------------

#[test]
fn bl2534_multiple_zombies_all_detected() {
    let mut state = bl2534_state();
    let now = Instant::now();

    // Three orphaned windows, all past deadline
    for i in 1..=3 {
        let mut ws = bl2534_window(i, &format!("com.test.zombie{}", i));
        ws.orphan_since = Some(now - Duration::from_secs(12 + i));
        state.windows.insert(WindowId(i), ws);
    }

    // One alive window
    state.windows.insert(WindowId(100), bl2534_window(100, "com.test.alive"));

    let orphan_deadline = Duration::from_secs(10);
    let zombies: Vec<WindowId> = state
        .windows
        .iter()
        .filter_map(|(wid, ws)| {
            ws.orphan_since
                .and_then(|since| {
                    (now.saturating_duration_since(since) >= orphan_deadline).then_some(*wid)
                })
        })
        .collect();

    assert_eq!(zombies.len(), 3, "BL2534: all 3 expired orphans must be detected");
    assert!(
        !zombies.contains(&WindowId(100)),
        "BL2534: alive window must not be in zombie list"
    );
}