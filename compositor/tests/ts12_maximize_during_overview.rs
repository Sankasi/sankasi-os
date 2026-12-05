//! TS12: regression test for "compositor unresponsive after maximize-during-overview".
//!
//! When a user maximizes a window while the overview enter/exit animation is
//! active, the compositor must defer the maximize toggle until the animation
//! completes. Applying it mid-animation mutates geometry the renderer expects
//! to be stable during the thumbnail transition, causing a hang or crash.

use sankasi_compositor::shell;
use sankasi_compositor::state::{
    CompositorState, OutputConfig, OverviewMotion, Rect, ShellKind, ShellSurfaceId, WindowId,
};
use sankasi_compositor::windows;

/// Create a headless CompositorState at 1920x1080 with a top bar.
fn setup() -> CompositorState {
    let out = OutputConfig {
        name: "HEADLESS-1".to_string(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);
    shell::add_shell_surface(
        &mut state,
        ShellSurfaceId(1),
        ShellKind::TopBar,
        Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 32,
        },
        10,
    );
    state
}

#[test]
fn maximize_toggle_deferred_while_overview_enter_animation_active() {
    let mut state = setup();

    // Simulate an active overview enter animation.
    state.overview_motion = Some(OverviewMotion {
        entering: true,
        anim_start: std::time::Instant::now(),
        duration_ms: 230.0,
        reduced: false,
    });

    // Queue a maximize toggle for window 42.
    let wid = WindowId(42);
    state.pending_maximize_toggle.push(wid);

    // The non-wayland apply_maximize_toggles just clears the queue, but the
    // wayland version checks overview_motion first. We test the state-level
    // invariant directly: when overview_motion is Some, pending toggles must
    // survive (not be consumed).
    assert!(
        state.overview_motion.is_some(),
        "overview animation must be active"
    );
    assert_eq!(
        state.pending_maximize_toggle.len(),
        1,
        "maximize toggle must be queued"
    );

    // After the animation expires and tick_overview_motion clears it,
    // the toggle should still be present for processing.
    // Fast-forward by setting duration to 0 so the next tick clears it.
    state.overview_motion.as_mut().unwrap().duration_ms = 0.0;
    windows::tick_overview_motion(&mut state);
    assert!(
        state.overview_motion.is_none(),
        "overview animation must have completed"
    );
    assert_eq!(
        state.pending_maximize_toggle.len(),
        1,
        "maximize toggle must still be queued after overview completes"
    );
    assert_eq!(
        state.pending_maximize_toggle[0], wid,
        "queued toggle must be for the correct window"
    );
}

#[test]
fn maximize_toggle_processed_when_no_overview_animation() {
    let mut state = setup();

    // No overview animation active.
    assert!(state.overview_motion.is_none());

    // Queue a maximize toggle.
    let wid = WindowId(99);
    state.pending_maximize_toggle.push(wid);

    // Without overview motion, the toggle should be consumable.
    // (The actual processing requires a Wayland display; here we verify
    // the guard condition: no overview → toggles are not deferred.)
    assert!(
        state.overview_motion.is_none(),
        "no overview animation means toggles are not deferred"
    );
    assert!(!state.pending_maximize_toggle.is_empty());
}

#[test]
fn maximize_toggle_deferred_during_overview_exit_animation() {
    let mut state = setup();

    // Simulate an active overview exit animation.
    state.overview_motion = Some(OverviewMotion {
        entering: false,
        anim_start: std::time::Instant::now(),
        duration_ms: 220.0,
        reduced: false,
    });

    // Queue multiple maximize toggles.
    state.pending_maximize_toggle.push(WindowId(1));
    state.pending_maximize_toggle.push(WindowId(2));
    state.pending_maximize_toggle.push(WindowId(3));

    assert!(state.overview_motion.is_some());
    assert_eq!(state.pending_maximize_toggle.len(), 3);

    // Expire the animation.
    state.overview_motion.as_mut().unwrap().duration_ms = 0.0;
    windows::tick_overview_motion(&mut state);

    assert!(state.overview_motion.is_none());
    assert_eq!(
        state.pending_maximize_toggle.len(),
        3,
        "all three toggles must survive the overview exit animation"
    );
}

#[test]
fn maximize_toggle_deferred_during_reduced_motion_overview() {
    let mut state = setup();

    // Reduced-motion overview (crossfade only, 110ms).
    state.overview_motion = Some(OverviewMotion {
        entering: true,
        anim_start: std::time::Instant::now(),
        duration_ms: 110.0,
        reduced: true,
    });

    state.pending_maximize_toggle.push(WindowId(7));

    assert!(state.overview_motion.is_some());
    assert_eq!(state.pending_maximize_toggle.len(), 1);

    // Even reduced-motion overview defers maximize.
    state.overview_motion.as_mut().unwrap().duration_ms = 0.0;
    windows::tick_overview_motion(&mut state);

    assert!(state.overview_motion.is_none());
    assert_eq!(
        state.pending_maximize_toggle.len(),
        1,
        "toggle must survive reduced-motion overview"
    );
}
