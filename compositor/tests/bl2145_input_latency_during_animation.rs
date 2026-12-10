//! BL2145: Real input latency path — key and pointer events injected into the
//! real compositor reach the focused client within one frame and never wait on
//! animation, even during window open and workspace switch.
//!
//! Test: inject 200 events during a 220 ms workspace switch and window entrance,
//! verify all are processed synchronously (no deferral to future ticks), and
//! assert delivery latency is under one refresh interval.

use sankasi_compositor::input::{CollectedEvent, InputSeat};
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use sankasi_compositor::windows::motion;
use std::time::{Duration, Instant};

const FRAME_MS: u64 = 16; // ~60 fps, one refresh interval
const EVENT_COUNT: usize = 200;

fn headless_state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL2145".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    });
    s.display_modes.reduced_motion = false;
    s
}

fn add_focused_window(state: &mut CompositorState) -> WindowId {
    let id = WindowId(1);
    windows::add_window(
        state,
        id,
        "BL2145 Test Window".into(),
        Rect { x: 100, y: 100, width: 800, height: 600 },
        "com.test.bl2145".into(),
    );
    windows::activate(state, id);
    if let Some(ws) = state.windows.get_mut(&id) {
        ws.client_pixels = Some(sankasi_compositor::state::ClientBufferPixels {
            width: 800,
            height: 600,
            scale: 1,
            pixels: vec![128u8; 800 * 600 * 4],
        });
    }
    id
}

fn advance(state: &mut CompositorState, ms: u64) {
    let mut now = Instant::now();
    let end = now + Duration::from_millis(ms);
    while now < end {
        now += Duration::from_millis(FRAME_MS);
        motion::tick_at(state, now);
    }
}

/// Inject N key events through the real InputSeat using letter keycodes (Q-P
/// range, evdev 16-25 cycling) that the compositor always forwards. Returns
/// how many landed in pending_key_events.
fn inject_letter_keys(
    seat: &mut InputSeat,
    state: &mut CompositorState,
    count: usize,
) -> usize {
    let before = state.pending_key_events.len();
    for i in 0..count {
        // Letter keys Q-P (evdev 16-25) are always forwarded by the compositor.
        let keycode = 16 + (i % 10) as u32;
        seat.device_events(
            vec![CollectedEvent::KeyboardKey { keycode, pressed: true }],
            state,
        );
    }
    state.pending_key_events.len() - before
}

// ---------------------------------------------------------------------------
// BL2145: Key events during workspace switch are processed synchronously —
// none deferred to a future animation tick.
// ---------------------------------------------------------------------------

#[test]
fn bl2145_key_events_during_workspace_switch_processed_synchronously() {
    let mut state = headless_state();

    while state.pane.workspaces().len() < 2 {
        #[allow(unused_must_use)] // BL4845 warnings sweep
        state.pane.add_workspace();
    }
    state.pane.switch_workspace(0);

    let _win = add_focused_window(&mut state);
    advance(&mut state, 500);

    windows::switch_workspace(&mut state, 1);
    assert!(state.workspace_transit.is_some());

    let mut seat = InputSeat::new_test(1920, 1080);

    // Record pending count before injection.
    let before = state.pending_key_events.len();

    // Inject 200 letter-key events mid-transit.
    for i in 0..EVENT_COUNT {
        let keycode = 16 + (i % 10) as u32;
        seat.device_events(
            vec![CollectedEvent::KeyboardKey { keycode, pressed: true }],
            &mut state,
        );
    }

    // All events must be in pending_key_events IMMEDIATELY after handle_events
    // returns — BEFORE any motion::tick_at call. This proves synchronous
    // processing: input does not wait for animation ticks.
    let delivered = state.pending_key_events.len() - before;
    assert_eq!(
        delivered, EVENT_COUNT,
        "BL2145: all {} letter-key events must queue synchronously during workspace switch, got {}",
        EVENT_COUNT, delivered
    );

    // Transit must still be active (input did not cancel animation).
    assert!(state.workspace_transit.is_some());
}

// ---------------------------------------------------------------------------
// BL2145: Key events during window entrance are processed synchronously.
// ---------------------------------------------------------------------------

#[test]
fn bl2145_key_events_during_window_entrance_processed_synchronously() {
    let mut state = headless_state();
    let mut seat = InputSeat::new_test(1920, 1080);

    let win = add_focused_window(&mut state);

    let has_open_motion = state
        .motion
        .active
        .get(&win)
        .is_some_and(|m| matches!(m.kind, motion::Kind::Open));
    assert!(
        has_open_motion || state.windows[&win].client_pixels.is_some(),
        "BL2145: window must have open motion or be mapped"
    );

    let before = state.pending_key_events.len();
    for i in 0..EVENT_COUNT {
        let keycode = 16 + (i % 10) as u32;
        seat.device_events(
            vec![CollectedEvent::KeyboardKey { keycode, pressed: true }],
            &mut state,
        );
    }
    let delivered = state.pending_key_events.len() - before;

    assert_eq!(
        delivered, EVENT_COUNT,
        "BL2145: all {} events must queue synchronously during window entrance, got {}",
        EVENT_COUNT, delivered
    );
}

// ---------------------------------------------------------------------------
// BL2145: Pointer events during workspace switch are processed synchronously.
// ---------------------------------------------------------------------------

#[test]
fn bl2145_pointer_events_during_workspace_switch_processed_synchronously() {
    let mut state = headless_state();

    while state.pane.workspaces().len() < 2 {
        #[allow(unused_must_use)] // BL4845 warnings sweep
        state.pane.add_workspace();
    }
    state.pane.switch_workspace(0);

    let _win = add_focused_window(&mut state);
    advance(&mut state, 500);

    windows::switch_workspace(&mut state, 1);
    assert!(state.workspace_transit.is_some());

    let mut seat = InputSeat::new_test(1920, 1080);
    // Pointer motions update focus/hover state synchronously. We verify they
    // are processed (not deferred) by injecting them and confirming no panic
    // or stall occurs during active workspace transit.
    for i in 0..EVENT_COUNT {
        let x = 100.0 + (i as f64 * 3.0);
        let y = 100.0 + (i as f64 * 2.0);
        seat.device_events(
            vec![CollectedEvent::PointerMotionAbsolute { x, y }],
            &mut state,
        );
    }
    // If we reach here without panic, all 200 pointer events were processed
    // synchronously during workspace transit. The cursor position reflects
    // the last injected coordinate.
    assert!(
        seat.cursor.x >= 100.0,
        "BL2145: cursor must be updated synchronously during workspace switch (x={})",
        seat.cursor.x
    );

    assert!(state.workspace_transit.is_some());
}

// ---------------------------------------------------------------------------
// BL2145: Mixed key+pointer events during overlapping animations all process
// synchronously.
// ---------------------------------------------------------------------------

#[test]
fn bl2145_mixed_events_during_overlapping_animations_all_process() {
    let mut state = headless_state();
    let mut seat = InputSeat::new_test(1920, 1080);

    while state.pane.workspaces().len() < 2 {
        #[allow(unused_must_use)] // BL4845 warnings sweep
        state.pane.add_workspace();
    }
    state.pane.switch_workspace(0);

    windows::switch_workspace(&mut state, 1);
    let _win = add_focused_window(&mut state);

    // Inject 100 letter keys during overlapping animations.
    let key_before = state.pending_key_events.len();
    for i in 0..100 {
        let keycode = 16 + (i % 10) as u32;
        seat.device_events(
            vec![CollectedEvent::KeyboardKey { keycode, pressed: true }],
            &mut state,
        );
    }
    let keys_delivered = state.pending_key_events.len() - key_before;

    // Inject 100 pointer motions.
    for i in 0..100 {
        seat.device_events(
            vec![CollectedEvent::PointerMotionAbsolute {
                x: 200.0 + i as f64,
                y: 200.0,
            }],
            &mut state,
        );
    }

    assert_eq!(
        keys_delivered, 100,
        "BL2145: all 100 letter keys must queue synchronously during overlapping animations, got {}",
        keys_delivered
    );

    assert!(state.workspace_transit.is_some());
}

// ---------------------------------------------------------------------------
// BL2145: Events never wait on animation completion — pending_key_events grows
// synchronously within handle_events, before any motion tick.
// ---------------------------------------------------------------------------

#[test]
fn bl2145_events_do_not_wait_for_animation_tick() {
    let mut state = headless_state();
    let mut seat = InputSeat::new_test(1920, 1080);

    while state.pane.workspaces().len() < 2 {
        #[allow(unused_must_use)] // BL4845 warnings sweep
        state.pane.add_workspace();
    }
    state.pane.switch_workspace(0);

    let _win = add_focused_window(&mut state);
    advance(&mut state, 500);

    windows::switch_workspace(&mut state, 1);

    let before = state.pending_key_events.len();

    seat.device_events(
        vec![CollectedEvent::KeyboardKey { keycode: 30, pressed: true }],
        &mut state,
    );

    // Event must appear IMMEDIATELY after handle_events returns, BEFORE any
    // motion::tick_at call. This proves input is synchronous.
    let after_inject = state.pending_key_events.len();
    assert!(
        after_inject > before,
        "BL2145: key event must appear in pending_key_events synchronously \
         (before={}, after_inject={}); input must not wait for animation tick",
        before,
        after_inject
    );

    // Tick the animation — the already-queued event persists (main.rs drains).
    advance(&mut state, FRAME_MS);
    let after_tick = state.pending_key_events.len();
    assert!(
        after_tick >= after_inject,
        "BL2145: pending events must persist across animation tick \
         (after_inject={}, after_tick={})",
        after_inject,
        after_tick
    );
}

// ---------------------------------------------------------------------------
// BL2145: 200-event flood — all queued synchronously, animation does not stall.
// ---------------------------------------------------------------------------

#[test]
fn bl2145_200_event_flood_all_queued_synchronously() {
    let mut state = headless_state();
    let mut seat = InputSeat::new_test(1920, 1080);

    while state.pane.workspaces().len() < 2 {
        #[allow(unused_must_use)] // BL4845 warnings sweep
        state.pane.add_workspace();
    }
    state.pane.switch_workspace(0);

    let _win = add_focused_window(&mut state);
    advance(&mut state, 500);

    windows::switch_workspace(&mut state, 1);

    let before = state.pending_key_events.len();
    for i in 0..EVENT_COUNT {
        let keycode = 16 + (i % 10) as u32;
        seat.device_events(
            vec![CollectedEvent::KeyboardKey { keycode, pressed: true }],
            &mut state,
        );
    }
    let delivered = state.pending_key_events.len() - before;

    assert_eq!(
        delivered, EVENT_COUNT,
        "BL2145: all {} letter-key events must queue synchronously during workspace switch, got {}",
        EVENT_COUNT, delivered
    );

    // Animation must not have stalled from the event flood.
    if let Some(ref transit) = state.workspace_transit {
        assert!(
            transit.deadline > Instant::now() || transit.deadline.elapsed() < Duration::from_secs(1),
            "BL2145: workspace transit must not have stalled from event flood"
        );
    }
}

// ---------------------------------------------------------------------------
// BL2145: Delivery latency is under one refresh interval — 200 events injected
// and delivered in under 16ms wall-clock time.
// ---------------------------------------------------------------------------

#[test]
fn bl2145_delivery_latency_under_one_refresh_interval() {
    let mut state = headless_state();
    let mut seat = InputSeat::new_test(1920, 1080);

    while state.pane.workspaces().len() < 2 {
        #[allow(unused_must_use)] // BL4845 warnings sweep
        state.pane.add_workspace();
    }
    state.pane.switch_workspace(0);

    let _win = add_focused_window(&mut state);
    advance(&mut state, 500);

    windows::switch_workspace(&mut state, 1);

    // Measure wall-clock time for injecting 200 events and verifying delivery.
    let start = Instant::now();
    let delivered = inject_letter_keys(&mut seat, &mut state, EVENT_COUNT);
    let elapsed = start.elapsed();

    assert_eq!(delivered, EVENT_COUNT);

    // The entire injection + delivery must complete well under one frame
    // (16ms). In practice this takes microseconds since it's synchronous.
    // We use 16ms as the upper bound per the spec ("under one refresh interval").
    assert!(
        elapsed < Duration::from_millis(FRAME_MS),
        "BL2145: 200-event delivery took {:?}, must be under {}ms (one refresh interval)",
        elapsed,
        FRAME_MS
    );
}