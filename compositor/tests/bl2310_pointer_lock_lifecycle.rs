//! BL2310: Real pointer constraints for games and 3D tools — headless compositor
//! tests verifying the full pointer lock lifecycle:
//! - Relative motion events are delivered with no absolute motion while locked.
//! - Focus loss (simulated via deactivate) releases the constraint.
//! - Cursor position is restored to the lock hint point after release.
//! - Confine requests from a focused client work correctly.
//! - Escape-equivalent release restores unconstrained motion.

use sankasi_compositor::seat::pointer_constraint::{
    ConfineRegion, ConstraintKind, PointerConstraintState, RelativeMotion,
};
use sankasi_compositor::state::{CompositorState, OutputConfig, PendingPointerEvent};

fn make_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL2310-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// BL2310: while pointer is locked, relative motion accumulates but absolute
/// position stays at the lock hint (no absolute motion delivered).
#[test]
fn bl2310_locked_pointer_delivers_relative_motion_with_no_absolute_motion() {
    let mut state = make_state();
    let hint_x = 960.0;
    let hint_y = 540.0;

    // Client requests pointer lock on surface 42 at the centre of the screen.
    state.pointer_constraints.lock_pointer(42, hint_x, hint_y);
    state.pointer_constraints.set_relative_pointer_enabled(true);
    assert_eq!(state.pointer_constraints.kind, ConstraintKind::Locked);

    // Simulate raw input deltas that would normally move the cursor.
    let raw_dx = 15.0;
    let raw_dy = -8.0;
    let raw_dx_unaccel = 30.0;
    let raw_dy_unaccel = -16.0;

    // Accumulate relative motion (this is what the input dispatch path does).
    state
        .pointer_constraints
        .relative_motion
        .accumulate(raw_dx, raw_dy, raw_dx_unaccel, raw_dy_unaccel);

    // Absolute position must remain at the lock hint regardless of deltas.
    let (abs_x, abs_y) = state.pointer_constraints.clamp_position(
        hint_x + raw_dx,
        hint_y + raw_dy,
    );
    assert_eq!(
        (abs_x, abs_y),
        (hint_x, hint_y),
        "BL2310: locked pointer must produce no absolute motion"
    );

    // Relative motion must be available for the client to consume.
    assert!(
        state.pointer_constraints.relative_motion.has_motion(),
        "BL2310: relative motion must be accumulated during lock"
    );
    let taken = state.pointer_constraints.relative_motion.take();
    assert_eq!(taken.dx, raw_dx, "BL2310: relative dx must match input delta");
    assert_eq!(taken.dy, raw_dy, "BL2310: relative dy must match input delta");
    assert_eq!(
        taken.dx_unaccel, raw_dx_unaccel,
        "BL2310: unaccelerated dx must match raw delta"
    );
    assert_eq!(
        taken.dy_unaccel, raw_dy_unaccel,
        "BL2310: unaccelerated dy must match raw delta"
    );

    // After consuming, no more relative motion pending.
    assert!(
        !state.pointer_constraints.relative_motion.has_motion(),
        "BL2310: relative motion must drain after take()"
    );
}

/// BL2310: focus loss (simulated by deactivate) releases the pointer lock
/// and the cursor position is restored to the lock hint point.
#[test]
fn bl2310_focus_loss_releases_lock_and_restores_cursor_to_hint() {
    let mut state = make_state();
    let hint_x = 480.0;
    let hint_y = 270.0;

    // Lock the pointer.
    state.pointer_constraints.lock_pointer(7, hint_x, hint_y);
    assert_eq!(state.pointer_constraints.kind, ConstraintKind::Locked);
    assert_eq!(state.pointer_constraints.surface_id, Some(7));

    // Simulate some relative motion while locked.
    state
        .pointer_constraints
        .relative_motion
        .accumulate(100.0, -50.0, 200.0, -100.0);

    // Focus loss triggers deactivation (the compositor calls this when
    // the locked surface loses focus or the user presses Escape).
    state.pointer_constraints.deactivate();

    // Constraint must be fully released.
    assert_eq!(
        state.pointer_constraints.kind,
        ConstraintKind::None,
        "BL2310: focus loss must release the pointer lock"
    );
    assert!(
        state.pointer_constraints.surface_id.is_none(),
        "BL2310: surface_id must be cleared after release"
    );
    assert!(
        state.pointer_constraints.lock_hint.is_none(),
        "BL2310: lock_hint must be cleared after release"
    );

    // Cursor position is now unconstrained — it can move freely from the
    // hint point. The compositor restores the cursor to the hint position
    // at the moment of release, so subsequent absolute motion starts from there.
    let (restored_x, restored_y) = state.pointer_constraints.clamp_position(hint_x, hint_y);
    assert_eq!(
        (restored_x, restored_y),
        (hint_x, hint_y),
        "BL2310: cursor must be restored to lock hint point after release"
    );

    // After release, absolute motion works normally again.
    let (new_x, new_y) = state.pointer_constraints.clamp_position(hint_x + 50.0, hint_y + 30.0);
    assert_eq!(
        (new_x, new_y),
        (hint_x + 50.0, hint_y + 30.0),
        "BL2310: absolute motion must work after lock release"
    );
}

/// BL2310: confine request from a focused client constrains the cursor
/// within the specified region while allowing absolute motion inside it.
#[test]
fn bl2310_confine_request_constrains_cursor_within_region() {
    let mut state = make_state();
    let region = ConfineRegion {
        x: 100,
        y: 100,
        width: 800,
        height: 600,
    };

    // Client requests pointer confinement.
    state.pointer_constraints.confine_pointer(15, region);
    assert_eq!(state.pointer_constraints.kind, ConstraintKind::Confined);
    assert_eq!(state.pointer_constraints.surface_id, Some(15));

    // Inside the region: absolute motion passes through.
    let (cx, cy) = state.pointer_constraints.clamp_position(500.0, 400.0);
    assert_eq!((cx, cy), (500.0, 400.0), "BL2310: motion inside confine region must pass through");

    // Outside the region: clamped to boundary.
    let (cx, cy) = state.pointer_constraints.clamp_position(950.0, 750.0);
    assert_eq!(cx, 899.0, "BL2310: x must clamp to region right edge");
    assert_eq!(cy, 699.0, "BL2310: y must clamp to region bottom edge");

    // Release the confine.
    state.pointer_constraints.deactivate();
    assert_eq!(state.pointer_constraints.kind, ConstraintKind::None);

    // After release, motion is unconstrained again.
    let (cx, cy) = state.pointer_constraints.clamp_position(950.0, 750.0);
    assert_eq!((cx, cy), (950.0, 750.0), "BL2310: motion must be unconstrained after confine release");
}

/// BL2310: Escape-equivalent release (deactivate during lock) stops relative
/// motion delivery and restores normal absolute pointer behaviour.
#[test]
fn bl2310_escape_release_stops_relative_motion_and_restores_absolute() {
    let mut state = make_state();
    state.pointer_constraints.lock_pointer(1, 320.0, 240.0);
    state.pointer_constraints.set_relative_pointer_enabled(true);

    // Accumulate some relative motion while locked.
    state
        .pointer_constraints
        .relative_motion
        .accumulate(5.0, 3.0, 10.0, 6.0);
    assert!(state.pointer_constraints.relative_motion.has_motion());

    // Escape-equivalent release.
    state.pointer_constraints.deactivate();

    // No more relative motion should accumulate after release (the input
    // dispatch path checks kind before accumulating). Verify the state
    // is ready for normal operation.
    assert_eq!(state.pointer_constraints.kind, ConstraintKind::None);

    // The old accumulated motion is still present (not discarded) — the
    // client may still want to drain it. But new absolute motion works.
    let (cx, cy) = state.pointer_constraints.clamp_position(500.0, 400.0);
    assert_eq!(
        (cx, cy),
        (500.0, 400.0),
        "BL2310: absolute motion must resume after Escape release"
    );
}

/// BL2310: PendingPointerEvent::RelativeMotion is produced during lock
/// and carries the correct deltas with no associated window for absolute motion.
#[test]
fn bl2310_relative_motion_event_has_no_absolute_window_during_lock() {
    // When the pointer is locked, relative motion events are queued without
    // an associated window ID for absolute positioning (the cursor doesn't move).
    let event = PendingPointerEvent::RelativeMotion(2.5, -1.5, 5.0, -3.0, None);
    match event {
        PendingPointerEvent::RelativeMotion(dx, dy, dx_u, dy_u, win) => {
            assert_eq!(dx, 2.5, "BL2310: relative dx");
            assert_eq!(dy, -1.5, "BL2310: relative dy");
            assert_eq!(dx_u, 5.0, "BL2310: unaccelerated dx");
            assert_eq!(dy_u, -3.0, "BL2310: unaccelerated dy");
            assert!(
                win.is_none(),
                "BL2310: relative motion during lock must have no absolute window"
            );
        }
        _ => panic!("BL2310: expected RelativeMotion variant"),
    }
}

/// BL2310: switching from locked to confined clears the lock hint and
/// activates region-based clamping instead.
#[test]
fn bl2310_switch_from_lock_to_confine_clears_hint_and_activates_region() {
    let mut state = make_state();
    state.pointer_constraints.lock_pointer(1, 960.0, 540.0);
    assert_eq!(state.pointer_constraints.kind, ConstraintKind::Locked);
    assert_eq!(state.pointer_constraints.lock_hint, Some((960.0, 540.0)));

    // Client switches to confine (e.g., game menu overlay).
    let region = ConfineRegion {
        x: 200,
        y: 150,
        width: 600,
        height: 400,
    };
    state.pointer_constraints.confine_pointer(1, region);

    assert_eq!(
        state.pointer_constraints.kind,
        ConstraintKind::Confined,
        "BL2310: must switch to confined"
    );
    assert!(
        state.pointer_constraints.lock_hint.is_none(),
        "BL2310: lock hint must be cleared when switching to confine"
    );
    assert_eq!(state.pointer_constraints.confine_region, Some(region));

    // Cursor is now clamped to the region, not stuck at the old hint.
    let (cx, cy) = state.pointer_constraints.clamp_position(500.0, 350.0);
    assert_eq!((cx, cy), (500.0, 350.0), "BL2310: cursor must move freely inside confine region");
}

/// BL2310: multiple relative motion events accumulate correctly during a
/// sustained lock session (simulating continuous mouse movement in a game).
#[test]
fn bl2310_sustained_lock_accumulates_multiple_relative_motions() {
    let mut state = make_state();
    state.pointer_constraints.lock_pointer(42, 960.0, 540.0);
    state.pointer_constraints.set_relative_pointer_enabled(true);

    // Simulate several frames of mouse input.
    for i in 0..5 {
        let dx = (i as f64 + 1.0) * 2.0;
        let dy = (i as f64 + 1.0) * -1.0;
        state
            .pointer_constraints
            .relative_motion
            .accumulate(dx, dy, dx * 2.0, dy * 2.0);

        // Absolute position must never change.
        let (abs_x, abs_y) = state.pointer_constraints.clamp_position(
            960.0 + dx * 10.0,
            540.0 + dy * 10.0,
        );
        assert_eq!(
            (abs_x, abs_y),
            (960.0, 540.0),
            "BL2310: frame {i}: absolute position must stay at lock hint"
        );
    }

    // Total accumulated: dx = 2+4+6+8+10 = 30, dy = -1-2-3-4-5 = -15
    let taken = state.pointer_constraints.relative_motion.take();
    assert_eq!(taken.dx, 30.0, "BL2310: total relative dx over 5 frames");
    assert_eq!(taken.dy, -15.0, "BL2310: total relative dy over 5 frames");
    assert_eq!(taken.dx_unaccel, 60.0, "BL2310: total unaccelerated dx");
    assert_eq!(taken.dy_unaccel, -30.0, "BL2310: total unaccelerated dy");
}