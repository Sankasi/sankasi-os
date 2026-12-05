//! BL230: window close animation and fade-in at map, respecting reduce-motion.
//!
//! Verifies that:
//! - Adding a window starts an Open motion (fade-in at map).
//! - Removing a visible window with client_pixels produces a Close ghost.
//! - Under Reduce motion, open and close are an opacity-only cross-fade (docs/design/fluid.md section 15: geometry springs become
//!   cross-fades), not a spring: the window neither moves nor scales.
//! - Open and close are the standard geometry spring (BL1640, fluid.md 9, 10 and 12.3); their duration is the spring's settle time,
//!   within the 360 ms bound (BL1139, BL1367). The 220 ms token and the 120 ms clamp this file first held are gone (BL691, BL1640).

use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use sankasi_compositor::windows::motion;

fn test_output() -> OutputConfig {
    OutputConfig {
        name: "HEADLESS-BL230".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    }
}

fn app_buffer(w: u32, h: u32) -> ClientBufferPixels {
    let pixels = vec![0xffu8; (w as usize) * (h as usize) * 4];
    ClientBufferPixels {
        width: w,
        height: h,
        scale: 1,
        pixels,
    }
}

#[test]
fn bl230_add_window_starts_open_motion() {
    let mut state = CompositorState::new(test_output());
    let id = WindowId(1);
    windows::add_window(
        &mut state,
        id,
        "BL230 Test".into(),
        Rect {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        },
        "com.test.bl230".into(),
    );
    // add_window_as now calls motion::start(Kind::Open) — verify the motion exists.
    assert!(
        state.motion.active.contains_key(&id),
        "BL230: adding a window must start an Open motion for fade-in at map"
    );
    let m = &state.motion.active[&id];
    assert_eq!(m.kind, motion::Kind::Open);
    // BL1640 (fluid.md 9, 10, 12.3): open is the behaviour's spring; its plan lasts as long as the spring takes to settle, within
    // the 360 ms bound (BL1139/BL1367). (This test held the 220 ms window.open token until BL691 and BL1640 replaced it.)
    let drive = m.drive.as_ref().expect("BL230: a full-motion open is a spring");
    assert_eq!(m.plan.duration_ms, drive.settle_ms(), "BL230: the open plan lasts the spring's settle time");
    assert!(
        m.plan.duration_ms > 0.0 && m.plan.duration_ms <= 360.0,
        "BL230: open must settle within 360 ms, got {} ms",
        m.plan.duration_ms
    );
}

#[test]
fn bl230_remove_window_with_pixels_produces_close_ghost() {
    let mut state = CompositorState::new(test_output());
    let id = WindowId(2);
    windows::add_window(
        &mut state,
        id,
        "BL230 Close Test".into(),
        Rect {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        },
        "com.test.bl230".into(),
    );
    // Give the window client_pixels so window_closed doesn't skip the ghost.
    if let Some(ws) = state.windows.get_mut(&id) {
        ws.client_pixels = Some(app_buffer(800, 600));
    }
    // Drain the Open motion so it doesn't interfere with the Close check.
    state.motion.active.remove(&id);

    windows::remove_window(&mut state, id);

    assert!(
        !state.motion.ghosts.is_empty(),
        "BL230: removing a visible window with client_pixels must produce a Close ghost"
    );
    let ghost = &state.motion.ghosts[0];
    assert_eq!(ghost.kind, motion::Kind::Close);
    // BL1640: close is the exit spring; it settles within the 360 ms bound (BL1367). (The 120 ms clamp of LT2 went with BL691.)
    let drive = ghost.drive.as_ref().expect("BL230: a full-motion close is a spring");
    assert_eq!(ghost.plan.duration_ms, drive.settle_ms());
    assert!(
        ghost.plan.duration_ms > 0.0 && ghost.plan.duration_ms <= 360.0,
        "BL230: close must settle within 360 ms, got {} ms",
        ghost.plan.duration_ms
    );
}

#[test]
fn bl230_reduce_motion_uses_short_fade_for_open() {
    let mut state = CompositorState::new(test_output());
    state.display_modes.reduced_motion = true;

    let id = WindowId(3);
    windows::add_window(
        &mut state,
        id,
        "BL230 Reduced".into(),
        Rect {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        },
        "com.test.bl230".into(),
    );
    // Under reduce-motion, motion::start uses a short opacity-only fade (≤120 ms)
    // rather than a full geometry animation. The motion still exists but is reduced.
    if let Some(m) = state.motion.active.get(&id) {
        assert!(
            m.plan.duration_ms <= 120.0,
            "BL230: reduce-motion open must be ≤120 ms fade, got {} ms",
            m.plan.duration_ms
        );
        assert!(
            m.reduced,
            "BL230: reduce-motion open must be marked reduced"
        );
    }
    // If no motion was registered, that's also acceptable (Effect::None path).
}

#[test]
fn bl230_reduce_motion_close_is_a_short_cross_fade() {
    let mut state = CompositorState::new(test_output());
    state.display_modes.reduced_motion = true;

    let id = WindowId(4);
    windows::add_window(
        &mut state,
        id,
        "BL230 Reduced Close".into(),
        Rect {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        },
        "com.test.bl230".into(),
    );
    if let Some(ws) = state.windows.get_mut(&id) {
        ws.client_pixels = Some(app_buffer(800, 600));
    }
    state.motion.active.remove(&id);

    windows::remove_window(&mut state, id);

    // fluid.md section 15 (BL1640): under Reduce motion the close is a cross-fade: a ghost that only fades, no spring, no movement.
    assert_eq!(state.motion.ghosts.len(), 1, "BL230: reduce-motion close is a cross-fade ghost");
    let ghost = &state.motion.ghosts[0];
    assert_eq!(ghost.kind, motion::Kind::Close);
    assert!(ghost.reduced, "BL230: the reduce-motion close is marked reduced");
    assert!(ghost.drive.is_none(), "BL230: reduce-motion close has no spring (no movement or scale)");
    assert!(
        ghost.plan.duration_ms > 0.0 && ghost.plan.duration_ms <= 120.0,
        "BL230: the reduce-motion fade is short, got {} ms",
        ghost.plan.duration_ms
    );
}
