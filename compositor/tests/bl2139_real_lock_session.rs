//! BL2139 (shell/tests, P1): the real lock and unlock path. Super+L on a session of two outputs and two windows locks through the
//! compositor; a lock frame covers every output; injected keys and clicks reach the lock prompt and nothing beneath it; a wrong password
//! shows the inline error and a correct one unlocks through the real libpam to the same windows and the same focus.
//!
//! What is real: the key path (`InputSeat`), `idle_lock::lock_now`, the lock lifecycle step `session::lock_screen::lifecycle_step` (the
//! very function main.rs runs every pass), the `LockScreenController`, its PAM thread and libpam itself. What stands in: the PAM stack is
//! the test's own service file for the production service (`sankasi-shell`) (a directory handed to `pam_start_confdir`), `pam_exec` deciding on the password the
//! person types, so no system account or root is needed; the user name is a throwaway that exists only to PAM.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sankasi_compositor::input::{CollectedEvent, InputSeat, KeyModifiers};
use sankasi_compositor::session::{idle_lock, lock_screen, pam_auth, LockScreenController};
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, SessionLockState, WindowId};
use sankasi_compositor::windows;
use std::time::{Duration, Instant};

const USER: &str = "throwaway-bl2139";
const RIGHT: &str = "correct42";
const WRONG: &str = "wrongpw12";

fn output(name: &str, w: u32, h: u32, scale: f64) -> OutputConfig {
    OutputConfig { name: name.into(), physical_size: (w, h), scale, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal }
}

/// Resets the PAM directory when the test ends, also when it panics.
struct PamStack(tempfile::TempDir);
impl PamStack {
    fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("secret"), RIGHT).unwrap();
        let check = dir.path().join("check.sh");
        // pam_exec hands the token on stdin, ended by a NUL
        std::fs::write(&check, format!("#!/bin/bash\nIFS= read -r -d '' pw\n[ \"$pw\" = \"$(cat {}/secret)\" ]\n", dir.path().display())).unwrap();
        std::fs::set_permissions(&check, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(
            dir.path().join(pam_auth::PRODUCTION_SERVICE),
            // pam_exec answers a refused password with PAM_SYSTEM_ERR; the stack turns that into what a real password module (pam_unix) gives,
            // PAM_AUTH_ERR: on success skip the pam_deny line, on anything else fall onto it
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

fn key(seat: &mut InputSeat, state: &mut CompositorState, keycode: u32) {
    seat.device_events(vec![CollectedEvent::KeyboardKey { keycode, pressed: true }, CollectedEvent::KeyboardKey { keycode, pressed: false }], state);
}

fn type_text(seat: &mut InputSeat, state: &mut CompositorState, text: &str) {
    for ch in text.chars() {
        // evdev codes of the US layout: a-z by the keyboard's rows, 1-9 then 0
        let letters = "qwertyuiop";
        let code = if let Some(i) = letters.find(ch) {
            16 + i as u32
        } else if let Some(i) = "asdfghjkl".find(ch) {
            30 + i as u32
        } else if let Some(i) = "zxcvbnm".find(ch) {
            44 + i as u32
        } else if let Some(i) = "1234567890".find(ch) {
            2 + i as u32
        } else {
            panic!("no keycode for {ch}")
        };
        key(seat, state, code);
    }
}

/// Run the lock lifecycle (the main loop's step) until `done` holds or ten seconds pass.
fn run_until(state: &mut CompositorState, ctrl: &mut Option<LockScreenController>, what: &str, done: impl Fn(&CompositorState) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        lock_screen::lifecycle_step(state, ctrl);
        if done(state) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn bl2139_super_l_locks_covers_both_outputs_isolates_input_and_unlocks_through_real_pam_to_the_same_focus() {
    let _pam = PamStack::new();
    let mut state = CompositorState::new(output("BL2139-A", 1920, 1080, 1.0));
    state.active_user = USER.into();
    let mut seat = InputSeat::new_test(1920, 1080);
    for (id, x) in [(1u64, 100), (2, 1000)] {
        windows::add_window(&mut state, WindowId(id), format!("Window {id}"), Rect { x, y: 100, width: 700, height: 500 }, format!("com.test.bl2139.w{id}"));
    }
    state.focused_window = Some(WindowId(1));
    let windows_before: Vec<_> = {
        let mut ids: Vec<_> = state.windows.keys().copied().collect();
        ids.sort_by_key(|i| i.0);
        ids
    };
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked);
    // the control: on an unlocked session a key is queued for the focused window (so "no key reaches a window" below is not vacuous)
    key(&mut seat, &mut state, 30);
    assert!(!state.pending_key_events.is_empty(), "an unlocked session queues the key for the focused window");
    state.pending_key_events.clear();

    // Super+L locks the session through the compositor
    seat.simulate_key_with_modifiers(38, KeyModifiers { super_key: true, ctrl: false, alt: false, shift: false }, &mut state);
    assert!(matches!(state.session_lock_state, SessionLockState::Locked | SessionLockState::Locking), "Super+L locks: {:?}", state.session_lock_state);
    assert!(idle_lock::is_locked(&state));
    let mut ctrl: Option<LockScreenController> = None;
    lock_screen::lifecycle_step(&mut state, &mut ctrl);
    assert!(ctrl.is_some(), "the lock controller (with its PAM thread) started for {USER}");

    // the lock frame covers every output: each of two outputs of different sizes and scales gets a whole, opaque frame with the card in it
    for (w, h, scale) in [(1920u32, 1080u32, 1), (1280, 720, 2)] {
        let frame = sankasi_compositor::shell::lock_frame(&state, w, h, scale);
        assert_eq!(frame.len(), (w * h * 4) as usize, "a full frame for the {w}x{h} output");
        assert!(frame.chunks_exact(4).all(|p| p[3] == 255), "the lock frame of the {w}x{h} output is opaque everywhere");
        let first = [frame[0], frame[1], frame[2]];
        assert!(frame.chunks_exact(4).any(|p| [p[0], p[1], p[2]] != first), "and it has the lock card in it, not one flat colour");
    }

    // injected clicks and keys reach the lock prompt and nothing beneath it
    let seq = state.input_seq;
    seat.device_events(
        vec![CollectedEvent::PointerMotionAbsolute { x: 1200.0, y: 300.0 }, CollectedEvent::PointerButton { button: 0x110, pressed: true }, CollectedEvent::PointerButton { button: 0x110, pressed: false }],
        &mut state,
    );
    assert_eq!(state.input_seq, seq, "a click on window 2 reaches no window");
    assert_eq!(state.focused_window, Some(WindowId(1)), "and moves no focus");
    type_text(&mut seat, &mut state, "abc");
    assert_eq!(state.lock_prompt.dots(), 3, "typed keys go to the lock prompt");
    assert!(state.pending_key_events.is_empty(), "and no key is queued for any window");
    state.lock_prompt.clear();

    // a wrong password: the inline error, still locked
    type_text(&mut seat, &mut state, WRONG);
    key(&mut seat, &mut state, 28);
    run_until(&mut state, &mut ctrl, "the inline error for a wrong password", |s| !s.lock_prompt.message.is_empty());
    assert_eq!(state.lock_prompt.message, "Incorrect password", "the inline error under the field");
    assert!(idle_lock::is_locked(&state), "a wrong password does not unlock");
    assert_eq!(state.failed_auth_attempts, 1);

    // the correct one: unlocked through real PAM, the same windows, the same focus
    type_text(&mut seat, &mut state, RIGHT);
    key(&mut seat, &mut state, 28);
    run_until(&mut state, &mut ctrl, "the unlock", |s| s.session_lock_state == SessionLockState::Unlocked);
    lock_screen::lifecycle_step(&mut state, &mut ctrl);
    assert!(ctrl.is_none(), "the controller is gone once unlocked");
    let mut after: Vec<_> = state.windows.keys().copied().collect();
    after.sort_by_key(|i| i.0);
    assert_eq!(after, windows_before, "the same windows");
    assert_eq!(state.focused_window, Some(WindowId(1)), "the original focus is restored");
    assert_eq!(state.failed_auth_attempts, 0, "the failure count is reset");
}
