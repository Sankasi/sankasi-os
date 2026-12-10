//! BL3266: Installation progress bar estimated time remaining.
//!
//! Shows "12 min left" right-aligned below bar in caption 12/16 `text_secondary`.
//! Estimate updates every 5 s using moving average of last 10 samples.
//! "Less than a minute" shown when <60 s remains. Bar fill animates at
//! `base` (220 ms) per look-and-feel.md §9.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Progress bar fill animation duration: `base` token = 220 ms per look-and-feel.md §9.
pub const BAR_FILL_ANIMATION_MS: u64 = 220;

/// How often the time-left estimate is recomputed (seconds).
pub const ESTIMATE_UPDATE_INTERVAL_SECS: u64 = 5;

/// Number of rate samples kept for the moving average.
pub const MOVING_AVERAGE_WINDOW: usize = 10;

/// Threshold below which "Less than a minute" is displayed instead of a numeric value.
pub const LESS_THAN_A_MINUTE_SECS: u64 = 60;

/// Caption font size / line-height for the time-left label (12/16).
pub const CAPTION_FONT_SIZE: f32 = 12.0;
pub const CAPTION_LINE_HEIGHT: f32 = 16.0;

/// Colour token for the time-left caption text.
pub const TIME_LEFT_COLOUR_TOKEN: &str = "text_secondary";

// ---------------------------------------------------------------------------
// Rate sampler
// ---------------------------------------------------------------------------

/// Collects progress-rate samples and computes a moving average for time-left estimation.
#[derive(Clone, Debug)]
pub struct ProgressRateSampler {
    /// Ring buffer of rate samples (fraction per second).
    samples: Vec<f64>,
    /// Maximum number of samples retained.
    window: usize,
    /// Last recorded progress fraction [0.0, 1.0].
    last_fraction: f64,
    /// Timestamp (seconds since install start) of the last sample.
    last_time_secs: f64,
    /// Seconds until the next estimate update is due.
    update_timer_secs: f64,
}

impl ProgressRateSampler {
    /// Create a new sampler with the default moving-average window.
    pub fn new() -> Self {
        Self {
            samples: Vec::with_capacity(MOVING_AVERAGE_WINDOW),
            window: MOVING_AVERAGE_WINDOW,
            last_fraction: 0.0,
            last_time_secs: 0.0,
            update_timer_secs: 0.0,
        }
    }

    /// Record a progress observation. Returns `true` if the estimate should be updated.
    ///
    /// `fraction`: current progress in [0.0, 1.0].
    /// `elapsed_secs`: seconds since installation started.
    pub fn record(&mut self, fraction: f64, elapsed_secs: f64) -> bool {
        let dt = elapsed_secs - self.last_time_secs;
        if dt <= 0.0 {
            return false;
        }

        let df = fraction - self.last_fraction;
        if df > 0.0 {
            let rate = df / dt;
            self.samples.push(rate);
            if self.samples.len() > self.window {
                self.samples.remove(0);
            }
        }

        self.last_fraction = fraction;
        self.last_time_secs = elapsed_secs;

        self.update_timer_secs += dt;
        if self.update_timer_secs >= ESTIMATE_UPDATE_INTERVAL_SECS as f64 {
            self.update_timer_secs = 0.0;
            true
        } else {
            false
        }
    }

    /// Compute the estimated seconds remaining based on the moving average rate.
    ///
    /// Returns `None` if there are no samples or the average rate is zero.
    pub fn estimated_seconds_remaining(&self, current_fraction: f64) -> Option<u64> {
        if self.samples.is_empty() {
            return None;
        }
        let avg_rate: f64 = self.samples.iter().sum::<f64>() / self.samples.len() as f64;
        if avg_rate <= 0.0 {
            return None;
        }
        let remaining_fraction = 1.0 - current_fraction;
        if remaining_fraction <= 0.0 {
            return Some(0);
        }
        let secs = remaining_fraction / avg_rate;
        Some(secs.ceil() as u64)
    }

    /// Reset the sampler for a new installation run.
    pub fn reset(&mut self) {
        self.samples.clear();
        self.last_fraction = 0.0;
        self.last_time_secs = 0.0;
        self.update_timer_secs = 0.0;
    }

    /// Number of samples currently held.
    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }
}

impl Default for ProgressRateSampler {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Time-left formatting
// ---------------------------------------------------------------------------

/// Format an estimated seconds-remaining value for display.
///
/// - `<60 s` → "Less than a minute"
/// - `60–3599 s` → "N min left" (no seconds)
/// - `≥3600 s` → "N hr M min left"
/// - `0 s` → "Complete"
pub fn format_time_left(secs: u64) -> &'static str {
    // We return owned strings via a helper; the public API returns String.
    // This function exists for the constant-threshold check only.
    if secs == 0 {
        return "Complete";
    }
    if secs < LESS_THAN_A_MINUTE_SECS {
        return "Less than a minute";
    }
    "numeric"
}

/// Format seconds remaining into a locale-aware display string.
///
/// No seconds are shown unless the value is under 60 s (which uses
/// "Less than a minute" instead). Minutes and hours use whole numbers.
pub fn format_time_left_string(secs: u64) -> String {
    if secs == 0 {
        return "Complete".to_string();
    }
    if secs < LESS_THAN_A_MINUTE_SECS {
        return "Less than a minute".to_string();
    }
    let total_minutes = secs / 60;
    if total_minutes < 60 {
        format!("{} min left", total_minutes)
    } else {
        let hours = total_minutes / 60;
        let mins = total_minutes % 60;
        if mins == 0 {
            format!("{} hr left", hours)
        } else {
            format!("{} hr {} min left", hours, mins)
        }
    }
}

// ---------------------------------------------------------------------------
// Progress display state
// ---------------------------------------------------------------------------

/// Combined progress display state for the installer UI.
#[derive(Clone, Debug)]
pub struct ProgressDisplay {
    /// Current progress fraction [0.0, 1.0].
    pub fraction: f64,
    /// Formatted time-left string (updated periodically).
    pub time_left_text: String,
    /// Whether the bar should animate to the new fraction.
    pub animate: bool,
}

impl ProgressDisplay {
    /// Create a new display at zero progress.
    pub fn new() -> Self {
        Self {
            fraction: 0.0,
            time_left_text: String::new(),
            animate: false,
        }
    }

    /// Update from a sampler observation. Returns whether the display changed.
    pub fn update(&mut self, sampler: &ProgressRateSampler, fraction: f64) -> bool {
        let old = self.fraction;
        self.fraction = fraction;
        self.animate = fraction != old;

        if let Some(secs) = sampler.estimated_seconds_remaining(fraction) {
            self.time_left_text = format_time_left_string(secs);
            true
        } else {
            false
        }
    }

    /// Whether the progress bar has reached 100%.
    pub fn is_complete(&self) -> bool {
        self.fraction >= 1.0
    }
}

impl Default for ProgressDisplay {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// BL3266 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3266_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3266_bar_fill_animation_is_base_220ms() {
        assert_eq!(
            BAR_FILL_ANIMATION_MS, 220,
            "BL3266: bar fill must animate at base (220 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3266_estimate_updates_every_5s() {
        assert_eq!(ESTIMATE_UPDATE_INTERVAL_SECS, 5);
    }

    #[test]
    fn bl3266_moving_average_window_is_10() {
        assert_eq!(MOVING_AVERAGE_WINDOW, 10);
    }

    #[test]
    fn bl3266_less_than_a_minute_threshold() {
        assert_eq!(LESS_THAN_A_MINUTE_SECS, 60);
    }

    #[test]
    fn bl3266_caption_font_size() {
        assert_eq!(CAPTION_FONT_SIZE, 12.0);
        assert_eq!(CAPTION_LINE_HEIGHT, 16.0);
    }

    #[test]
    fn bl3266_time_left_colour_token() {
        assert_eq!(TIME_LEFT_COLOUR_TOKEN, "text_secondary");
    }

    // -- Time-left formatting ---------------------------------------------

    #[test]
    fn bl3266_zero_seconds_is_complete() {
        assert_eq!(format_time_left_string(0), "Complete");
    }

    #[test]
    fn bl3266_under_60s_shows_less_than_a_minute() {
        assert_eq!(format_time_left_string(1), "Less than a minute");
        assert_eq!(format_time_left_string(30), "Less than a minute");
        assert_eq!(format_time_left_string(59), "Less than a minute");
    }

    #[test]
    fn bl3266_exactly_60s_shows_minutes() {
        assert_eq!(format_time_left_string(60), "1 min left");
    }

    #[test]
    fn bl3266_minutes_only_format() {
        assert_eq!(format_time_left_string(720), "12 min left");
        assert_eq!(format_time_left_string(1800), "30 min left");
        assert_eq!(format_time_left_string(3599), "59 min left");
    }

    #[test]
    fn bl3266_hours_and_minutes_format() {
        assert_eq!(format_time_left_string(3600), "1 hr left");
        assert_eq!(format_time_left_string(3660), "1 hr 1 min left");
        assert_eq!(format_time_left_string(7200), "2 hr left");
        assert_eq!(format_time_left_string(7320), "2 hr 2 min left");
    }

    #[test]
    fn bl3266_no_seconds_in_output() {
        // The spec says no seconds unless <60 s (which uses "Less than a minute").
        for secs in [60, 120, 300, 3600, 7200] {
            let text = format_time_left_string(secs);
            assert!(
                !text.contains("sec"),
                "BL3266: '{}' must not contain seconds",
                text
            );
        }
    }

    // -- Rate sampler: basic operation ------------------------------------

    #[test]
    fn bl3266_sampler_starts_empty() {
        let s = ProgressRateSampler::new();
        assert_eq!(s.sample_count(), 0);
        assert!(s.estimated_seconds_remaining(0.0).is_none());
    }

    #[test]
    fn bl3266_sampler_records_rate() {
        let mut s = ProgressRateSampler::new();
        // 10% progress in 5 seconds → rate = 0.02/s
        let updated = s.record(0.1, 5.0);
        assert!(updated, "BL3266: first sample at 5s must trigger update");
        assert_eq!(s.sample_count(), 1);
    }

    #[test]
    fn bl3266_sampler_estimates_remaining() {
        let mut s = ProgressRateSampler::new();
        // Simulate steady progress: 10% every 5 seconds.
        for i in 1..=10 {
            let frac = i as f64 * 0.1;
            let time = i as f64 * 5.0;
            s.record(frac, time);
        }
        // At 100% complete, remaining should be 0.
        let est = s.estimated_seconds_remaining(1.0);
        assert_eq!(est, Some(0));
    }

    #[test]
    fn bl3266_sampler_estimate_at_halfway() {
        let mut s = ProgressRateSampler::new();
        // Steady rate: 10% per 10 seconds → 1%/sec → full install = 100s.
        for i in 1..=5 {
            s.record(i as f64 * 0.1, i as f64 * 10.0);
        }
        // At 50%, remaining should be ~50 seconds.
        let est = s.estimated_seconds_remaining(0.5).unwrap();
        assert!(
            est >= 40 && est <= 60,
            "BL3266: at 50% with 1%/s rate, expected ~50s, got {}",
            est
        );
    }

    // -- Moving average window --------------------------------------------

    #[test]
    fn bl3266_sampler_truncates_to_window_size() {
        let mut s = ProgressRateSampler::new();
        for i in 1..=15 {
            s.record(i as f64 * 0.01, i as f64 * 5.0);
        }
        assert_eq!(
            s.sample_count(),
            MOVING_AVERAGE_WINDOW,
            "BL3266: sampler must truncate to {} samples",
            MOVING_AVERAGE_WINDOW
        );
    }

    #[test]
    fn bl3266_sampler_reset_clears_state() {
        let mut s = ProgressRateSampler::new();
        s.record(0.5, 10.0);
        assert_eq!(s.sample_count(), 1);
        s.reset();
        assert_eq!(s.sample_count(), 0);
        assert!(s.estimated_seconds_remaining(0.5).is_none());
    }

    // -- Monotonic decrease of time-left ----------------------------------

    #[test]
    fn bl3266_time_left_decreases_monotonically() {
        let mut s = ProgressRateSampler::new();
        let mut prev_estimate: Option<u64> = None;

        // Simulate steady install: 5% every 5 seconds for 100 seconds.
        for i in 1..=20 {
            let frac = i as f64 * 0.05;
            let time = i as f64 * 5.0;
            s.record(frac, time);

            if let Some(est) = s.estimated_seconds_remaining(frac) {
                if let Some(prev) = prev_estimate {
                    assert!(
                        est <= prev,
                        "BL3266: time-left must decrease monotonically (prev={}, now={}, frac={})",
                        prev,
                        est,
                        frac
                    );
                }
                prev_estimate = Some(est);
            }
        }
    }

    #[test]
    fn bl3266_final_minute_shows_less_than_a_minute() {
        let mut s = ProgressRateSampler::new();
        // Fast install: 95% at 95s, then 99% at 99s.
        s.record(0.5, 50.0);
        s.record(0.95, 95.0);
        s.record(0.99, 99.0);

        let est = s.estimated_seconds_remaining(0.99).unwrap();
        let text = format_time_left_string(est);
        assert_eq!(
            text, "Less than a minute",
            "BL3266: at 99% with ~1s remaining, must show 'Less than a minute'"
        );
    }

    // -- Progress display -------------------------------------------------

    #[test]
    fn bl3266_display_starts_at_zero() {
        let d = ProgressDisplay::new();
        assert_eq!(d.fraction, 0.0);
        assert!(!d.is_complete());
        assert!(d.time_left_text.is_empty());
    }

    #[test]
    fn bl3266_display_update_sets_fraction() {
        let mut s = ProgressRateSampler::new();
        let mut d = ProgressDisplay::new();
        s.record(0.5, 50.0);
        d.update(&s, 0.5);
        assert_eq!(d.fraction, 0.5);
        assert!(d.animate);
    }

    #[test]
    fn bl3266_display_complete_at_100_percent() {
        let mut d = ProgressDisplay::new();
        d.fraction = 1.0;
        assert!(d.is_complete());
    }

    #[test]
    fn bl3266_display_no_animate_when_unchanged() {
        let s = ProgressRateSampler::new();
        let mut d = ProgressDisplay::new();
        d.fraction = 0.5;
        d.update(&s, 0.5);
        assert!(!d.animate, "BL3266: no animation when fraction unchanged");
    }

    // -- Full workflow simulation -----------------------------------------

    #[test]
    fn bl3266_full_install_simulation() {
        let mut sampler = ProgressRateSampler::new();
        let mut display = ProgressDisplay::new();

        // Simulate a 20-step install over 200 seconds (10s per step).
        let total_steps = 20u64;
        for step in 1..=total_steps {
            let frac = step as f64 / total_steps as f64;
            let time = step as f64 * 10.0;
            sampler.record(frac, time);
            display.update(&sampler, frac);
        }

        assert!(display.is_complete(), "BL3266: bar must reach 100%");
        assert_eq!(
            display.time_left_text, "Complete",
            "BL3266: at 100%, time-left must say 'Complete'"
        );
    }

    #[test]
    fn bl3266_bar_reaches_100_before_success() {
        let mut sampler = ProgressRateSampler::new();
        let mut display = ProgressDisplay::new();

        // Simulate install reaching 100%.
        for i in 1..=10 {
            sampler.record(i as f64 * 0.1, i as f64 * 5.0);
            display.update(&sampler, i as f64 * 0.1);
        }

        assert!(
            display.is_complete(),
            "BL3266: bar must reach 100% before success screen"
        );
        assert_eq!(display.fraction, 1.0);
    }

    // -- Edge cases -------------------------------------------------------

    #[test]
    fn bl3266_no_progress_no_estimate() {
        let s = ProgressRateSampler::new();
        assert!(s.estimated_seconds_remaining(0.0).is_none());
    }

    #[test]
    fn bl3266_duplicate_time_ignored() {
        let mut s = ProgressRateSampler::new();
        s.record(0.1, 5.0);
        let count_before = s.sample_count();
        // Same timestamp → dt=0 → ignored.
        s.record(0.2, 5.0);
        assert_eq!(s.sample_count(), count_before);
    }

    #[test]
    fn bl3266_format_time_left_static_helper() {
        assert_eq!(format_time_left(0), "Complete");
        assert_eq!(format_time_left(30), "Less than a minute");
        assert_eq!(format_time_left(120), "numeric");
    }
}