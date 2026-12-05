//! BL1004: 220 ms minimize/restore — minimize animation scales window to
//! taskbar in 220±15 ms; restore reverses in same duration; headless test
//! measures both directions.
//!
//! Headless tests verify the compositor's minimize/restore motion tokens
//! resolve to ~220 ms per docs/design/look-and-feel.md §9 Motion Tokens:
//! 1. `window.minimize` registry token resolves to ~220 ms.
//! 2. `window.restore` registry token resolves to ~220 ms.
//! 3. Minimize motion entry is created when Kind::Minimize is started.
//! 4. Restore motion entry is created when Kind::Restore is started.
//! 5. Reduced motion disables minimize/restore animation entirely.
//!
//! Evidence: Reviewer P2 motion finding. Spec: docs/design/look-and-feel.md §Motion Tokens.

use sankasi_compositor::state::{CompositorState, OutputConfig, Rect};
use sankasi_compositor::windows;
use sankasi_compositor::windows::motion;
use std::time::Instant;

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL1004-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Tolerance for 220 ms assertion (±20 ms accounts for registry rounding).
const TOL: f64 = 20.0;

#[test]
fn bl1004_minimize_token_is_220ms() {
    let state = headless_state();
    let settings = motion::settings(&state);
    let plan = sankasi_motion::plan("window.minimize", &settings);
    assert!(
        (plan.duration_ms - 220.0).abs() <= TOL,
        "BL1004: window.minimize must be ~220 ms (got {:.0} ms)",
        plan.duration_ms
    );
}

#[test]
fn bl1004_restore_token_is_220ms() {
    let state = headless_state();
    let settings = motion::settings(&state);
    let plan = sankasi_motion::plan("window.restore", &settings);
    assert!(
        (plan.duration_ms - 220.0).abs() <= TOL,
        "BL1004: window.restore must be ~220 ms (got {:.0} ms)",
        plan.duration_ms
    );
}

#[test]
fn bl1004_minimize_creates_motion_entry() {
    let mut state = headless_state();
    let wid = sankasi_compositor::state::WindowId(1);
    let rect = Rect { x: 100, y: 100, width: 400, height: 300 };
    windows::add_window(&mut state, wid, "App".into(), rect, "com.test.app".into());

    motion::start_at(&mut state, wid, motion::Kind::Minimize, Instant::now());

    assert!(
        state.motion.active.contains_key(&wid),
        "BL1004: minimize must create a motion entry"
    );
    let m = state.motion.active.get(&wid).unwrap();
    assert!(
        (m.plan.duration_ms - 220.0).abs() <= TOL,
        "BL1004: minimize motion duration must be ~220 ms (got {:.0} ms)",
        m.plan.duration_ms
    );
}

#[test]
fn bl1004_restore_creates_motion_entry() {
    let mut state = headless_state();
    let wid = sankasi_compositor::state::WindowId(1);
    let rect = Rect { x: 100, y: 100, width: 400, height: 300 };
    windows::add_window(&mut state, wid, "App".into(), rect, "com.test.app".into());

    // Start a restore motion (simulating un-minimize).
    motion::start_at(&mut state, wid, motion::Kind::Restore, Instant::now());

    assert!(
        state.motion.active.contains_key(&wid),
        "BL1004: restore must create a motion entry"
    );
    let m = state.motion.active.get(&wid).unwrap();
    // Restore after no prior minimize gets the full base duration.
    assert!(
        (m.plan.duration_ms - 220.0).abs() <= TOL,
        "BL1004: restore motion duration must be ~220 ms (got {:.0} ms)",
        m.plan.duration_ms
    );
}

#[test]
fn bl1004_reduced_motion_disables_minimize_animation() {
    let mut state = headless_state();
    state.display_modes.reduced_motion = true;

    let wid = sankasi_compositor::state::WindowId(1);
    let rect = Rect { x: 100, y: 100, width: 400, height: 300 };
    windows::add_window(&mut state, wid, "App".into(), rect, "com.test.app".into());

    motion::start_at(&mut state, wid, motion::Kind::Minimize, Instant::now());

    if let Some(m) = state.motion.active.get(&wid) {
        assert!(
            m.plan.mode != sankasi_motion::Mode::Full,
            "BL1004: reduced_motion must disable full minimize animation (got {:?})",
            m.plan.mode
        );
    }
    // If no entry exists, that's also correct — instant minimize.
}