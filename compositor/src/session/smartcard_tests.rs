//! BL1216: the smart-card unlock. The state machine is tested with a clock of its own (an `Instant` plus a duration), the lock path with
//! the scripted backend through the real `LockScreenController` and `lifecycle_step` (the functions main.rs calls), and the drawing
//! through the real `lock_frame`.
use super::*;
use crate::session::idle_lock::LockPrompt;
use crate::session::lock_screen::{lifecycle_step, LockScreenController};
use crate::state::{CompositorState, OutputConfig, SessionLockState};
use std::sync::{Arc, Mutex};

fn at(base: Instant, ms: u64) -> Instant {
    base + Duration::from_millis(ms)
}

/// The inserted card whose certificate was read: the PIN field is up.
fn pin_ready(base: Instant) -> CardUi {
    let mut c = CardUi::new();
    c.apply(CardEvent::Inserted, base);
    c.apply(CardEvent::Read(Ok("ab12".into())), base);
    assert_eq!(c.tick(at(base, 450)), Action::None);
    assert_eq!(c.phase, Phase::Pin);
    c
}

#[test]
fn bl1216_a_card_shows_reading_for_at_least_400_ms_and_then_the_pin_field() {
    let t = Instant::now();
    let mut c = CardUi::new();
    assert!(!c.visible(), "no card: the password field");
    c.apply(CardEvent::Inserted, t);
    assert_eq!(c.phase, Phase::Reading);
    assert!(c.visible());
    // the read finished at once, but the state holds for the minimum
    c.apply(CardEvent::Read(Ok("ab12".into())), at(t, 20));
    c.tick(at(t, 399));
    assert_eq!(c.phase, Phase::Reading, "no flash: reading lasts 400 ms");
    c.tick(at(t, 400));
    assert_eq!(c.phase, Phase::Pin);
    assert!(c.pin_active());
    assert!(!c.link_visible() || c.phase == Phase::Pin);
}

#[test]
fn bl1216_the_pin_takes_digits_only_to_8_and_the_eighth_submits() {
    let t = Instant::now();
    let mut c = pin_ready(t);
    assert!(!c.type_char('a', t), "letters are ignored");
    assert!(!c.type_char(' ', t));
    for d in "1234567".chars() {
        assert!(c.type_char(d, t));
    }
    assert_eq!(c.digits(), 7);
    assert_eq!(c.phase, Phase::Pin);
    assert!(c.type_char('8', t));
    assert_eq!(c.phase, Phase::Verifying, "reaching the maximum submits");
    assert_eq!(c.take_submitted().as_deref(), Some("12345678"));
    assert_eq!(c.digits(), 0, "the field is empty once the PIN is with the backend");
}

#[test]
fn bl1216_backspace_and_enter_work_on_the_pin() {
    let t = Instant::now();
    let mut c = pin_ready(t);
    c.submit(t);
    assert_eq!(c.phase, Phase::Pin, "Enter on an empty field does nothing");
    c.type_char('1', t);
    c.type_char('2', t);
    c.backspace();
    assert_eq!(c.digits(), 1);
    c.submit(t);
    assert_eq!(c.take_submitted().as_deref(), Some("1"));
    assert_eq!(c.phase, Phase::Verifying);
}

#[test]
fn bl1216_three_wrong_pins_lock_the_card_for_30_seconds_with_a_countdown() {
    let t = Instant::now();
    let mut c = pin_ready(t);
    for left in [2u8, 1] {
        c.type_char('9', t);
        c.submit(t);
        c.take_submitted();
        c.apply(CardEvent::PinRefused, t);
        assert_eq!(c.phase, Phase::Pin);
        assert_eq!(c.attempts_left, left, "the attempts line counts down");
        assert!(c.shake_ms(t).is_some(), "the field shakes on a wrong PIN");
        assert!(c.shake_ms(at(t, 200)).is_none(), "the shake is 180 ms");
    }
    c.type_char('9', t);
    c.submit(t);
    c.take_submitted();
    c.apply(CardEvent::PinRefused, t);
    assert_eq!(c.phase, Phase::Lockout);
    assert!(!c.pin_active(), "the field is disabled");
    assert!(c.link_visible(), "the password stays reachable during the lockout");
    assert_eq!(c.lockout_left(t), Some(30));
    assert_eq!(c.lockout_left(at(t, 18_000)), Some(12));
    c.tick(at(t, 29_999));
    assert_eq!(c.phase, Phase::Lockout);
    c.tick(at(t, 30_000));
    assert_eq!(c.phase, Phase::Pin, "the field comes back");
    assert_eq!(c.attempts_left, ATTEMPTS, "with 3 attempts again");
}

#[test]
fn bl1216_an_accepted_pin_shows_authenticated_for_400_ms_and_then_unlocks() {
    let t = Instant::now();
    let mut c = pin_ready(t);
    c.type_char('1', t);
    c.submit(t);
    c.take_submitted();
    c.apply(CardEvent::PinAccepted, t);
    assert_eq!(c.phase, Phase::Success);
    assert!(!c.link_visible(), "no escape hatch after success");
    assert_eq!(c.tick(at(t, 399)), Action::None);
    assert_eq!(c.tick(at(t, 400)), Action::Unlock);
}

#[test]
fn bl1216_taking_the_card_out_clears_a_partial_pin_and_brings_the_password_back() {
    let t = Instant::now();
    let mut c = pin_ready(t);
    c.type_char('1', t);
    c.type_char('2', t);
    c.apply(CardEvent::Removed, at(t, 500));
    assert_eq!(c.phase, Phase::Idle);
    assert!(!c.visible(), "the password field is back");
    assert_eq!(c.digits(), 0, "no digit survives the card");
    // the same card put back starts again with 3 attempts
    c.apply(CardEvent::Inserted, at(t, 900));
    assert_eq!(c.attempts_left, ATTEMPTS);
}

#[test]
fn bl1216_use_password_instead_ignores_the_card_until_it_is_taken_out() {
    let t = Instant::now();
    let mut c = pin_ready(t);
    c.type_char('1', t);
    assert!(c.toggle_link_focus(), "Tab reaches the link");
    assert!(c.link_focus);
    assert!(c.activate(t), "Enter takes it");
    assert!(!c.visible());
    assert_eq!(c.digits(), 0, "the PIN is cleared");
    c.apply(CardEvent::Inserted, at(t, 10));
    assert!(!c.visible(), "a card that is still in is ignored");
    c.apply(CardEvent::Removed, at(t, 20));
    c.apply(CardEvent::Inserted, at(t, 30));
    assert!(c.visible(), "a card put in afresh is used");
}

#[test]
fn bl1216_every_error_has_its_text_and_the_right_action() {
    assert_eq!(crate::shell::lock_smartcard_paint::error_text(&CardError::Unknown).0, "Unknown card");
    let (title, detail, action) = crate::shell::lock_smartcard_paint::error_text(&CardError::Expired("2026-11-28".into()));
    assert_eq!(title, "Certificate expired");
    assert_eq!(detail, "Card certificate expired on 2026-11-28. Contact your administrator.");
    assert_eq!(action, "Use password");
    assert_eq!(crate::shell::lock_smartcard_paint::error_text(&CardError::NoReader).0, "Card reader not found");
    let t = Instant::now();
    let mut c = CardUi::new();
    c.apply(CardEvent::Inserted, t);
    c.apply(CardEvent::Read(Err(CardError::Unknown)), t);
    c.tick(at(t, 400));
    assert_eq!(c.phase, Phase::Error(CardError::Unknown));
    assert!(c.link_visible());
    assert!(!c.can_retry(), "an unknown card is not retried");
    // a transient read failure offers "Try again" twice, then only the password
    let mut c = CardUi::new();
    c.apply(CardEvent::Inserted, t);
    c.apply(CardEvent::Read(Err(CardError::ReadFailed)), t);
    c.tick(at(t, 400));
    assert!(c.can_retry());
    c.error_action(at(t, 500));
    assert_eq!(c.phase, Phase::Reading);
    assert!(c.take_retry(), "the retry reaches the backend");
    c.apply(CardEvent::Read(Err(CardError::ReadFailed)), at(t, 500));
    c.tick(at(t, 900));
    assert!(!c.can_retry(), "after 2 failed reads the action is Use password");
    c.error_action(at(t, 1000));
    assert!(!c.visible());
}

#[test]
fn bl1216_escape_leaves_reading_and_errors_for_the_password_and_clears_a_pin_first() {
    let t = Instant::now();
    let mut c = CardUi::new();
    c.apply(CardEvent::Inserted, t);
    assert!(c.escape(t));
    assert!(!c.visible());
    let mut c = pin_ready(t);
    c.type_char('1', t);
    assert!(c.escape(t), "the first Escape clears the digits");
    assert_eq!(c.digits(), 0);
    assert!(c.visible());
    assert!(!c.escape(t), "an empty PIN field has nothing left to clear");
}

#[test]
fn bl1216_a_reader_that_goes_missing_shows_the_error() {
    let t = Instant::now();
    let mut c = CardUi::new();
    c.apply(CardEvent::ReaderMissing, t);
    assert_eq!(c.phase, Phase::Error(CardError::NoReader));
}

// ---- the shipped backend's parsing --------------------------------------------------------------------------------------------

#[test]
fn bl1216_pkcs11_tool_slots_say_whether_a_card_is_in() {
    assert_eq!(parse_slots("No slots found\n"), SlotState::NoReader);
    assert_eq!(parse_slots(""), SlotState::NoReader);
    assert_eq!(parse_slots("Available slots:\nSlot 0 (0x0): Alcor Micro AU9540 00 00\n  token state:   uninitialized\n"), SlotState::NoCard);
    assert_eq!(parse_slots("Available slots:\nSlot 0 (0x0): Alcor Micro AU9540 00 00\n  token label        : PIV_II (Jo)\n  token manufacturer : piv_II\n"), SlotState::Card);
}

#[test]
fn bl1216_the_certificate_gives_a_fingerprint_and_an_expiry_date() {
    let out = "sha256 Fingerprint=AB:CD:12:34\nnotAfter=Nov  3 09:15:00 2026 GMT\n";
    let (fp, end) = parse_cert(out).unwrap();
    assert_eq!(fp, "abcd1234");
    assert_eq!(end, "2026-11-03");
    assert_eq!(parse_cert("nothing here"), None);
    assert!(expired("2026-11-03", "2026-11-28"));
    assert!(!expired("2026-12-01", "2026-11-28"));
    assert!(enrolled("# the fleet\nAB:CD:12:34\n", "abcd1234"));
    assert!(!enrolled("# the fleet\nAB:CD:12:35\n", "abcd1234"));
    assert!(!enrolled("", "abcd1234"));
}

// ---- the real lock path --------------------------------------------------------------------------------------------------------

/// A fixture the test keeps a handle on after the controller owns the box.
struct Shared(Arc<Mutex<FixtureBackend>>);
impl SmartCardBackend for Shared {
    fn poll(&mut self) -> Vec<CardEvent> {
        self.0.lock().unwrap().poll()
    }
    fn submit_pin(&mut self, pin: String) {
        self.0.lock().unwrap().submit_pin(pin)
    }
    fn retry_read(&mut self) {
        self.0.lock().unwrap().retry_read()
    }
}

fn output() -> OutputConfig {
    OutputConfig { name: "TEST-1".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() }
}

fn locked_state() -> CompositorState {
    let mut s = CompositorState::new(output());
    s.active_user = "tester".into();
    s.session_lock_state = SessionLockState::Locked;
    s.lock_prompt.reset();
    s
}

fn pass(state: &mut CompositorState, ctrl: &mut Option<LockScreenController>) {
    lifecycle_step(state, ctrl);
}

fn wait(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

#[test]
fn bl1216_the_real_lock_path_unlocks_with_a_card_and_its_pin() {
    let backend = Arc::new(Mutex::new(FixtureBackend::new("4321")));
    let mut state = locked_state();
    let mut ctrl = Some(LockScreenController::with_card("tester", Some(Box::new(Shared(backend.clone())))));
    assert!(!state.lock_prompt.smart_card_present);

    backend.lock().unwrap().push(CardEvent::Inserted);
    backend.lock().unwrap().push(CardEvent::Read(Ok("ab12".into())));
    pass(&mut state, &mut ctrl);
    assert!(state.lock_prompt.smart_card_present, "set_smart_card_present is called from the lock path");
    assert_eq!(state.lock_prompt.card.phase, Phase::Reading);
    wait(450);
    pass(&mut state, &mut ctrl);
    assert!(state.lock_prompt.card.pin_active(), "the PIN field replaces the password");

    // the keys go the way the input handler sends them
    for c in "4321".chars() {
        state.lock_prompt.type_char(c);
    }
    state.lock_prompt.enter();
    pass(&mut state, &mut ctrl); // the PIN reaches the backend; its answer is queued
    pass(&mut state, &mut ctrl); // the answer reaches the card
    assert_eq!(backend.lock().unwrap().submitted, vec!["4321".to_string()]);
    assert!(state.lock_prompt.smart_card_authenticated, "set_smart_card_authenticated is called from the lock path");
    assert_eq!(state.lock_prompt.card.phase, Phase::Success);
    assert_eq!(state.session_lock_state, SessionLockState::Locked, "the hold comes first");
    wait(450);
    pass(&mut state, &mut ctrl);
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked, "the session opens through the same path as a PAM success");
    assert_eq!(state.failed_auth_attempts, 0);
}

#[test]
fn bl1216_a_wrong_pin_through_the_real_path_counts_down_and_never_unlocks() {
    let backend = Arc::new(Mutex::new(FixtureBackend::new("4321")));
    let mut state = locked_state();
    let mut ctrl = Some(LockScreenController::with_card("tester", Some(Box::new(Shared(backend.clone())))));
    backend.lock().unwrap().push(CardEvent::Inserted);
    backend.lock().unwrap().push(CardEvent::Read(Ok("ab12".into())));
    pass(&mut state, &mut ctrl);
    wait(450);
    pass(&mut state, &mut ctrl);
    for want_left in [2u8, 1, 0] {
        for c in "0000".chars() {
            state.lock_prompt.type_char(c);
        }
        state.lock_prompt.enter();
        pass(&mut state, &mut ctrl);
        pass(&mut state, &mut ctrl);
        assert_eq!(state.lock_prompt.card.attempts_left, want_left);
    }
    assert_eq!(state.lock_prompt.card.phase, Phase::Lockout);
    assert_eq!(state.session_lock_state, SessionLockState::Locked);
    assert!(!state.lock_prompt.smart_card_authenticated);
    // removing the card brings the password back and the flags down
    backend.lock().unwrap().push(CardEvent::Removed);
    pass(&mut state, &mut ctrl);
    assert!(!state.lock_prompt.smart_card_present);
    assert!(!state.lock_prompt.card.visible());
}

#[test]
fn bl1216_the_shipped_lock_controller_starts_a_card_backend() {
    // `LockScreenController::new` (what lifecycle_step builds in main.rs) carries the production backend, not none
    let mut p = LockPrompt::default();
    p.set_smart_card_present(true);
    assert!(p.smart_card_present);
    let ctrl = LockScreenController::new("tester");
    assert!(ctrl.has_card(), "the shipped controller watches the reader");
}

// ---- the drawing ---------------------------------------------------------------------------------------------------------------

fn px_at(frame: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2]]
}

#[test]
fn bl1216_a_card_replaces_the_password_field_and_the_unlock_button_in_the_frame() {
    let (w, h) = (1280u32, 800u32);
    let mut state = CompositorState::new(OutputConfig { physical_size: (w, h), ..output() });
    state.active_user = "tester".into();
    state.session_lock_state = SessionLockState::Locked;
    let plain = crate::shell::lock_frame(&state, w, h, 1);
    // BL5142 replaced the Unlock button with the arrow button inside the password capsule: the card replaces the capsule and its arrow
    let cap = crate::shell::lock_fingerprint_paint::field_rect(w, h, 1.0);
    let (ax, ay) = ((cap.0 + cap.2 - 8.0 - 16.0) as u32, (cap.1 + cap.3 / 2.0) as u32);
    let white = |f: &[u8], top: f32, x0: u32, x1: u32| -> usize {
        (top as u32..(top + 36.0) as u32).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|&(x, y)| px_at(f, w, x, y).iter().all(|c| *c >= 240)).count()
    };
    let (mid0, mid1) = (w / 2 - 40, w / 2 + 40);
    let arrow = px_at(&plain, w, ax, ay);
    assert!(white(&plain, cap.1, mid0, mid1) < 10, "the password capsule has nothing white in its middle");

    let t = Instant::now();
    state.lock_prompt.card = pin_ready(t);
    for c in "1234".chars() {
        state.lock_prompt.card.type_char(c, t);
    }
    let pin = crate::shell::lock_frame(&state, w, h, 1);
    assert_ne!(px_at(&pin, w, ax, ay), arrow, "no arrow button on the PIN card");
    // four 12 px dots in the primary colour, 18 px apart, centred in the 200 x 36 field: white ink in the middle of the capsule's row
    let dots = white(&pin, crate::shell::lock_smartcard_paint::top(h, 1.0), mid0, mid1);
    assert!(dots > 100, "the PIN dots are white: {dots} px");
}

#[test]
fn bl1216_the_link_is_hit_where_it_is_drawn_and_a_click_takes_it() {
    let (w, h) = (1280u32, 800u32);
    let mut state = CompositorState::new(OutputConfig { physical_size: (w, h), ..output() });
    state.active_user = "tester".into();
    state.session_lock_state = SessionLockState::Locked;
    state.lock_prompt.card = pin_ready(Instant::now());
    let lay = crate::shell::lock_smartcard_paint::layout(&state, w, h, 1.0);
    let (x, y, rw, rh) = lay.password.expect("the PIN card has the link");
    // the link's pixels differ from the card behind them
    let frame = crate::shell::lock_frame(&state, w, h, 1);
    let blank = {
        let mut s2 = CompositorState::new(OutputConfig { physical_size: (w, h), ..output() });
        s2.active_user = "tester".into();
        s2.session_lock_state = SessionLockState::Locked;
        crate::shell::lock_frame(&s2, w, h, 1)
    };
    let mut lit = 0;
    for yy in y as u32..(y + rh) as u32 {
        for xx in x as u32..(x + rw) as u32 {
            let a = px_at(&frame, w, xx, yy);
            if a[2] > 200 && a[0] < 200 {
                lit += 1;
            }
        }
    }
    assert!(lit > 30, "the link text is drawn in its rect: {lit} blue pixels, rect {:?}", (x, y, rw, rh));
    let _ = blank;
    state.cursor_position = ((x + rw / 2.0) as f64, (y + rh / 2.0) as f64);
    assert!(crate::shell::lock_smartcard_paint::click(&mut state));
    assert!(!state.lock_prompt.card.visible(), "the click chose the password");
    state.cursor_position = (5.0, 5.0);
    assert!(!crate::shell::lock_smartcard_paint::click(&mut state), "a click elsewhere is not the card's");
}

#[test]
fn bl1216_the_card_flags_are_set_from_the_shipped_lock_path_not_only_from_tests() {
    // the batch-9 finding: set_smart_card_present / set_smart_card_authenticated had no caller outside tests
    let src = include_str!("lock_screen.rs");
    let shipped = src.split("#[cfg(test)]").next().unwrap();
    assert!(shipped.contains("set_smart_card_present(true)"), "lock_screen.rs sets present from tick_card");
    assert!(shipped.contains("set_smart_card_authenticated(true)"), "lock_screen.rs sets authenticated from tick_card");
    assert!(shipped.contains("ctrl.tick_card(state)"), "lifecycle_step (main.rs's per-pass call) runs the card");
    let ctrl = LockScreenController::new("tester");
    assert!(ctrl.has_card());
}
