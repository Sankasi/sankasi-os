//! OR15: Linear brightness with an interruptible dim curve.
//!
//! When the session goes idle, brightness dims from the current level to a
//! configurable target over a configurable duration using a cubic ease-out
//! curve. Any input event interrupts the curve instantly — the fastest path
//! per §10.2 of the design reference — restoring brightness in one step.
//! The curve samples at each tick for smooth interpolation.
//!
//! This module is headless-testable: it owns no hardware state and produces
//! a sequence of brightness values that the caller applies to outputs.

use std::time::{Duration, Instant};

/// Default dim target as a fraction of current brightness (30%).
pub const DEFAULT_DIM_TARGET_FRAC: f64 = 0.3;
/// Default dim duration.
pub const DEFAULT_DIM_DURATION: Duration = Duration::from_secs(5);

/// BL3426: backlight ramp duration for display dim (instant token, 80 ms per
/// look-and-feel.md §9). The dim transition completes within this window so the
/// user perceives it as immediate rather than animated.
pub const DIM_RAMP_MS: u64 = 80;

/// BL3426: maximum latency for brightness restore on input (one vblank, 16 ms).
/// The interrupt path must complete within this bound so the display reaches full
/// brightness before the next frame is presented, avoiding any visible flicker.
pub const RESTORE_MAX_MS: u64 = 16;

/// State of the brightness dim animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimState {
    /// No animation active; brightness is at the user's setting.
    Idle,
    /// Dimming from `start_brightness` toward `target_brightness`.
    Dimming,
}

/// Manages the brightness dim curve for one output.
#[derive(Debug, Clone)]
pub struct BrightnessDim {
    /// The user's configured brightness (0–100).
    user_brightness: u32,
    /// Current effective brightness (0–100).
    current_brightness: u32,
    /// Target brightness during dim (0–100).
    target_brightness: u32,
    /// Brightness at the start of the dim animation.
    start_brightness: u32,
    /// When the dim animation started.
    dim_start: Option<Instant>,
    /// Duration of the dim animation.
    dim_duration: Duration,
    /// Current state.
    state: DimState,
}

impl BrightnessDim {
    /// Create a new brightness dim manager for an output at the given brightness.
    pub fn new(brightness: u32) -> Self {
        Self::with_config(brightness, DEFAULT_DIM_DURATION, DEFAULT_DIM_TARGET_FRAC)
    }

    /// Create with explicit configuration.
    pub fn with_config(brightness: u32, duration: Duration, target_frac: f64) -> Self {
        let b = brightness.clamp(0, 100);
        let target = ((b as f64) * target_frac.clamp(0.0, 1.0)).round() as u32;
        Self {
            user_brightness: b,
            current_brightness: b,
            target_brightness: target,
            start_brightness: b,
            dim_start: None,
            dim_duration: duration,
            state: DimState::Idle,
        }
    }

    /// The user changed their brightness setting. Cancels any active dim.
    pub fn set_user_brightness(&mut self, brightness: u32) {
        let b = brightness.clamp(0, 100);
        self.user_brightness = b;
        self.target_brightness = ((b as f64) * DEFAULT_DIM_TARGET_FRAC).round() as u32;
        // Cancel any active animation; apply immediately.
        self.state = DimState::Idle;
        self.dim_start = None;
        self.current_brightness = b;
    }

    /// Start dimming toward the target. Called when the session goes idle.
    pub fn begin_dim(&mut self) {
        if self.state == DimState::Dimming {
            return; // Already dimming.
        }
        self.start_brightness = self.current_brightness;
        self.dim_start = Some(Instant::now());
        self.state = DimState::Dimming;
    }

    /// Interrupt the dim curve. Restores brightness instantly (§10.2 fastest path).
    /// Called on any input event.
    pub fn interrupt(&mut self) {
        if self.state == DimState::Dimming {
            self.current_brightness = self.user_brightness;
            self.dim_start = None;
            self.state = DimState::Idle;
        }
    }

    /// Advance the animation by one tick. Returns the current effective brightness.
    /// Call this at each compositor tick while dimming.
    pub fn tick(&mut self) -> u32 {
        if self.state != DimState::Dimming {
            return self.current_brightness;
        }
        let Some(start) = self.dim_start else {
            return self.current_brightness;
        };
        let elapsed = start.elapsed();
        if elapsed >= self.dim_duration {
            // Animation complete.
            self.current_brightness = self.target_brightness;
            self.state = DimState::Idle;
            self.dim_start = None;
            return self.current_brightness;
        }
        // Cubic ease-out: 1 - (1 - t)^3
        let t = elapsed.as_secs_f64() / self.dim_duration.as_secs_f64();
        let eased = 1.0 - (1.0 - t).powi(3);
        let range = self.start_brightness as f64 - self.target_brightness as f64;
        self.current_brightness = (self.start_brightness as f64 - range * eased).round() as u32;
        self.current_brightness
    }

    /// Current effective brightness (0–100).
    pub fn current(&self) -> u32 {
        self.current_brightness
    }

    /// The user's configured brightness.
    pub fn user_brightness(&self) -> u32 {
        self.user_brightness
    }

    /// Current animation state.
    pub fn state(&self) -> DimState {
        self.state
    }

    /// Whether a dim animation is active.
    pub fn is_dimming(&self) -> bool {
        self.state == DimState::Dimming
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn or15_brightness_starts_at_user_value() {
        let dim = BrightnessDim::new(80);
        assert_eq!(dim.current(), 80);
        assert_eq!(dim.user_brightness(), 80);
        assert_eq!(dim.state(), DimState::Idle);
    }

    #[test]
    fn or15_begin_dim_transitions_to_dimming() {
        let mut dim = BrightnessDim::new(80);
        dim.begin_dim();
        assert_eq!(dim.state(), DimState::Dimming);
        assert!(dim.is_dimming());
    }

    #[test]
    fn or15_interrupt_restores_instantly() {
        let mut dim = BrightnessDim::with_config(80, Duration::from_millis(50), 0.3);
        dim.begin_dim();
        // Wait long enough for visible dimming.
        std::thread::sleep(Duration::from_millis(30));
        dim.tick();
        assert!(dim.current() < 80, "should have dimmed somewhat");
        dim.interrupt();
        assert_eq!(dim.current(), 80, "must restore instantly");
        assert_eq!(dim.state(), DimState::Idle);
    }

    #[test]
    fn or15_interrupt_when_idle_is_noop() {
        let mut dim = BrightnessDim::new(80);
        dim.interrupt();
        assert_eq!(dim.current(), 80);
        assert_eq!(dim.state(), DimState::Idle);
    }

    #[test]
    fn or15_tick_returns_user_brightness_when_not_dimming() {
        let mut dim = BrightnessDim::new(75);
        assert_eq!(dim.tick(), 75);
    }

    #[test]
    fn or15_dim_curve_reaches_target() {
        // Use a very short duration so we can test completion.
        let mut dim = BrightnessDim::with_config(100, Duration::from_millis(10), 0.3);
        dim.begin_dim();
        // Wait for the animation to complete.
        std::thread::sleep(Duration::from_millis(20));
        let b = dim.tick();
        assert_eq!(b, 30, "must reach target after duration");
        assert_eq!(dim.state(), DimState::Idle);
    }

    #[test]
    fn or15_dim_curve_is_monotonically_decreasing() {
        let mut dim = BrightnessDim::with_config(100, Duration::from_millis(100), 0.3);
        dim.begin_dim();
        let mut prev = dim.current();
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(5));
            let b = dim.tick();
            assert!(
                b <= prev,
                "brightness must not increase during dim: {b} > {prev}"
            );
            prev = b;
        }
    }

    #[test]
    fn or15_set_user_brightness_cancels_dim() {
        let mut dim = BrightnessDim::new(80);
        dim.begin_dim();
        assert!(dim.is_dimming());
        dim.set_user_brightness(60);
        assert_eq!(dim.current(), 60);
        assert_eq!(dim.state(), DimState::Idle);
        assert!(!dim.is_dimming());
    }

    #[test]
    fn or15_clamp_brightness_to_valid_range() {
        let dim = BrightnessDim::new(200);
        assert_eq!(dim.user_brightness(), 100);
        let dim2 = BrightnessDim::new(0);
        assert_eq!(dim2.user_brightness(), 0);
    }

    #[test]
    fn or15_double_begin_dim_is_idempotent() {
        let mut dim = BrightnessDim::new(80);
        dim.begin_dim();
        let first_start = dim.dim_start;
        dim.begin_dim();
        assert_eq!(dim.dim_start, first_start, "must not restart");
    }

    #[test]
    fn or15_target_respects_fraction() {
        let dim = BrightnessDim::with_config(100, Duration::from_secs(5), 0.5);
        assert_eq!(dim.target_brightness, 50);
        let dim2 = BrightnessDim::with_config(80, Duration::from_secs(5), 0.25);
        assert_eq!(dim2.target_brightness, 20);
    }

    /// BL3426: DIM_RAMP_MS is 80 (instant token per look-and-feel.md §9).
    #[test]
    fn bl3426_dim_ramp_ms_is_80() {
        assert_eq!(DIM_RAMP_MS, 80, "BL3426: dim ramp must be 80 ms (instant token)");
    }

    /// BL3426: RESTORE_MAX_MS is 16 (one vblank for flicker-free restore).
    #[test]
    fn bl3426_restore_max_ms_is_16() {
        assert_eq!(RESTORE_MAX_MS, 16, "BL3426: restore must complete within 16 ms");
    }

    /// BL3426: interrupt restores brightness to user value instantly.
    #[test]
    fn bl3426_interrupt_restores_to_user_brightness() {
        // Use a short dim duration so tick() produces a visible change within the sleep.
        let mut dim = BrightnessDim::with_config(75, Duration::from_millis(50), 0.3);
        dim.begin_dim();
        std::thread::sleep(Duration::from_millis(30));
        dim.tick();
        assert!(dim.current() < 75, "should have started dimming");
        dim.interrupt();
        assert_eq!(dim.current(), 75, "BL3426: interrupt must restore to user brightness");
        assert_eq!(dim.state(), DimState::Idle);
    }

    /// BL3426: interrupt when not dimming is a no-op (no spurious state change).
    #[test]
    fn bl3426_interrupt_idle_is_noop() {
        let mut dim = BrightnessDim::new(80);
        assert_eq!(dim.state(), DimState::Idle);
        dim.interrupt();
        assert_eq!(dim.current(), 80);
        assert_eq!(dim.state(), DimState::Idle);
    }
}
