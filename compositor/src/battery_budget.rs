//! BL3425: Full desktop idle drain budget enforcement.
//!
//! Target: ≤2% battery per hour on reference laptop (50 Wh battery, 25 h standby).
//! Compositor + top bar + one idle app window must consume ≤800 mW measured at
//! battery; screen-on brightness 200 nits, Wi-Fi connected, no peripherals.
//!
//! Design decision: budget derived from 50 Wh × 2% = 1 Wh/h = 1000 mW max;
//! 800 mW target leaves 20% margin for measurement variance and background tasks.

/// BL3425: maximum idle power draw in milliwatts for the full desktop stack
/// (compositor + top bar + one idle app window) at 200 nits brightness.
pub const IDLE_POWER_BUDGET_MW: u32 = 800;

/// BL3425: reference battery capacity in watt-hours (50 Wh laptop battery).
pub const REFERENCE_BATTERY_WH: u32 = 50;

/// BL3425: target standby duration in hours (derived from 50 Wh / 2 W = 25 h).
pub const TARGET_STANDBY_HOURS: u32 = 25;

/// BL3425: maximum drain percentage per hour (2% of 50 Wh = 1 Wh/h = 1000 mW).
pub const MAX_DRAIN_PERCENT_PER_HOUR: u32 = 2;

/// BL3425: discharge test start percentage.
pub const DISCHARGE_TEST_START_PERCENT: u32 = 80;

/// BL3425: discharge test end percentage (2% drop from start).
pub const DISCHARGE_TEST_END_PERCENT: u32 = 78;

/// BL3425: minimum elapsed time for discharge test in seconds (1 hour = 3600 s).
/// A 2% drop taking less than this indicates excessive drain.
pub const DISCHARGE_TEST_MIN_SECONDS: u64 = 3600;

/// BL3425: check whether a measured idle power draw is within budget.
/// Returns true if `measured_mw` is at or below the 800 mW budget.
pub fn within_budget(measured_mw: u32) -> bool {
    measured_mw <= IDLE_POWER_BUDGET_MW
}

/// BL3425: compute expected drain percentage per hour from a power measurement.
/// Formula: (measured_mw / 1000) / battery_wh × 100
pub fn drain_percent_per_hour(measured_mw: u32) -> f64 {
    (measured_mw as f64 / 1000.0) / REFERENCE_BATTERY_WH as f64 * 100.0
}

/// BL3425: estimate standby hours from a power measurement.
/// Formula: battery_wh / (measured_mw / 1000)
pub fn estimated_standby_hours(measured_mw: u32) -> f64 {
    if measured_mw == 0 {
        return f64::INFINITY;
    }
    REFERENCE_BATTERY_WH as f64 / (measured_mw as f64 / 1000.0)
}

/// BL3425: validate that a discharge test result meets the budget.
/// `elapsed_seconds` is the time to go from 80% to 78% battery.
/// Returns Ok(()) if the test passes (≥1 hour), Err with diagnostic otherwise.
pub fn validate_discharge_test(elapsed_seconds: u64) -> Result<(), String> {
    if elapsed_seconds < DISCHARGE_TEST_MIN_SECONDS {
        let actual_percent_per_hour = 2.0 * 3600.0 / elapsed_seconds as f64;
        return Err(format!(
            "BL3425: discharge test failed - 2% drop took {} s (expected ≥{} s); \
             implied drain {:.1}%/h exceeds {}%/h budget",
            elapsed_seconds,
            DISCHARGE_TEST_MIN_SECONDS,
            actual_percent_per_hour,
            MAX_DRAIN_PERCENT_PER_HOUR
        ));
    }
    Ok(())
}

/// BL3425: validate that average power telemetry is within budget.
/// `samples` are individual mW readings over the measurement period.
/// Returns Ok(avg_mw) if within budget, Err with diagnostic otherwise.
pub fn validate_power_telemetry(samples: &[u32]) -> Result<u32, String> {
    if samples.is_empty() {
        return Err("BL3425: no power telemetry samples provided".into());
    }
    let sum: u64 = samples.iter().map(|&s| s as u64).sum();
    let avg = (sum / samples.len() as u64) as u32;
    if !within_budget(avg) {
        return Err(format!(
            "BL3425: average idle power {} mW exceeds budget {} mW \
             (drain {:.1}%/h, est. {:.1} h standby)",
            avg,
            IDLE_POWER_BUDGET_MW,
            drain_percent_per_hour(avg),
            estimated_standby_hours(avg)
        ));
    }
    Ok(avg)
}

// ---------------------------------------------------------------------------
// BL3425 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3425_tests {
    use super::*;

    /// BL3425: idle power budget is 800 mW.
    #[test]
    fn bl3425_idle_power_budget_is_800mw() {
        assert_eq!(
            IDLE_POWER_BUDGET_MW, 800,
            "BL3425: idle power budget must be 800 mW"
        );
    }

    /// BL3425: reference battery is 50 Wh.
    #[test]
    fn bl3425_reference_battery_is_50wh() {
        assert_eq!(
            REFERENCE_BATTERY_WH, 50,
            "BL3425: reference battery must be 50 Wh"
        );
    }

    /// BL3425: target standby is 25 hours.
    #[test]
    fn bl3425_target_standby_is_25_hours() {
        assert_eq!(
            TARGET_STANDBY_HOURS, 25,
            "BL3425: target standby must be 25 hours"
        );
    }

    /// BL3425: max drain is 2% per hour.
    #[test]
    fn bl3425_max_drain_is_2_percent() {
        assert_eq!(
            MAX_DRAIN_PERCENT_PER_HOUR, 2,
            "BL3425: max drain must be 2% per hour"
        );
    }

    /// BL3425: 800 mW is within budget.
    #[test]
    fn bl3425_800mw_is_within_budget() {
        assert!(within_budget(800), "BL3425: 800 mW must be within budget");
        assert!(within_budget(799), "BL3425: 799 mW must be within budget");
        assert!(within_budget(0), "BL3425: 0 mW must be within budget");
    }

    /// BL3425: 801 mW exceeds budget.
    #[test]
    fn bl3425_801mw_exceeds_budget() {
        assert!(!within_budget(801), "BL3425: 801 mW must exceed budget");
        assert!(!within_budget(1000), "BL3425: 1000 mW must exceed budget");
    }

    /// BL3425: drain percent calculation is correct.
    #[test]
    fn bl3425_drain_percent_calculation() {
        // 800 mW = 0.8 W; 0.8 / 50 × 100 = 1.6%
        let drain = drain_percent_per_hour(800);
        assert!(
            (drain - 1.6).abs() < 0.01,
            "BL3425: 800 mW must be 1.6%/h, got {:.2}",
            drain
        );
        // 1000 mW = 1.0 W; 1.0 / 50 × 100 = 2.0%
        let drain = drain_percent_per_hour(1000);
        assert!(
            (drain - 2.0).abs() < 0.01,
            "BL3425: 1000 mW must be 2.0%/h, got {:.2}",
            drain
        );
    }

    /// BL3425: standby hours estimation is correct.
    #[test]
    fn bl3425_standby_hours_estimation() {
        // 800 mW = 0.8 W; 50 / 0.8 = 62.5 h
        let hours = estimated_standby_hours(800);
        assert!(
            (hours - 62.5).abs() < 0.1,
            "BL3425: 800 mW must give 62.5 h standby, got {:.1}",
            hours
        );
        // 2000 mW = 2.0 W; 50 / 2.0 = 25.0 h
        let hours = estimated_standby_hours(2000);
        assert!(
            (hours - 25.0).abs() < 0.1,
            "BL3425: 2000 mW must give 25.0 h standby, got {:.1}",
            hours
        );
    }

    /// BL3425: discharge test passes when elapsed ≥ 3600 s.
    #[test]
    fn bl3425_discharge_test_passes_at_one_hour() {
        assert!(
            validate_discharge_test(3600).is_ok(),
            "BL3425: exactly 1 hour must pass"
        );
        assert!(
            validate_discharge_test(7200).is_ok(),
            "BL3425: 2 hours must pass"
        );
    }

    /// BL3425: discharge test fails when elapsed < 3600 s.
    #[test]
    fn bl3425_discharge_test_fails_under_one_hour() {
        let err = validate_discharge_test(1800).unwrap_err();
        assert!(
            err.contains("exceeds"),
            "BL3425: error must mention budget exceedance: {}",
            err
        );
        assert!(
            err.contains("3600"),
            "BL3425: error must mention minimum seconds: {}",
            err
        );
    }

    /// BL3425: power telemetry validation passes when average ≤ 800 mW.
    #[test]
    fn bl3425_telemetry_passes_within_budget() {
        let samples = vec![750, 800, 780, 790, 810];
        let avg = validate_power_telemetry(&samples).unwrap();
        assert!(avg <= 800, "BL3425: average must be within budget, got {}", avg);
    }

    /// BL3425: power telemetry validation fails when average > 800 mW.
    #[test]
    fn bl3425_telemetry_fails_over_budget() {
        let samples = vec![900, 950, 1000, 850, 900];
        let err = validate_power_telemetry(&samples).unwrap_err();
        assert!(
            err.contains("exceeds budget"),
            "BL3425: error must mention budget: {}",
            err
        );
    }

    /// BL3425: empty telemetry samples returns error.
    #[test]
    fn bl3425_telemetry_empty_samples_errors() {
        let err = validate_power_telemetry(&[]).unwrap_err();
        assert!(
            err.contains("no power telemetry"),
            "BL3425: must report missing samples: {}",
            err
        );
    }

    /// BL3425: budget derivation is consistent (50 Wh × 2% = 1 Wh/h ≈ 1000 mW max).
    #[test]
    fn bl3425_budget_derivation_consistent() {
        let max_mw = REFERENCE_BATTERY_WH * MAX_DRAIN_PERCENT_PER_HOUR * 10; // 50 * 2 * 10 = 1000
        assert_eq!(max_mw, 1000, "BL3425: 2% of 50 Wh = 1000 mW max");
        assert!(
            IDLE_POWER_BUDGET_MW <= max_mw,
            "BL3425: 800 mW budget must be ≤ 1000 mW max (20% margin)"
        );
    }
}