//! BL2937: Login-to-desktop timing budget probe.
//!
//! Measures greeter credential submit to first compositor frame of user session.
//! Cold login (first boot / cleared caches) must complete in <= 3 s on NVMe.
//! Warm login (cached services) must complete in <= 1.5 s.
//! Test: 10 cold + 10 warm logins, assert p95 within budget.
//! Spec: specs/scaling-and-splash.md section Login Budget.

/// Cold login budget in milliseconds (3 seconds).
pub const COLD_LOGIN_BUDGET_MS: u64 = 3000;

/// Warm login budget in milliseconds (1.5 seconds).
pub const WARM_LOGIN_BUDGET_MS: u64 = 1500;

/// Number of samples per category for statistical validation.
pub const SAMPLE_COUNT: usize = 10;

/// Login category for budget classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginCategory {
    /// First boot or cleared caches; services start from scratch.
    Cold,
    /// Cached services; most subsystems already warmed.
    Warm,
}

impl LoginCategory {
    /// The budget in milliseconds for this login category.
    pub fn budget_ms(self) -> u64 {
        match self {
            LoginCategory::Cold => COLD_LOGIN_BUDGET_MS,
            LoginCategory::Warm => WARM_LOGIN_BUDGET_MS,
        }
    }
}

/// Compute the p95 value from a slice of millisecond measurements.
/// Returns None if the slice is empty. Uses nearest-rank method:
/// sort ascending, take the value at index ceil(0.95 * n) - 1.
pub fn percentile_95(samples: &[u64]) -> Option<u64> {
    if samples.is_empty() {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort();
    let rank = ((sorted.len() as f64) * 0.95).ceil() as usize;
    let idx = rank.saturating_sub(1).min(sorted.len() - 1);
    Some(sorted[idx])
}

/// Whether a set of samples meets the budget for the given login category.
/// Returns true if p95 <= budget_ms.
pub fn meets_budget(samples: &[u64], category: LoginCategory) -> bool {
    match percentile_95(samples) {
        Some(p95) => p95 <= category.budget_ms(),
        None => false,
    }
}

/// A single login timing measurement.
#[derive(Clone, Debug)]
pub struct LoginMeasurement {
    /// Category of this login.
    pub category: LoginCategory,
    /// Duration from credential submit to first compositor frame, in ms.
    pub duration_ms: u64,
}

/// Collects login timing measurements and validates against budgets.
#[derive(Clone, Debug, Default)]
pub struct LoginBudgetProbe {
    /// All recorded measurements.
    pub measurements: Vec<LoginMeasurement>,
}

impl LoginBudgetProbe {
    pub fn new() -> Self {
        Self {
            measurements: Vec::new(),
        }
    }

    /// Record a login timing measurement.
    pub fn record(&mut self, category: LoginCategory, duration_ms: u64) {
        self.measurements.push(LoginMeasurement {
            category,
            duration_ms,
        });
    }

    /// Get all cold login durations.
    pub fn cold_durations(&self) -> Vec<u64> {
        self.measurements
            .iter()
            .filter(|m| m.category == LoginCategory::Cold)
            .map(|m| m.duration_ms)
            .collect()
    }

    /// Get all warm login durations.
    pub fn warm_durations(&self) -> Vec<u64> {
        self.measurements
            .iter()
            .filter(|m| m.category == LoginCategory::Warm)
            .map(|m| m.duration_ms)
            .collect()
    }

    /// Whether cold logins meet the budget (p95 <= 3000 ms).
    pub fn cold_meets_budget(&self) -> bool {
        meets_budget(&self.cold_durations(), LoginCategory::Cold)
    }

    /// Whether warm logins meet the budget (p95 <= 1500 ms).
    pub fn warm_meets_budget(&self) -> bool {
        meets_budget(&self.warm_durations(), LoginCategory::Warm)
    }

    /// Whether both cold and warm logins meet their respective budgets.
    pub fn all_meet_budget(&self) -> bool {
        self.cold_meets_budget() && self.warm_meets_budget()
    }

    /// P95 cold login duration, or None if no cold samples.
    pub fn cold_p95(&self) -> Option<u64> {
        percentile_95(&self.cold_durations())
    }

    /// P95 warm login duration, or None if no warm samples.
    pub fn warm_p95(&self) -> Option<u64> {
        percentile_95(&self.warm_durations())
    }
}

// ---------------------------------------------------------------------------
// BL2937 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2937_tests {
    use super::*;

    #[test]
    fn bl2937_cold_budget_is_3_seconds() {
        assert_eq!(COLD_LOGIN_BUDGET_MS, 3000,
            "BL2937: cold login budget must be 3000 ms");
        assert_eq!(LoginCategory::Cold.budget_ms(), 3000);
    }

    #[test]
    fn bl2937_warm_budget_is_1_5_seconds() {
        assert_eq!(WARM_LOGIN_BUDGET_MS, 1500,
            "BL2937: warm login budget must be 1500 ms");
        assert_eq!(LoginCategory::Warm.budget_ms(), 1500);
    }

    #[test]
    fn bl2937_sample_count_is_10() {
        assert_eq!(SAMPLE_COUNT, 10,
            "BL2937: must collect 10 samples per category");
    }

    #[test]
    fn bl2937_p95_of_ten_samples_takes_ninth() {
        // 10 samples: p95 = ceil(0.95 * 10) = 10th rank = index 9
        let samples: Vec<u64> = (1..=10).collect();
        assert_eq!(percentile_95(&samples), Some(10));
    }

    #[test]
    fn bl2937_p95_of_single_sample() {
        assert_eq!(percentile_95(&[500]), Some(500));
    }

    #[test]
    fn bl2937_p95_of_empty_returns_none() {
        assert_eq!(percentile_95(&[]), None);
    }

    #[test]
    fn bl2937_p95_unsorted_input() {
        let samples = vec![3000, 100, 2500, 500, 2000, 1500, 800, 2800, 1200, 900];
        let p95 = percentile_95(&samples).unwrap();
        // Sorted: [100, 500, 800, 900, 1200, 1500, 2000, 2500, 2800, 3000]
        // p95 index = ceil(9.5) - 1 = 9 -> value 3000
        assert_eq!(p95, 3000);
    }

    #[test]
    fn bl2937_cold_within_budget_passes() {
        // 10 cold samples all under 3000 ms
        let samples: Vec<u64> = (0..10).map(|i| 2000 + i * 50).collect();
        assert!(meets_budget(&samples, LoginCategory::Cold),
            "BL2937: cold samples under 3s must pass");
    }

    #[test]
    fn bl2937_cold_exceeding_budget_fails() {
        // 10 cold samples where p95 exceeds 3000 ms
        let mut samples: Vec<u64> = (0..9).map(|i| 2000 + i * 50).collect();
        samples.push(5000); // p95 will be this value
        assert!(!meets_budget(&samples, LoginCategory::Cold),
            "BL2937: cold samples with p95 > 3s must fail");
    }

    #[test]
    fn bl2937_warm_within_budget_passes() {
        let samples: Vec<u64> = (0..10).map(|i| 800 + i * 50).collect();
        assert!(meets_budget(&samples, LoginCategory::Warm),
            "BL2937: warm samples under 1.5s must pass");
    }

    #[test]
    fn bl2937_warm_exceeding_budget_fails() {
        let mut samples: Vec<u64> = (0..9).map(|i| 800 + i * 50).collect();
        samples.push(3000);
        assert!(!meets_budget(&samples, LoginCategory::Warm),
            "BL2937: warm samples with p95 > 1.5s must fail");
    }

    #[test]
    fn bl2937_probe_records_and_classifies() {
        let mut probe = LoginBudgetProbe::new();
        probe.record(LoginCategory::Cold, 2500);
        probe.record(LoginCategory::Warm, 1000);
        probe.record(LoginCategory::Cold, 2800);
        assert_eq!(probe.cold_durations().len(), 2);
        assert_eq!(probe.warm_durations().len(), 1);
    }

    #[test]
    fn bl2937_probe_all_meet_budget_with_good_samples() {
        let mut probe = LoginBudgetProbe::new();
        for i in 0..10 {
            probe.record(LoginCategory::Cold, 2000 + i * 50);
            probe.record(LoginCategory::Warm, 800 + i * 30);
        }
        assert!(probe.all_meet_budget(),
            "BL2937: all good samples must meet budget");
    }

    #[test]
    fn bl2937_probe_p95_values() {
        let mut probe = LoginBudgetProbe::new();
        for i in 0..10 {
            probe.record(LoginCategory::Cold, 2000 + i * 100);
        }
        let p95 = probe.cold_p95().unwrap();
        // Sorted: [2000, 2100, ..., 2900], p95 index 9 = 2900
        assert_eq!(p95, 2900);
    }

    #[test]
    fn bl2937_empty_probe_fails_budget() {
        let probe = LoginBudgetProbe::new();
        assert!(!probe.cold_meets_budget());
        assert!(!probe.warm_meets_budget());
        assert!(!probe.all_meet_budget());
        assert_eq!(probe.cold_p95(), None);
        assert_eq!(probe.warm_p95(), None);
    }

    #[test]
    fn bl2937_full_validation_scenario() {
        // Simulate 10 cold + 10 warm logins within budget
        let mut probe = LoginBudgetProbe::new();
        let cold_times = [2100, 2200, 2300, 2400, 2500, 2600, 2700, 2800, 2900, 2950];
        let warm_times = [900, 950, 1000, 1050, 1100, 1150, 1200, 1250, 1300, 1400];
        for &t in &cold_times {
            probe.record(LoginCategory::Cold, t);
        }
        for &t in &warm_times {
            probe.record(LoginCategory::Warm, t);
        }
        assert_eq!(probe.cold_durations().len(), 10);
        assert_eq!(probe.warm_durations().len(), 10);
        assert!(probe.cold_meets_budget(),
            "BL2937: cold p95={} must be <= {}",
            probe.cold_p95().unwrap(), COLD_LOGIN_BUDGET_MS);
        assert!(probe.warm_meets_budget(),
            "BL2937: warm p95={} must be <= {}",
            probe.warm_p95().unwrap(), WARM_LOGIN_BUDGET_MS);
        assert!(probe.all_meet_budget());
    }
}
