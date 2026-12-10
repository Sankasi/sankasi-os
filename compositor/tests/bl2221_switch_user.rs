//! BL2221: the lock screen's Switch User control against the design team's spec (docs/design/lock-switch-user.md): 160 x 36 px, radius 8, 24 px
//! below the card's last control and 32 px above the card's bottom, `text_link_on_glass` on the glass card, the overlay on hover and press,
//! the two-colour ring on keyboard focus only, visible when more than one user exists or after 20 failures, last in the Tab order and
//! the accessibility tree, and activation that wipes the typed password but keeps the failed-attempt count.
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

fn dist(a: [u8; 3], b: [u8; 3]) -> i32 {
    (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).max().unwrap()
}

/// section 6: more than one user: shown; one user: hidden below 20 failures and shown from the 20th; no space is kept when hidden.
#[test]
fn bl2221_visibility_follows_the_user_count_and_the_failure_count_and_hidden_keeps_no_space() {
    let (mut state, _) = locked(1);
    assert!(!lock_switch::visible(&state), "one user, no failures");
    assert!(lock_switch::rect(&state, 1.0).is_none());
    let hidden = lock_frame(&state, 1280, 720, 1);
    state.failed_auth_attempts = 19;
    assert!(!lock_switch::visible(&state), "19 failures");
    state.failed_auth_attempts = 20;
    assert!(lock_switch::visible(&state), "20 failures");
    state.failed_auth_attempts = 0;
    state.lock_prompt.user_count = 2;
    assert!(lock_switch::visible(&state), "two users");
    // the card is shorter without it: the frame below the old card bottom differs only when it is shown
    let shown = lock_frame(&state, 1280, 720, 1);
    let old_bottom = 720 / 2 - 62 + 356; // the card without the button (BL2716: 32 px taller under the 96 px avatar)
    let below = old_bottom + 4;
    let differs = |a: &[u8], b: &[u8]| (0..1280).any(|x| dist(px(a, 1280, x, below), px(b, 1280, x, below)) > 3);
    assert!(differs(&shown, &hidden), "the card grew for the button");
    state.lock_prompt.user_count = 1;
    assert!(lock_frame(&state, 1280, 720, 1) == hidden, "hidden again: the frame is the one without it");
}

/// sections 1 and 2: the numbers, at two scales, from the layout the painter and the pointer share, and as painted.
#[test]
fn bl2221_the_button_is_160_by_36_24_px_below_the_last_control_and_32_px_above_the_card_bottom_also_with_the_error_line() {
    for k in [1.0f32, 2.0] {
        for has_error in [false, true] {
            let h = (720.0 * k) as u32;
            let l = lock_switch::layout((1280.0 * k) as u32, h, k, has_error);
            let (bx, by, bw, bh) = l.button;
            assert_eq!((bw, bh), (160.0 * k, 36.0 * k));
            let card_top = h as f32 / 2.0 - 40.0 * k;
            let last = if has_error { 290.0 } else { 252.0 }; // the control bottoms, 32 px lower under the 96 px avatar (BL2716)
            assert_eq!(by - card_top, (last + 24.0) * k, "24 px below the last control (error={has_error}) at {k}x");
            assert_eq!(bx + bw / 2.0, 1280.0 * k / 2.0, "centred");
            let card_bottom = h as f32 / 2.0 - 62.0 * k + l.card_h;
            assert!(card_bottom - (by + bh) >= 32.0 * k - 0.01, "at least 32 px of margin (error={has_error}): {}", card_bottom - (by + bh));
            if has_error {
                assert!((card_bottom - (by + bh) - 32.0 * k).abs() < 0.01, "with the error line the margin is exactly 32 px");
            }
        }
    }
    // as painted: the hover overlay covers exactly the 160 x 36 rectangle
    let (mut state, _) = locked(2);
    let base = lock_frame(&state, 1280, 720, 1);
    state.lock_prompt.switch_hover = true;
    let hover = lock_frame(&state, 1280, 720, 1);
    let (bx, by, bw, bh) = lock_switch::rect(&state, 1.0).unwrap();
    let mid = (by + bh / 2.0) as u32;
    let changed: Vec<u32> = (0..1280).filter(|&x| dist(px(&base, 1280, x, mid), px(&hover, 1280, x, mid)) > 1).collect();
    // the label and icon change colour too, so measure the extent of the overlay on a row above the text
    let row = (by + 3.0) as u32;
    let edge: Vec<u32> = (0..1280).filter(|&x| dist(px(&base, 1280, x, row), px(&hover, 1280, x, row)) > 1).collect();
    assert!(!changed.is_empty());
    assert_eq!((*edge.first().unwrap(), *edge.last().unwrap()), (bx as u32 + 1, (bx + bw) as u32 - 2), "the overlay spans the 160 px, rounded at the top corners");
    let col = (bx + bw / 2.0) as u32;
    let vert: Vec<u32> = (0..720).filter(|&y| dist(px(&base, 1280, col, y), px(&hover, 1280, col, y)) > 1).collect();
    assert_eq!((*vert.first().unwrap(), *vert.last().unwrap()), (by as u32, (by + bh) as u32 - 1), "and the 36 px height");
}

/// sections 4 and 5: the label and icon are `text_link_on_glass`, hover brightens them and lays the overlay, press the stronger one.
#[test]
fn bl2221_colours_follow_the_tokens_in_normal_hover_and_pressed_and_meet_contrast_on_the_card() {
    let (mut state, _) = locked(2);
    let (bx, by, bw, bh) = lock_switch::rect(&state, 1.0).unwrap();
    let card_bg = |f: &[u8]| px(f, 1280, bx as u32 + 4, by as u32 + 18);
    // how close the nearest painted pixel of the button comes to a colour (thin text: the full-coverage pixels are the ink)
    let nearest = |f: &[u8], want: [u8; 3]| -> i32 {
        (by as u32..(by + bh) as u32).flat_map(|y| (bx as u32..(bx + bw) as u32).map(move |x| (x, y))).map(|(x, y)| dist(px(f, 1280, x, y), want)).min().unwrap()
    };
    let ink = |f: &[u8], want: [u8; 3]| -> bool { nearest(f, want) <= 24 };
    let (link, _) = lock_switch::token("text_link_on_glass");
    let (link_hover, _) = lock_switch::token("text_link_on_glass_hover");
    assert_eq!(link, [0x7E, 0xB8, 0xFF]);
    assert_eq!(link_hover, [0xA3, 0xD1, 0xFF]);
    let normal = lock_frame(&state, 1280, 720, 1);
    assert!(ink(&normal, link), "the label is text_link_on_glass: nearest {}", nearest(&normal, link));
    assert!(nearest(&normal, link) < nearest(&normal, link_hover), "and not the hover colour");
    let lum = |c: [u8; 3]| {
        let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
    };
    let ratio = |a: [u8; 3], b: [u8; 3]| { let (x, y) = (lum(a), lum(b)); (x.max(y) + 0.05) / (x.min(y) + 0.05) };
    assert!(ratio(link, card_bg(&normal)) >= 4.5, "contrast {} on the card", ratio(link, card_bg(&normal)));
    state.lock_prompt.switch_hover = true;
    let hover = lock_frame(&state, 1280, 720, 1);
    assert!(nearest(&hover, link_hover) < nearest(&hover, link), "hover: text_link_on_glass_hover ({} vs {})", nearest(&hover, link_hover), nearest(&hover, link));
    assert!(lum(card_bg(&hover)) > lum(card_bg(&normal)), "hover lays the glass overlay");
    state.lock_prompt.switch_down = true;
    let pressed = lock_frame(&state, 1280, 720, 1);
    assert!(nearest(&pressed, link) < nearest(&pressed, link_hover), "pressed: back to text_link_on_glass");
    assert!(lum(card_bg(&pressed)) > lum(card_bg(&hover)), "pressed lays the stronger overlay");
}

/// section 5.4: the ring (white outer, dark inner) on keyboard focus only, not on hover.
#[test]
fn bl2221_the_two_colour_ring_shows_for_keyboard_focus_only() {
    let (mut state, _) = locked(2);
    let (bx, by, _bw, bh) = lock_switch::rect(&state, 1.0).unwrap();
    let (outer, _) = lock_switch::token("focus_ring_outer");
    let (inner, _) = lock_switch::token("focus_ring_inner");
    let mid_y = (by + bh / 2.0) as u32;
    let left_outer = (bx as u32, mid_y);
    let left_inner = (bx as u32 + 1, mid_y);
    let rest = lock_frame(&state, 1280, 720, 1);
    assert!(dist(px(&rest, 1280, left_outer.0, left_outer.1), outer) > 40);
    state.lock_prompt.switch_focus = true;
    let focused = lock_frame(&state, 1280, 720, 1);
    assert!(dist(px(&focused, 1280, left_outer.0, left_outer.1), outer) <= 8, "outer ring on the boundary");
    assert!(dist(px(&focused, 1280, left_inner.0, left_inner.1), inner) <= 8, "inner ring just inside");
    state.lock_prompt.switch_hover = true;
    let hover = lock_frame(&state, 1280, 720, 1);
    assert!(dist(px(&hover, 1280, left_outer.0, left_outer.1), outer) > 40, "no ring while the pointer is on it");
    // Reduce transparency: the opaque-pane ring values
    state.lock_prompt.switch_hover = false;
    state.display_modes.reduced_transparency = true;
    let (opaque_inner, _) = lock_switch::token("focus_ring_opaque_inner");
    let opaque = lock_frame(&state, 1280, 720, 1);
    assert!(dist(px(&opaque, 1280, left_inner.0, left_inner.1), opaque_inner) <= 8);
}

/// The error line and the button do not overlap when both show, and the button follows the line.
#[test]
fn bl2221_the_error_line_and_the_button_do_not_overlap() {
    let (mut state, _) = locked(2);
    state.lock_prompt.set_message("Incorrect password");
    let (bx, by, bw, bh) = lock_switch::rect(&state, 1.0).unwrap();
    let frame = lock_frame(&state, 1280, 720, 1);
    let card_top = 720.0 / 2.0 - 40.0;
    let rows: Vec<u32> = ((card_top as u32 + 200)..720).filter(|&y| (400..880).any(|x| { let p = px(&frame, 1280, x, y); p[0] > 200 && p[1] < 170 && p[2] < 170 })).collect();
    assert!(!rows.is_empty(), "the error line is painted");
    assert!((*rows.last().unwrap() as f32) < by - 20.0, "the line ends at {} and the button starts at {by}", rows.last().unwrap());
    let in_button = (by as u32..(by + bh) as u32).any(|y| (bx as u32..(bx + bw) as u32).any(|x| { let p = px(&frame, 1280, x, y); p[0] > 200 && p[1] < 170 && p[2] < 170 }));
    assert!(!in_button, "no error ink inside the button");
    assert_eq!(by, card_top + 290.0 + 24.0, "24 px under the error line, 32 px lower under the 96 px avatar (BL2716)");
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
    assert!(!state.lock_prompt.take_switch_request());
    // Shift+Tab from the button returns to the field
    key(&mut seat, &mut state, TAB);
    shift_tab(&mut seat, &mut state);
    assert!(!state.lock_prompt.switch_focus);
    // Space activates on release, not on press
    key(&mut seat, &mut state, TAB);
    seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: SPACE, pressed: true }], &mut state);
    assert!(!state.lock_prompt.take_switch_request(), "not on the press");
    seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: SPACE, pressed: false }], &mut state);
    assert!(state.lock_prompt.take_switch_request(), "on the release");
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
    assert!(state.lock_prompt.take_switch_request(), "Enter activates at once");
    assert_eq!((state.lock_prompt.dots(), state.failed_auth_attempts), (0, 3));
    // typing with the focus on the button goes to the field
    state.lock_prompt.switch_focus = true;
    key(&mut seat, &mut state, 30);
    assert!(!state.lock_prompt.switch_focus);
    assert_eq!(state.lock_prompt.dots(), 1);
    // with the button hidden Tab does nothing
    let (mut hidden, mut seat) = locked(1);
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
    assert!(!state.lock_prompt.take_switch_request());
    state.failed_auth_attempts = 4;
    key(&mut seat, &mut state, 30);
    seat.device_events(vec![CollectedEvent::PointerMotionAbsolute { x: cx, y: cy }, CollectedEvent::PointerButton { button: 0x110, pressed: true }, CollectedEvent::PointerButton { button: 0x110, pressed: false }], &mut state);
    assert!(state.lock_prompt.take_switch_request(), "a click on it");
    assert_eq!((state.lock_prompt.dots(), state.failed_auth_attempts), (0, 4));
}

/// Accessibility (sections 7.1 and 7.2): the button comes after the field and Unlock, says how many users there are, and is absent when hidden.
#[test]
fn bl2221_the_tree_has_the_button_last_with_the_user_count_and_not_when_hidden() {
    let (state, _) = locked(3);
    let t = lock_a11y::tree(&state);
    // the card group (BL3335 put the clock heading before it)
    let card = &t["children"].as_array().unwrap().iter().find(|c| c["children"].as_array().is_some_and(|k| k.iter().any(|n| n["name"] == "Password"))).expect("the card group")["children"];
    let names: Vec<&str> = card.as_array().unwrap().iter().map(|n| n["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Password", "Unlock", "Switch User"], "field, Unlock, then Switch User last");
    assert_eq!(find(&t, "button", "Switch User").unwrap()["description"], "3 users available");
    let (hidden, _) = locked(1);
    assert!(find(&lock_a11y::tree(&hidden), "button", "Switch User").is_none());
}

#[test]
fn bl2221_users_are_counted_like_the_greeter_does() {
    let passwd = "root:x:0:0::/root:/bin/bash\nrobin:x:1000:1000::/home/robin:/bin/bash\nguest:x:1001:1001::/home/guest:/usr/sbin/nologin\nana:x:1002:1002::/home/ana:/bin/zsh\nnobody:x:65534:65534::/:/usr/sbin/nologin\nbad\n";
    assert_eq!(lock_switch::count_users_in(passwd), 2);
}
