//! Real key-down/key-up handling, including transfer between physical Alt keys.
use super::*;
use crate::{
    state::{CompositorState, OutputConfig, Rect, WindowId},
    windows,
};

fn desk() -> CompositorState {
    let mut state = CompositorState::new(OutputConfig {
        physical_size: (1280, 720),
        scale: 1.0,
        ..Default::default()
    });
    state.display_modes.reduced_motion = true;
    for id in 1..=3 {
        windows::add_window(
            &mut state,
            WindowId(id),
            format!("BL986 {id}"),
            Rect {
                x: 40 * id as i32,
                y: 80,
                width: 300,
                height: 220,
            },
            // BL9777: Alt+Tab lists apps; three apps so the switcher has three entries
            format!("bl986.app{id}"),
        );
    }
    for id in [3, 2, 1] {
        windows::set_focus(&mut state, Some(WindowId(id)));
    }
    state
}
fn key(seat: &mut InputSeat, state: &mut CompositorState, code: u32, pressed: bool) {
    seat.handle_events(
        vec![CollectedEvent::KeyboardKey {
            keycode: code,
            pressed,
        }],
        state,
    );
}

#[test]
fn bl986_switcher_waits_for_the_last_alt_release_through_the_real_key_path() {
    for (first, second) in [(56, 100), (100, 56)] {
        for lose_focus in [false, true] {
            let mut state = desk();
            let mut seat = InputSeat::new_test(1280, 720);
            key(&mut seat, &mut state, first, true);
            key(&mut seat, &mut state, 15, true);
            key(&mut seat, &mut state, 15, false);
            assert_eq!(state.focused_window, Some(WindowId(1)));
            assert_eq!(state.switcher.as_ref().unwrap().index, 1);
            key(&mut seat, &mut state, second, true);
            if lose_focus {
                windows::set_focus(&mut state, None);
            }
            let focus_before_release = state.focused_window;
            key(&mut seat, &mut state, first, false);
            assert!(
                seat.keymap.get_modifiers().alt,
                "another Alt modifier remains held"
            );
            assert!(state.switcher.is_some(),"first Alt release must not commit while the second remains held (first={first}, focus_lost={lose_focus})");
            assert_eq!(state.focused_window, focus_before_release);
            key(&mut seat, &mut state, 15, true);
            key(&mut seat, &mut state, 15, false);
            assert_eq!(
                state.switcher.as_ref().unwrap().index,
                2,
                "Tab still advances while the second Alt is held"
            );
            assert_eq!(state.focused_window, focus_before_release);
            let selected = state.switcher.as_ref().unwrap().order[2];
            assert_eq!(selected, WindowId(3));
            key(&mut seat, &mut state, second, false);
            assert!(!seat.keymap.get_modifiers().alt);
            assert!(state.switcher.is_none());
            assert_eq!(state.focused_window, Some(selected));
            assert!(state.windows[&selected].focused);
            assert_eq!(windows::switcher_order(&state)[0], selected);
            assert!(
                state
                    .pending_key_events
                    .iter()
                    .all(|event| event.keycode != 15),
                "neither Tab half may leak to the application"
            );
            for code in [first, second] {
                assert!(
                    state
                        .pending_key_events
                        .iter()
                        .any(|event| event.keycode == code && !event.pressed),
                    "modifier releases must still reach the client keyboard state"
                );
            }
        }
    }
}
