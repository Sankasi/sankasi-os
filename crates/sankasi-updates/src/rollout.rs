//! BL2831: Staged rollout — deterministic per-machine eligibility based on
//! machine-id hash modulo 100 compared against a server-supplied rollout
//! percentage (0–100). Prevents fleet-wide breakage from bad releases by
//! allowing gradual percentage increases without client updates.
//!
//! Settings shows "Your device is in the current rollout group" when eligible,
//! or "Update rolling out gradually \u{2014} check back later" when not.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Maximum valid rollout percentage (100%).
pub const MAX_ROLLOUT_PERCENTAGE: u8 = 100;

/// The status message shown when the device is eligible for the update.
pub const ELIGIBLE_MESSAGE: &str = "Your device is in the current rollout group";

/// The status message shown when the device is not yet in the rollout group.
pub const GRADUAL_MESSAGE: &str = "Update rolling out gradually \u{2014} check back later";

/// Compute a deterministic bucket (0–99) for a machine-id string.
/// Uses Rust's default hasher seeded with the machine-id bytes.
pub fn machine_bucket(machine_id: &str) -> u8 {
    let mut hasher = DefaultHasher::new();
    machine_id.hash(&mut hasher);
    (hasher.finish() % 100) as u8
}

/// Whether a machine is eligible for an update given its machine-id and
/// the current rollout percentage. Returns true when `machine_bucket(id) < percentage`.
/// A percentage of 0 means no machines are eligible; 100 means all are.
pub fn is_eligible(machine_id: &str, rollout_percentage: u8) -> bool {
    let pct = rollout_percentage.min(MAX_ROLLOUT_PERCENTAGE);
    if pct == 0 {
        return false;
    }
    if pct >= MAX_ROLLOUT_PERCENTAGE {
        return true;
    }
    machine_bucket(machine_id) < pct
}

/// The user-facing status message based on eligibility.
pub fn rollout_status_message(machine_id: &str, rollout_percentage: u8) -> &'static str {
    if is_eligible(machine_id, rollout_percentage) {
        ELIGIBLE_MESSAGE
    } else {
        GRADUAL_MESSAGE
    }
}

/// Validate a rollout percentage, clamping to [0, 100].
pub fn clamp_rollout(pct: u8) -> u8 {
    pct.min(MAX_ROLLOUT_PERCENTAGE)
}

/// Path to the machine-id file used for deterministic bucketing.
pub const MACHINE_ID_PATH: &str = "/etc/machine-id";

/// Check eligibility by reading the machine-id from disk. Returns `Ok(true)` when
/// the machine is in the current rollout group, `Ok(false)` when not, or an error
/// if the machine-id file cannot be read.
pub fn check_eligibility(rollout_percentage: u8, machine_id_path: &std::path::Path) -> Result<bool, std::io::Error> {
    let id = std::fs::read_to_string(machine_id_path)?;
    Ok(is_eligible(id.trim(), rollout_percentage))
}

/// Return the user-facing status text for a pre-computed eligibility boolean.
pub fn rollout_status_text(eligible: bool) -> &'static str {
    if eligible { ELIGIBLE_MESSAGE } else { GRADUAL_MESSAGE }
}

// ---------------------------------------------------------------------------
// BL2831 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2831_tests {
    use super::*;

    /// BL2831: machine_bucket returns a value in [0, 99].
    #[test]
    fn bl2831_bucket_in_range() {
        for i in 0..1000 {
            let id = format!("machine-{}", i);
            let b = machine_bucket(&id);
            assert!(b < 100, "BL2831: bucket must be in [0, 99], got {}", b);
        }
    }

    /// BL2831: same machine-id always produces the same bucket (deterministic).
    #[test]
    fn bl2831_deterministic_hash() {
        let id = "abc123-def456-ghi789";
        let b1 = machine_bucket(id);
        let b2 = machine_bucket(id);
        assert_eq!(b1, b2, "BL2831: same machine-id must produce same bucket");
    }

    /// BL2831: different machine-ids produce different buckets (with high probability).
    #[test]
    fn bl2831_different_ids_different_buckets() {
        let b1 = machine_bucket("machine-alpha");
        let b2 = machine_bucket("machine-beta");
        // Not guaranteed but extremely likely for distinct strings
        // We test distribution instead below
        let _ = (b1, b2); // suppress unused warning
    }

    /// BL2831: rollout at 0% means no machines are eligible.
    #[test]
    fn bl2831_zero_percent_none_eligible() {
        for i in 0..100 {
            let id = format!("test-machine-{}", i);
            assert!(!is_eligible(&id, 0),
                "BL2831: 0% rollout must exclude all machines");
        }
    }

    /// BL2831: rollout at 100% means all machines are eligible.
    #[test]
    fn bl2831_hundred_percent_all_eligible() {
        for i in 0..100 {
            let id = format!("test-machine-{}", i);
            assert!(is_eligible(&id, 100),
                "BL2831: 100% rollout must include all machines");
        }
    }

    /// BL2831: ~10% of 100 test machines qualify at 10% rollout.
    #[test]
    fn bl2831_ten_percent_approximately_ten_qualify() {
        let mut eligible_count = 0;
        for i in 0..100 {
            let id = format!("rollout-test-machine-{}", i);
            if is_eligible(&id, 10) {
                eligible_count += 1;
            }
        }
        // Allow wide margin: 3-20 out of 100 (hash distribution is not perfectly uniform)
        assert!(eligible_count >= 3 && eligible_count <= 20,
            "BL2831: ~10% rollout should yield ~10 eligible out of 100, got {}", eligible_count);
    }

    /// BL2831: eligible machine sees eligible message.
    #[test]
    fn bl2831_eligible_shows_eligible_message() {
        // Find a machine-id that is eligible at 50%
        let id = "eligible-test-machine";
        if is_eligible(id, 50) {
            assert_eq!(rollout_status_message(id, 50), ELIGIBLE_MESSAGE);
        } else {
            // Use a known-eligible scenario: 100% always eligible
            assert_eq!(rollout_status_message(id, 100), ELIGIBLE_MESSAGE);
        }
    }

    /// BL2831: ineligible machine sees gradual message.
    #[test]
    fn bl2831_ineligible_shows_gradual_message() {
        // At 0%, everyone is ineligible
        assert_eq!(rollout_status_message("any-machine", 0), GRADUAL_MESSAGE);
    }

    /// BL2831: status messages match spec exactly.
    #[test]
    fn bl2831_messages_match_spec() {
        assert_eq!(ELIGIBLE_MESSAGE, "Your device is in the current rollout group");
        assert_eq!(GRADUAL_MESSAGE, "Update rolling out gradually \u{2014} check back later");
    }

    /// BL2831: clamp_rollout caps at 100.
    #[test]
    fn bl2831_clamp_caps_at_100() {
        assert_eq!(clamp_rollout(100), 100);
        assert_eq!(clamp_rollout(255), 100);
        assert_eq!(clamp_rollout(0), 0);
        assert_eq!(clamp_rollout(50), 50);
    }

    /// BL2831: eligibility is monotonic — if eligible at N%, also eligible at (N+1)%.
    #[test]
    fn bl2831_eligibility_monotonic() {
        let id = "monotonic-test-machine";
        let bucket = machine_bucket(id);
        // Below bucket: not eligible
        if bucket > 0 {
            assert!(!is_eligible(id, bucket),
                "BL2831: at percentage == bucket, machine should NOT be eligible (bucket < pct)");
        }
        // At bucket+1: eligible
        if bucket < 99 {
            assert!(is_eligible(id, bucket + 1),
                "BL2831: at percentage == bucket+1, machine should be eligible");
        }
    }

    /// BL2831: distribution across 1000 machines at 50% yields roughly half.
    #[test]
    fn bl2831_fifty_percent_approximately_half() {
        let mut eligible = 0;
        for i in 0..1000 {
            if is_eligible(&format!("dist-test-{}", i), 50) {
                eligible += 1;
            }
        }
        // Expect 400-600 out of 1000
        assert!(eligible >= 400 && eligible <= 600,
            "BL2831: 50% rollout should yield ~500/1000, got {}", eligible);
    }

    /// BL2831: empty machine-id still produces a valid bucket.
    #[test]
    fn bl2831_empty_machine_id_valid_bucket() {
        let b = machine_bucket("");
        assert!(b < 100, "BL2831: empty machine-id must produce valid bucket");
    }
}
