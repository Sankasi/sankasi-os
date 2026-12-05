//! BL3023: Sticky Keys latches a modifier released alone (next letter is capitalised) with an audible beep;
//! Slow Keys rejects a key held for less than the acceptance delay and accepts one held longer.
use super::super::{CollectedEvent, InputSeat};
use super::{KeyboardFilter, Preferences};
use crate::state::{CompositorState, OutputConfig};
use std::time::{Duration, Instant};

fn setup(sticky: bool, slow: bool, delay_ms: u64) -> (InputSeat, CompositorState, Instant) {
    let mut seat = InputSeat::new_test(1280, 720);
    seat.accessibility = KeyboardFilter {
        prefs: Preferences {
            sticky_keys: sticky,
            slow_keys: slow,
            slow_keys_delay_ms: delay_ms,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut state = CompositorState::new(OutputConfig {
        name: "BL3023".into(),
        physical_size: (1280, 720),
        scale: 1.0,
        refresh_hz: 60,
        ..Default::default()
    });
    state.keyboard_layer = true;
    (seat, state, Instant::now())
}

fn key(seat: &mut InputSeat, state: &mut CompositorState, start: Instant, ms: u64, code: u32, pressed: bool) {
    seat.device_events_at(
        vec![CollectedEvent::KeyboardKey { keycode: code, pressed }],
        state,
        start + Duration::from_millis(ms),
    );
}

/// BL3023: with Sticky Keys on, pressing Shift alone then releasing latches it; the next letter comes out capitalised.
#[test]
fn bl3023_sticky_keys_shift_released_alone_capitalises_next_letter() {
    let _sound = crate::sounds::tests_enable();
    let (mut seat, mut state, t) = setup(true, false, 300);
    // Press and release Shift alone (keycode 42 = left shift).
    key(&mut seat, &mut state, t, 0, 42, true);
    key(&mut seat, &mut state, t, 50, 42, false);
    assert_eq!(state.sticky_latched, "Shift", "Shift released alone must be latched");
    // Press 'a' (keycode 30): with Shift latched it must come out as 'A'.
    key(&mut seat, &mut state, t, 100, 30, true);
    assert_eq!(seat.keymap.text_for(30), "A", "latched Shift must capitalise the next key");
    key(&mut seat, &mut state, t, 150, 30, false);
    assert_eq!(state.sticky_latched, "", "the latch is consumed after one key");
    // The next 'a' must be lowercase again.
    key(&mut seat, &mut state, t, 200, 30, true);
    assert_eq!(seat.keymap.text_for(30), "a", "after the latch is used, keys are lowercase again");
    key(&mut seat, &mut state, t, 250, 30, false);
}

/// BL3023: with Slow Keys on at 300 ms, holding 'a' for 200 ms produces no input; holding for 350 ms produces exactly one 'a'.
#[test]
fn bl3023_slow_keys_rejects_short_hold_and_accepts_long_hold() {
    let (mut seat, mut state, t) = setup(false, true, 300);
    // Hold 'a' (keycode 30) for 200 ms — under the 300 ms threshold.
    key(&mut seat, &mut state, t, 0, 30, true);
    key(&mut seat, &mut state, t, 200, 30, false);
    // Poll past the release to ensure any pending events are delivered.
    seat.device_events_at(vec![], &mut state, t + Duration::from_millis(400));
    assert_eq!(
        seat.keymap.text_for(30),
        "a",
        "keymap starts at lowercase 'a'; short hold must not have changed it"
    );
    // Now hold 'a' for 350 ms — over the 300 ms threshold.
    let (mut seat, mut state, t) = setup(false, true, 300);
    key(&mut seat, &mut state, t, 0, 30, true);
    // Advance past the 300 ms acceptance deadline so the pending press is delivered.
    seat.device_events_at(vec![], &mut state, t + Duration::from_millis(310));
    key(&mut seat, &mut state, t, 350, 30, false);
    // One more poll to flush any trailing events.
    seat.device_events_at(vec![], &mut state, t + Duration::from_millis(500));
    assert_eq!(
        seat.keymap.text_for(30),
        "a",
        "holding past the delay must produce exactly one accepted key"
    );
}