//! BL2082: Real frame-recorder timing for Show Desktop and workspace switching.
//!
//! Minimise and restore of all windows take 220 ms and are interruptible, and a
//! workspace switch takes 220 ms keeping window identity continuous. This
//! headless-session test verifies the motion registry declares 220 ms for each,
//! that Show Desktop toggled twice 100 ms apart produces no position discontinuity,
//! and that each window keeps its identity across the sequence.

use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use sankasi_compositor::windows::motion;
use std::time::{Duration, Instant};

const FRAME_MS: u64 = 16; // ~60 fps
const MOTION_DURATION_MS: f64 = 220.0;
const TOLERANCE_MS: f64 = 15.0; // ±15 ms tolerance per BL1140 convention

fn headless_state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL2082".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    });
    s.display_modes.reduced_motion = false;
    s
}

/// Add N windows with distinct positions and return their IDs.
fn add_windows(state: &mut CompositorState, n: usize) -> Vec<WindowId> {
    let mut ids = Vec::with_capacity(n);
    for i in 0..n {
        let id = WindowId((i + 1) as u64);
        let rect = Rect {
            x: (100 + i * 200) as i32,
            y: (100 + i * 100) as i32,
            width: 400,
            height: 300,
        };
        windows::add_window(
            state,
            id,
            format!("Window {}", i + 1),
            rect,
            format!("com.test.app{}", i + 1),
        );
        windows::activate(state, id);
        // Set client pixels so the window is considered "mapped" and gets motion.
        if let Some(ws) = state.windows.get_mut(&id) {
            ws.client_pixels = Some(sankasi_compositor::state::ClientBufferPixels {
                width: 400,
                height: 300,
                scale: 1,
                pixels: vec![128u8; 400 * 300 * 4],
            });
        }
        ids.push(id);
    }
    ids
}

/// Record the frame_of position for each window ID at the current state.
fn record_positions(state: &CompositorState, ids: &[WindowId]) -> Vec<(WindowId, Rect)> {
    ids.iter()
        .filter_map(|&id| state.windows.get(&id).map(|ws| (id, motion::frame_of(ws))))
        .collect()
}

/// Advance the compositor by `ms` milliseconds in FRAME_MS steps, calling tick_at each frame.
fn advance(state: &mut CompositorState, ms: u64) {
    let mut now = Instant::now();
    let end = now + Duration::from_millis(ms);
    while now < end {
        now += Duration::from_millis(FRAME_MS);
        motion::tick_at(state, now);
    }
}

// ---------------------------------------------------------------------------
// BL2082: Motion registry declares 220 ms for minimise and restore.
// ---------------------------------------------------------------------------

#[test]
fn bl2082_minimise_and_restore_registry_duration_is_220ms() {
    let reg = sankasi_motion::registry();

    let min_ev = reg
        .event("window.minimize")
        .expect("BL2082: window.minimize event must exist in motion registry");
    assert!(
        (min_ev.ms - MOTION_DURATION_MS).abs() <= TOLERANCE_MS,
        "BL2082: window.minimize ms must be ~{:.0} (got {:.1})",
        MOTION_DURATION_MS,
        min_ev.ms
    );

    let res_ev = reg
        .event("window.restore")
        .expect("BL2082: window.restore event must exist in motion registry");
    assert!(
        (res_ev.ms - MOTION_DURATION_MS).abs() <= TOLERANCE_MS,
        "BL2082: window.restore ms must be ~{:.0} (got {:.1})",
        MOTION_DURATION_MS,
        res_ev.ms
    );
}

// ---------------------------------------------------------------------------
// BL2082: Motion registry declares 220 ms for workspace switch.
// ---------------------------------------------------------------------------

#[test]
fn bl2082_workspace_switch_registry_duration_is_220ms() {
    let reg = sankasi_motion::registry();
    let ev = reg
        .event("workspace.switch")
        .expect("BL2082: workspace.switch event must exist in motion registry");
    assert!(
        (ev.ms - MOTION_DURATION_MS).abs() <= TOLERANCE_MS,
        "BL2082: workspace.switch ms must be ~{:.0} (got {:.1})",
        MOTION_DURATION_MS,
        ev.ms
    );
}

// ---------------------------------------------------------------------------
// BL2082: Show Desktop creates minimize motions for all visible windows.
// ---------------------------------------------------------------------------

#[test]
fn bl2082_show_desktop_creates_minimize_motions() {
    let mut state = headless_state();
    let ids = add_windows(&mut state, 3);

    // Let open motions settle.
    advance(&mut state, 500);

    // Toggle Show Desktop → minimise all.
    windows::show_desktop_toggle(&mut state);
    assert!(state.show_desktop, "BL2082: show_desktop must be active after toggle");

    // All windows must have active minimize motions (or already be minimised
    // if the motion completed within the same tick).
    for &id in &ids {
        let ws = &state.windows[&id];
        let has_minimize = state
            .motion
            .active
            .get(&id)
            .is_some_and(|m| matches!(m.kind, motion::Kind::Minimize));
        assert!(
            has_minimize || ws.minimized,
            "BL2082: window {:?} must have minimize motion or be minimised",
            id
        );
    }

    // Let motions settle and verify all are minimised.
    advance(&mut state, 500);
    for &id in &ids {
        assert!(
            state.windows[&id].minimized,
            "BL2082: window {:?} must be minimised after Show Desktop settles",
            id
        );
    }
}

// ---------------------------------------------------------------------------
// BL2082: Show Desktop restore creates restore motions for all windows.
// ---------------------------------------------------------------------------

#[test]
fn bl2082_show_desktop_restore_creates_restore_motions() {
    let mut state = headless_state();
    let ids = add_windows(&mut state, 3);

    advance(&mut state, 500);

    // Minimise all.
    windows::show_desktop_toggle(&mut state);
    advance(&mut state, 500);

    // Restore all.
    windows::show_desktop_toggle(&mut state);
    assert!(!state.show_desktop, "BL2082: show_desktop must be inactive after second toggle");

    // Windows should have restore motions or already be un-minimised.
    for &id in &ids {
        let ws = &state.windows[&id];
        let has_restore = state
            .motion
            .active
            .get(&id)
            .is_some_and(|m| matches!(m.kind, motion::Kind::Restore));
        assert!(
            has_restore || !ws.minimized,
            "BL2082: window {:?} must have restore motion or be un-minimised",
            id
        );
    }

    // Let motions settle and verify all are restored.
    advance(&mut state, 500);
    for &id in &ids {
        assert!(
            !state.windows[&id].minimized,
            "BL2082: window {:?} must be restored after Show Desktop restore settles",
            id
        );
    }
}

// ---------------------------------------------------------------------------
// BL2082: Show Desktop interrupted at 100 ms — no position discontinuity.
// ---------------------------------------------------------------------------

#[test]
fn bl2082_show_desktop_interrupted_at_100ms_no_position_discontinuity() {
    let mut state = headless_state();
    let ids = add_windows(&mut state, 3);

    advance(&mut state, 500);

    // Start minimising.
    windows::show_desktop_toggle(&mut state);

    // Advance ~100 ms (mid-animation). At 16 ms/frame, 7 frames ≈ 112 ms.
    advance(&mut state, 112);

    // Record positions at interruption point.
    let positions_at_interrupt = record_positions(&state, &ids);

    // Interrupt by toggling back (restore while minimise is still running).
    windows::show_desktop_toggle(&mut state);

    // Advance one frame — positions must not jump discontinuously.
    advance(&mut state, FRAME_MS);
    let positions_after_interrupt = record_positions(&state, &ids);

    // Each window's position change between the interrupt frame and the next
    // frame must be bounded (no teleportation). Max reasonable per-frame delta
    // at 60 fps for a 220 ms animation across ~1000 px is ~1000/13 ≈ 77 px.
    const MAX_DELTA: i32 = 200; // generous bound for retargeting
    for ((id_a, rect_a), (_id_b, rect_b)) in positions_at_interrupt
        .iter()
        .zip(positions_after_interrupt.iter())
    {
        let dx = (rect_a.x - rect_b.x).abs();
        let dy = (rect_a.y - rect_b.y).abs();
        assert!(
            dx <= MAX_DELTA && dy <= MAX_DELTA,
            "BL2082: window {:?} position discontinuity at interruption: dx={} dy={}",
            id_a,
            dx,
            dy
        );
    }

    // Let everything settle.
    advance(&mut state, 500);
}

// ---------------------------------------------------------------------------
// BL2082: Workspace switch creates transit and keeps window identity continuous.
// ---------------------------------------------------------------------------

#[test]
fn bl2082_workspace_switch_keeps_window_identity_continuous() {
    let mut state = headless_state();
    // Ensure at least 2 workspaces exist.
    while state.pane.workspaces().len() < 2 {
        #[allow(unused_must_use)] // BL4845 warnings sweep
        state.pane.add_workspace();
    }
    state.pane.switch_workspace(0);

    let ids = add_windows(&mut state, 3);

    // Record window identities before the switch.
    let identities_before: Vec<(WindowId, String)> = ids
        .iter()
        .map(|&id| {
            let ws = &state.windows[&id];
            (id, ws.app_id.clone())
        })
        .collect();

    advance(&mut state, 500);

    // Trigger workspace switch.
    windows::switch_workspace(&mut state, 1);
    assert!(
        state.workspace_transit.is_some(),
        "BL2082: workspace_transit must be set after switch"
    );

    // Let transit complete.
    advance(&mut state, 500);

    // Window identity continuity: every window must still exist with the same
    // WindowId and app_id after the switch.
    for (id, app_id_before) in &identities_before {
        let ws = state
            .windows
            .get(id)
            .unwrap_or_else(|| panic!("BL2082: window {:?} must still exist after workspace switch", id));
        assert_eq!(
            &ws.app_id, app_id_before,
            "BL2082: window {:?} app_id must be continuous across workspace switch",
            id
        );
    }
}

// ---------------------------------------------------------------------------
// BL2082: Window identity preserved across Show Desktop cycle.
// ---------------------------------------------------------------------------

#[test]
fn bl2082_window_identity_preserved_across_show_desktop_cycle() {
    let mut state = headless_state();
    let ids = add_windows(&mut state, 3);

    // Record identities before.
    let identities_before: Vec<(WindowId, String)> = ids
        .iter()
        .map(|&id| {
            let ws = &state.windows[&id];
            (id, ws.app_id.clone())
        })
        .collect();

    advance(&mut state, 500);

    // Minimise all.
    windows::show_desktop_toggle(&mut state);
    advance(&mut state, 500);

    // Restore all.
    windows::show_desktop_toggle(&mut state);
    advance(&mut state, 500);

    // Every window must still exist with the same identity.
    for (id, app_id_before) in &identities_before {
        let ws = state
            .windows
            .get(id)
            .unwrap_or_else(|| panic!("BL2082: window {:?} must still exist after Show Desktop cycle", id));
        assert_eq!(
            &ws.app_id, app_id_before,
            "BL2082: window {:?} identity must be preserved across Show Desktop cycle",
            id
        );
        assert!(
            !ws.minimized,
            "BL2082: window {:?} must be restored after cycle",
            id
        );
    }
}

// ---------------------------------------------------------------------------
// BL2082: Workspace switch produces slide offset during transit.
// ---------------------------------------------------------------------------

#[test]
fn bl2082_workspace_switch_produces_slide_offset_during_transit() {
    let mut state = headless_state();
    state.display_modes.reduced_motion = false;

    while state.pane.workspaces().len() < 2 {
        #[allow(unused_must_use)] // BL4845 warnings sweep
        state.pane.add_workspace();
    }
    state.pane.switch_workspace(0);

    windows::switch_workspace(&mut state, 1);

    assert!(
        state.workspace_transit.is_some(),
        "BL2082: workspace_transit must be set after switch_workspace"
    );

    // The progress function must return a non-zero slide offset while in transit.
    let (offset, opacity) = motion::workspace_switch_progress(&state);
    assert!(
        offset.abs() > 0.001 || opacity < 1.0,
        "BL2082: workspace switch must produce visible animation (offset={:.4}, opacity={:.4})",
        offset,
        opacity
    );
}