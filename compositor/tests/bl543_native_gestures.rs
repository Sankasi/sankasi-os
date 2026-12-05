//! Production input routing into a real Wayland client, with observable zoom pixels.
#![cfg(feature = "wayland")]
#[path = "support/bl543_native.rs"]
mod native;
use sankasi_compositor::{
    input::{CollectedEvent as E, SwipePhase},
    state::{PendingPinchEvent, ScrollEvent, ScrollSource},
};
use native::{Harness, Observed};

fn pinch(phase: SwipePhase, fingers: u32, scale: f64, cancelled: bool) -> E {
    E::Pinch(PendingPinchEvent {
        phase,
        time_msec: 1,
        fingers,
        delta: (0.0, 0.0),
        scale,
        rotation: 0.0,
        cancelled,
        position: (0.0, 0.0),
        target: None,
    })
}

#[test]
#[serial_test::serial]
fn bl543_native_pinch_zooms_real_client_and_two_finger_scroll_reaches_it() {
    let mut h = Harness::new();
    assert_eq!(h.white_pixels(), 64 * 64);
    h.seat.device_events(
        vec![
            pinch(SwipePhase::Begin, 2, 1.0, false),
            pinch(SwipePhase::Update, 2, 1.5, false),
            pinch(SwipePhase::End, 2, 1.0, false),
        ],
        &mut h.state,
    );
    h.wait(|h| {
        h.white_pixels() == 96 * 96 && h.observed.lock().unwrap().contains(&Observed::End(false))
    });
    assert_eq!(
        *h.observed.lock().unwrap(),
        vec![
            Observed::Begin(2),
            Observed::Scale(1.5),
            Observed::End(false)
        ]
    );
    h.seat.device_events(
        vec![
            E::Scroll(ScrollEvent {
                source: ScrollSource::Finger,
                v: Some(22.0),
                h: None,
                v120: None,
                h120: None,
            }),
            E::Scroll(ScrollEvent {
                source: ScrollSource::Finger,
                v: Some(0.0),
                h: None,
                v120: None,
                h120: None,
            }),
        ],
        &mut h.state,
    );
    h.wait(|h| h.observed.lock().unwrap().contains(&Observed::Stop));
    assert!(h.observed.lock().unwrap().contains(&Observed::Scroll(22.0)));
}

#[test]
#[serial_test::serial]
fn bl543_production_three_finger_swipe_switches_workspace_and_cancel_does_not() {
    let mut h = Harness::new();
    sankasi_compositor::windows::add_workspace(&mut h.state);
    let start = h.state.pane.active_workspace();
    let swipe = |h: &mut Harness, cancelled| {
        h.seat.device_events(
            vec![
                E::Swipe {
                    phase: SwipePhase::Begin,
                    fingers: 3,
                    dx: 0.0,
                    dy: 0.0,
                    cancelled: false,
                },
                E::Swipe {
                    phase: SwipePhase::Update,
                    fingers: 3,
                    dx: -240.0,
                    dy: 0.0,
                    cancelled: false,
                },
                E::Swipe {
                    phase: SwipePhase::End,
                    fingers: 3,
                    dx: 0.0,
                    dy: 0.0,
                    cancelled,
                },
            ],
            &mut h.state,
        )
    };
    swipe(&mut h, true);
    assert_eq!(h.state.pane.active_workspace(), start);
    swipe(&mut h, false);
    assert_eq!(h.state.pane.active_workspace(), start + 1);
}

#[test]
#[serial_test::serial]
fn bl543_pinch_ignores_orphan_invalid_updates_and_preserves_cancellation() {
    let mut h = Harness::new();
    let update = |scale| pinch(SwipePhase::Update, 2, scale, false);
    h.seat.device_events(
        vec![
            update(2.0),
            pinch(SwipePhase::End, 2, 1.0, false),
            pinch(SwipePhase::Begin, 1, 1.0, false),
            update(2.0),
        ],
        &mut h.state,
    );
    assert!(h.state.pending_pinch_events.is_empty());
    h.seat.device_events(
        vec![
            pinch(SwipePhase::Begin, 2, 1.0, false),
            update(f64::NAN),
            update(-1.0),
            update(0.0),
            pinch(SwipePhase::End, 2, 1.0, true),
        ],
        &mut h.state,
    );
    h.wait(|h| h.observed.lock().unwrap().contains(&Observed::End(true)));
    assert_eq!(
        *h.observed.lock().unwrap(),
        vec![Observed::Begin(2), Observed::End(true)]
    );
    assert_eq!(h.white_pixels(), 64 * 64);
    h.observed.lock().unwrap().clear();
    h.seat.device_events(
        vec![
            pinch(SwipePhase::Begin, 2, 1.0, false),
            pinch(SwipePhase::Begin, 2, 1.0, false),
            pinch(SwipePhase::End, 2, 1.0, false),
        ],
        &mut h.state,
    );
    h.wait(|h| h.observed.lock().unwrap().contains(&Observed::End(false)));
    assert_eq!(
        *h.observed.lock().unwrap(),
        vec![
            Observed::Begin(2),
            Observed::End(true),
            Observed::Begin(2),
            Observed::End(false),
        ]
    );
}

#[test]
#[serial_test::serial]
fn bl543_workspace_swipe_requires_a_fresh_begin_after_lock_or_consent() {
    use sankasi_compositor::state::{CompositorState, SessionLockState};
    let event = |phase, dx| E::Swipe {
        phase,
        fingers: 3,
        dx,
        dy: 0.0,
        cancelled: false,
    };
    let gate = |state: &mut CompositorState, lock: bool, blocked: bool| {
        if lock {
            state.session_lock_state = if blocked {
                SessionLockState::Locked
            } else {
                SessionLockState::Unlocked
            };
        } else if blocked {
            state
                .consent
                .ask_quit_confirm(state.focused_window.expect("mapped gesture client is focused"), "Swipe client");
        } else {
            state.consent = Default::default();
        }
    };
    for lock in [true, false] {
        let mut h = Harness::new();
        assert!(
            h.state.windows[&h.window].client_seq > 0,
            "exercise a real mapped client"
        );
        sankasi_compositor::windows::add_workspace(&mut h.state);
        let start = h.state.pane.active_workspace();
        h.seat.device_events(
            vec![
                event(SwipePhase::Begin, 0.0),
                event(SwipePhase::Update, -240.0),
            ],
            &mut h.state,
        );
        gate(&mut h.state, lock, true);
        h.seat
            .device_events(vec![event(SwipePhase::End, 0.0)], &mut h.state);
        gate(&mut h.state, lock, false);
        h.seat
            .device_events(vec![event(SwipePhase::End, 0.0)], &mut h.state);
        assert_eq!(
            h.state.pane.active_workspace(),
            start,
            "lock={lock}: a swipe interrupted by an input gate cannot finish afterwards"
        );

        gate(&mut h.state, lock, true);
        h.seat
            .device_events(vec![event(SwipePhase::Begin, 0.0)], &mut h.state);
        gate(&mut h.state, lock, false);
        h.seat.device_events(
            vec![
                event(SwipePhase::Update, -240.0),
                event(SwipePhase::End, 0.0),
            ],
            &mut h.state,
        );
        assert_eq!(
            h.state.pane.active_workspace(),
            start,
            "lock={lock}: updates from a Begin swallowed by the gate cannot switch workspaces"
        );

        h.seat.device_events(
            vec![
                event(SwipePhase::Begin, 0.0),
                event(SwipePhase::Update, -240.0),
                event(SwipePhase::End, 0.0),
            ],
            &mut h.state,
        );
        assert_eq!(
            h.state.pane.active_workspace(),
            start + 1,
            "a fresh complete gesture still switches normally"
        );
    }
}

#[test]
#[serial_test::serial]
fn bl543_swipe_requires_a_matching_begin_before_changing_workspace() {
    let mut h = Harness::new();
    let start = h.state.pane.active_workspace();
    let event = |phase, fingers, dx, cancelled| E::Swipe {
        phase,
        fingers,
        dx,
        dy: 0.0,
        cancelled,
    };
    let begin = |fingers| event(SwipePhase::Begin, fingers, 0.0, false);
    let update = |fingers, dx| event(SwipePhase::Update, fingers, dx, false);
    let end = |fingers, cancelled| event(SwipePhase::End, fingers, 0.0, cancelled);
    for (name, events) in [
        ("orphan", vec![update(3, -240.0), end(3, false)]),
        (
            "after cancellation",
            vec![
                begin(3),
                update(3, -240.0),
                end(3, true),
                update(3, -240.0),
                end(3, false),
            ],
        ),
        (
            "changed contacts",
            vec![begin(3), update(4, -240.0), end(4, false)],
        ),
        (
            "two-finger start",
            vec![begin(2), update(3, -240.0), end(3, false)],
        ),
        (
            "nonfinite motion",
            vec![begin(3), update(3, f64::NEG_INFINITY), end(3, false)],
        ),
        (
            "nonfinite after threshold",
            vec![
                begin(3),
                update(3, -240.0),
                update(3, f64::NAN),
                end(3, false),
            ],
        ),
        (
            "changed contacts after threshold",
            vec![begin(3), update(3, -240.0), update(4, 0.0), end(3, false)],
        ),
        (
            "cancelled update after threshold",
            vec![
                begin(3),
                update(3, -240.0),
                event(SwipePhase::Update, 3, 0.0, true),
                end(3, false),
            ],
        ),
        (
            "mismatched end",
            vec![begin(3), update(3, -240.0), end(4, false)],
        ),
        (
            "replacement begin",
            vec![begin(3), update(3, -240.0), begin(3), end(3, false)],
        ),
    ] {
        h.seat.device_events(events, &mut h.state);
        h.tick();
        assert_eq!(
            h.state.pane.active_workspace(),
            start,
            "{name}: an invalid sequence must not switch the real compositor workspace"
        );
        assert!(
            h.state.workspace_transit.is_none(),
            "{name}: no transition may be queued"
        );
    }
    h.seat.device_events(
        vec![begin(3), update(3, -240.0), end(3, false)],
        &mut h.state,
    );
    assert_eq!(
        h.state.pane.active_workspace(),
        start + 1,
        "a fresh valid three-finger sequence must still switch after rejected input"
    );
}

#[test]
fn bl543_nonfinite_swipe_totals_never_choose_a_workspace_or_overview_action() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for fingers in [3, 4] {
            assert_eq!(
                sankasi_compositor::input::swipe_action(fingers, bad, 0.0, false),
                None
            );
            assert_eq!(
                sankasi_compositor::input::swipe_action(fingers, 0.0, bad, false),
                None
            );
        }
    }
}
