//! BL2710 (P0): the password the lock screen hands to PAM is exactly what was typed. The owner could not unlock the test machine and its journal shows
//! pam_unix rejecting what PAM was given, so this types a known password through the real input seat, with the real keymap and the real
//! shift and caps handling, into a lock whose PAM stack (the test's own service for `sankasi-shell`, run through the real libpam) accepts
//! only that exact byte string, and asserts both the bytes the prompt submits and the unlock.
//!
//! The password has capitals (shifted letters and Caps Lock), digits, shifted symbols, unshifted punctuation and a space. Nothing here
//! prints the password: failures name the length and the first differing position, never a character.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sankasi_compositor::input::{CollectedEvent, InputSeat};
use sankasi_compositor::session::{idle_lock, lock_screen, pam_auth, LockScreenController};
use sankasi_compositor::state::{CompositorState, OutputConfig, SessionLockState};
use std::time::{Duration, Instant};

const USER: &str = "throwaway-bl2710";
/// US-layout password with every class of character.
const PASSWORD: &str = "Tr0ub4dor&3 x-=;/.,[]'`\\ Zq!@#$%^*()_+{}|:\"<>?~";

fn output() -> OutputConfig {
    OutputConfig { name: "BL2710".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal }
}

struct PamStack(tempfile::TempDir);
impl PamStack {
    fn new(secret: &str) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("secret"), secret).unwrap();
        let check = dir.path().join("check.sh");
        // the token arrives on stdin (pam_exec may or may not end it with a NUL: strip one, a password has none); compare it byte for byte with the secret file ($(cat) would eat trailing newlines, so
        // both sides go through cmp)
        std::fs::write(&check, format!("#!/bin/bash\ntr -d '\\0' > {d}/got\ncmp -s {d}/got {d}/secret\n", d = dir.path().display())).unwrap();
        std::fs::set_permissions(&check, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(
            dir.path().join(pam_auth::PRODUCTION_SERVICE),
            format!("auth [success=1 default=ignore] pam_exec.so quiet expose_authtok {}\nauth requisite pam_deny.so\nauth required pam_permit.so\naccount required pam_permit.so\nsession required pam_permit.so\npassword required pam_deny.so\n", check.display()),
        )
        .unwrap();
        pam_auth::use_test_confdir(Some(dir.path().to_path_buf()));
        Self(dir)
    }
}
impl Drop for PamStack {
    fn drop(&mut self) {
        pam_auth::use_test_confdir(None);
    }
}

const SHIFT: u32 = 42;
const CAPS: u32 = 58;
const SPACE: u32 = 57;
const ENTER: u32 = 28;

/// (evdev keycode, shifted) of an ASCII character on the US layout.
fn code_of(ch: char) -> (u32, bool) {
    let row = |s: &str, base: u32, c: char| s.find(c).map(|i| base + i as u32);
    if ch.is_ascii_lowercase() {
        let c = row("qwertyuiop", 16, ch).or_else(|| row("asdfghjkl", 30, ch)).or_else(|| row("zxcvbnm", 44, ch)).unwrap();
        return (c, false);
    }
    if ch.is_ascii_uppercase() {
        return (code_of(ch.to_ascii_lowercase()).0, true);
    }
    if let Some(c) = row("1234567890", 2, ch) {
        return (c, false);
    }
    match ch {
        ' ' => (SPACE, false),
        '-' => (12, false),
        '=' => (13, false),
        '[' => (26, false),
        ']' => (27, false),
        ';' => (39, false),
        '\'' => (40, false),
        '`' => (41, false),
        '\\' => (43, false),
        ',' => (51, false),
        '.' => (52, false),
        '/' => (53, false),
        '!' => (2, true),
        '@' => (3, true),
        '#' => (4, true),
        '$' => (5, true),
        '%' => (6, true),
        '^' => (7, true),
        '&' => (8, true),
        '*' => (9, true),
        '(' => (10, true),
        ')' => (11, true),
        '_' => (12, true),
        '+' => (13, true),
        '{' => (26, true),
        '}' => (27, true),
        '|' => (43, true),
        ':' => (39, true),
        '"' => (40, true),
        '<' => (51, true),
        '>' => (52, true),
        '?' => (53, true),
        '~' => (41, true),
        _ => panic!("no key for a test character"),
    }
}

fn down_up(seat: &mut InputSeat, state: &mut CompositorState, code: u32) {
    seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: code, pressed: true }, CollectedEvent::KeyboardKey { keycode: code, pressed: false }], state);
}

/// Type `text` the way a person does: Shift held down around a shifted key, in separate events.
fn type_text(seat: &mut InputSeat, state: &mut CompositorState, text: &str) {
    for ch in text.chars() {
        let (code, shifted) = code_of(ch);
        if shifted {
            seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: SHIFT, pressed: true }], state);
        }
        down_up(seat, state, code);
        if shifted {
            seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: SHIFT, pressed: false }], state);
        }
    }
}

fn locked() -> (CompositorState, InputSeat) {
    let mut state = CompositorState::new(output());
    state.active_user = USER.into();
    state.display_modes.reduced_motion = true;
    assert!(idle_lock::lock_now(&mut state));
    // the lock counts the host's login accounts: one, so no Switch User button is in the way
    state.lock_prompt.user_count = 1;
    (state, InputSeat::new_test(1920, 1080))
}

/// The first position where `got` differs from `want`, as a number (never a character).
fn first_difference(got: &[u8], want: &[u8]) -> Option<usize> {
    got.iter().zip(want).position(|(a, b)| a != b).or((got.len() != want.len()).then(|| got.len().min(want.len())))
}

#[test]
fn bl2710_the_prompt_submits_exactly_the_typed_bytes_capitals_symbols_and_space_included() {
    let (mut state, mut seat) = locked();
    type_text(&mut seat, &mut state, PASSWORD);
    assert_eq!(state.lock_prompt.dots(), PASSWORD.chars().count(), "every typed character is in the field");
    down_up(&mut seat, &mut state, ENTER);
    let got = state.lock_prompt.take_submitted().expect("Enter submits");
    assert_eq!(first_difference(got.as_bytes(), PASSWORD.as_bytes()), None, "the submitted bytes differ from the typed ones (lengths {} and {})", got.len(), PASSWORD.len());
    assert!(!got.contains('\n') && !got.contains('\r') && !got.contains('\0'), "no newline, carriage return or NUL");
    assert_eq!(state.lock_prompt.dots(), 0, "the field starts fresh after the submit");
}

#[test]
fn bl2710_caps_lock_gives_capitals_and_shift_with_caps_lock_gives_lowercase() {
    let (mut state, mut seat) = locked();
    down_up(&mut seat, &mut state, CAPS);
    for ch in "caps".chars() {
        down_up(&mut seat, &mut state, code_of(ch).0);
    }
    // Shift with Caps Lock on types lowercase
    seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: SHIFT, pressed: true }], &mut state);
    down_up(&mut seat, &mut state, code_of('x').0);
    seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: SHIFT, pressed: false }], &mut state);
    down_up(&mut seat, &mut state, CAPS);
    down_up(&mut seat, &mut state, code_of('y').0);
    down_up(&mut seat, &mut state, ENTER);
    let got = state.lock_prompt.take_submitted().expect("submitted");
    assert_eq!(first_difference(got.as_bytes(), b"CAPSxy"), None, "caps lock on gives capitals, Shift under it gives lowercase, caps lock off gives lowercase (lengths {})", got.len());
}

#[test]
fn bl2710_keys_pressed_together_with_overlap_and_held_shift_across_letters_keep_every_character() {
    // fast typing: the next key goes down before the last comes up, and Shift stays down over several letters
    let (mut state, mut seat) = locked();
    let ev = |code: u32, pressed: bool| CollectedEvent::KeyboardKey { keycode: code, pressed };
    let (a, b, c) = (code_of('a').0, code_of('b').0, code_of('c').0);
    seat.device_events(vec![ev(SHIFT, true), ev(a, true), ev(b, true), ev(a, false), ev(c, true), ev(b, false), ev(c, false), ev(SHIFT, false), ev(a, true), ev(a, false)], &mut state);
    down_up(&mut seat, &mut state, ENTER);
    let got = state.lock_prompt.take_submitted().expect("submitted");
    assert_eq!(first_difference(got.as_bytes(), b"ABCa"), None, "overlapping keys and held Shift keep every character (length {})", got.len());
}

#[test]
fn bl2710_keys_that_move_focus_or_dismiss_cards_do_not_change_the_password() {
    // Delete with a notification card present dismisses the card, and does not touch the typed password; Tab moves focus away and back
    let (mut state, mut seat) = locked();
    state.lock_policy = sankasi_compositor::session::lock_notices::LockPolicy::Show;
    state.lock_notices = vec![sankasi_compositor::session::lock_notices::LockNotice { app: "A".into(), summary: "s".into(), body: "b".into(), sensitive: false, time: 0 }];
    type_text(&mut seat, &mut state, "Ab1");
    down_up(&mut seat, &mut state, 111); // Delete
    assert_eq!(state.lock_prompt.dots(), 3, "Delete leaves the typed characters alone");
    down_up(&mut seat, &mut state, 15); // Tab
    down_up(&mut seat, &mut state, 15);
    type_text(&mut seat, &mut state, "z");
    down_up(&mut seat, &mut state, ENTER);
    let got = state.lock_prompt.take_submitted().expect("submitted");
    assert_eq!(first_difference(got.as_bytes(), b"Ab1z"), None, "Delete and Tab change nothing in the field (length {})", got.len());
    // Backspace removes exactly one character
    type_text(&mut seat, &mut state, "xyz");
    down_up(&mut seat, &mut state, 14);
    down_up(&mut seat, &mut state, ENTER);
    let got = state.lock_prompt.take_submitted().expect("submitted");
    assert_eq!(first_difference(got.as_bytes(), b"xy"), None, "Backspace removes one (length {})", got.len());
}

#[test]
fn bl2710_the_exact_typed_password_unlocks_through_real_pam_and_a_one_character_difference_does_not() {
    let _pam = PamStack::new(PASSWORD);
    let (mut state, mut seat) = locked();
    let mut ctrl: Option<LockScreenController> = None;
    lock_screen::lifecycle_step(&mut state, &mut ctrl);
    // a wrong password first (one character short): refused, still locked
    type_text(&mut seat, &mut state, &PASSWORD[..PASSWORD.len() - 1]);
    down_up(&mut seat, &mut state, ENTER);
    let end = Instant::now() + Duration::from_secs(10);
    while state.lock_prompt.message.is_empty() {
        lock_screen::lifecycle_step(&mut state, &mut ctrl);
        assert!(Instant::now() < end, "timed out waiting for the refusal");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(idle_lock::is_locked(&state), "a password one character short does not unlock");
    // the exact one unlocks
    type_text(&mut seat, &mut state, PASSWORD);
    down_up(&mut seat, &mut state, ENTER);
    let end = Instant::now() + Duration::from_secs(10);
    while state.session_lock_state != SessionLockState::Unlocked {
        lock_screen::lifecycle_step(&mut state, &mut ctrl);
        assert!(Instant::now() < end, "timed out waiting for the unlock with the exact password");
        std::thread::sleep(Duration::from_millis(20));
    }
}


#[test]
fn bl2710_backspace_edits_the_password_even_with_the_pointer_resting_on_a_notification_card() {
    // BL2622 let Backspace dismiss a card the pointer had focused: a mistyped character then could not be erased and the wrong password
    // was submitted. Backspace is the password field's, always; only Delete dismisses a card.
    let (mut state, mut seat) = locked();
    state.lock_policy = sankasi_compositor::session::lock_notices::LockPolicy::Show;
    state.lock_notices = vec![sankasi_compositor::session::lock_notices::LockNotice { app: "A".into(), summary: "s".into(), body: "b".into(), sensitive: false, time: 0 }];
    let card = sankasi_compositor::shell::lock_extras_paint::layout(&state, 1920, 1080, 1.0).cards[0];
    seat.device_events(vec![CollectedEvent::PointerMotionAbsolute { x: (card.0 + card.2 / 2.0) as f64, y: (card.1 + card.3 / 2.0) as f64 }], &mut state);
    assert_eq!(state.lock_prompt.notice_focus, Some(0), "the pointer is on the card");
    type_text(&mut seat, &mut state, "abx");
    down_up(&mut seat, &mut state, 14); // Backspace
    type_text(&mut seat, &mut state, "c");
    down_up(&mut seat, &mut state, ENTER);
    assert!(state.lock_prompt.notice_dismiss.is_none(), "Backspace dismissed no card");
    let got = state.lock_prompt.take_submitted().expect("submitted");
    assert_eq!(first_difference(got.as_bytes(), b"abc"), None, "Backspace erased the mistyped character (length {})", got.len());
}

#[test]
fn bl2710_a_shift_or_super_whose_release_was_lost_is_not_held_against_the_password() {
    // the keymap was told Shift and Super went down (before the lock) and never that they came up: after the first moments of the lock the
    // keymap is put back in step with the keys that are down, so the password is lowercase and no character is dropped
    let mut state = CompositorState::new(output());
    state.active_user = USER.into();
    state.display_modes.reduced_motion = true;
    let mut seat = InputSeat::new_test(1920, 1080);
    seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: SHIFT, pressed: true }, CollectedEvent::KeyboardKey { keycode: 125, pressed: true }], &mut state);
    assert!(idle_lock::lock_now(&mut state));
    std::thread::sleep(Duration::from_millis(1700));
    type_text(&mut seat, &mut state, "abc");
    down_up(&mut seat, &mut state, ENTER);
    let got = state.lock_prompt.take_submitted().expect("submitted");
    assert_eq!(first_difference(got.as_bytes(), b"abc"), None, "stuck modifiers changed the password (length {})", got.len());
    // a modifier that really is down is respected: Ctrl held types nothing, and the ignored keys are counted
    let (mut state, mut seat) = locked();
    seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: 29, pressed: true }], &mut state);
    down_up(&mut seat, &mut state, code_of('q').0);
    seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: 29, pressed: false }], &mut state);
    assert_eq!(state.lock_prompt.dots(), 0, "Ctrl+key is not a password character");
    assert_eq!(state.lock_prompt.keys_ignored, 1, "and is counted");
}
