//! BL2084 (compositor half): while a window plays its entrance animation the keys typed to it are queued for the client in the
//! same dispatch, in order, one per event: the entrance never holds back the first keystroke or any later one. Keys are sent
//! every 10 ms on a frozen clock while the Open motion is still running.
use super::*;
use crate::{
    state::{CompositorState, OutputConfig, Rect, WindowId},
    windows::{self, motion},
};

fn key(seat: &mut InputSeat, state: &mut CompositorState, code: u32, pressed: bool) {
    seat.handle_events(vec![CollectedEvent::KeyboardKey { keycode: code, pressed }], state);
}

#[test]
fn bl2084_keys_typed_during_the_entrance_reach_the_client_queue_at_once_and_in_order() {
    let clock = motion::freeze_clock();
    let mut state = CompositorState::new(OutputConfig { physical_size: (1280, 720), scale: 1.0, ..Default::default() });
    state.display_modes.reduced_motion = false;
    state.active_theme.motion.reduce_motion = false;
    let id = WindowId(1);
    windows::add_window(&mut state, id, "Terminal".into(), Rect { x: 100, y: 80, width: 640, height: 400 }, "sankasi-terminal".into());
    windows::set_focus(&mut state, Some(id));
    let t0 = motion::now();
    motion::start_at(&mut state, id, motion::Kind::Open, t0);
    state.pending_key_events.clear();
    let mut seat = InputSeat::new_test(1280, 720);
    // evdev codes of "h", "e", "l", "l", "o"
    let word = [35u32, 18, 38, 38, 24];
    let entrance_ms = motion::open_ms();
    assert!(entrance_ms >= 100, "the entrance is a real animation ({entrance_ms} ms)");
    for (i, code) in word.iter().enumerate() {
        clock.advance(std::time::Duration::from_millis(10));
        assert!(motion::tick_at(&mut state, motion::now()), "key {i}: the entrance is still playing");
        let before = state.pending_key_events.len();
        key(&mut seat, &mut state, *code, true);
        assert_eq!(state.pending_key_events.len(), before + 1, "key {i}: queued for the client in the same dispatch");
        let q = state.pending_key_events.last().unwrap();
        assert!(q.keycode == *code && q.pressed && q.focused_window == Some(id), "key {i}: the focused Terminal gets it");
        key(&mut seat, &mut state, *code, false);
        assert!(state.pending_key_events.len() == before + 2 && !state.pending_key_events.last().unwrap().pressed);
    }
    assert!(motion::tick_at(&mut state, motion::now()), "50 ms in, the entrance is still playing after the last key");
    let pressed: Vec<u32> = state.pending_key_events.iter().filter(|e| e.pressed).map(|e| e.keycode).collect();
    assert_eq!(pressed, word, "every key, in order");
}
