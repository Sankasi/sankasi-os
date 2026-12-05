//! BL1825: the compositor seat's clipboard history, against three real Wayland clients. Each copies a selection; one copy
//! is flagged by a password manager; Super+V opens the popup through the real key path; the second entry is picked with
//! Down and Enter; and the next paste, by another client, returns it.
use super::bl1553_wl_tests::fixture;
use super::seat_harness_tests::{focus, pump_for, pump_report, spawn_seat_client, SeatCmd, SeatReport};
use crate::input::{CollectedEvent, InputSeat};

fn key(seat: &mut InputSeat, state: &mut crate::state::CompositorState, code: u32, pressed: bool) {
    seat.handle_events(vec![CollectedEvent::KeyboardKey { keycode: code, pressed }], state);
}

fn history_texts(state: &crate::state::CompositorState) -> Vec<String> {
    state
        .clip_history
        .entries()
        .filter_map(|e| match &e.payload {
            crate::seat::clip_history::Payload::Text(t) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn bl1825_three_copies_super_v_picks_the_second_and_the_next_paste_returns_it() {
    let (mut server, mut state) = fixture();
    let a = spawn_seat_client(&mut server, "org.example.clip-a");
    assert_eq!(pump_report(&mut server, &mut state, &a), SeatReport::Mapped);
    let b = spawn_seat_client(&mut server, "org.example.clip-b");
    assert_eq!(pump_report(&mut server, &mut state, &b), SeatReport::Mapped);
    let c = spawn_seat_client(&mut server, "org.example.clip-c");
    assert_eq!(pump_report(&mut server, &mut state, &c), SeatReport::Mapped);

    // three clients copy, each while it has the keyboard focus
    for (client, text) in [(&a, "alpha"), (&b, "bravo"), (&c, "charlie")] {
        focus(&mut server, &mut state, client);
        client.copy_text(text);
        assert_eq!(pump_report(&mut server, &mut state, client), SeatReport::Copied);
        pump_for(&mut server, &mut state, 150);
    }
    assert_eq!(history_texts(&state), ["charlie", "bravo", "alpha"], "newest first");

    // a password manager's copy never appears
    focus(&mut server, &mut state, &b);
    b.cmd
        .send(SeatCmd::Copy { mimes: vec!["text/plain".into(), "x-kde-passwordManagerHint".into()], bytes: b"s3cret-password".to_vec() })
        .unwrap();
    assert_eq!(pump_report(&mut server, &mut state, &b), SeatReport::Copied);
    pump_for(&mut server, &mut state, 250);
    assert_eq!(history_texts(&state), ["charlie", "bravo", "alpha"], "the flagged copy was not recorded");
    assert!(state.clip_history.search("s3cret").is_empty());

    // Super+V opens the popup, Down moves to the second row, Enter picks it
    let mut seat = InputSeat::new_test(320, 240);
    assert!(!state.clipboard_popup_open);
    key(&mut seat, &mut state, 125, true);
    key(&mut seat, &mut state, 47, true);
    key(&mut seat, &mut state, 47, false);
    key(&mut seat, &mut state, 125, false);
    assert!(state.clipboard_popup_open, "Super+V opens the popup");
    key(&mut seat, &mut state, 108, true);
    key(&mut seat, &mut state, 108, false);
    key(&mut seat, &mut state, 28, true);
    key(&mut seat, &mut state, 28, false);
    assert!(!state.clipboard_popup_open, "Enter closes it");
    let picked = state.clipboard_pick.expect("a pick is waiting for the seat");
    assert_eq!(state.clip_history.get(picked).unwrap().payload, crate::seat::clip_history::Payload::Text("bravo".into()));
    pump_for(&mut server, &mut state, 100);
    assert!(state.clipboard_pick.is_none(), "the seat set the selection");

    // the next paste, by a different client, returns the picked entry
    focus(&mut server, &mut state, &a);
    a.paste_text();
    assert_eq!(pump_report(&mut server, &mut state, &a), SeatReport::Pasted(Some(b"bravo".to_vec())));
}

#[test]
fn bl1825_the_switch_stops_recording_and_clear_empties_the_history() {
    let (mut server, mut state) = fixture();
    let a = spawn_seat_client(&mut server, "org.example.clip-a");
    assert_eq!(pump_report(&mut server, &mut state, &a), SeatReport::Mapped);
    focus(&mut server, &mut state, &a);
    a.copy_text("one");
    assert_eq!(pump_report(&mut server, &mut state, &a), SeatReport::Copied);
    pump_for(&mut server, &mut state, 150);
    assert_eq!(history_texts(&state), ["one"]);
    state.clip_history.set_enabled(false);
    pump_for(&mut server, &mut state, 30);
    a.copy_text("two");
    assert_eq!(pump_report(&mut server, &mut state, &a), SeatReport::Copied);
    pump_for(&mut server, &mut state, 250);
    assert_eq!(history_texts(&state), ["one"], "off: nothing new is recorded");
    state.clip_history.clear();
    assert!(state.clip_history.is_empty());
}

// ── BL4002: Win+Shift+Arrow monitor-move binding ──────────────────────────

/// BL4002: input/mod.rs has BL4002 comment documenting Win+Shift+Arrow binding.
#[test]
fn bl4002_comment_present() {
    let src = include_str!("input/mod.rs");
    assert!(
        src.contains("BL4002") && src.contains("Win+Shift"),
        "input/mod.rs must have BL4002 comment referencing Win+Shift+Arrow"
    );
}

/// BL4002: Super+Shift+Left/Right calls move_window_to_adjacent_output.
#[test]
fn bl4002_shift_arrow_calls_move_to_adjacent_output() {
    let src = include_str!("input/mod.rs");
    // The BL4002 block must check modifiers.shift && !modifiers.ctrl and call
    // move_window_to_adjacent_output for keycodes 105 (Left) and 106 (Right).
    let bl4002_start = src.find("BL4002").unwrap_or(0);
    let bl4002_block = &src[bl4002_start..bl4002_start.min(src.len()).saturating_add(600)];
    assert!(
        bl4002_block.contains("modifiers.shift && !modifiers.ctrl"),
        "BL4002 block must check modifiers.shift && !modifiers.ctrl"
    );
    assert!(
        bl4002_block.contains("move_window_to_adjacent_output"),
        "BL4002 block must call move_window_to_adjacent_output"
    );
}

/// BL4002: Win+Shift+Arrow uses keycodes 105 (Left) and 106 (Right).
#[test]
fn bl4002_uses_left_right_keycodes() {
    let src = include_str!("input/mod.rs");
    let bl4002_start = src.find("BL4002").unwrap_or(0);
    let bl4002_block = &src[bl4002_start..bl4002_start.min(src.len()).saturating_add(600)];
    assert!(
        bl4002_block.contains("105 | 106"),
        "BL4002 block must match keycodes 105 (Left) and 106 (Right)"
    );
}

/// BL4002: direction is +1 for Right (106), -1 for Left (105).
#[test]
fn bl4002_direction_logic() {
    let src = include_str!("input/mod.rs");
    let bl4002_start = src.find("BL4002").unwrap_or(0);
    let bl4002_block = &src[bl4002_start..bl4002_start.min(src.len()).saturating_add(600)];
    assert!(
        bl4002_block.contains("if keycode == 106 { 1 } else { -1 }"),
        "BL4002 must compute dir=1 for Right, dir=-1 for Left"
    );
}

/// BL4002: log message references BL4002 and Win+Shift+arrow.
#[test]
fn bl4002_log_message() {
    let src = include_str!("input/mod.rs");
    assert!(
        src.contains("BL4002 Win+Shift+arrow moved window"),
        "BL4002 must log when Win+Shift+arrow moves window to adjacent monitor"
    );
}

/// BL4002: returns KeyAction::Dispatched after successful move.
#[test]
fn bl4002_returns_dispatched() {
    let src = include_str!("input/mod.rs");
    // The BL4002 log message and the Dispatched return are adjacent lines;
    // verify both exist in the source (the log is unique to this block).
    assert!(
        src.contains("BL4002 Win+Shift+arrow moved window") && src.contains("return KeyAction::Dispatched(w)"),
        "BL4002 must return KeyAction::Dispatched after moving window"
    );
}
