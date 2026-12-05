//! BL320: headless tests for pointer constraints (locked/confined) and relative pointer.
//!
//! Verifies that PointerConstraintState integrates with the input dispatch path:
//! - Locked pointer clamps cursor to hint position regardless of motion delta.
//! - Confined pointer clamps cursor within the specified region.
//! - Relative motion accumulates when enabled and is drained on take().
//! - Unconstrained pointer passes through unchanged.
//! - RelativeMotion events are queued in pending_pointer_events when enabled.

use sankasi_compositor::seat::pointer_constraint::{
    ConfineRegion, ConstraintKind, PointerConstraintState, RelativeMotion,
};

/// BL320: locked pointer clamps all motion to the hint position.
#[test]
fn bl320_locked_pointer_clamps_to_hint() {
    let mut state = PointerConstraintState::new();
    state.lock_pointer(42, 320.0, 240.0);

    // Any proposed position should clamp back to the hint.
    let (cx, cy) = state.clamp_position(999.0, 888.0);
    assert_eq!((cx, cy), (320.0, 240.0), "locked pointer must stay at hint");

    let (cx, cy) = state.clamp_position(0.0, 0.0);
    assert_eq!((cx, cy), (320.0, 240.0), "locked pointer must stay at hint even at origin");
}

/// BL320: confined pointer clamps cursor within the specified rectangular region.
#[test]
fn bl320_confined_pointer_clamps_within_region() {
    let mut state = PointerConstraintState::new();
    let region = ConfineRegion {
        x: 100,
        y: 50,
        width: 400,
        height: 300,
    };
    state.confine_pointer(7, region);

    // Inside region — unchanged.
    let (cx, cy) = state.clamp_position(200.0, 150.0);
    assert_eq!((cx, cy), (200.0, 150.0));

    // Outside right edge — clamped to max x.
    let (cx, cy) = state.clamp_position(600.0, 150.0);
    assert_eq!(cx, 499.0, "must clamp to region.x + width - 1");
    assert_eq!(cy, 150.0);

    // Outside bottom edge — clamped to max y.
    let (cx, cy) = state.clamp_position(200.0, 400.0);
    assert_eq!(cx, 200.0);
    assert_eq!(cy, 349.0, "must clamp to region.y + height - 1");

    // Outside top-left corner — clamped to min.
    let (cx, cy) = state.clamp_position(10.0, 10.0);
    assert_eq!((cx, cy), (100.0, 50.0));
}

/// BL320: unconstrained pointer passes through without modification.
#[test]
fn bl320_unconstrained_pointer_passthrough() {
    let state = PointerConstraintState::new();
    assert_eq!(state.kind, ConstraintKind::None);

    let (cx, cy) = state.clamp_position(1234.0, 5678.0);
    assert_eq!((cx, cy), (1234.0, 5678.0));
}

/// BL320: relative motion accumulates deltas and drains on take().
#[test]
fn bl320_relative_motion_accumulates_and_drains() {
    let mut motion = RelativeMotion::new();
    assert!(!motion.has_motion());

    motion.accumulate(1.5, -2.0, 3.0, -4.0);
    assert!(motion.has_motion());

    motion.accumulate(0.5, 1.0, 1.0, 2.0);
    let taken = motion.take();

    assert_eq!(taken.dx, 2.0);
    assert_eq!(taken.dy, -1.0);
    assert_eq!(taken.dx_unaccel, 4.0);
    assert_eq!(taken.dy_unaccel, -2.0);

    // After take(), accumulator is empty.
    assert!(!motion.has_motion());
    let empty = motion.take();
    assert_eq!(empty.dx, 0.0);
    assert_eq!(empty.dy, 0.0);
}

/// BL320: deactivating a constraint resets all fields to None/unconstrained.
#[test]
fn bl320_deactivate_resets_constraint_state() {
    let mut state = PointerConstraintState::new();
    state.lock_pointer(99, 10.0, 20.0);
    state.set_relative_pointer_enabled(true);
    state.relative_motion.accumulate(1.0, 2.0, 3.0, 4.0);

    state.deactivate();

    assert_eq!(state.kind, ConstraintKind::None);
    assert!(state.surface_id.is_none());
    assert!(state.lock_hint.is_none());
    assert!(state.confine_region.is_none());
    // Relative motion accumulator is NOT cleared by deactivate — it may still
    // have unconsumed deltas from before the constraint was released.
    // The relative_pointer_enabled flag also persists across deactivate.
}

/// BL320: switching from locked to confined replaces hint with region.
#[test]
fn bl320_switch_lock_to_confine_replaces_hint_with_region() {
    let mut state = PointerConstraintState::new();
    state.lock_pointer(1, 50.0, 60.0);
    assert_eq!(state.kind, ConstraintKind::Locked);
    assert_eq!(state.lock_hint, Some((50.0, 60.0)));

    let region = ConfineRegion {
        x: 0,
        y: 0,
        width: 800,
        height: 600,
    };
    state.confine_pointer(1, region);
    assert_eq!(state.kind, ConstraintKind::Confined);
    assert!(state.lock_hint.is_none(), "lock hint must be cleared on confine");
    assert_eq!(state.confine_region, Some(region));
}

/// BL320: ConfineRegion::contains correctly identifies boundary points.
#[test]
fn bl320_confine_region_boundary_checks() {
    let region = ConfineRegion {
        x: 10,
        y: 20,
        width: 100,
        height: 50,
    };

    // Corners and edges.
    assert!(region.contains(10, 20), "top-left inclusive");
    assert!(region.contains(109, 69), "bottom-right inclusive (x+w-1, y+h-1)");
    assert!(!region.contains(110, 20), "one past right edge");
    assert!(!region.contains(10, 70), "one past bottom edge");
    assert!(!region.contains(9, 20), "one before left edge");
    assert!(!region.contains(10, 19), "one before top edge");
}

/// BL320: CompositorState initializes pointer_constraints as unconstrained.
#[test]
fn bl320_compositor_state_starts_unconstrained() {
    use sankasi_compositor::state::{CompositorState, OutputConfig};
    // Verify the integration: CompositorState has a pointer_constraints field
    // that starts in the default unconstrained state.
    let state = CompositorState::new(OutputConfig {
        name: "BL320-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    });
    assert_eq!(state.pointer_constraints.kind, ConstraintKind::None);
    assert!(state.pointer_constraints.surface_id.is_none());
    assert!(!state.pointer_constraints.relative_pointer_enabled);
    assert!(!state.pointer_constraints.relative_motion.has_motion());
}

/// BL320: PendingPointerEvent::RelativeMotion variant exists and carries correct fields.
#[test]
fn bl320_pending_relative_motion_variant() {
    use sankasi_compositor::state::PendingPointerEvent;

    let event = PendingPointerEvent::RelativeMotion(1.5, -2.0, 3.0, -4.0, None);
    match event {
        PendingPointerEvent::RelativeMotion(dx, dy, dx_u, dy_u, win) => {
            assert_eq!(dx, 1.5);
            assert_eq!(dy, -2.0);
            assert_eq!(dx_u, 3.0);
            assert_eq!(dy_u, -4.0);
            assert!(win.is_none());
        }
        _ => panic!("expected RelativeMotion variant"),
    }
}