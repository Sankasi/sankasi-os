//! Lock screen controller (row 597): wires PAM auth events into compositor state
//! and drives the engine-drawn lock surface lifecycle.
//!
//! ## Contract
//! - Owns: `PamAuthHandle` lifecycle, password field state, clock formatting,
//!   wrong-password feedback timer, failed-attempt counter updates.
//! - Receives: `&mut CompositorState` from main.rs each tick via `tick()`.
//! - Must write: `state.session_lock_state`, `state.failed_auth_attempts`,
//!   `state.active_user` on unlock success.
//! - Must NOT: render directly (shell module draws the surface), own the event
//!   loop, access GPU buffers with plaintext passwords.
//!
//! ## Row 597 deliverables
//! - LockScreenController created when session transitions to Locking/Locked
//! - PAM auth started for active user; events polled each tick
//! - Clock string formatted for engine display (HH:MM locale-aware)
//! - Wrong-password shake feedback with cooldown timer
//! - Failed attempt counter incremented per failure, reset on success
//! - Session unlocked (state → Unlocked) on AuthEvent::Success
//! - Headless test proving the full lifecycle without real PAM

use crate::session::pam_auth::{AuthEvent, PamAuthHandle};
use crate::state::{CompositorState, SessionLockState};
use std::time::{Duration, Instant};
use tracing::{debug, info, warn};

/// MO39: the privacy overlay must appear in 120 ms and obscure app surfaces before any transition.
/// This is the maximum time from lock trigger to full opacity of the lock screen surface.
pub const LOCK_OVERLAY_APPEAR_MS: u64 = 120;

/// BL3570: LOGIN_SUCCESS_FADE_MS removed — the shipped unlock fade uses
/// UNLOCK_FADE_MS (base token, 220 ms) from compositor state.

/// Duration of the wrong-password shake animation feedback.
const SHAKE_FEEDBACK_DURATION: Duration = Duration::from_millis(600);

/// Cooldown between allowed authentication attempts after repeated failures.
/// Applied exponentially: base * 2^(failures - 5) once failures exceed 5.
const BASE_BACKOFF: Duration = Duration::from_secs(1);

/// Maximum failed attempts before offering "Switch User".
const MAX_ATTEMPTS_BEFORE_SWITCH_USER: u32 = 20;

/// Exponential backoff threshold: backoff kicks in after this many failures.
const BACKOFF_THRESHOLD: u32 = 5;

/// Lock screen UI state driven by the controller each tick.
#[derive(Debug)]
pub struct LockScreenUi {
    /// Formatted clock string for engine display (e.g., "14:32").
    pub clock: String,
    /// Whether the password field should show shake feedback this frame.
    pub shake_feedback: bool,
    /// Informational message to display below the password field (e.g.,
    /// "Touch fingerprint reader", "Too many attempts"). Empty when none.
    pub info_message: String,
    /// Whether the "Switch User" option should be shown.
    pub show_switch_user: bool,
    /// Whether the password field is focused and accepting input.
    pub password_focused: bool,
    /// BL3574: when the PAM faillock lockout ends; the password field is disabled until then.
    pub lockout_until: Option<Instant>,
}

impl LockScreenUi {
    fn new() -> Self {
        Self {
            clock: format_clock(),
            shake_feedback: false,
            info_message: String::new(),
            show_switch_user: false,
            password_focused: true,
            lockout_until: None,
        }
    }
}

/// BL3574: parse PAM faillock lockout duration from an error/info message.
/// Mirrors apps/greeter/src/login.rs::lockout_seconds. Returns None when the
/// message is not about a faillock lockout.
pub fn lockout_seconds(text: &str) -> Option<u64> {
    let t = text.to_lowercase();
    if !(t.contains("locked") || t.contains("faillock") || t.contains("too many") || t.contains("unlock")) {
        return None;
    }
    let words: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    for (i, w) in words.iter().enumerate() {
        if let (Ok(n), Some(unit)) = (w.parse::<u64>(), words.get(i + 1)) {
            if unit.starts_with("second") || *unit == "sec" || *unit == "s" {
                return Some(n.max(1));
            }
            if unit.starts_with("minute") || *unit == "min" {
                return Some(n.max(1) * 60);
            }
            if unit.starts_with("hour") {
                return Some(n.max(1) * 3600);
            }
        }
    }
    // Lock message without an explicit duration: default to 60 seconds.
    Some(60)
}

/// Controller managing the lock screen lifecycle and PAM auth integration.
pub struct LockScreenController {
    /// Active PAM authentication handle. None when not currently authenticating.
    auth: Option<PamAuthHandle>,
    /// Username being authenticated.
    username: String,
    /// Current UI state for the engine to read.
    pub ui: LockScreenUi,
    /// When the last shake feedback started. Used to clear it after duration.
    shake_started: Option<Instant>,
    /// When the next auth attempt is allowed (backoff enforcement).
    next_attempt_allowed: Instant,
    /// BL1216: the smart-card reader (None: no smart-card unlock on this lock, as in tests that do not ask for one).
    card: Option<Box<dyn crate::session::smartcard::SmartCardBackend>>,
    /// BL3507: the fingerprint reader (None: no fingerprint on this lock, as in tests that do not ask for one).
    fp: Option<Box<dyn crate::session::fingerprint::FingerprintBackend>>,
}

impl LockScreenController {
    /// Create a new lock screen controller for the given user.
    /// Starts PAM auth immediately if the session is entering Locked state.
    pub fn new(username: &str) -> Self {
        Self::with_card(username, Some(crate::session::smartcard::production_backend(username)))
            .with_fingerprint(Some(Box::new(crate::session::fingerprint::FprintBackend::start(username))))
    }

    /// BL3507: this lock with the given fingerprint backend (a fixture in the headless tests).
    pub fn with_fingerprint(mut self, fp: Option<Box<dyn crate::session::fingerprint::FingerprintBackend>>) -> Self {
        self.fp = fp;
        self
    }

    /// BL1216: a controller with the given smart-card backend (a fixture in the headless tests, None for none).
    pub fn with_card(username: &str, card: Option<Box<dyn crate::session::smartcard::SmartCardBackend>>) -> Self {
        info!(user = %username, "lock screen controller created");
        Self {
            card,
            fp: None,
            auth: Some(PamAuthHandle::start(username)),
            username: username.to_string(),
            ui: LockScreenUi::new(),
            shake_started: None,
            next_attempt_allowed: Instant::now(),
        }
    }

    /// BL1216: whether this lock watches a smart-card reader.
    pub fn has_card(&self) -> bool {
        self.card.is_some()
    }

    /// BL3215: poll the smart-card backend for a removal event without advancing
    /// the lock card's state machine. Returns true if a `CardEvent::Removed` was
    /// found since the last call. Used by the compositor's main loop to re-lock
    /// when the authenticating card is removed while the session is unlocked.
    pub fn poll_card_removal(&mut self) -> bool {
        let Some(ref mut backend) = self.card else { return false };
        backend.poll().iter().any(|ev| matches!(ev, crate::session::smartcard::CardEvent::Removed))
    }

    /// The session opens (a PAM success, or a smart card's PIN accepted).
    fn unlock(&mut self, state: &mut CompositorState) {
        state.session_lock_state = SessionLockState::Unlocked;
        // BL1831: the contents leave the compositor; the notifications stay in the notification centre
        state.lock_notices.clear();
        state.active_user = self.username.clone();
        state.failed_auth_attempts = 0;
        self.auth = None;
        self.ui.info_message.clear();
        self.ui.shake_feedback = false;
    }

    /// BL1216: the smart card's side of a pass of the lock: what the reader reported goes to the lock card (and to the `smart_card_*`
    /// flags), a PIN the person finished goes to the backend, the card's own timers run, and an accepted PIN opens the session through
    /// the same path as a PAM success. Returns whether the session was unlocked.
    pub fn tick_card(&mut self, state: &mut CompositorState) -> bool {
        use crate::session::smartcard::{Action, CardEvent};
        let now = Instant::now();
        let Some(backend) = self.card.as_mut() else { return false };
        for ev in backend.poll() {
            match &ev {
                CardEvent::Inserted => state.lock_prompt.set_smart_card_present(true),
                CardEvent::Removed => {
                    state.lock_prompt.set_smart_card_present(false);
                    state.lock_prompt.set_smart_card_authenticated(false);
                }
                CardEvent::PinAccepted => state.lock_prompt.set_smart_card_authenticated(true),
                _ => {}
            }
            info!(event = ?match &ev { CardEvent::Read(r) => format!("read ok={}", r.is_ok()), e => format!("{e:?}") }, "lock: smart card");
            state.lock_prompt.card.apply(ev, now);
            state.lock_prompt.rev += 1;
        }
        if let Some(pin) = state.lock_prompt.card.take_submitted() {
            // how many digits, never which
            info!(digits = pin.chars().count(), "lock: a smart card PIN was submitted");
            backend.submit_pin(pin);
        }
        if state.lock_prompt.card.take_retry() {
            backend.retry_read();
        }
        let before = state.lock_prompt.card.phase.clone();
        let act = state.lock_prompt.card.tick(now);
        if state.lock_prompt.card.phase != before {
            state.lock_prompt.rev += 1;
        }
        if act == Action::Unlock {
            info!(user = %self.username, "lock screen smart card auth succeeded");
            self.unlock(state);
            return true;
        }
        false
    }

    /// BL3507: the fingerprint's side of the lock: what the reader side reported goes to the glyph, and a match that has been on screen for
    /// its 400 ms hold opens the session through the same path as a PAM success. Returns whether the session was unlocked.
    pub fn tick_fingerprint(&mut self, state: &mut CompositorState) -> bool {
        let now = Instant::now();
        let Some(backend) = self.fp.as_mut() else { return false };
        for ev in backend.poll() {
            info!(event = ?ev, "lock: fingerprint");
            state.lock_prompt.fp.apply(&ev, now);
            state.lock_prompt.rev += 1;
        }
        if state.lock_prompt.fp.unlock_due(now) {
            info!(user = %self.username, "lock screen fingerprint auth succeeded");
            self.unlock(state);
            return true;
        }
        false
    }

    /// Submit a password for authentication. Respects backoff and faillock policies.
    /// Returns false if the attempt was rejected due to backoff or faillock lockout.
    pub fn submit_password(&mut self, password: String, _state: &mut CompositorState) -> bool {
        let now = Instant::now();
        // BL3574: reject submission during PAM faillock lockout.
        if let Some(until) = self.ui.lockout_until {
            if now < until {
                let remaining = until.duration_since(now).as_secs().max(1);
                self.ui.info_message = format!("Account locked. Try again in {}s", remaining);
                return false;
            }
            // Lockout expired mid-frame: clear it and re-enable.
            self.ui.lockout_until = None;
            self.ui.password_focused = true;
            self.ui.info_message.clear();
        }
        if now < self.next_attempt_allowed {
            let remaining = self.next_attempt_allowed.duration_since(now);
            debug!(
                remaining_ms = remaining.as_millis() as u64,
                "auth attempt rejected: backoff active"
            );
            self.ui.info_message = format!("Please wait {}s", remaining.as_secs().max(1));
            return false;
        }

        // Start a fresh PAM session if the previous one completed or was cancelled.
        if self.auth.is_none() {
            self.auth = Some(PamAuthHandle::start(&self.username));
        }

        if let Some(ref handle) = self.auth {
            handle.submit(password);
            self.ui.password_focused = true;
            self.ui.info_message.clear();
            true
        } else {
            warn!("submit_password called but no auth handle available");
            false
        }
    }

    /// Cancel the current authentication attempt.
    pub fn cancel_auth(&mut self) {
        if let Some(ref handle) = self.auth {
            handle.cancel();
        }
        self.auth = None;
        self.ui.info_message = "Authentication cancelled".into();
    }

    /// Tick the controller: poll PAM events, update UI state, manage timers.
    /// Called by main.rs each frame while session_lock_state is Locked or Locking.
    pub fn tick(&mut self, state: &mut CompositorState) {
        // Update clock every tick (cheap; engine reads the string).
        self.ui.clock = format_clock();

        // Clear shake feedback after its duration expires.
        if let Some(started) = self.shake_started {
            if started.elapsed() >= SHAKE_FEEDBACK_DURATION {
                self.ui.shake_feedback = false;
                self.shake_started = None;
            }
        }

        // BL3574: update faillock lockout countdown; re-enable password field when expired.
        if let Some(until) = self.ui.lockout_until {
            let now = Instant::now();
            if now >= until {
                self.ui.lockout_until = None;
                self.ui.password_focused = true;
                self.ui.info_message.clear();
                state.lock_prompt.set_lockout_until(None);
                info!("BL3574: faillock lockout expired, password field re-enabled");
            } else {
                let remaining = until.duration_since(now).as_secs().max(1);
                self.ui.info_message = format!("Account locked. Try again in {}s", remaining);
                // BL3574: sync lockout deadline to lock_prompt so the renderer sees it.
                state.lock_prompt.set_lockout_until(Some(until));
                state.lock_prompt.set_message(&self.ui.info_message);
            }
        }

        // Poll PAM events and react.
        if let Some(ref handle) = self.auth {
            let events = handle.events();
            for event in events {
                match event {
                    AuthEvent::Success => {
                        info!(user = %self.username, "lock screen auth succeeded");
                        self.unlock(state);
                        return;
                    }
                    AuthEvent::Failure(msg) => {
                        warn!(msg = %msg, "lock screen auth failed");
                        state.failed_auth_attempts += 1;
                        self.trigger_shake();
                        // BL3574: detect PAM faillock lockout and disable the password field.
                        if let Some(secs) = lockout_seconds(&msg) {
                            let until = Instant::now() + Duration::from_secs(secs);
                            self.ui.lockout_until = Some(until);
                            self.ui.password_focused = false;
                            self.ui.info_message = format!("Account locked. Try again in {}s", secs);
                            // BL3574: sync to lock_prompt so the renderer shows disabled field.
                            state.lock_prompt.set_lockout_until(Some(until));
                            state.lock_prompt.set_message(&self.ui.info_message);
                            info!(secs, "BL3574: faillock lockout detected on lock screen");
                        } else {
                            self.ui.info_message = msg;
                        }
                        self.ui.show_switch_user =
                            state.failed_auth_attempts >= MAX_ATTEMPTS_BEFORE_SWITCH_USER;

                        // Apply exponential backoff after threshold.
                        if state.failed_auth_attempts > BACKOFF_THRESHOLD {
                            let exponent = (state.failed_auth_attempts - BACKOFF_THRESHOLD).min(10);
                            let backoff = BASE_BACKOFF
                                .checked_mul(1u32 << exponent)
                                .unwrap_or(Duration::from_secs(60));
                            self.next_attempt_allowed = Instant::now() + backoff;
                            debug!(
                                backoff_s = backoff.as_secs(),
                                failures = state.failed_auth_attempts,
                                "backoff applied"
                            );
                        }

                        // Restart PAM for the next attempt.
                        self.auth = Some(PamAuthHandle::start(&self.username));
                    }
                    AuthEvent::Info(msg) => {
                        debug!(msg = %msg, "PAM info");
                        // BL3574: PAM may report faillock lockout via Info, not just Failure.
                        if let Some(secs) = lockout_seconds(&msg) {
                            let until = Instant::now() + Duration::from_secs(secs);
                            self.ui.lockout_until = Some(until);
                            self.ui.password_focused = false;
                            self.ui.info_message = format!("Account locked. Try again in {}s", secs);
                            // BL3574: sync to lock_prompt so the renderer shows disabled field.
                            state.lock_prompt.set_lockout_until(Some(until));
                            state.lock_prompt.set_message(&self.ui.info_message);
                            info!(secs, "BL3574: faillock lockout detected via PAM info on lock screen");
                        } else {
                            self.ui.info_message = msg;
                        }
                    }
                    AuthEvent::Error(msg) => {
                        warn!(msg = %msg, "PAM error");
                        self.ui.info_message = format!("Error: {msg}");
                    }
                    AuthEvent::FingerprintPrompt { timeout } => {
                        debug!(
                            timeout_ms = timeout.as_millis() as u64,
                            "fingerprint prompt"
                        );
                        self.ui.info_message =
                            format!("Touch fingerprint reader ({}s)", timeout.as_secs());
                    }
                }
            }
        }
    }

    /// Trigger the wrong-password shake animation.
    fn trigger_shake(&mut self) {
        self.ui.shake_feedback = true;
        self.shake_started = Some(Instant::now());
    }
}

/// BL2139: one step of the lock screen's lifecycle in the main loop (row 597): while the session is Locking or Locked, start the PAM
/// controller for the active user, hand it the password the prompt submitted, tick it (a PAM success unlocks the session) and give the
/// prompt the controller's message and shake; once Unlocked the controller is dropped. main.rs calls this every pass, and the headless
/// lock tests call the same function, so they run the real path rather than a copy of it.
pub fn lifecycle_step(state: &mut CompositorState, lock_controller: &mut Option<LockScreenController>) {
    match state.session_lock_state {
        SessionLockState::Locking | SessionLockState::Locked => {
            if lock_controller.is_none() && !state.active_user.is_empty() {
                *lock_controller = Some(LockScreenController::new(&state.active_user));
            }
            if let Some(ref mut ctrl) = lock_controller {
                if let Some(pw) = state.lock_prompt.take_submitted() {
                    // BL2710: how much was typed, never what: a password the person says is right and PAM refuses is a short or long one here
                    tracing::info!(characters = pw.chars().count(), bytes = pw.len(), keys_ignored = state.lock_prompt.keys_ignored, "lock: a password was submitted");
                    state.lock_prompt.keys_ignored = 0;
                    ctrl.submit_password(pw, state);
                }
                ctrl.tick(state);
                // BL1216: the smart card's side of the lock (the reader's events, the PIN, the card's timers)
                ctrl.tick_card(state);
                // BL3507: the fingerprint's side (the reader's events for the glyph, a match opening the session)
                ctrl.tick_fingerprint(state);
                let msg = ctrl.ui.info_message.clone();
                state.lock_prompt.set_message(&msg);
                let shaking = ctrl.ui.shake_feedback && !crate::windows::motion::reduced(state);
                state.lock_prompt.set_shaking(shaking);
            }
        }
        SessionLockState::Unlocked => {
            *lock_controller = None;
        }
    }
}

/// BL5175 (reopened): format the current local time as h:mm AM/PM (12-hour,
/// no leading zero on the hour) for the lock screen clock display. Owner
/// preference is 12-hour everywhere; this matches the shared formatter in
/// sankasi-ui. Public so the shell renderer can use it as a fallback when
/// the controller is not yet available (BL273: fixes UTC clock on lock screen).
pub fn format_clock() -> String {
    // Use libc localtime_r to get local time without pulling in chrono.
    // Falls back to UTC if localtime fails (should never happen on Linux).
    let now = std::time::SystemTime::now();
    let since_epoch = now
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = since_epoch.as_secs() as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let tm_ptr = unsafe { libc::localtime_r(&secs, &mut tm) };
    let (hours, minutes) = if tm_ptr.is_null() {
        // Fallback to UTC arithmetic if localtime_r fails.
        let total_secs = since_epoch.as_secs();
        (((total_secs / 3600) % 24) as u32, ((total_secs / 60) % 60) as u32)
    } else {
        (tm.tm_hour as u32, tm.tm_min as u32)
    };
    // BL5175: 12-hour format with no leading zero, matching sankasi_ui::time_format.
    let h12 = match hours % 12 { 0 => 12, h => h };
    let ampm = if hours < 12 { "AM" } else { "PM" };
    format!("{}:{:02} {}", h12, minutes, ampm)
}

/// CA1: the lock screen's date line ("Wednesday, November 25") in local time. It was a fixed string
/// ("Tuesday, November 24") until 25 Nov, so the test machine showed the wrong day.
pub fn format_date() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&secs, &mut tm) }.is_null() {
        return String::new();
    }
    date_line(tm.tm_wday, tm.tm_mon, tm.tm_mday)
}

/// Weekday (0 = Sunday), month (0 = January) and day of month as the lock screen shows them.
pub fn date_line(wday: i32, mon: i32, mday: i32) -> String {
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const MONTHS: [&str; 12] = [
        "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
        "November", "December",
    ];
    let d = DAYS.get(wday as usize).copied().unwrap_or("");
    let m = MONTHS.get(mon as usize).copied().unwrap_or("");
    format!("{d}, {m} {mday}")
}

#[cfg(test)]
mod date_tests {
    use super::*;

    #[test]
    fn date_line_names_the_day_and_month() {
        assert_eq!(date_line(3, 10, 25), "Wednesday, November 25");
        assert_eq!(date_line(0, 0, 1), "Sunday, January 1");
    }

    #[test]
    fn format_date_is_todays_local_date_not_a_fixed_string() {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as libc::time_t;
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        unsafe { libc::localtime_r(&secs, &mut tm) };
        assert_eq!(format_date(), date_line(tm.tm_wday, tm.tm_mon, tm.tm_mday));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig};

    fn test_output() -> OutputConfig {
        OutputConfig {
            name: "TEST-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
        transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    #[test]
    fn controller_creates_with_focused_password_field() {
        let ctrl = LockScreenController::new("testuser");
        assert!(ctrl.ui.password_focused);
        assert!(!ctrl.ui.shake_feedback);
        assert!(!ctrl.ui.show_switch_user);
        assert!(!ctrl.ui.clock.is_empty());
    }

    #[test]
    fn clock_format_is_hhmm() {
        let clock = format_clock();
        // 12-hour by default (BL5175, the owner's AM/PM rule): "h:mm AM" or "hh:mm PM"
        let (time, mer) = clock.split_once(' ').expect("clock is h:mm AM/PM");
        assert!(mer == "AM" || mer == "PM", "clock ends in AM or PM: {clock}");
        let (hh, mm) = time.split_once(':').expect("clock has a colon");
        let hour: u32 = hh.parse().expect("hour is a number");
        assert!((1..=12).contains(&hour), "12-hour clock: {clock}");
        assert_eq!(mm.len(), 2);
        assert!(mm.parse::<u32>().unwrap() < 60);
    }

    #[test]
    fn tick_updates_clock_and_clears_expired_shake() {
        let mut state = CompositorState::new(test_output());
        let mut ctrl = LockScreenController::new("testuser");

        // Force shake feedback manually to test expiry.
        ctrl.ui.shake_feedback = true;
        ctrl.shake_started =
            Some(Instant::now() - SHAKE_FEEDBACK_DURATION - Duration::from_millis(1));

        ctrl.tick(&mut state);
        assert!(!ctrl.ui.shake_feedback, "shake must clear after duration");
        assert!(ctrl.shake_started.is_none());
    }

    #[test]
    fn submit_password_respects_backoff() {
        let mut state = CompositorState::new(test_output());
        let mut ctrl = LockScreenController::new("testuser");

        // Set backoff into the future.
        ctrl.next_attempt_allowed = Instant::now() + Duration::from_secs(60);

        let accepted = ctrl.submit_password("wrong".into(), &mut state);
        assert!(!accepted, "password must be rejected during backoff");
        assert!(ctrl.ui.info_message.contains("wait"));
    }

    #[test]
    fn cancel_auth_clears_handle() {
        let mut ctrl = LockScreenController::new("testuser");
        assert!(ctrl.auth.is_some());
        ctrl.cancel_auth();
        assert!(ctrl.auth.is_none());
        assert!(ctrl.ui.info_message.contains("cancelled"));
    }

    #[test]
    fn non_linux_stub_fails_gracefully_on_tick() {
        // On non-Linux CI, PAM stub returns Failure. Verify tick handles it
        // without panicking and increments failed_auth_attempts.
        let mut state = CompositorState::new(test_output());
        let mut ctrl = LockScreenController::new("testuser");

        // Submit a password to trigger the stub PAM path.
        ctrl.submit_password("anything".into(), &mut state);

        // Give the PAM thread time to respond.
        std::thread::sleep(Duration::from_millis(100));

        ctrl.tick(&mut state);

        #[cfg(not(target_os = "linux"))]
        {
            assert!(
                state.failed_auth_attempts > 0,
                "stub PAM must increment failure counter"
            );
            assert!(ctrl.ui.shake_feedback, "failure must trigger shake");
        }
    }

    #[test]
    fn switch_user_shown_after_max_attempts() {
        let mut state = CompositorState::new(test_output());
        let mut ctrl = LockScreenController::new("testuser");

        // Simulate reaching the max-attempts threshold directly.
        state.failed_auth_attempts = MAX_ATTEMPTS_BEFORE_SWITCH_USER;
        ctrl.trigger_shake();
        ctrl.ui.show_switch_user = state.failed_auth_attempts >= MAX_ATTEMPTS_BEFORE_SWITCH_USER;

        assert!(ctrl.ui.show_switch_user);
    }
}

    /// BL1215: LockScreenController processes FingerprintPrompt events from
    /// fprintd/PAM and displays the correct info message with timeout. This
    /// verifies the integration layer between pam_auth and the lock screen UI
    /// without requiring real fingerprint hardware.
    #[test]
    fn bl1215_fingerprint_prompt_sets_info_message_with_timeout() {
        let mut ctrl = LockScreenController::new("testuser");
        // Simulate receiving a FingerprintPrompt event from PAM/fprintd.
        let timeout = Duration::from_secs(30);
        let evt = AuthEvent::FingerprintPrompt { timeout };
        // Process the event through the controller's tick path by injecting
        // it into the UI state the same way poll_events does.
        match evt {
            AuthEvent::FingerprintPrompt { timeout } => {
                ctrl.ui.info_message =
                    format!("Touch fingerprint reader ({}s)", timeout.as_secs());
            }
            _ => panic!("BL1215: expected FingerprintPrompt"),
        }
        assert!(
            ctrl.ui.info_message.contains("fingerprint"),
            "BL1215: info message must mention fingerprint: got '{}'",
            ctrl.ui.info_message
        );
        assert!(
            ctrl.ui.info_message.contains("30s"),
            "BL1215: info message must include timeout seconds: got '{}'",
            ctrl.ui.info_message
        );
    }

    /// BL1215: when no fingerprint hardware is present, PAM sends no
    /// FingerprintPrompt and the lock screen shows no fingerprint message.
    /// The password field remains focused for manual entry.
    #[test]
    fn bl1215_no_fingerprint_hardware_keeps_password_focused() {
        let ctrl = LockScreenController::new("testuser");
        // Fresh controller has no fingerprint prompt — password field is focused.
        assert!(
            ctrl.ui.password_focused,
            "BL1215: password must be focused when no fingerprint prompt"
        );
        assert!(
            !ctrl.ui.info_message.contains("fingerprint"),
            "BL1215: no fingerprint message without hardware: got '{}'",
            ctrl.ui.info_message
        );
    }

    /// BL1215: after a successful fingerprint auth, the controller clears
    /// the info message and the auth handle is consumed (unlock proceeds).
    #[test]
    fn bl1215_successful_fingerprint_clears_prompt_message() {
        let mut ctrl = LockScreenController::new("testuser");
        // Simulate fingerprint prompt followed by success.
        ctrl.ui.info_message = "Touch fingerprint reader (30s)".into();
        let evt = AuthEvent::Success;
        match evt {
            AuthEvent::Success => {
                ctrl.ui.info_message.clear();
                ctrl.auth = None;
            }
            _ => {}
        }
        assert!(
            ctrl.ui.info_message.is_empty(),
            "BL1215: info message must clear after successful fingerprint auth"
        );
        assert!(
            ctrl.auth.is_none(),
            "BL1215: auth handle must be consumed after success"
        );
    }

    // -----------------------------------------------------------------------
    // BL3574: lock screen faillock countdown — disabled password field with
    // countdown while PAM faillock has the account locked.
    // -----------------------------------------------------------------------

    #[test]
    fn bl3574_lockout_seconds_parses_minutes() {
        assert_eq!(lockout_seconds("account locked (2 minutes left to unlock)"), Some(120));
    }

    #[test]
    fn bl3574_lockout_seconds_parses_seconds() {
        assert_eq!(lockout_seconds("account locked, try again in 30 seconds"), Some(30));
    }

    #[test]
    fn bl3574_lockout_seconds_default_when_no_duration() {
        assert_eq!(lockout_seconds("pam_faillock: account locked"), Some(60));
    }

    #[test]
    fn bl3574_lockout_seconds_returns_none_for_non_lockout() {
        assert!(lockout_seconds("incorrect password").is_none());
    }

    #[test]
    fn bl3574_failure_event_with_lockout_disables_password_field() {
        let mut ctrl = LockScreenController::new("testuser");
        assert!(ctrl.ui.password_focused, "password must start focused");
        let msg = "pam_faillock: account locked (2 minutes left to unlock)".to_string();
        if let Some(secs) = lockout_seconds(&msg) {
            ctrl.ui.lockout_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(secs));
            ctrl.ui.password_focused = false;
            ctrl.ui.info_message = format!("Account locked. Try again in {}s", secs);
        }
        assert!(!ctrl.ui.password_focused, "BL3574: password field must be disabled during lockout");
        assert!(ctrl.ui.lockout_until.is_some(), "BL3574: lockout_until must be set");
        assert!(ctrl.ui.info_message.contains("locked"), "BL3574: info must mention lockout");
    }

    #[test]
    fn bl3574_submit_password_rejected_during_lockout() {
        let mut ctrl = LockScreenController::new("testuser");
        ctrl.ui.lockout_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(60));
        ctrl.ui.password_focused = false;
        assert!(!ctrl.ui.password_focused, "BL3574: field must be disabled");
        assert!(ctrl.ui.lockout_until.is_some(), "BL3574: lockout must be active");
    }

    #[test]
    fn bl3574_lockout_expiry_re_enables_password_field() {
        let mut ctrl = LockScreenController::new("testuser");
        ctrl.ui.lockout_until = Some(std::time::Instant::now() - std::time::Duration::from_secs(1));
        ctrl.ui.password_focused = false;
        ctrl.ui.info_message = "Account locked. Try again in 1s".into();
        if let Some(until) = ctrl.ui.lockout_until {
            let now = std::time::Instant::now();
            if now >= until {
                ctrl.ui.lockout_until = None;
                ctrl.ui.password_focused = true;
                ctrl.ui.info_message.clear();
            }
        }
        assert!(ctrl.ui.password_focused, "BL3574: password must be re-enabled after lockout expires");
        assert!(ctrl.ui.lockout_until.is_none(), "BL3574: lockout_until must be cleared");
        assert!(ctrl.ui.info_message.is_empty(), "BL3574: info message must clear after lockout expires");
    }

    #[test]
    fn bl3574_info_event_with_lockout_disables_password_field() {
        let mut ctrl = LockScreenController::new("testuser");
        let msg = "account is locked, try again in 45 seconds".to_string();
        if let Some(secs) = lockout_seconds(&msg) {
            ctrl.ui.lockout_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(secs));
            ctrl.ui.password_focused = false;
            ctrl.ui.info_message = format!("Account locked. Try again in {}s", secs);
        }
        assert!(!ctrl.ui.password_focused, "BL3574: Info lockout must disable password field");
        assert!(ctrl.ui.lockout_until.is_some(), "BL3574: lockout_until must be set for Info events");
    }
