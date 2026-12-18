//! BL2221: the lock screen's Switch User control. BL10025 moved it from under the avatar into the bottom row, beside Sleep, Restart and Shut Down:
//! a round icon with its label, feedback on hover and press, a ring on keyboard focus only, visible when there is an account to list or after 20
//! failures, next after the field in the Tab order and the accessibility tree, and activation that wipes the typed password but keeps the
//! failed-attempt count.
use sankasi_compositor::input::{CollectedEvent, InputSeat};
use sankasi_compositor::session::{idle_lock, lock_a11y, lock_switch};
use sankasi_compositor::shell::lock_frame;
use sankasi_compositor::state::{CompositorState, OutputConfig};

fn output(w: u32, h: u32, scale: f64) -> OutputConfig {
    OutputConfig { name: "BL2221".into(), physical_size: (w, h), scale, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal }
}

fn locked(users: usize) -> (CompositorState, InputSeat) {
    let mut state = CompositorState::new(output(1280, 720, 1.0));
    state.active_user = "robin".into();
    idle_lock::lock_now(&mut state);
    state.lock_prompt.user_count = users;
    // the card arrives with a 180 ms fade; these frames are the settled ones
    state.display_modes.reduced_motion = true;
    (state, InputSeat::new_test(1280, 720))
}

fn key(seat: &mut InputSeat, state: &mut CompositorState, keycode: u32) {
    seat.device_events(vec![CollectedEvent::KeyboardKey { keycode, pressed: true }, CollectedEvent::KeyboardKey { keycode, pressed: false }], state);
}
const TAB: u32 = 15;
const SHIFT: u32 = 42;
const SPACE: u32 = 57;
const ENTER: u32 = 28;
const ESC: u32 = 1;

fn shift_tab(seat: &mut InputSeat, state: &mut CompositorState) {
    seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: SHIFT, pressed: true }], state);
    key(seat, state, TAB);
    seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: SHIFT, pressed: false }], state);
}

fn find<'a>(v: &'a serde_json::Value, role: &str, name: &str) -> Option<&'a serde_json::Value> {
    if v["role"] == role && v["name"] == name {
        return Some(v);
    }
    v["children"].as_array()?.iter().find_map(|c| find(c, role, name))
}

fn px(frame: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2]]
}

/// Switch User was activated: the picker opened (the host has accounts to list, BL3076), or the greeter was asked for.
fn activated(state: &mut CompositorState) -> bool {
    state.lock_prompt.take_switch_request() || state.lock_prompt.picker.is_open()
}

/// The pixels that differ between two 1280 px wide frames.
fn changed(a: &[u8], b: &[u8]) -> Vec<(u32, u32)> {
    (0..a.len() / 4).filter(|&i| a[i * 4..i * 4 + 3] != b[i * 4..i * 4 + 3]).map(|i| (i as u32 % 1280, i as u32 / 1280)).collect()
}

fn near_rect(r: (f32, f32, f32, f32), x: u32, y: u32, pad: f32) -> bool {
    let (x, y) = (x as f32, y as f32);
    x >= r.0 - pad && x < r.0 + r.2 + pad && y >= r.1 - pad && y < r.1 + r.3 + pad
}

/// Shown as soon as there is an account to list (BL5308), or from the 20th failure; the rest of the row does not move when it is hidden.
#[test]
fn bl2221_visibility_follows_the_user_count_and_the_failure_count() {
    let (mut state, _) = locked(0);
    assert!(!lock_switch::visible(&state) && lock_switch::rect(&state, 1.0).is_none(), "no account, no failures");
    let hidden = lock_frame(&state, 1280, 720, 1);
    state.failed_auth_attempts = 19;
    assert!(!lock_switch::visible(&state), "19 failures");
    state.failed_auth_attempts = 20;
    assert!(lock_switch::visible(&state), "20 failures");
    state.failed_auth_attempts = 0;
    state.lock_prompt.user_count = 2;
    let r = lock_switch::rect(&state, 1.0).expect("two users");
    let shown = lock_frame(&state, 1280, 720, 1);
    let changed = changed(&hidden, &shown);
    assert!(changed.len() > 300, "the button is drawn: {}", changed.len());
    assert!(changed.iter().all(|&(x, y)| near_rect(r, x, y, 8.0)), "and nothing else moves");
}

/// BL10025: it is in the bottom row, well under the avatar, at two scales, with or without an error line.
#[test]
fn bl2221_the_button_is_in_the_bottom_row_clear_of_the_avatar_and_of_the_other_controls() {
    for k in [1.0f32, 2.0] {
        let (w, h) = ((1280.0 * k) as u32, (720.0 * k) as u32);
        let g = lock_switch::mac(w, h, k);
        let b = g.actions[3];
        assert!(b.1 > g.status.1 + g.status.3, "under the field and its message at {k}x");
        assert!(b.1 + b.3 <= h as f32, "whole on the screen");
        for pair in g.actions.windows(2) {
            assert_eq!(pair[0].1, pair[1].1, "one row");
            assert!(pair[0].0 + pair[0].2 <= pair[1].0, "no overlap");
        }
        assert!(((g.actions[0].0 + b.0 + b.2) / 2.0 - w as f32 / 2.0).abs() < 1.0, "the row is centred");
    }
    let (mut state, _) = locked(2);
    let before = lock_switch::rect(&state, 1.0);
    state.lock_prompt.set_message("Incorrect password");
    assert_eq!(lock_switch::rect(&state, 1.0), before, "an error does not move it");
}

/// Hover and press each look different, and only the button changes.
#[test]
fn bl2221_hover_and_press_are_visible_on_the_button_only() {
    let (mut state, _) = locked(2);
    let r = lock_switch::rect(&state, 1.0).unwrap();
    let normal = lock_frame(&state, 1280, 720, 1);
    state.lock_prompt.switch_hover = true;
    let hover = lock_frame(&state, 1280, 720, 1);
    state.lock_prompt.switch_down = true;
    let pressed = lock_frame(&state, 1280, 720, 1);
    for (a, b, what) in [(&normal, &hover, "hover"), (&hover, &pressed, "press")] {
        let c = changed(a, b);
        assert!(c.len() > 300, "{what} is visible: {}", c.len());
        assert!(c.iter().all(|&(x, y)| near_rect(r, x, y, 8.0)), "{what} changes the button only");
    }
}

/// The white ring stands round the disc on keyboard focus, not while the pointer is on it.
#[test]
fn bl2221_the_ring_shows_for_keyboard_focus_only() {
    let (mut state, _) = locked(2);
    let r = lock_switch::rect(&state, 1.0).unwrap();
    let at = ((r.0 + r.2 / 2.0) as u32, (r.1 - 3.0) as u32);
    let white = |f: &[u8]| px(f, 1280, at.0, at.1).iter().all(|c| *c > 200);
    assert!(!white(&lock_frame(&state, 1280, 720, 1)), "no ring at rest");
    state.lock_prompt.switch_focus = true;
    assert!(white(&lock_frame(&state, 1280, 720, 1)), "the ring over the disc");
    state.lock_prompt.switch_hover = true;
    assert!(!white(&lock_frame(&state, 1280, 720, 1)), "no ring while the pointer is on it");
}

/// The error is written under the field and leaves the button alone.
#[test]
fn bl2221_the_error_line_and_the_button_do_not_overlap() {
    let (mut state, _) = locked(2);
    let r = lock_switch::rect(&state, 1.0).unwrap();
    let before = lock_frame(&state, 1280, 720, 1);
    state.lock_prompt.set_message("Incorrect password");
    let c = changed(&before, &lock_frame(&state, 1280, 720, 1));
    assert!(c.len() > 100, "the error line is painted");
    assert!(c.iter().all(|&(_, y)| (y as f32) < r.1), "and ends above the button");
}

/// sections 7 and 8: Tab from the password field reaches it last, Shift+Tab and Escape go back, Enter and Space activate (Space on
/// release), and activation wipes the password, keeps the failure count and asks for the greeter.
#[test]
fn bl2221_tab_order_keys_and_activation_follow_the_spec() {
    let (mut state, mut seat) = locked(2);
    state.failed_auth_attempts = 7;
    for c in [30u32, 48, 46] {
        key(&mut seat, &mut state, c); // a b c
    }
    assert_eq!(state.lock_prompt.dots(), 3);
    assert!(!state.lock_prompt.switch_focus);
    key(&mut seat, &mut state, TAB);
    assert!(state.lock_prompt.switch_focus, "Tab: the button");
    let t = lock_a11y::tree(&state);
    assert_eq!(find(&t, "button", "Switch User").unwrap()["focused"], true);
    assert_eq!(find(&t, "textbox", "Password").unwrap()["focused"], false);
    // Escape goes back to the field and does not activate or clear it
    key(&mut seat, &mut state, ESC);
    assert!(!state.lock_prompt.switch_focus);
    assert_eq!(state.lock_prompt.dots(), 3, "Escape on the button did not clear the field");
    assert!(!activated(&mut state));
    // Shift+Tab from the button returns to the field
    key(&mut seat, &mut state, TAB);
    shift_tab(&mut seat, &mut state);
    assert!(!state.lock_prompt.switch_focus);
    // Space activates on release, not on press
    key(&mut seat, &mut state, TAB);
    seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: SPACE, pressed: true }], &mut state);
    assert!(!activated(&mut state), "not on the press");
    seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: SPACE, pressed: false }], &mut state);
    assert!(activated(&mut state), "on the release");
    assert_eq!(state.lock_prompt.dots(), 0, "the typed password is wiped");
    assert_eq!(state.failed_auth_attempts, 7, "the failure count is kept");
}

#[test]
fn bl2221_enter_on_the_button_activates_and_typing_returns_the_focus_to_the_field() {
    let (mut state, mut seat) = locked(2);
    state.failed_auth_attempts = 3;
    key(&mut seat, &mut state, 30);
    key(&mut seat, &mut state, TAB);
    key(&mut seat, &mut state, ENTER);
    assert!(activated(&mut state), "Enter activates at once");
    assert_eq!((state.lock_prompt.dots(), state.failed_auth_attempts), (0, 3));
    // typing with the focus on the button goes to the field
    let (mut state, mut seat) = locked(2);
    state.lock_prompt.switch_focus = true;
    key(&mut seat, &mut state, 30);
    assert!(!state.lock_prompt.switch_focus);
    assert_eq!(state.lock_prompt.dots(), 1);
    // with the button hidden Tab passes it by
    let (mut hidden, mut seat) = locked(0);
    key(&mut seat, &mut hidden, TAB);
    assert!(!hidden.lock_prompt.switch_focus);
}

/// The pointer: hover, press and release on the button activate it; a release elsewhere does not.
#[test]
fn bl2221_pointer_hover_press_and_release_on_the_button_activate_it() {
    let (mut state, mut seat) = locked(2);
    let (bx, by, bw, bh) = lock_switch::rect(&state, 1.0).unwrap();
    let (cx, cy) = ((bx + bw / 2.0) as f64, (by + bh / 2.0) as f64);
    seat.device_events(vec![CollectedEvent::PointerMotionAbsolute { x: cx, y: cy }], &mut state);
    assert!(state.lock_prompt.switch_hover);
    seat.device_events(vec![CollectedEvent::PointerMotionAbsolute { x: 10.0, y: 10.0 }], &mut state);
    assert!(!state.lock_prompt.switch_hover);
    // press on it, move off, release: no activation
    seat.device_events(vec![CollectedEvent::PointerMotionAbsolute { x: cx, y: cy }, CollectedEvent::PointerButton { button: 0x110, pressed: true }], &mut state);
    seat.device_events(vec![CollectedEvent::PointerMotionAbsolute { x: 10.0, y: 10.0 }, CollectedEvent::PointerButton { button: 0x110, pressed: false }], &mut state);
    assert!(!activated(&mut state));
    state.failed_auth_attempts = 4;
    key(&mut seat, &mut state, 30);
    seat.device_events(vec![CollectedEvent::PointerMotionAbsolute { x: cx, y: cy }, CollectedEvent::PointerButton { button: 0x110, pressed: true }, CollectedEvent::PointerButton { button: 0x110, pressed: false }], &mut state);
    assert!(activated(&mut state), "a click on it");
    assert_eq!((state.lock_prompt.dots(), state.failed_auth_attempts), (0, 4));
}

/// Accessibility (sections 7.1 and 7.2): the button comes after the field and Unlock, says how many users there are, and is absent when hidden.
#[test]
fn bl2221_the_tree_has_the_button_after_unlock_with_the_user_count_and_not_when_hidden() {
    let (state, _) = locked(3);
    let t = lock_a11y::tree(&state);
    // the card group (BL3335 put the clock heading before it)
    let card = &t["children"].as_array().unwrap().iter().find(|c| c["children"].as_array().is_some_and(|k| k.iter().any(|n| n["name"] == "Password"))).expect("the card group")["children"];
    let names: Vec<&str> = card.as_array().unwrap().iter().map(|n| n["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Password", "Unlock", "Switch User", "Sleep", "Restart", "Shut Down"], "field, Unlock, then the bottom row");
    assert_eq!(find(&t, "button", "Switch User").unwrap()["description"], "3 users available");
    let (hidden, _) = locked(0);
    assert!(find(&lock_a11y::tree(&hidden), "button", "Switch User").is_none());
}

#[test]
fn bl2221_users_are_counted_like_the_greeter_does() {
    let passwd = "root:x:0:0::/root:/bin/bash\nrobin:x:1000:1000::/home/robin:/bin/bash\nguest:x:1001:1001::/home/guest:/usr/sbin/nologin\nana:x:1002:1002::/home/ana:/bin/zsh\nnobody:x:65534:65534::/:/usr/sbin/nologin\nbad\n";
    assert_eq!(lock_switch::count_users_in(passwd), 2);
}
