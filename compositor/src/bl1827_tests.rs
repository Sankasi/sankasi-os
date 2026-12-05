//! BL1827: the emoji picker against real Wayland clients. Super+period opens it through the real key path; typing "smile"
//! searches; Enter inserts the first result into the focused client's text field (zwp_text_input_v3 commit_string); a client
//! with no text field gets it on the clipboard and the "Copied" notice; the Recent row survives a restart of the picker.
use super::bl1553_wl_tests::fixture;
use super::seat_harness_tests::{focus, pump_for, pump_report, spawn_seat_client_with, SeatCmd, SeatReport};
use crate::input::{CollectedEvent, InputSeat};
use crate::seat::emoji_picker::EmojiPicker;

fn key(seat: &mut InputSeat, state: &mut crate::state::CompositorState, code: u32, pressed: bool) {
    seat.handle_events(vec![CollectedEvent::KeyboardKey { keycode: code, pressed }], state);
}

fn tap(seat: &mut InputSeat, state: &mut crate::state::CompositorState, code: u32) {
    key(seat, state, code, true);
    key(seat, state, code, false);
}

/// Super+period, then "smile" typed on the keyboard, in evdev codes.
fn open_and_search_smile(seat: &mut InputSeat, state: &mut crate::state::CompositorState) {
    key(seat, state, 125, true);
    tap(seat, state, 52);
    key(seat, state, 125, false);
    assert!(state.emoji_picker.open, "Super+period opens the picker");
    for code in [31, 50, 23, 38, 18] {
        tap(seat, state, code); // s m i l e
    }
    assert_eq!(state.emoji_picker.query, "smile");
}

#[test]
fn bl1827_search_smile_pick_the_first_and_the_text_field_gets_commit_string_and_recent_survives_a_restart() {
    let home = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_STATE_HOME", home.path());
    let (mut server, mut state) = fixture();
    state.emoji_picker = EmojiPicker::load();
    let a = spawn_seat_client_with(&mut server, "org.example.emoji-a", true);
    assert_eq!(pump_report(&mut server, &mut state, &a), SeatReport::Mapped);
    focus(&mut server, &mut state, &a);
    pump_for(&mut server, &mut state, 100); // the client got the text-input enter and enabled its field

    let mut seat = InputSeat::new_test(320, 240);
    open_and_search_smile(&mut seat, &mut state);
    let results = state.emoji_picker.results();
    assert!(results.len() > 3, "several smiling emoji");
    let first = results[0].clone();
    tap(&mut seat, &mut state, 28); // Enter
    assert!(!state.emoji_picker.open, "Enter closes the picker");
    assert_eq!(state.emoji_pick.as_deref(), Some(first.as_str()));
    pump_for(&mut server, &mut state, 150);
    assert!(state.emoji_pick.is_none(), "the seat inserted it");

    // the client's text field received commit_string with that emoji
    a.cmd.send(SeatCmd::TakeCommitted).unwrap();
    assert_eq!(pump_report(&mut server, &mut state, &a), SeatReport::Committed(vec![first.clone()]));
    assert!(state.emoji_toast.is_none(), "no Copied notice when it was typed");

    // the Recent row holds it, and holds it after a restart of the picker
    assert_eq!(state.emoji_picker.recents.items()[0], first);
    let restarted = EmojiPicker::load();
    assert_eq!(restarted.recents.items()[0], first, "persisted across a restart");
    crate::tenv::remove_var("XDG_STATE_HOME");
}

#[test]
fn bl1827_a_client_without_a_text_field_gets_the_emoji_on_the_clipboard_and_a_copied_notice() {
    let home = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_STATE_HOME", home.path());
    let (mut server, mut state) = fixture();
    let a = spawn_seat_client_with(&mut server, "org.example.emoji-plain", false);
    assert_eq!(pump_report(&mut server, &mut state, &a), SeatReport::Mapped);
    focus(&mut server, &mut state, &a);
    let mut seat = InputSeat::new_test(320, 240);
    open_and_search_smile(&mut seat, &mut state);
    let first = state.emoji_picker.results()[0].clone();
    tap(&mut seat, &mut state, 28);
    pump_for(&mut server, &mut state, 150);
    let (text, _) = state.emoji_toast.clone().expect("a Copied notice");
    assert_eq!(text, "Copied");
    a.paste_text();
    assert_eq!(pump_report(&mut server, &mut state, &a), SeatReport::Pasted(Some(first.into_bytes())));
    crate::tenv::remove_var("XDG_STATE_HOME");
}

#[test]
fn bl1827_escape_closes_without_inserting_and_arrows_tab_and_tone_keys_act() {
    let (_server, mut state) = fixture();
    let mut seat = InputSeat::new_test(320, 240);
    key(&mut seat, &mut state, 125, true);
    tap(&mut seat, &mut state, 52);
    key(&mut seat, &mut state, 125, false);
    assert!(state.emoji_picker.open);
    tap(&mut seat, &mut state, 106); // Right
    assert_eq!(state.emoji_picker.selected, 1);
    tap(&mut seat, &mut state, 108); // Down: a row of 8
    assert_eq!(state.emoji_picker.selected, 9);
    tap(&mut seat, &mut state, 15); // Tab: the first category
    assert_eq!(state.emoji_picker.category, Some(0));
    tap(&mut seat, &mut state, 109); // Page Down: first skin tone
    assert_eq!(state.emoji_picker.tone, 1);
    tap(&mut seat, &mut state, 1); // Escape
    assert!(!state.emoji_picker.open);
    assert!(state.emoji_pick.is_none(), "nothing was picked");
}
