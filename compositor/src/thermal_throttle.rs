//! BL3427: Thermal throttle reduces motion complexity before dropping frames.
//!
//! At >85°C CPU temp, compositor disables blur and reduces particle count
//! (instant 80 ms swap per look-and-feel.md §9); animation durations unchanged;
//! frame rate maintained ≥58 fps; notification shown only if sustained >90°C
//! for 60 s.

/// BL3427: CPU temperature threshold in °C at which motion complexity is reduced.
/// Blur is disabled and particle count reduced when temperature exceeds this.
pub const THERMAL_THROTTLE_TEMP_C: u32 = 85;

/// BL3427: CPU temperature threshold in °C at which a notification is shown.
/// Only triggered if sustained above this temperature for the notification delay.
pub const THERMAL_NOTIFY_TEMP_C: u32 = 90;

/// BL3427: duration in seconds that temperature must remain above
/// `THERMAL_NOTIFY_TEMP_C` before a notification is shown.
pub const THERMAL_NOTIFY_DELAY_SECS: u64 = 60;

/// BL3427: duration of the thermal throttle state swap animation (`instant`
/// token per look-and-feel.md §9). Blur disable and particle reduction happen
/// within this window.
pub const THERMAL_SWAP_MS: u128 = 80;

/// BL3427: minimum acceptable frame rate during thermal throttle (fps).
/// The compositor must maintain at least this rate by reducing complexity.
pub const MIN_FRAME_RATE_FPS: u32 = 58;

/// BL3427: maximum p99 frame pacing in milliseconds during thermal throttle.
/// At 60 Hz, one frame is ~16.67 ms; p99 must stay ≤17 ms.
pub const MAX_P99_FRAME_MS: f64 = 17.0;

/// BL3427: current thermal throttle state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThermalState {
    /// Whether blur is currently disabled due to thermal throttling.
    pub blur_disabled: bool,
    /// Whether particle count is currently reduced.
    pub particles_reduced: bool,
    /// Whether animation durations have been modified (they should NOT be).
    pub animations_modified: bool,
}

impl ThermalState {
    /// Create the default (unthrottled) state.
    pub fn normal() -> Self {
        Self {
            blur_disabled: false,
            particles_reduced: false,
            animations_modified: false,
        }
    }

    /// Create the throttled state: blur disabled, particles reduced,
    /// animations unchanged.
    pub fn throttled() -> Self {
        Self {
            blur_disabled: true,
            particles_reduced: true,
            animations_modified: false,
        }
    }
}

/// BL3427: determine whether thermal throttling should be active based on
/// current CPU temperature. Returns `ThermalState::throttled()` when
/// `temp_c > THERMAL_THROTTLE_TEMP_C`, otherwise `ThermalState::normal()`.
pub fn thermal_state_for_temp(temp_c: u32) -> ThermalState {
    if temp_c > THERMAL_THROTTLE_TEMP_C {
        ThermalState::throttled()
    } else {
        ThermalState::normal()
    }
}

/// BL3427: determine whether a thermal notification should be shown.
/// Returns true only when `temp_c > THERMAL_NOTIFY_TEMP_C` AND the temperature
/// has been above that threshold for at least `sustained_secs` seconds.
pub fn should_show_notification(temp_c: u32, sustained_secs: u64) -> bool {
    temp_c > THERMAL_NOTIFY_TEMP_C && sustained_secs >= THERMAL_NOTIFY_DELAY_SECS
}

/// BL3427: verify that the thermal swap completes within the instant token.
/// Returns Ok(()) if `swap_ms <= THERMAL_SWAP_MS`, Err otherwise.
pub fn validate_swap_timing(swap_ms: u128) -> Result<(), String> {
    if swap_ms > THERMAL_SWAP_MS {
        Err(format!(
            "BL3427: thermal swap took {} ms, exceeds instant token {} ms",
            swap_ms, THERMAL_SWAP_MS
        ))
    } else {
        Ok(())
    }
}

/// BL3427: verify that frame pacing meets the minimum frame rate target.
/// `p99_ms` is the 99th percentile frame time in milliseconds.
/// Returns Ok(()) if p99 ≤ 17 ms (≥58 fps), Err otherwise.
pub fn validate_frame_pacing(p99_ms: f64) -> Result<(), String> {
    if p99_ms > MAX_P99_FRAME_MS {
        let fps = 1000.0 / p99_ms;
        Err(format!(
            "BL3427: p99 frame time {:.1} ms ({:.0} fps) exceeds {} ms ({} fps) target",
            p99_ms, fps, MAX_P99_FRAME_MS, MIN_FRAME_RATE_FPS
        ))
    } else {
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// BL3427 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3427_tests {
    use super::*;

    /// BL3427: thermal throttle temperature is 85°C.
    #[test]
    fn bl3427_throttle_temp_is_85c() {
        assert_eq!(
            THERMAL_THROTTLE_TEMP_C, 85,
            "BL3427: throttle must trigger above 85°C"
        );
    }

    /// BL3427: notification temperature is 90°C.
    #[test]
    fn bl3427_notify_temp_is_90c() {
        assert_eq!(
            THERMAL_NOTIFY_TEMP_C, 90,
            "BL3427: notification must trigger above 90°C"
        );
    }

    /// BL3427: notification delay is 60 seconds.
    #[test]
    fn bl3427_notify_delay_is_60s() {
        assert_eq!(
            THERMAL_NOTIFY_DELAY_SECS, 60,
            "BL3427: notification requires 60 s sustained above 90°C"
        );
    }

    /// BL3427: swap animation uses instant token (80 ms).
    #[test]
    fn bl3427_swap_ms_is_instant_token() {
        assert_eq!(
            THERMAL_SWAP_MS, 80,
            "BL3427: thermal swap must use instant token (80 ms)"
        );
    }

    /// BL3427: minimum frame rate is 58 fps.
    #[test]
    fn bl3427_min_fps_is_58() {
        assert_eq!(
            MIN_FRAME_RATE_FPS, 58,
            "BL3427: must maintain ≥58 fps during throttle"
        );
    }

    /// BL3427: max p99 frame time is 17 ms.
    #[test]
    fn bl3427_max_p99_is_17ms() {
        assert!(
            (MAX_P99_FRAME_MS - 17.0).abs() < f64::EPSILON,
            "BL3427: p99 must be ≤17 ms, got {}",
            MAX_P99_FRAME_MS
        );
    }

    /// BL3427: throttled state disables blur and reduces particles.
    #[test]
    fn bl3427_throttled_state_correct() {
        let state = ThermalState::throttled();
        assert!(state.blur_disabled, "BL3427: blur must be disabled when throttled");
        assert!(state.particles_reduced, "BL3427: particles must be reduced when throttled");
        assert!(!state.animations_modified, "BL3427: animations must NOT be modified");
    }

    /// BL3427: normal state has blur enabled and full particles.
    #[test]
    fn bl3427_normal_state_correct() {
        let state = ThermalState::normal();
        assert!(!state.blur_disabled, "BL3427: blur must be enabled normally");
        assert!(!state.particles_reduced, "BL3427: particles must be full normally");
        assert!(!state.animations_modified, "BL3427: animations must NOT be modified");
    }

    /// BL3427: thermal_state_for_temp returns throttled above 85°C.
    #[test]
    fn bl3427_state_throttled_above_85() {
        let state = thermal_state_for_temp(86);
        assert!(state.blur_disabled, "BL3427: 86°C must trigger throttle");
        assert!(state.particles_reduced);

        let state = thermal_state_for_temp(87);
        assert!(state.blur_disabled, "BL3427: 87°C must trigger throttle");

        let state = thermal_state_for_temp(100);
        assert!(state.blur_disabled, "BL3427: 100°C must trigger throttle");
    }

    /// BL3427: thermal_state_for_temp returns normal at or below 85°C.
    #[test]
    fn bl3427_state_normal_at_or_below_85() {
        let state = thermal_state_for_temp(85);
        assert!(!state.blur_disabled, "BL3427: 85°C must NOT trigger throttle (threshold is >85)");

        let state = thermal_state_for_temp(80);
        assert!(!state.blur_disabled, "BL3427: 80°C must not trigger throttle");

        let state = thermal_state_for_temp(0);
        assert!(!state.blur_disabled, "BL3427: 0°C must not trigger throttle");
    }

    /// BL3427: no notification at 87°C regardless of duration.
    #[test]
    fn bl3427_no_notification_at_87c() {
        assert!(!should_show_notification(87, 0), "BL3427: 87°C must not notify");
        assert!(!should_show_notification(87, 60), "BL3427: 87°C must not notify even after 60 s");
        assert!(!should_show_notification(87, 3600), "BL3427: 87°C must not notify even after 1 h");
    }

    /// BL3427: no notification at 92°C before 60 s sustained.
    #[test]
    fn bl3427_no_notification_before_60s() {
        assert!(!should_show_notification(92, 0), "BL3427: 92°C at 0 s must not notify");
        assert!(!should_show_notification(92, 30), "BL3427: 92°C at 30 s must not notify");
        assert!(!should_show_notification(92, 59), "BL3427: 92°C at 59 s must not notify");
    }

    /// BL3427: notification shown at 92°C after 60 s sustained.
    #[test]
    fn bl3427_notification_at_92c_after_60s() {
        assert!(should_show_notification(92, 60), "BL3427: 92°C at 60 s must notify");
        assert!(should_show_notification(92, 120), "BL3427: 92°C at 120 s must notify");
        assert!(should_show_notification(95, 60), "BL3427: 95°C at 60 s must notify");
    }

    /// BL3427: no notification at exactly 90°C (threshold is >90).
    #[test]
    fn bl3427_no_notification_at_exactly_90c() {
        assert!(!should_show_notification(90, 60), "BL3427: 90°C must not notify (threshold is >90)");
        assert!(!should_show_notification(90, 3600), "BL3427: 90°C must not notify even after 1 h");
    }

    /// BL3427: swap timing validation passes within instant token.
    #[test]
    fn bl3427_validate_swap_passes_within_budget() {
        assert!(validate_swap_timing(50).is_ok());
        assert!(validate_swap_timing(80).is_ok());
        assert!(validate_swap_timing(0).is_ok());
    }

    /// BL3427: swap timing validation fails over instant token.
    #[test]
    fn bl3427_validate_swap_fails_over_budget() {
        let err = validate_swap_timing(81).unwrap_err();
        assert!(err.contains("exceeds"), "BL3427: must report exceedance: {}", err);
        assert!(err.contains("80"), "BL3427: must mention instant token: {}", err);
    }

    /// BL3427: frame pacing validation passes at 16 ms (~62 fps).
    #[test]
    fn bl3427_validate_pacing_passes_at_16ms() {
        assert!(validate_frame_pacing(16.0).is_ok(), "BL3427: 16 ms p99 must pass");
        assert!(validate_frame_pacing(17.0).is_ok(), "BL3427: 17 ms p99 must pass");
        assert!(validate_frame_pacing(10.0).is_ok(), "BL3427: 10 ms p99 must pass");
    }

    /// BL3427: frame pacing validation fails above 17 ms.
    #[test]
    fn bl3427_validate_pacing_fails_above_17ms() {
        let err = validate_frame_pacing(17.1).unwrap_err();
        assert!(err.contains("exceeds"), "BL3427: must report exceedance: {}", err);
        assert!(err.contains("17"), "BL3427: must mention target: {}", err);
    }

    /// BL3427: animations are never modified during thermal throttle.
    #[test]
    fn bl3427_animations_never_modified() {
        let normal = ThermalState::normal();
        let throttled = ThermalState::throttled();
        assert!(!normal.animations_modified, "BL3427: normal state must not modify animations");
        assert!(!throttled.animations_modified, "BL3427: throttled state must not modify animations");
    }
}