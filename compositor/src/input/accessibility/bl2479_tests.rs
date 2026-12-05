//! BL2479: with Sticky Keys on, a modifier released alone is latched for the next key, and the compositor names the latched
//! modifiers (`CompositorState::sticky_latched`, published for the top bar's indicator) from its release to that next key.
use super::super::{CollectedEvent, InputSeat};
use super::{KeyboardFilter, Preferences};
use crate::state::{CompositorState, OutputConfig};
use std::time::{Duration, Instant};

fn setup(sticky: bool) -> (InputSeat, CompositorState, Instant) {
    let mut seat = InputSeat::new_test(1280, 720);
    seat.accessibility = KeyboardFilter { prefs: Preferences { sticky_keys: sticky, ..Default::default() }, ..Default::default() };
    let mut state = CompositorState::new(OutputConfig { name: "BL2479".into(), physical_size: (1280, 720), scale: 1.0, refresh_hz: 60, ..Default::default() });
    state.keyboard_layer = true;
    (seat, state, Instant::now())
}

fn key(seat: &mut InputSeat, state: &mut CompositorState, start: Instant, ms: u64, code: u32, pressed: bool) {
    seat.device_events_at(vec![CollectedEvent::KeyboardKey { keycode: code, pressed }], state, start + Duration::from_millis(ms));
}

#[test]
fn bl2479_shift_released_alone_is_latched_and_named_until_the_next_key_which_comes_out_uppercase() {
    let (mut seat, mut state, t) = setup(true);
    key(&mut seat, &mut state, t, 0, 42, true);
    assert_eq!(state.sticky_latched, "", "held, not latched yet");
    key(&mut seat, &mut state, t, 1, 42, false);
    assert_eq!(state.sticky_latched, "Shift", "released alone: latched, and the bar can show it");
    assert_eq!(seat.keymap.text_for(30), "A", "the next key is uppercase");
    key(&mut seat, &mut state, t, 2, 30, true);
    assert_eq!(state.sticky_latched, "", "used by the next key: the indicator goes");
    key(&mut seat, &mut state, t, 3, 30, false);
    assert_eq!(seat.keymap.text_for(30), "a", "and one key only");
}

#[test]
fn bl2479_several_latched_modifiers_are_named_together_and_without_sticky_keys_nothing_is() {
    let (mut seat, mut state, t) = setup(true);
    key(&mut seat, &mut state, t, 0, 42, true);
    key(&mut seat, &mut state, t, 1, 42, false);
    key(&mut seat, &mut state, t, 2, 29, true);
    key(&mut seat, &mut state, t, 3, 29, false);
    assert_eq!(state.sticky_latched, "Ctrl+Shift");
    let (mut seat, mut state, t) = setup(false);
    key(&mut seat, &mut state, t, 0, 42, true);
    key(&mut seat, &mut state, t, 1, 42, false);
    assert_eq!(state.sticky_latched, "", "Sticky Keys off: no latching, no indicator");
    assert_eq!(seat.keymap.text_for(30), "a");
}
