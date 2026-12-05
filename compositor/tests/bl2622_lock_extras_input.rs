//! BL2622 BL2623 (docs/design/lock-screen.md sections 3 and 4) through the input seat: Delete dismisses a lock-screen card, a swipe to the
//! right past 80 px (or a fast flick) dismisses the card under the pointer and a short slow one does not, a left swipe does nothing, Tab reaches the media buttons and a
//! click on one asks the player for that action.
use sankasi_compositor::input::{CollectedEvent, InputSeat};
use sankasi_compositor::session::idle_lock;
use sankasi_compositor::session::lock_extras::SwipeEnd;
use sankasi_compositor::session::lock_notices::{LockNotice, LockPolicy};
use sankasi_compositor::session::mpris::Command;
use sankasi_compositor::shell::lock_extras_paint;
use sankasi_compositor::state::{CompositorState, OutputConfig};

const BTN: u32 = 0x110;
const DELETE: u32 = 111;
const TAB: u32 = 15;

fn locked() -> (CompositorState, InputSeat) {
    let mut state = CompositorState::new(OutputConfig { name: "BL2622".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal });
    state.active_user = "robin".into();
    idle_lock::lock_now(&mut state);
    // the lock counts the host's login accounts: one, so Switch User is not in the Tab order of this test
    state.lock_prompt.user_count = 1;
    state.display_modes.reduced_motion = true;
    state.lock_policy = LockPolicy::Show;
    state.lock_notices = (0..3).map(|i| LockNotice { app: format!("App{i}"), summary: "s".into(), body: "b".into(), sensitive: false, time: 0 }).collect();
    (state, InputSeat::new_test(1920, 1080))
}
fn key(seat: &mut InputSeat, state: &mut CompositorState, keycode: u32) {
    seat.device_events(vec![CollectedEvent::KeyboardKey { keycode, pressed: true }, CollectedEvent::KeyboardKey { keycode, pressed: false }], state);
}
fn moved(seat: &mut InputSeat, state: &mut CompositorState, x: f64, y: f64) {
    seat.device_events(vec![CollectedEvent::PointerMotionAbsolute { x, y }], state);
}
fn button(seat: &mut InputSeat, state: &mut CompositorState, pressed: bool) {
    seat.device_events(vec![CollectedEvent::PointerButton { button: BTN, pressed }], state);
}
fn centre(r: (f32, f32, f32, f32)) -> (f64, f64) {
    ((r.0 + r.2 / 2.0) as f64, (r.1 + r.3 / 2.0) as f64)
}

#[test]
fn bl2622_delete_dismisses_the_top_card_or_the_one_under_the_pointer() {
    let (mut state, mut seat) = locked();
    key(&mut seat, &mut state, DELETE);
    assert_eq!(state.lock_prompt.notice_dismiss.map(|d| d.0), Some(0), "no card focused: the top one");
    assert_eq!(state.lock_prompt.finish_dismiss(true), Some(0));
    // the pointer over the second card focuses it: Delete dismisses that one
    let cards = lock_extras_paint::layout(&state, 1920, 1080, 1.0).cards;
    let (x, y) = centre(cards[1]);
    moved(&mut seat, &mut state, x, y);
    assert_eq!(state.lock_prompt.notice_focus, Some(1));
    key(&mut seat, &mut state, DELETE);
    assert_eq!(state.lock_prompt.notice_dismiss.map(|d| d.0), Some(1));
}

#[test]
fn bl2622_a_swipe_right_past_80_px_dismisses_and_a_short_slow_one_or_a_left_one_does_not() {
    let (mut state, mut seat) = locked();
    let cards = lock_extras_paint::layout(&state, 1920, 1080, 1.0).cards;
    let (x, y) = centre(cards[0]);
    // 100 px right
    moved(&mut seat, &mut state, x, y);
    button(&mut seat, &mut state, true);
    assert!(state.lock_prompt.swipe.is_some(), "a press on a card begins a swipe");
    moved(&mut seat, &mut state, x + 100.0, y);
    assert!(state.lock_prompt.swipe.unwrap().offset() > 0.0, "the card follows");
    button(&mut seat, &mut state, false);
    assert_eq!(state.lock_prompt.notice_dismiss.map(|d| d.0), Some(0), "past 80 px: dismissed");
    assert_eq!(state.lock_prompt.finish_dismiss(true), Some(0));
    state.lock_notices.remove(0);
    // 40 px, slowly: back to place
    let cards = lock_extras_paint::layout(&state, 1920, 1080, 1.0).cards;
    let (x, y) = centre(cards[0]);
    moved(&mut seat, &mut state, x, y);
    button(&mut seat, &mut state, true);
    std::thread::sleep(std::time::Duration::from_millis(250));
    moved(&mut seat, &mut state, x + 40.0, y);
    assert_eq!(state.lock_prompt.swipe.unwrap().end(), SwipeEnd::Cancel);
    button(&mut seat, &mut state, false);
    assert!(state.lock_prompt.notice_dismiss.is_none() && state.lock_prompt.swipe.is_none(), "a short slow swipe returns the card");
    // to the left: nothing
    moved(&mut seat, &mut state, x, y);
    button(&mut seat, &mut state, true);
    moved(&mut seat, &mut state, x - 150.0, y);
    button(&mut seat, &mut state, false);
    assert!(state.lock_prompt.notice_dismiss.is_none(), "a left swipe does nothing");
}

#[test]
fn bl2623_a_click_on_a_media_button_asks_the_player_and_tab_reaches_the_buttons() {
    let (mut state, mut seat) = locked();
    state.lock_notices.clear();
    state.mpris_title = "Blue in Green".into();
    state.mpris_artist = "Miles Davis".into();
    state.mpris_playback_status = "Playing".into();
    let m = lock_extras_paint::layout(&state, 1920, 1080, 1.0).media.expect("the media row");
    for (i, want) in [(0usize, Command::Previous), (1, Command::PlayPause), (2, Command::Next)] {
        let (x, y) = centre(m.buttons[i]);
        moved(&mut seat, &mut state, x, y);
        assert_eq!(state.lock_prompt.media_hover, Some(i));
        button(&mut seat, &mut state, true);
        assert_eq!(state.lock_prompt.media_down, Some(i));
        button(&mut seat, &mut state, false);
        assert_eq!(state.lock_prompt.media_command.take(), Some(want));
    }
    // a press that slides off the button before the release does nothing
    let (x, y) = centre(m.buttons[1]);
    moved(&mut seat, &mut state, x, y);
    button(&mut seat, &mut state, true);
    moved(&mut seat, &mut state, 10.0, 10.0);
    button(&mut seat, &mut state, false);
    assert_eq!(state.lock_prompt.media_command, None);
    // Tab: the field, then the three buttons; Enter presses the focused one
    key(&mut seat, &mut state, TAB);
    assert_eq!(state.lock_prompt.media_focus, Some(0));
    key(&mut seat, &mut state, TAB);
    key(&mut seat, &mut state, 28);
    assert_eq!(state.lock_prompt.media_command.take(), Some(Command::PlayPause));
}
