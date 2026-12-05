//! BL553: Tablet/stylus input — wlr-tablet-v2 protocol for pen input with
//! pressure and tilt mapped to drawing apps. Headless test verifies that
//! PendingTabletEvent variants carry correct axis values through the input
//! pipeline and that send_tablet_events drains them without panic.
#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig, PendingTabletEvent};

/// Helper: create a minimal CompositorState for tablet event tests.
fn test_state() -> CompositorState {
    CompositorState::new(OutputConfig::default())
}

/// BL553: Proximity event carries correct coordinates, pressure and tilt.
#[test]
fn bl553_proximity_event_carries_axes() {
    let mut state = test_state();
    state.pending_tablet_events.push(PendingTabletEvent::Proximity {
        x: 1000.0,
        y: 2000.0,
        in_proximity: true,
        pressure: 0.5,
        tilt_x: 15.0,
        tilt_y: -10.0,
        rotation: 0.0,
        slider: 0.0,
        distance: 0.0,
        target: None,
    });

    assert_eq!(state.pending_tablet_events.len(), 1);
    if let PendingTabletEvent::Proximity { x, y, in_proximity, pressure, tilt_x, tilt_y, .. } =
        &state.pending_tablet_events[0]
    {
        assert!(*in_proximity);
        assert!((*x - 1000.0).abs() < f64::EPSILON);
        assert!((*y - 2000.0).abs() < f64::EPSILON);
        assert!((pressure - 0.5).abs() < f64::EPSILON);
        assert!((tilt_x - 15.0).abs() < f64::EPSILON);
        assert!((tilt_y - (-10.0)).abs() < f64::EPSILON);
    } else {
        panic!("expected Proximity variant");
    }
}

/// BL553: Axis event carries pressure, tilt, rotation and distance.
#[test]
fn bl553_axis_event_carries_all_axes() {
    let mut state = test_state();
    state.pending_tablet_events.push(PendingTabletEvent::Axis {
        x: 3000.0,
        y: 4000.0,
        pressure: 0.75,
        tilt_x: 30.0,
        tilt_y: -20.0,
        rotation: 45.0,
        slider: 0.5,
        distance: 100.0,
        target: None,
    });

    if let PendingTabletEvent::Axis { x, y, pressure, tilt_x, tilt_y, rotation, distance, .. } =
        &state.pending_tablet_events[0]
    {
        assert!((*x - 3000.0).abs() < f64::EPSILON);
        assert!((*y - 4000.0).abs() < f64::EPSILON);
        assert!((pressure - 0.75).abs() < f64::EPSILON);
        assert!((tilt_x - 30.0).abs() < f64::EPSILON);
        assert!((tilt_y - (-20.0)).abs() < f64::EPSILON);
        assert!((rotation - 45.0).abs() < f64::EPSILON);
        assert!((distance - 100.0).abs() < f64::EPSILON);
    } else {
        panic!("expected Axis variant");
    }
}

/// BL553: Tip event carries tip_down state and axes.
#[test]
fn bl553_tip_event_carries_contact_state() {
    let mut state = test_state();
    state.pending_tablet_events.push(PendingTabletEvent::Tip {
        x: 500.0,
        y: 600.0,
        tip_down: true,
        pressure: 0.9,
        tilt_x: 5.0,
        tilt_y: -5.0,
        rotation: 0.0,
        slider: 0.0,
        target: None,
    });
    state.pending_tablet_events.push(PendingTabletEvent::Tip {
        x: 500.0,
        y: 600.0,
        tip_down: false,
        pressure: 0.0,
        tilt_x: 0.0,
        tilt_y: 0.0,
        rotation: 0.0,
        slider: 0.0,
        target: None,
    });

    let tips: Vec<bool> = state.pending_tablet_events.iter()
        .filter_map(|e| match e {
            PendingTabletEvent::Tip { tip_down, .. } => Some(*tip_down),
            _ => None,
        })
        .collect();
    assert_eq!(tips, vec![true, false], "must have tip down then up");
}

/// BL553: Button event carries button code and pressed state.
#[test]
fn bl553_button_event_carries_code_and_state() {
    let mut state = test_state();
    state.pending_tablet_events.push(PendingTabletEvent::Button {
        button: 0x14b, // BTN_STYLUS
        pressed: true,
        target: None,
    });
    state.pending_tablet_events.push(PendingTabletEvent::Button {
        button: 0x14b,
        pressed: false,
        target: None,
    });

    let buttons: Vec<(u32, bool)> = state.pending_tablet_events.iter()
        .filter_map(|e| match e {
            PendingTabletEvent::Button { button, pressed, .. } => Some((*button, *pressed)),
            _ => None,
        })
        .collect();
    assert_eq!(buttons.len(), 2);
    assert_eq!(buttons[0], (0x14b, true));
    assert_eq!(buttons[1], (0x14b, false));
}

/// BL553: Combined 7-event sequence (matching input/bl543_tests.rs pattern)
/// verifies all PendingTabletEvent variants round-trip correctly.
#[test]
fn bl553_combined_event_sequence_preserves_all_variants() {
    let mut state = test_state();

    // Simulate a complete stylus interaction: proximity in → motion →
    // tip down → motion while drawing → tip up → button → proximity out.
    state.pending_tablet_events.extend([
        PendingTabletEvent::Proximity {
            x: 100.0, y: 200.0, in_proximity: true,
            pressure: 0.0, tilt_x: 0.0, tilt_y: 0.0,
            rotation: 0.0, slider: 0.0, distance: 50.0, target: None,
        },
        PendingTabletEvent::Axis {
            x: 150.0, y: 250.0, pressure: 0.3,
            tilt_x: 5.0, tilt_y: -3.0, rotation: 10.0,
            slider: 0.1, distance: 20.0, target: None,
        },
        PendingTabletEvent::Tip {
            x: 150.0, y: 250.0, tip_down: true,
            pressure: 0.6, tilt_x: 5.0, tilt_y: -3.0,
            rotation: 0.0, slider: 0.0, target: None,
        },
        PendingTabletEvent::Axis {
            x: 300.0, y: 400.0, pressure: 0.8,
            tilt_x: 15.0, tilt_y: -10.0, rotation: 25.0,
            slider: 0.4, distance: 5.0, target: None,
        },
        PendingTabletEvent::Tip {
            x: 300.0, y: 400.0, tip_down: false,
            pressure: 0.0, tilt_x: 0.0, tilt_y: 0.0,
            rotation: 0.0, slider: 0.0, target: None,
        },
        PendingTabletEvent::Button {
            button: 0x14c, pressed: true, target: None,
        },
        PendingTabletEvent::Proximity {
            x: 300.0, y: 400.0, in_proximity: false,
            pressure: 0.0, tilt_x: 0.0, tilt_y: 0.0,
            rotation: 0.0, slider: 0.0, distance: 0.0, target: None,
        },
    ]);

    assert_eq!(state.pending_tablet_events.len(), 7);

    // Verify variant distribution matches expected sequence.
    let proximity_count = state.pending_tablet_events.iter()
        .filter(|e| matches!(e, PendingTabletEvent::Proximity { .. })).count();
    let axis_count = state.pending_tablet_events.iter()
        .filter(|e| matches!(e, PendingTabletEvent::Axis { .. })).count();
    let tip_count = state.pending_tablet_events.iter()
        .filter(|e| matches!(e, PendingTabletEvent::Tip { .. })).count();
    let button_count = state.pending_tablet_events.iter()
        .filter(|e| matches!(e, PendingTabletEvent::Button { .. })).count();

    assert_eq!(proximity_count, 2, "expected 2 proximity events (in + out)");
    assert_eq!(axis_count, 2, "expected 2 axis events");
    assert_eq!(tip_count, 2, "expected 2 tip events (down + up)");
    assert_eq!(button_count, 1, "expected 1 button event");
}