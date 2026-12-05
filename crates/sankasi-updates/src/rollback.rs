//! BL2832: Version rollback — btrfs snapshot before applying, automatic restore
//! on failure, reboot after completion (≤5 min), and history entry recording.
//!
//! The rollback dialog warns: "Rolling back to {version}. Current changes since
//! last update will be lost." with Cancel/Rollback buttons (danger fill for
//! Rollback). Only the immediately previous version is eligible for rollback.

use serde::{Deserialize, Serialize};

/// Maximum duration of a rollback operation before it is considered failed.
pub const ROLLBACK_TIMEOUT_SECS: u64 = 300; // 5 minutes

/// The rollback dialog warning template. `{version}` is replaced with the
/// target version string.
pub const ROLLBACK_WARNING_TEMPLATE: &str =
    "Rolling back to {version}. Current changes since last update will be lost.";

/// Format the rollback warning message for a specific target version.
pub fn rollback_warning(target_version: &str) -> String {
    ROLLBACK_WARNING_TEMPLATE.replace("{version}", target_version)
}

/// The outcome of a rollback attempt, stored in update history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RollbackOutcome {
    /// Rollback succeeded; system rebooted to the target version.
    Success,
    /// Rollback failed; snapshot was restored to the pre-rollback state.
    Failed { error: String },
}

/// A rollback request capturing all state needed to execute and record the
/// operation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackRequest {
    /// The version to roll back to (the immediately previous installed version).
    pub target_version: String,
    /// The version being rolled back from (the current version).
    pub current_version: String,
    /// Btrfs snapshot name created before the rollback begins.
    pub snapshot_name: String,
}

impl RollbackRequest {
    /// Create a new rollback request. Returns `None` if `target_version` is
    /// empty (no previous version available).
    pub fn new(current_version: &str, target_version: &str) -> Option<Self> {
        if target_version.is_empty() {
            return None;
        }
        Some(RollbackRequest {
            target_version: target_version.to_string(),
            current_version: current_version.to_string(),
            snapshot_name: format!("sankasi-rollback-{}", target_version),
        })
    }

    /// The history label for this rollback entry: "Rolled back from {newer}".
    pub fn history_label(&self) -> String {
        format!("Rolled back from {}", self.current_version)
    }

    /// The formatted warning message for the confirmation dialog.
    pub fn warning_message(&self) -> String {
        rollback_warning(&self.target_version)
    }
}

/// Whether a version is eligible for rollback: only the immediately previous
/// version qualifies. Given a list of installed versions sorted newest-first,
/// only index 1 (the second entry) is eligible.
pub fn is_rollback_eligible(installed_versions: &[&str], candidate: &str) -> bool {
    if installed_versions.len() < 2 {
        return false;
    }
    installed_versions.get(1).map(|v| *v == candidate).unwrap_or(false)
}

/// Generate a btrfs snapshot name for a rollback operation.
pub fn snapshot_name(target_version: &str) -> String {
    format!("sankasi-rollback-{}", target_version)
}

// ---------------------------------------------------------------------------
// BL2832 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2832_tests {
    use super::*;

    /// BL2832: rollback warning formats the target version correctly.
    #[test]
    fn bl2832_rollback_warning_formats_version() {
        let msg = rollback_warning("1.2.3");
        assert_eq!(
            msg,
            "Rolling back to 1.2.3. Current changes since last update will be lost.",
            "BL2832: warning must include target version"
        );
    }

    /// BL2832: RollbackRequest::new returns None for empty target version.
    #[test]
    fn bl2832_request_none_for_empty_target() {
        assert!(
            RollbackRequest::new("1.3.0", "").is_none(),
            "BL2832: no previous version means no rollback"
        );
    }

    /// BL2832: RollbackRequest::new creates valid request with snapshot name.
    #[test]
    fn bl2832_request_creates_valid_request() {
        let req = RollbackRequest::new("1.3.0", "1.2.3").expect("must create request");
        assert_eq!(req.target_version, "1.2.3");
        assert_eq!(req.current_version, "1.3.0");
        assert_eq!(req.snapshot_name, "sankasi-rollback-1.2.3");
    }

    /// BL2832: history label reads "Rolled back from {newer}".
    #[test]
    fn bl2832_history_label_format() {
        let req = RollbackRequest::new("1.3.0", "1.2.3").unwrap();
        assert_eq!(
            req.history_label(),
            "Rolled back from 1.3.0",
            "BL2832: history label must reference the newer version"
        );
    }

    /// BL2832: warning message matches the spec template.
    #[test]
    fn bl2832_warning_message_matches_template() {
        let req = RollbackRequest::new("2.0.0", "1.9.5").unwrap();
        assert_eq!(
            req.warning_message(),
            "Rolling back to 1.9.5. Current changes since last update will be lost."
        );
    }

    /// BL2832: only the immediately previous version is rollback-eligible.
    #[test]
    fn bl2832_only_previous_version_is_eligible() {
        let versions = vec!["1.3.0", "1.2.3", "1.2.0", "1.1.0"];
        assert!(
            is_rollback_eligible(&versions, "1.2.3"),
            "BL2832: previous version must be eligible"
        );
        assert!(
            !is_rollback_eligible(&versions, "1.3.0"),
            "BL2832: current version must not be eligible"
        );
        assert!(
            !is_rollback_eligible(&versions, "1.2.0"),
            "BL2832: older versions must not be eligible"
        );
        assert!(
            !is_rollback_eligible(&versions, "1.1.0"),
            "BL2832: oldest version must not be eligible"
        );
    }

    /// BL2832: no rollback when only one version is installed.
    #[test]
    fn bl2832_no_rollback_with_single_version() {
        let versions = vec!["1.0.0"];
        assert!(
            !is_rollback_eligible(&versions, "1.0.0"),
            "BL2832: single version means no rollback target"
        );
    }

    /// BL2832: no rollback when no versions are installed.
    #[test]
    fn bl2832_no_rollback_with_empty_list() {
        let versions: Vec<&str> = vec![];
        assert!(
            !is_rollback_eligible(&versions, "1.0.0"),
            "BL2832: empty list means no rollback"
        );
    }

    /// BL2832: rollback timeout is 5 minutes (300 seconds).
    #[test]
    fn bl2832_timeout_is_five_minutes() {
        assert_eq!(
            ROLLBACK_TIMEOUT_SECS, 300,
            "BL2832: rollback must complete within 5 minutes"
        );
    }

    /// BL2832: snapshot name includes target version.
    #[test]
    fn bl2832_snapshot_name_includes_version() {
        assert_eq!(snapshot_name("1.2.3"), "sankasi-rollback-1.2.3");
        assert_eq!(snapshot_name("2.0.0-beta"), "sankasi-rollback-2.0.0-beta");
    }

    /// BL2832: RollbackOutcome serializes and deserializes correctly.
    #[test]
    fn bl2832_outcome_roundtrip() {
        let success = RollbackOutcome::Success;
        let json = serde_json::to_string(&success).unwrap();
        let back: RollbackOutcome = serde_json::from_str(&json).unwrap();
        assert_eq!(back, RollbackOutcome::Success);

        let failed = RollbackOutcome::Failed {
            error: "snapshot restore failed".into(),
        };
        let json = serde_json::to_string(&failed).unwrap();
        let back: RollbackOutcome = serde_json::from_str(&json).unwrap();
        assert_eq!(
            back,
            RollbackOutcome::Failed {
                error: "snapshot restore failed".into()
            }
        );
    }

    /// BL2832: RollbackRequest serializes and deserializes correctly.
    #[test]
    fn bl2832_request_roundtrip() {
        let req = RollbackRequest::new("1.3.0", "1.2.3").unwrap();
        let json = serde_json::to_string(&req).unwrap();
        let back: RollbackRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(back, req);
    }

    /// BL2832: warning template constant matches spec wording exactly.
    #[test]
    fn bl2832_warning_template_exact_wording() {
        assert_eq!(
            ROLLBACK_WARNING_TEMPLATE,
            "Rolling back to {version}. Current changes since last update will be lost.",
            "BL2832: warning template must match spec exactly"
        );
    }
}