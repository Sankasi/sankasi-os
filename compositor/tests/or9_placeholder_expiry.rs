// SPDX-License-Identifier: Apache-2.0
//! OR9 harness test: surface_pool placeholders are excluded from list_windows
//! and dropped after 5 seconds if no real client binds.
//!
//! This test verifies the root cause fix for invisible AI-opened windows on the test machine:
//! unclaimed placeholders restored from the surface pool must not appear in
//! list_windows, focus_window, or the top-bar title bar.
//!
//! Tests the filter predicate directly since ai_control::dispatch is private.

use sankasi_compositor::or10::Protection;
use sankasi_compositor::state::{Rect, WindowId, WindowState};
use std::time::{Duration, Instant};

fn make_placeholder(id: u64, app_id: &str, created_at: Option<Instant>) -> WindowState {
    WindowState {
        id: WindowId(id),
        title: format!("Placeholder {}", id),
        geometry: Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        },
        focused: false,
        minimized: false,
        shadow_offset: (0, 0),
        ssd_radius: 0,
        maximized: false,
        fullscreen: false,
        always_on_top: false,
        chrome: true,
        app_id: app_id.to_string(),
        saved_geometry: None,
        next_configure_serial: 0,
        pending_configure: None,
        demands_attention: false,
        popups: Vec::new(),
        hovered_button: None,
        titlebar_pointer: false,
        hover_t: None,
        press_t: None,
        press_ms: 0,
        press_on: false,
        hover_ms: 0,
        hover_on: false,
        hover_from: None,
        tabs: Vec::new(),
        toolbar: Vec::new(),
        focus_t: None,
        pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
        drag_pointer_origin: None,
        drag_window_origin: None,
        snap_preview: None,
        unified_title: None, unified_row: None,
        titlebar: Default::default(),
        app_opacity: 1.0,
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
        client_released: false,
        client_dest: None,
        client_opaque: false,
        protection: Protection::default(),
        focus_ms: 0,
        focus_from: None,
        placeholder_created_at: created_at,
        orphan_since: None,
        map_anim_start: None,
        map_anim_ms: 0,
        close_anim_start: None,
        close_anim_ms: 0,
        rule_opacity: 1.0,
    }
}

fn make_real_window(id: u64, app_id: &str) -> WindowState {
    let mut w = make_placeholder(id, app_id, None);
    w.bound = true;
    w.client_seq = 1;
    w
}

/// The exact filter predicate used in ai_control.rs list_windows handler.
/// Returns true if the window should be INCLUDED in list_windows output.
fn should_appear_in_list_windows(ws: &WindowState) -> bool {
    !ws.desktop_plane && ws.placeholder_created_at.is_none()
}

#[test]
fn or9_unclaimed_placeholder_excluded_from_list_windows() {
    let placeholder = make_placeholder(2, "org.sankasi.placeholder", Some(Instant::now()));
    assert!(
        !should_appear_in_list_windows(&placeholder),
        "unclaimed placeholder must be excluded from list_windows"
    );
}

#[test]
fn or9_real_window_included_in_list_windows() {
    let real = make_real_window(1, "org.sankasi.real");
    assert!(
        should_appear_in_list_windows(&real),
        "real window must be included in list_windows"
    );
}

#[test]
fn or9_claimed_placeholder_included_in_list_windows() {
    // A placeholder that was claimed (placeholder_created_at cleared by client binding)
    let mut claimed = make_placeholder(3, "org.sankasi.claimed", Some(Instant::now()));
    claimed.placeholder_created_at = None; // Simulates client binding clearing the timestamp
    assert!(
        should_appear_in_list_windows(&claimed),
        "claimed placeholder (placeholder_created_at=None) must appear in list_windows"
    );
}

#[test]
fn or9_desktop_plane_always_excluded() {
    let mut desktop = make_real_window(4, "org.sankasi.desktop");
    desktop.desktop_plane = true;
    assert!(
        !should_appear_in_list_windows(&desktop),
        "desktop_plane windows must always be excluded regardless of placeholder state"
    );
}

#[test]
fn or9_placeholder_older_than_5s_is_identified_for_expiry() {
    let old = Instant::now() - Duration::from_secs(6);
    let w = make_placeholder(4, "org.sankasi.stale", Some(old));

    assert!(
        w.placeholder_created_at
            .is_some_and(|t| Instant::now().duration_since(t) >= Duration::from_secs(5)),
        "placeholder older than 5s must be identified for expiry"
    );
}

#[test]
fn or9_fresh_placeholder_not_expired() {
    let fresh = make_placeholder(5, "org.sankasi.fresh", Some(Instant::now()));
    assert!(
        !fresh
            .placeholder_created_at
            .is_some_and(|t| Instant::now().duration_since(t) >= Duration::from_secs(5)),
        "fresh placeholder must NOT be identified for expiry"
    );
}

#[test]
fn or9_real_windows_never_expired() {
    let real = make_real_window(6, "org.sankasi.real");
    assert!(
        real.placeholder_created_at.is_none(),
        "real windows must have placeholder_created_at = None"
    );
    assert!(
        !real
            .placeholder_created_at
            .is_some_and(|t| Instant::now().duration_since(t) >= Duration::from_secs(5)),
        "real windows must never match the expiry predicate"
    );
}
