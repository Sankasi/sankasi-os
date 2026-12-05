//! BL2777: Instant preview on Night Light toggle.
//!
//! Toggling Night Light on applies the stored temperature immediately (no
//! fade-in delay); toggling off reverts to 6500 K immediately. The transition
//! uses `motion.duration.fast` (140 ms) standard ease per look-and-feel.md §2.
//!
//! Design decision: instant feedback prevents confusion about whether the
//! toggle worked; short ease avoids harsh flash.

use std::time::{Duration, Instant};

/// The fast transition duration for instant preview (ms).
/// Matches `motion.duration.fast` from look-and-feel.md §2.
pub const FAST_TRANSITION_MS: u64 = 140;

/// The fast transition duration as a float in seconds, for the NightLight engine.
pub const FAST_TRANSITION_SECS: f32 = FAST_TRANSITION_MS as f32 / 1000.0;

/// Default colour temperature when Night Light is off (Kelvin).
pub const DEFAULT_TEMPERATURE_K: f32 = 6500.0;

/// Standard ease (smoothstep) applied to the transition progress.
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Compute the colour temperature at a given point in the fast transition.
///
/// `from_k` is the starting temperature, `to_k` is the target temperature,
/// and `elapsed` is the time since the toggle began. Returns the current
/// temperature in Kelvin, eased over 140 ms.
pub fn temperature_at(from_k: f32, to_k: f32, elapsed: Duration) -> f32 {
    let progress = elapsed.as_secs_f32() / FAST_TRANSITION_SECS;
    let eased = ease(progress);
    from_k + (to_k - from_k) * eased
}

/// Whether the fast transition has completed.
pub fn transition_complete(elapsed: Duration) -> bool {
    elapsed.as_millis() >= FAST_TRANSITION_MS as u128
}

/// State tracking for an instant-preview toggle transition.
#[derive(Debug, Clone)]
pub struct PreviewTransition {
    /// Temperature at the start of the transition (K).
    pub from_k: f32,
    /// Target temperature (K).
    pub to_k: f32,
    /// When the toggle began.
    pub started: Instant,
}

impl PreviewTransition {
    /// Begin a new instant-preview transition.
    pub fn start(from_k: f32, to_k: f32) -> Self {
        Self {
            from_k,
            to_k,
            started: Instant::now(),
        }
    }

    /// Current temperature, eased over 140 ms.
    pub fn current_temperature(&self) -> f32 {
        temperature_at(self.from_k, self.to_k, self.started.elapsed())
    }

    /// Whether the transition has finished.
    pub fn is_complete(&self) -> bool {
        transition_complete(self.started.elapsed())
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2777_tests {
    use super::*;

    #[test]
    fn bl2777_fast_transition_is_140ms() {
        assert_eq!(
            FAST_TRANSITION_MS, 140,
            "BL2777: fast transition must be 140 ms per motion.duration.fast"
        );
    }

    #[test]
    fn bl2777_fast_transition_secs_matches_ms() {
        let expected = 140.0 / 1000.0;
        assert!(
            (FAST_TRANSITION_SECS - expected).abs() < 1e-6,
            "BL2777: FAST_TRANSITION_SECS must be 0.14, got {}",
            FAST_TRANSITION_SECS
        );
    }

    #[test]
    fn bl2777_default_temperature_is_6500k() {
        assert_eq!(
            DEFAULT_TEMPERATURE_K, 6500.0,
            "BL2777: default temperature must be 6500 K"
        );
    }

    #[test]
    fn bl2777_ease_at_boundaries() {
        assert!(
            (ease(0.0)).abs() < 1e-6,
            "BL2777: ease(0) must be 0"
        );
        assert!(
            (ease(1.0) - 1.0).abs() < 1e-6,
            "BL2777: ease(1) must be 1"
        );
    }

    #[test]
    fn bl2777_ease_midpoint_is_half() {
        // smoothstep(0.5) = 0.5
        assert!(
            (ease(0.5) - 0.5).abs() < 1e-6,
            "BL2777: ease(0.5) must be 0.5, got {}",
            ease(0.5)
        );
    }

    #[test]
    fn bl2777_ease_clamps_out_of_range() {
        assert!(
            (ease(-1.0)).abs() < 1e-6,
            "BL2777: ease(-1) must clamp to 0"
        );
        assert!(
            (ease(2.0) - 1.0).abs() < 1e-6,
            "BL2777: ease(2) must clamp to 1"
        );
    }

    #[test]
    fn bl2777_temperature_at_start_returns_from() {
        let t = temperature_at(6500.0, 3400.0, Duration::from_millis(0));
        assert!(
            (t - 6500.0).abs() < 1.0,
            "BL2777: at t=0, temperature must be from_k (6500), got {}",
            t
        );
    }

    #[test]
    fn bl2777_temperature_at_end_returns_to() {
        let t = temperature_at(6500.0, 3400.0, Duration::from_millis(140));
        assert!(
            (t - 3400.0).abs() < 1.0,
            "BL2777: at t=140ms, temperature must be to_k (3400), got {}",
            t
        );
    }

    #[test]
    fn bl2777_temperature_past_end_stays_at_target() {
        let t = temperature_at(6500.0, 3400.0, Duration::from_millis(500));
        assert!(
            (t - 3400.0).abs() < 1.0,
            "BL2777: past 140 ms, temperature must stay at to_k, got {}",
            t
        );
    }

    #[test]
    fn bl2777_toggle_on_goes_from_6500_to_stored() {
        let stored = 3400.0;
        let mid = temperature_at(DEFAULT_TEMPERATURE_K, stored, Duration::from_millis(70));
        // At midpoint (70 ms), eased progress ≈ 0.5, so temp ≈ 4950 K.
        assert!(
            mid > 3400.0 && mid < 6500.0,
            "BL2777: midpoint temperature must be between from and to, got {}",
            mid
        );
    }

    #[test]
    fn bl2777_toggle_off_reverts_to_6500k() {
        let t = temperature_at(3400.0, DEFAULT_TEMPERATURE_K, Duration::from_millis(140));
        assert!(
            (t - 6500.0).abs() < 1.0,
            "BL2777: toggle off at 140 ms must reach 6500 K, got {}",
            t
        );
    }

    #[test]
    fn bl2777_transition_complete_at_140ms() {
        assert!(
            !transition_complete(Duration::from_millis(139)),
            "BL2777: 139 ms must not be complete"
        );
        assert!(
            transition_complete(Duration::from_millis(140)),
            "BL2777: 140 ms must be complete"
        );
        assert!(
            transition_complete(Duration::from_millis(200)),
            "BL2777: 200 ms must be complete"
        );
    }

    #[test]
    fn bl2777_preview_transition_tracks_state() {
        let pt = PreviewTransition::start(6500.0, 3400.0);
        assert!(!pt.is_complete(), "BL2777: just-started transition must not be complete");
        let temp = pt.current_temperature();
        assert!(
            temp >= 3400.0 && temp <= 6500.0,
            "BL2777: current temperature must be in range, got {}",
            temp
        );
    }
}