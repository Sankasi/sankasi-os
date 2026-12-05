//! BL2480 (accessibility/slow-keys, P2): Slow Keys with 500 ms acceptance
//! delay must ignore key presses held < 500 ms and accept those held ≥ 500 ms;
//! an audible tick plays on acceptance.
//!
//! Tests use the headless seat harness to simulate key events at precise
//! timestamps and verify both the filtering behaviour and the tick sound.

use super::super::{CollectedEvent, InputSeat};
use super::{KeyboardFilter, Preferences};
use crate::sounds;
use crate::state::{CompositorState, OutputConfig};
use sankasi_sound::testing::FakePlayer;
use std::time::{Duration, Instant};

fn bl2480_setup(delay_ms: u64) -> (InputSeat, CompositorState, Instant) {
    let mut seat = InputSeat::new_test(1280, 720);
    seat.accessibility = KeyboardFilter {
        prefs: Preferences {
            slow_keys: true,
            slow_keys_delay_ms: delay_ms,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut state = CompositorState::new(OutputConfig {
        name: "BL2480".into(),
        physical_size: (1280, 720),
        scale: 1.0,
        refresh_hz: 60,
        ..Default::default()
    });
    state.keyboard_layer = true;
    (seat, state, Instant::now())
}

fn bl2480_setup_off() -> (InputSeat, CompositorState, Instant) {
    let mut seat = InputSeat::new_test(1280, 720);
    seat.accessibility = KeyboardFilter {
        prefs: Preferences {
            slow_keys: false,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut state = CompositorState::new(OutputConfig {
        name: "BL2480-off".into(),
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
        vec![CollectedEvent::KeyboardKey {
            keycode: code,
            pressed,
        }],
        state,
        start + Duration::from_millis(ms),
    );
}

fn keys(state: &CompositorState) -> Vec<(u32, bool)> {
    state
        .pending_key_events
        .iter()
        .map(|k| (k.keycode, k.pressed))
        .collect()
}

// ---------------------------------------------------------------------------
// BL2480-1: Key held 200 ms with 500 ms delay is rejected (no output).
// ---------------------------------------------------------------------------

#[test]
fn bl2480_tap_200ms_rejected_with_500ms_delay() {
    let (mut seat, mut state, now) = bl2480_setup(500);

    // Press 'x' (keycode 45) at t=0, release at t=200ms.
    key(&mut seat, &mut state, now, 0, 45, true);
    key(&mut seat, &mut state, now, 200, 45, false);

    // Process events well past the 500ms window to ensure no late delivery.
    seat.device_events_at(vec![], &mut state, now + Duration::from_millis(600));

    assert!(
        keys(&state).is_empty(),
        "BL2480: 200ms tap must be rejected with 500ms slow-keys delay, got {:?}",
        keys(&state)
    );
}

// ---------------------------------------------------------------------------
// BL2480-2: Key held 600 ms with 500 ms delay is accepted.
// ---------------------------------------------------------------------------

#[test]
fn bl2480_hold_600ms_accepted_with_500ms_delay() {
    let (mut seat, mut state, now) = bl2480_setup(500);

    // Press 'x' (keycode 45) at t=0.
    key(&mut seat, &mut state, now, 0, 45, true);

    // Before 500ms: no delivery.
    seat.device_events_at(vec![], &mut state, now + Duration::from_millis(499));
    assert!(
        keys(&state).is_empty(),
        "BL2480: key must not be delivered before 500ms delay"
    );

    // At 500ms: key is accepted.
    seat.device_events_at(vec![], &mut state, now + Duration::from_millis(500));
    let d = keys(&state);
    assert!(
        d.contains(&(45, true)),
        "BL2480: key held ≥500ms must be accepted, got {:?}",
        d
    );

    // Release produces the key-up event.
    key(&mut seat, &mut state, now, 600, 45, false);
    let d = keys(&state);
    assert!(
        d.contains(&(45, false)),
        "BL2480: key release must produce key-up, got {:?}",
        d
    );
}

// ---------------------------------------------------------------------------
// BL2480-3: Audible tick plays on slow-keys acceptance.
// ---------------------------------------------------------------------------

#[test]
fn bl2480_tick_sound_plays_on_acceptance() {
    let fp = FakePlayer::install();
    let _on = sounds::tests_enable();

    let (mut seat, mut state, now) = bl2480_setup(500);

    // Press 'x' at t=0.
    key(&mut seat, &mut state, now, 0, 45, true);

    // No sound before acceptance.
    seat.device_events_at(vec![], &mut state, now + Duration::from_millis(499));
    assert!(
        fp.played().is_empty(),
        "BL2480: no tick before acceptance, got {:?}",
        fp.played()
    );

    // At 500ms: key accepted AND tick plays.
    seat.device_events_at(vec![], &mut state, now + Duration::from_millis(500));
    let played = fp.played_n(1, Duration::from_secs(3));
    assert!(
        played.iter().any(|s| s.contains("audio-volume-change")),
        "BL2480: tick sound must play on slow-keys acceptance, got {:?}",
        played
    );
}

// ---------------------------------------------------------------------------
// BL2480-4: No tick sound when slow-keys is disabled.
// ---------------------------------------------------------------------------

#[test]
fn bl2480_no_tick_when_slow_keys_disabled() {
    let fp = FakePlayer::install();
    let _on = sounds::tests_enable();

    let (mut seat, mut state, now) = bl2480_setup_off();

    // Press and release 'x' immediately (no slow-keys filtering).
    key(&mut seat, &mut state, now, 0, 45, true);
    key(&mut seat, &mut state, now, 10, 45, false);

    // Key should be delivered immediately without any tick sound.
    let d = keys(&state);
    assert!(
        d.contains(&(45, true)),
        "BL2480: key must be delivered immediately when slow-keys off"
    );
    assert!(
        fp.played().is_empty(),
        "BL2480: no tick when slow-keys disabled, got {:?}",
        fp.played()
    );
}

// ---------------------------------------------------------------------------
// BL2480-5: Boundary — key held exactly 500 ms is accepted.
// ---------------------------------------------------------------------------

#[test]
fn bl2480_hold_exactly_500ms_is_accepted() {
    let (mut seat, mut state, now) = bl2480_setup(500);

    key(&mut seat, &mut state, now, 0, 45, true);

    // Exactly at the boundary.
    seat.device_events_at(vec![], &mut state, now + Duration::from_millis(500));
    let d = keys(&state);
    assert!(
        d.contains(&(45, true)),
        "BL2480: key held exactly 500ms must be accepted, got {:?}",
        d
    );
}

// ---------------------------------------------------------------------------
// BL2480-6: Multiple keys — only held keys are accepted, short taps rejected.
// ---------------------------------------------------------------------------

#[test]
fn bl2480_mixed_taps_and_holds() {
    let (mut seat, mut state, now) = bl2480_setup(500);

    // Tap 'a' (keycode 30) for 200ms — should be rejected.
    key(&mut seat, &mut state, now, 0, 30, true);
    key(&mut seat, &mut state, now, 200, 30, false);

    // Hold 'b' (keycode 48) for 600ms — should be accepted.
    key(&mut seat, &mut state, now, 100, 48, true);

    // Process past both deadlines.
    seat.device_events_at(vec![], &mut state, now + Duration::from_millis(700));

    let d = keys(&state);
    assert!(
        !d.iter().any(|(k, _)| *k == 30),
        "BL2480: short tap of 'a' must be rejected, got {:?}",
        d
    );
    assert!(
        d.contains(&(48, true)),
        "BL2480: held 'b' must be accepted, got {:?}",
        d
    );
}