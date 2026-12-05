//! BL2761: CPU compose performance budgets and gate functions.
//!
//! Ten windows at 1080p ≤ 16 ms and a one-window move at 4K ≤ 16 ms
//! (BL43's budgets, release, unchanged; also ten windows at 4K).
//! Part 1 (commit 3075bc3b5) brought the 4K move to 12.5 ms; ten windows
//! are 18–21 ms at 1080p and ~64 ms at 4K and still need work (shadows,
//! title bar frost per window, scan optimizations).

/// BL43 budget: maximum frame time for ten windows at 1080p, in milliseconds.
pub const BUDGET_TEN_WINDOWS_1080P_MS: f64 = 16.0;

/// BL43 budget: maximum frame time for a one-window move at 4K, in milliseconds.
pub const BUDGET_ONE_WINDOW_MOVE_4K_MS: f64 = 16.0;

/// BL43 budget: maximum frame time for ten windows at 4K, in milliseconds.
/// This is an aspirational target; current measurements are ~64 ms.
pub const BUDGET_TEN_WINDOWS_4K_MS: f64 = 16.0;

/// Resolution dimensions for 1080p.
pub const RES_1080P: (u32, u32) = (1920, 1080);

/// Resolution dimensions for 4K.
pub const RES_4K: (u32, u32) = (3840, 2160);

/// Number of windows in the multi-window benchmark case.
pub const TEN_WINDOWS_COUNT: usize = 10;

/// The verdict of a budget gate check.
#[derive(Debug, Clone, PartialEq)]
pub enum BudgetVerdict {
    /// Frame time is within budget.
    Pass { measured_ms: f64, budget_ms: f64 },
    /// Frame time exceeds budget.
    Fail { measured_ms: f64, budget_ms: f64 },
}

impl BudgetVerdict {
    pub fn is_pass(&self) -> bool {
        matches!(self, BudgetVerdict::Pass { .. })
    }

    /// Human-readable verdict message.
    pub fn message(&self, label: &str) -> String {
        match self {
            BudgetVerdict::Pass { measured_ms, budget_ms } => {
                format!("{label}: PASS {measured_ms:.1} ms within budget {budget_ms:.1} ms")
            }
            BudgetVerdict::Fail { measured_ms, budget_ms } => {
                format!(
                    "{label}: FAIL {measured_ms:.1} ms exceeds budget {budget_ms:.1} ms by {:.1} ms",
                    measured_ms - budget_ms
                )
            }
        }
    }
}

/// Check whether a measured frame time (ms) is within the given budget (ms).
pub fn gate(measured_ms: f64, budget_ms: f64) -> BudgetVerdict {
    if measured_ms <= budget_ms {
        BudgetVerdict::Pass { measured_ms, budget_ms }
    } else {
        BudgetVerdict::Fail { measured_ms, budget_ms }
    }
}

/// Compute median of a slice of f64 values. Returns 0.0 for empty input.
pub fn median(v: &[f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let n = s.len();
    if n % 2 == 1 {
        s[n / 2]
    } else {
        (s[n / 2 - 1] + s[n / 2]) / 2.0
    }
}

/// Gate using the median of multiple frame samples against a budget.
/// An empty sample set is a fail (nothing was measured).
/// Gate using the median of multiple frame samples against a budget.
/// An empty sample set is a fail (nothing was measured).
pub fn gate_median(frame_ms: &[f64], budget_ms: f64) -> BudgetVerdict {
    if frame_ms.is_empty() {
        return BudgetVerdict::Fail {
            measured_ms: 0.0,
            budget_ms,
        };
    }
    let m = median(frame_ms);
    gate(m, budget_ms)
}

// ---------------------------------------------------------------------------
// BL2761: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2761_tests {
    use super::*;

    #[test]
    fn bl2761_budget_constants_match_bl43_spec() {
        assert_eq!(
            BUDGET_TEN_WINDOWS_1080P_MS, 16.0,
            "BL2761: ten windows at 1080p must be ≤ 16 ms"
        );
        assert_eq!(
            BUDGET_ONE_WINDOW_MOVE_4K_MS, 16.0,
            "BL2761: one-window move at 4K must be ≤ 16 ms"
        );
        assert_eq!(
            BUDGET_TEN_WINDOWS_4K_MS, 16.0,
            "BL2761: ten windows at 4K target is 16 ms"
        );
    }

    #[test]
    fn bl2761_resolution_constants() {
        assert_eq!(RES_1080P, (1920, 1080), "BL2761: 1080p resolution");
        assert_eq!(RES_4K, (3840, 2160), "BL2761: 4K resolution");
        assert_eq!(TEN_WINDOWS_COUNT, 10, "BL2761: ten-window benchmark count");
    }

    #[test]
    fn bl2761_gate_pass_when_within_budget() {
        let v = gate(12.5, BUDGET_ONE_WINDOW_MOVE_4K_MS);
        assert!(v.is_pass(), "BL2761: 12.5 ms must pass 16 ms budget");
        assert_eq!(
            v,
            BudgetVerdict::Pass {
                measured_ms: 12.5,
                budget_ms: 16.0
            }
        );
    }

    #[test]
    fn bl2761_gate_pass_at_exact_budget() {
        let v = gate(16.0, BUDGET_TEN_WINDOWS_1080P_MS);
        assert!(v.is_pass(), "BL2761: exactly 16 ms must pass 16 ms budget");
    }

    #[test]
    fn bl2761_gate_fail_when_over_budget() {
        let v = gate(18.0, BUDGET_TEN_WINDOWS_1080P_MS);
        assert!(!v.is_pass(), "BL2761: 18 ms must fail 16 ms budget");
        assert_eq!(
            v,
            BudgetVerdict::Fail {
                measured_ms: 18.0,
                budget_ms: 16.0
            }
        );
    }

    #[test]
    fn bl2761_gate_fail_message_contains_delta() {
        let v = gate(21.0, BUDGET_TEN_WINDOWS_1080P_MS);
        let msg = v.message("ten_windows_1080p");
        assert!(msg.contains("FAIL"), "BL2761: fail message must say FAIL");
        assert!(msg.contains("21.0"), "BL2761: fail message must show measured");
        assert!(msg.contains("16.0"), "BL2761: fail message must show budget");
        assert!(msg.contains("5.0"), "BL2761: fail message must show delta");
    }

    #[test]
    fn bl2761_gate_pass_message_format() {
        let v = gate(12.5, BUDGET_ONE_WINDOW_MOVE_4K_MS);
        let msg = v.message("one_window_move_4k");
        assert!(msg.contains("PASS"), "BL2761: pass message must say PASS");
        assert!(msg.contains("12.5"), "BL2761: pass message must show measured");
        assert!(msg.contains("16.0"), "BL2761: pass message must show budget");
    }

    #[test]
    fn bl2761_median_odd_count() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), 2.0, "BL2761: median of [3,1,2] = 2");
        assert_eq!(median(&[5.0]), 5.0, "BL2761: median of single value");
    }

    #[test]
    fn bl2761_median_even_count() {
        assert_eq!(median(&[4.0, 1.0, 2.0, 3.0]), 2.5, "BL2761: median of [4,1,2,3] = 2.5");
        assert_eq!(median(&[10.0, 20.0]), 15.0, "BL2761: median of [10,20] = 15");
    }

    #[test]
    fn bl2761_median_empty_returns_zero() {
        assert_eq!(median(&[]), 0.0, "BL2761: median of empty = 0");
    }

    #[test]
    fn bl2761_gate_median_pass_with_samples_under_budget() {
        // Simulate ten frames all under 16 ms budget
        let samples: Vec<f64> = (0..10).map(|i| 14.0 + (i as f64) * 0.1).collect();
        let v = gate_median(&samples, BUDGET_TEN_WINDOWS_1080P_MS);
        assert!(v.is_pass(), "BL2761: median of sub-budget samples must pass");
    }

    #[test]
    fn bl2761_gate_median_fail_with_samples_over_budget() {
        // Simulate ten frames all over 16 ms budget (current state: ~18-21 ms)
        let samples: Vec<f64> = (0..10).map(|i| 18.0 + (i as f64) * 0.3).collect();
        let v = gate_median(&samples, BUDGET_TEN_WINDOWS_1080P_MS);
        assert!(!v.is_pass(), "BL2761: median of over-budget samples must fail");
    }

    #[test]
    fn bl2761_gate_median_spike_does_not_fail() {
        // One spike should not affect median-based gate
        let mut samples = vec![14.0; 9];
        samples.push(100.0); // one outlier
        let v = gate_median(&samples, BUDGET_TEN_WINDOWS_1080P_MS);
        assert!(v.is_pass(), "BL2761: one spike must not fail median gate");
    }

    #[test]
    fn bl2761_gate_median_empty_fails() {
        let v = gate_median(&[], BUDGET_TEN_WINDOWS_1080P_MS);
        assert!(!v.is_pass(), "BL2761: empty samples must fail (not measured)");
    }

    #[test]
    fn bl2761_part1_4k_move_at_12_5ms_passes() {
        // Part 1 achieved 12.5 ms for one-window 4K move
        let v = gate(12.5, BUDGET_ONE_WINDOW_MOVE_4K_MS);
        assert!(v.is_pass(), "BL2761: Part 1 result 12.5 ms must pass 16 ms budget");
    }

    #[test]
    fn bl2761_current_ten_windows_1080p_fails() {
        // Current state: 18-21 ms at 1080p, needs optimization
        let v = gate(19.5, BUDGET_TEN_WINDOWS_1080P_MS);
        assert!(!v.is_pass(), "BL2761: current 19.5 ms must fail 16 ms budget (needs work)");
    }

    #[test]
    fn bl2761_current_ten_windows_4k_fails() {
        // Current state: ~64 ms at 4K, needs significant optimization
        let v = gate(64.0, BUDGET_TEN_WINDOWS_4K_MS);
        assert!(!v.is_pass(), "BL2761: current 64 ms must fail 16 ms budget (needs work)");
    }
}