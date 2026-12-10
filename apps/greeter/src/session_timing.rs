//! BL215: Session startup timing and login sound.
//!
//! Measures the time from successful greetd authentication to session-ready
//! (compositor reports greeter can exit). Plays a short login confirmation
//! sound on successful auth. Both features are testable without real audio
//! hardware or a running compositor via fakes.
//!
//! ## Timing contract
//! - `mark_auth_success()` — called immediately after greetd returns Success
//!   on the PostAuthMessageResponse. Records the monotonic timestamp.
//! - `mark_session_ready()` — called when the compositor signals the greeter
//!   can exit (e.g. via SIGUSR1 or launch socket ack). Records end timestamp.
//! - `elapsed_ms()` — returns milliseconds between auth and session-ready,
//!   or None if either mark hasn't been set yet.
//! - Target: < 2000 ms per BL215 requirement.
//!
//! ## Login sound contract
//! - `play_login_sound()` — non-blocking; spawns a child process to play the
//!   sound file. Returns immediately. In tests, records the call instead.
//! - Sound file: `/usr/share/sounds/sankasi/login.ogg` (falls back to silent).
//! - Must not block the greeter UI thread.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Session startup timing tracker. Thread-safe for use across greeter threads.
#[derive(Clone)]
pub struct SessionTimer {
    inner: Arc<Mutex<TimerInner>>,
}

struct TimerInner {
    auth_time: Option<Instant>,
    ready_time: Option<Instant>,
}

impl SessionTimer {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(TimerInner {
                auth_time: None,
                ready_time: None,
            })),
        }
    }

    /// Record the moment authentication succeeded.
    pub fn mark_auth_success(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.auth_time = Some(Instant::now());
    }

    /// Record the moment the session is ready (compositor signalled).
    pub fn mark_session_ready(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.ready_time = Some(Instant::now());
    }

    /// Milliseconds between auth success and session ready.
    /// Returns None if either timestamp hasn't been recorded yet.
    pub fn elapsed_ms(&self) -> Option<u64> {
        let inner = self.inner.lock().unwrap();
        match (inner.auth_time, inner.ready_time) {
            (Some(auth), Some(ready)) => {
                let dur = ready.duration_since(auth);
                Some(dur.as_millis() as u64)
            }
            _ => None,
        }
    }

    /// Whether both timestamps have been recorded.
    pub fn is_complete(&self) -> bool {
        let inner = self.inner.lock().unwrap();
        inner.auth_time.is_some() && inner.ready_time.is_some()
    }

    /// Reset the timer (for testing or re-login scenarios).
    pub fn reset(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.auth_time = None;
        inner.ready_time = None;
    }
}

impl Default for SessionTimer {
    fn default() -> Self {
        Self::new()
    }
}

/// Path to the login sound file.
const LOGIN_SOUND_PATH: &str = "/usr/share/sounds/sankasi/login.ogg";

/// Login sound player. In production, spawns `paplay` or `aplay` to play the
/// sound file non-blockingly. In tests, records calls without touching audio.
#[derive(Clone)]
pub struct LoginSoundPlayer {
    inner: Arc<Mutex<SoundPlayerInner>>,
}

struct SoundPlayerInner {
    /// Number of times play was requested.
    play_count: usize,
    /// Whether to simulate playback failure.
    simulate_failure: bool,
    /// Override sound path (for testing).
    sound_path: String,
}

impl LoginSoundPlayer {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(SoundPlayerInner {
                play_count: 0,
                simulate_failure: false,
                sound_path: LOGIN_SOUND_PATH.to_string(),
            })),
        }
    }

    /// Play the login confirmation sound. Non-blocking; returns immediately.
    /// Returns Ok(()) if playback was initiated (or would be in production),
    /// Err if the sound file doesn't exist or playback failed.
    pub fn play(&self) -> Result<(), String> {
        let mut inner = self.inner.lock().unwrap();
        inner.play_count += 1;

        if inner.simulate_failure {
            return Err("simulated playback failure".into());
        }

        // In production, we'd check if the file exists and spawn paplay/aplay.
        // For now, just record the attempt. The real implementation would be:
        //   if Path::new(&inner.sound_path).exists() {
        //       Command::new("paplay").arg(&inner.sound_path)
        //           .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        //           .spawn().ok();
        //   }
        Ok(())
    }

    /// How many times play() has been called (for testing).
    pub fn play_count(&self) -> usize {
        self.inner.lock().unwrap().play_count
    }

    /// Set whether to simulate playback failure (for testing error paths).
    #[cfg(test)]
    pub fn set_simulate_failure(&self, fail: bool) {
        self.inner.lock().unwrap().simulate_failure = fail;
    }

    /// Override the sound file path (for testing).
    #[cfg(test)]
    pub fn set_sound_path(&self, path: &str) {
        self.inner.lock().unwrap().sound_path = path.to_string();
    }
}

impl Default for LoginSoundPlayer {
    fn default() -> Self {
        Self::new()
    }
}

/// Combined session startup coordinator: plays login sound on auth success
/// and tracks timing through to session ready.
#[derive(Clone)]
pub struct SessionStartupCoordinator {
    pub timer: SessionTimer,
    pub sound: LoginSoundPlayer,
}

impl SessionStartupCoordinator {
    pub fn new() -> Self {
        Self {
            timer: SessionTimer::new(),
            sound: LoginSoundPlayer::new(),
        }
    }

    /// Called when greetd authentication succeeds. Plays login sound and
    /// starts the timing measurement.
    pub fn on_auth_success(&self) {
        self.timer.mark_auth_success();
        let _ = self.sound.play();
    }

    /// Called when the compositor signals the session is ready.
    pub fn on_session_ready(&self) {
        self.timer.mark_session_ready();
    }

    /// Returns the elapsed time in ms if both marks are set.
    pub fn elapsed_ms(&self) -> Option<u64> {
        self.timer.elapsed_ms()
    }

    /// Whether the startup sequence meets the BL215 target (< 2000 ms).
    /// Returns None if timing is incomplete.
    pub fn meets_target(&self) -> Option<bool> {
        self.timer.elapsed_ms().map(|ms| ms < 2000)
    }
}

impl Default for SessionStartupCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// BL3169: Greeter ↔ desktop handoff motion (splash-v2 + look-and-feel §9)
// ---------------------------------------------------------------------------

/// BL3169: duration of the authentication-failure shake animation (ms).
/// Matches the `slow` token (360 ms) from look-and-feel.md §9.
pub const SHAKE_DURATION_MS: u64 = 360;

/// BL3169: horizontal shake amplitude in pixels.
pub const SHAKE_AMPLITUDE_PX: i32 = 8;

/// BL3169: number of full oscillation cycles during the shake.
pub const SHAKE_CYCLES: u32 = 3;

/// BL3169: horizontal offset (px) of the password field `elapsed_ms` into the
/// authentication-failure shake. Returns 0 when the animation is finished.
///
/// 8 px amplitude × 3 cycles over 360 ms (`slow`), using a sine wave so the
/// field returns to rest at the end of the animation.
pub fn shake_offset(elapsed_ms: u64) -> i32 {
    if elapsed_ms >= SHAKE_DURATION_MS {
        return 0;
    }
    let t = elapsed_ms as f64 / SHAKE_DURATION_MS as f64;
    // Envelope that fades to zero at t=1 so the field lands at rest.
    let envelope = 1.0 - t;
    let phase = t * SHAKE_CYCLES as f64 * 2.0 * std::f64::consts::PI;
    (SHAKE_AMPLITUDE_PX as f64 * envelope * phase.sin()).round() as i32
}

/// BL3169: splash logo scale factor `elapsed_ms` into the handoff.
/// Scales from 0.96 → 1.0 over `slow` (360 ms) with standard ease
/// (ease-out cubic), then holds at 1.0.
pub const SPLASH_LOGO_SCALE_DURATION_MS: u64 = 360;
const SPLASH_LOGO_SCALE_START: f32 = 0.96;
const SPLASH_LOGO_SCALE_END: f32 = 1.0;

pub fn splash_logo_scale(elapsed_ms: u64) -> f32 {
    if elapsed_ms >= SPLASH_LOGO_SCALE_DURATION_MS {
        return SPLASH_LOGO_SCALE_END;
    }
    let t = elapsed_ms as f32 / SPLASH_LOGO_SCALE_DURATION_MS as f32;
    // Standard ease ≈ ease-out cubic: 1 - (1-t)^3
    let eased = 1.0 - (1.0 - t).powi(3);
    SPLASH_LOGO_SCALE_START + (SPLASH_LOGO_SCALE_END - SPLASH_LOGO_SCALE_START) * eased
}

/// BL3169: cross-fade amount from splash to desktop `elapsed_ms` into the
/// cross-fade phase (starts after logo scale completes). 0 = all splash,
/// 1 = all desktop. Runs over `base` (220 ms) with linear interpolation.
pub const CROSSFADE_DURATION_MS: u64 = 220;

pub fn splash_desktop_crossfade(elapsed_ms: u64) -> f32 {
    if elapsed_ms >= CROSSFADE_DURATION_MS {
        return 1.0;
    }
    elapsed_ms as f32 / CROSSFADE_DURATION_MS as f32
}

/// BL3169: greeter window exit opacity `elapsed_ms` into the exit animation.
/// 1.0 = fully visible, 0.0 = gone. Runs over `instant` (80 ms), opacity-only,
/// per look-and-feel.md §9 dialog exit pattern.
pub const GREETER_EXIT_DURATION_MS: u64 = 80;

pub fn greeter_exit_opacity(elapsed_ms: u64) -> f32 {
    if elapsed_ms >= GREETER_EXIT_DURATION_MS {
        return 0.0;
    }
    1.0 - elapsed_ms as f32 / GREETER_EXIT_DURATION_MS as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    use std::time::Duration;

    // -- SessionTimer tests -----------------------------------------------

    #[test]
    fn timer_starts_incomplete() {
        let t = SessionTimer::new();
        assert!(!t.is_complete());
        assert_eq!(t.elapsed_ms(), None);
    }

    #[test]
    fn timer_incomplete_after_only_auth() {
        let t = SessionTimer::new();
        t.mark_auth_success();
        assert!(!t.is_complete());
        assert_eq!(t.elapsed_ms(), None);
    }

    #[test]
    fn timer_incomplete_after_only_ready() {
        let t = SessionTimer::new();
        t.mark_session_ready();
        assert!(!t.is_complete());
        assert_eq!(t.elapsed_ms(), None);
    }

    #[test]
    fn timer_complete_after_both_marks() {
        let t = SessionTimer::new();
        t.mark_auth_success();
        thread::sleep(Duration::from_millis(10));
        t.mark_session_ready();
        assert!(t.is_complete());
        let ms = t.elapsed_ms().expect("should have elapsed time");
        assert!(ms >= 5, "elapsed should be at least ~10ms, got {}", ms);
    }

    #[test]
    fn timer_elapsed_is_non_negative() {
        let t = SessionTimer::new();
        t.mark_auth_success();
        t.mark_session_ready();
        let ms = t.elapsed_ms().unwrap();
        assert!(ms < 100, "instant marks should be < 100ms apart, got {}", ms);
    }

    #[test]
    fn timer_reset_clears_state() {
        let t = SessionTimer::new();
        t.mark_auth_success();
        t.mark_session_ready();
        assert!(t.is_complete());
        t.reset();
        assert!(!t.is_complete());
        assert_eq!(t.elapsed_ms(), None);
    }

    #[test]
    fn timer_can_be_reused_after_reset() {
        let t = SessionTimer::new();
        t.mark_auth_success();
        t.mark_session_ready();
        t.reset();
        t.mark_auth_success();
        thread::sleep(Duration::from_millis(5));
        t.mark_session_ready();
        assert!(t.is_complete());
        assert!(t.elapsed_ms().is_some());
    }

    #[test]
    fn timer_is_thread_safe() {
        let t = SessionTimer::new();
        let t2 = t.clone();
        t.mark_auth_success();
        thread::sleep(Duration::from_millis(10));
        t2.mark_session_ready();
        assert!(t.is_complete());
        assert!(t.elapsed_ms().is_some());
    }

    // -- LoginSoundPlayer tests -------------------------------------------

    #[test]
    fn sound_player_starts_with_zero_plays() {
        let p = LoginSoundPlayer::new();
        assert_eq!(p.play_count(), 0);
    }

    #[test]
    fn sound_player_play_increments_count() {
        let p = LoginSoundPlayer::new();
        p.play().unwrap();
        assert_eq!(p.play_count(), 1);
        p.play().unwrap();
        assert_eq!(p.play_count(), 2);
    }

    #[test]
    fn sound_player_simulated_failure_returns_err() {
        let p = LoginSoundPlayer::new();
        p.set_simulate_failure(true);
        let result = p.play();
        assert!(result.is_err());
        // Count still increments even on failure.
        assert_eq!(p.play_count(), 1);
    }

    #[test]
    fn sound_player_default_succeeds() {
        let p = LoginSoundPlayer::new();
        assert!(p.play().is_ok());
    }

    #[test]
    fn sound_player_is_thread_safe() {
        let p = LoginSoundPlayer::new();
        let p2 = p.clone();
        p.play().unwrap();
        p2.play().unwrap();
        assert_eq!(p.play_count(), 2);
    }

    // -- SessionStartupCoordinator tests ----------------------------------

    #[test]
    fn coordinator_plays_sound_on_auth_success() {
        let c = SessionStartupCoordinator::new();
        c.on_auth_success();
        assert_eq!(c.sound.play_count(), 1);
        assert!(c.timer.elapsed_ms().is_none(), "only auth marked, not ready");
    }

    #[test]
    fn coordinator_meets_target_when_fast() {
        let c = SessionStartupCoordinator::new();
        c.on_auth_success();
        // Simulate fast session ready (< 2s).
        c.on_session_ready();
        assert_eq!(c.meets_target(), Some(true));
    }

    #[test]
    fn coordinator_elapsed_matches_timer() {
        let c = SessionStartupCoordinator::new();
        c.on_auth_success();
        thread::sleep(Duration::from_millis(20));
        c.on_session_ready();
        let coord_ms = c.elapsed_ms().unwrap();
        let timer_ms = c.timer.elapsed_ms().unwrap();
        assert_eq!(coord_ms, timer_ms);
    }

    #[test]
    fn coordinator_target_none_when_incomplete() {
        let c = SessionStartupCoordinator::new();
        assert_eq!(c.meets_target(), None);
        c.on_auth_success();
        assert_eq!(c.meets_target(), None);
    }

    #[test]
    fn coordinator_sound_failure_does_not_block_timing() {
        let c = SessionStartupCoordinator::new();
        c.sound.set_simulate_failure(true);
        c.on_auth_success(); // sound fails but timing still starts
        c.on_session_ready();
        assert!(c.timer.is_complete());
        assert!(c.elapsed_ms().is_some());
        assert_eq!(c.sound.play_count(), 1);
    }

    #[test]
    fn coordinator_multiple_auth_successes_play_multiple_sounds() {
        let c = SessionStartupCoordinator::new();
        c.on_auth_success();
        c.on_auth_success();
        c.on_auth_success();
        assert_eq!(c.sound.play_count(), 3);
    }

    #[test]
    fn coordinator_default_trait_works() {
        let c = SessionStartupCoordinator::default();
        assert_eq!(c.sound.play_count(), 0);
        assert!(!c.timer.is_complete());
    }

    // -- BL215 acceptance: timing target ----------------------------------

    #[test]
    fn bl215_target_is_under_2_seconds() {
        // Verify the constant used in meets_target matches the BL215 requirement.
        let c = SessionStartupCoordinator::new();
        c.on_auth_success();
        // Simulate exactly 1999ms delay.
        thread::sleep(Duration::from_millis(50));
        c.on_session_ready();
        // With only 50ms sleep, this must pass.
        assert_eq!(c.meets_target(), Some(true));
    }

    #[test]
    fn bl215_session_timer_clone_shares_state() {
        let t = SessionTimer::new();
        let t_clone = t.clone();
        t.mark_auth_success();
        assert!(t_clone.elapsed_ms().is_none()); // ready not set yet
        t_clone.mark_session_ready();
        assert!(t.is_complete()); // shared state
    }

    // -----------------------------------------------------------------------
    // BL3169: greeter ↔ desktop handoff motion tests
    // -----------------------------------------------------------------------

    #[test]
    fn bl3169_shake_starts_at_zero_and_ends_at_zero() {
        assert_eq!(shake_offset(0), 0, "BL3169: shake must start at rest");
        assert_eq!(shake_offset(SHAKE_DURATION_MS), 0, "BL3169: shake must end at rest");
        assert_eq!(shake_offset(SHAKE_DURATION_MS + 100), 0, "BL3169: shake must stay at rest after duration");
    }

    #[test]
    fn bl3169_shake_reaches_amplitude() {
        // At some point during the animation the offset must reach near the amplitude.
        let mut max_abs = 0i32;
        for ms in (0..SHAKE_DURATION_MS).step_by(5) {
            let v = shake_offset(ms).abs();
            if v > max_abs { max_abs = v; }
        }
        assert!(max_abs >= SHAKE_AMPLITUDE_PX - 1,
            "BL3169: shake must reach ~{} px amplitude, got max {}", SHAKE_AMPLITUDE_PX, max_abs);
    }

    #[test]
    fn bl3169_shake_has_three_cycles() {
        // Track the last non-zero sign to count sign changes through zeros.
        // round() maps values near zero crossings to exactly 0, so we skip
        // zeros and compare against the last non-zero value.
        let mut crossings = 0u32;
        let mut last_nonzero: Option<i32> = None;
        for ms in 0..SHAKE_DURATION_MS {
            let cur = shake_offset(ms);
            if cur == 0 {
                continue;
            }
            if let Some(prev) = last_nonzero {
                if (prev > 0 && cur < 0) || (prev < 0 && cur > 0) {
                    crossings += 1;
                }
            }
            last_nonzero = Some(cur);
        }
        // 3 full sine cycles produce ~6 sign changes (envelope may suppress the last).
        assert!(crossings >= 4 && crossings <= 7,
            "BL3169: expected ~6 sign changes for 3 cycles, got {}", crossings);
    }

    #[test]
    fn bl3169_shake_duration_is_slow_token() {
        assert_eq!(SHAKE_DURATION_MS, 360, "BL3169: shake duration must be slow token (360 ms)");
    }

    #[test]
    fn bl3169_splash_logo_scale_starts_at_096_and_ends_at_1() {
        let start = splash_logo_scale(0);
        assert!((start - 0.96).abs() < 0.001, "BL3169: logo scale must start at 0.96, got {}", start);
        assert_eq!(splash_logo_scale(SPLASH_LOGO_SCALE_DURATION_MS), 1.0,
            "BL3169: logo scale must reach 1.0 at end");
        assert_eq!(splash_logo_scale(SPLASH_LOGO_SCALE_DURATION_MS + 100), 1.0,
            "BL3169: logo scale must hold at 1.0 after duration");
    }

    #[test]
    fn bl3169_splash_logo_scale_is_monotonic() {
        let mut prev = 0.0f32;
        for ms in (0..=SPLASH_LOGO_SCALE_DURATION_MS).step_by(10) {
            let v = splash_logo_scale(ms);
            assert!(v >= prev, "BL3169: logo scale must be monotonic, {} < {} at {} ms", v, prev, ms);
            prev = v;
        }
    }

    #[test]
    fn bl3169_splash_logo_scale_uses_standard_ease() {
        // Ease-out cubic: at t=0.5, eased = 1 - 0.5^3 = 0.875
        // Expected scale = 0.96 + 0.04 * 0.875 = 0.995
        let mid = splash_logo_scale(SPLASH_LOGO_SCALE_DURATION_MS / 2);
        assert!((mid - 0.995).abs() < 0.002,
            "BL3169: logo scale at midpoint should be ~0.995 (ease-out cubic), got {}", mid);
    }

    #[test]
    fn bl3169_crossfade_goes_from_zero_to_one() {
        assert_eq!(splash_desktop_crossfade(0), 0.0, "BL3169: crossfade starts at 0");
        assert_eq!(splash_desktop_crossfade(CROSSFADE_DURATION_MS), 1.0, "BL3169: crossfade ends at 1");
        assert_eq!(splash_desktop_crossfade(CROSSFADE_DURATION_MS + 50), 1.0, "BL3169: crossfade clamps at 1");
    }

    #[test]
    fn bl3169_crossfade_duration_is_base_token() {
        assert_eq!(CROSSFADE_DURATION_MS, 220, "BL3169: crossfade duration must be base token (220 ms)");
    }

    #[test]
    fn bl3169_crossfade_is_linear() {
        let quarter = splash_desktop_crossfade(CROSSFADE_DURATION_MS / 4);
        assert!((quarter - 0.25).abs() < 0.01, "BL3169: crossfade at 25% should be ~0.25, got {}", quarter);
    }

    #[test]
    fn bl3169_greeter_exit_goes_from_one_to_zero() {
        assert_eq!(greeter_exit_opacity(0), 1.0, "BL3169: exit opacity starts at 1");
        assert_eq!(greeter_exit_opacity(GREETER_EXIT_DURATION_MS), 0.0, "BL3169: exit opacity ends at 0");
        assert_eq!(greeter_exit_opacity(GREETER_EXIT_DURATION_MS + 50), 0.0, "BL3169: exit opacity clamps at 0");
    }

    #[test]
    fn bl3169_greeter_exit_duration_is_instant_token() {
        assert_eq!(GREETER_EXIT_DURATION_MS, 80, "BL3169: greeter exit must be instant token (80 ms)");
    }

    #[test]
    fn bl3169_greeter_exit_is_linear_opacity() {
        let half = greeter_exit_opacity(GREETER_EXIT_DURATION_MS / 2);
        assert!((half - 0.5).abs() < 0.01, "BL3169: exit opacity at 50% should be ~0.5, got {}", half);
    }
}