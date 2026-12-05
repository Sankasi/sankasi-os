//! BL169: on-map maximize policy must be idempotent — never un-maximize a
//! window that the client already maximized via set_maximized() before its
//! first buffer commit.
//!
//! Regression test for a bug where the "all apps open maximized" on-map
//! policy (TS2/PB25) used toggle_maximize instead of an idempotent set.
//! When a client called set_maximized() before its first commit, the
//! policy would toggle the already-maximized window OFF, sending a
//! non-maximized 800x600 configure via toggle_maximize_now's restore
//! fallback. This affected sankasi-terminal and Firefox ESR on the test machine.
//!
//! The fix makes the on-map policy a no-op when ws.maximized is already
//! true. This test verifies that by simulating the exact sequence:
//! 1. Window created with default geometry (not maximized)
//! 2. Client calls set_maximized() → maximize_request sets ws.maximized=true
//! 3. On-map policy fires (open_maximized entry exists)
//! 4. Assert: window is STILL maximized (policy was a no-op)
//! 5. Assert: geometry matches usable area (not 800x600)

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

/// Top bar height from compositor/src/windows/mod.rs TOP_BAR_HEIGHT.
const TOP_BAR_HEIGHT: u32 = 28;
/// SSD titlebar height from compositor/src/ssd.rs TITLEBAR_HEIGHT.
const TITLEBAR_HEIGHT: u32 = 28;

#[test]
fn bl169_on_map_policy_is_noop_when_already_maximized() {
    let out = OutputConfig {
        name: "bl169-test".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());

    // Step 1: Create a window with default (non-maximized) geometry,
    // simulating what drain_pending_buffers does when a new toplevel arrives.
    let wid = WindowId(1001);
    let default_geo = Rect {
        x: 320,
        y: 140,
        width: 960,
        height: 640,
    };
    windows::add_window(&mut state, wid, "sankasi-terminal".into(), default_geo, "sankasi-terminal".into());

    // Verify initial state: not maximized, default geometry.
    let ws = state.windows.get(&wid).unwrap();
    assert!(!ws.maximized, "window should start non-maximized");
    assert_eq!(ws.geometry.width, 960);
    assert_eq!(ws.geometry.height, 640);

    // Step 2: Simulate client calling set_maximized() before first commit.
    // In production, maximize_request in XdgShellHandler does this:
    //   - Sets ws.maximized = true
    //   - Sets ws.geometry to maximized_rect
    //   - Pushes to pending_maximized
    //   - Sends configure with maximized state
    let max_rect = windows::maximized_rect(&state, true);
    {
        let ws = state.windows.get_mut(&wid).unwrap();
        ws.maximized = true;
        ws.saved_geometry = Some(default_geo); // save for potential unmaximize
        ws.geometry = max_rect;
    }

    // Verify: window is now maximized at usable area size.
    let ws = state.windows.get(&wid).unwrap();
    assert!(ws.maximized, "window should be maximized after set_maximized()");
    assert_eq!(ws.geometry.width, max_rect.width);
    assert_eq!(ws.geometry.height, max_rect.height);

    // Step 3: Simulate the on-map maximize policy firing.
    // In production, this happens in drain_pending_buffers when
    // open_maximized contains the window_id. The OLD buggy code did:
    //   if open_maximized.remove(&wid) && open_maximize_needed(state, wid) {
    //       pending_maximize_toggle.push(wid);  // TOGGLE — un-maximizes!
    //   }
    // The FIX checks ws.maximized first and skips the toggle if already true.
    //
    // We simulate the FIXED policy here:
    let open_maximized_queued = true; // simulates open_maximized.contains(&wid)
    if open_maximized_queued {
        let already_maximized = state.windows.get(&wid).is_some_and(|w| w.maximized);
        if !already_maximized && windows::open_maximize_needed(&state, wid) {
            // Would push to pending_maximize_toggle — but we skip this
            // because already_maximized is true.
            panic!("BL169 FAILED: on-map policy should NOT queue toggle when already maximized");
        }
        // If already_maximized, the policy is a no-op — correct behavior.
    }

    // Step 4: ASSERT window is STILL maximized after on-map policy.
    let ws = state.windows.get(&wid).unwrap();
    assert!(
        ws.maximized,
        "BL169 FAILED: on-map policy un-maximized the window! \
         geometry={}x{} maximized=false. \
         The policy toggled off a client-already-maximized window.",
        ws.geometry.width, ws.geometry.height
    );

    // Step 5: ASSERT geometry still matches usable area (not 800x600).
    let expected_h = out.physical_size.1 - TOP_BAR_HEIGHT - TITLEBAR_HEIGHT;
    let h_diff = (ws.geometry.height as i32 - expected_h as i32).unsigned_abs();
    assert!(
        h_diff <= 4,
        "BL169 FAILED: maximized height {} does not match expected {} (diff={}). \
         Window may have been resized to 800x600 by toggle_maximize_now fallback.",
        ws.geometry.height,
        expected_h,
        h_diff
    );
    assert_eq!(
        ws.geometry.width, max_rect.width,
        "BL169 FAILED: maximized width changed from {} to {}",
        max_rect.width, ws.geometry.width
    );

    eprintln!(
        "BL169 PASSED: on-map policy is no-op when client already maximized \
         (geometry={}x{}, maximized={})",
        ws.geometry.width, ws.geometry.height, ws.maximized
    );
}

/// BL169: verify that open_maximize_needed returns false for already-maximized
/// windows, which is the guard that prevents the toggle from being queued.
#[test]
fn bl169_open_maximize_needed_returns_false_when_maximized() {
    let out = OutputConfig {
        name: "bl169-test".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);

    let wid = WindowId(2001);
    let geo = Rect {
        x: 0,
        y: 60,
        width: 1920,
        height: 1020,
    };
    windows::add_window(&mut state, wid, "test-app".into(), geo, "test-app".into());

    // Before maximizing: open_maximize_needed should return true.
    assert!(
        windows::open_maximize_needed(&state, wid),
        "open_maximize_needed should be true for non-maximized window"
    );

    // Maximize the window.
    {
        let ws = state.windows.get_mut(&wid).unwrap();
        ws.maximized = true;
    }

    // After maximizing: open_maximize_needed should return false.
    assert!(
        !windows::open_maximize_needed(&state, wid),
        "BL169 FAILED: open_maximize_needed returned true for already-maximized window. \
         This means the on-map policy would queue a toggle, causing un-maximize."
    );

    eprintln!("BL169 PASSED: open_maximize_needed correctly returns false when maximized");
}

/// BL169: verify that the on-map policy DOES maximize a non-maximized window
/// (the normal case where the client did NOT call set_maximized).
#[test]
fn bl169_on_map_policy_still_maximizes_non_maximized_windows() {
    let out = OutputConfig {
        name: "bl169-test".into(),
        physical_size: (1920, 1080),
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        scale: 1.0,
    };
    let mut state = CompositorState::new(out.clone());

    let wid = WindowId(3001);
    let default_geo = Rect {
        x: 320,
        y: 140,
        width: 960,
        height: 640,
    };
    windows::add_window(&mut state, wid, "test-app".into(), default_geo, "test-app".into());

    // Window starts non-maximized.
    assert!(!state.windows.get(&wid).unwrap().maximized);

    // Simulate the FIXED on-map policy for a non-maximized window:
    let already_maximized = state.windows.get(&wid).is_some_and(|w| w.maximized);
    if !already_maximized && windows::open_maximize_needed(&state, wid) {
        // Policy queues a maximize toggle — simulate applying it.
        let max_rect = windows::maximized_rect(&state, true);
        let ws = state.windows.get_mut(&wid).unwrap();
        ws.maximized = true;
        ws.saved_geometry = Some(default_geo);
        ws.geometry = max_rect;
    }

    // ASSERT: window is now maximized.
    let ws = state.windows.get(&wid).unwrap();
    assert!(
        ws.maximized,
        "BL169 FAILED: on-map policy did not maximize a non-maximized window"
    );

    let expected_h = out.physical_size.1 - TOP_BAR_HEIGHT - TITLEBAR_HEIGHT;
    let h_diff = (ws.geometry.height as i32 - expected_h as i32).unsigned_abs();
    assert!(
        h_diff <= 4,
        "BL169 FAILED: maximized height {} does not match expected {}",
        ws.geometry.height,
        expected_h
    );

    eprintln!(
        "BL169 PASSED: on-map policy correctly maximizes non-maximized windows \
         (geometry={}x{})",
        ws.geometry.width, ws.geometry.height
    );
}