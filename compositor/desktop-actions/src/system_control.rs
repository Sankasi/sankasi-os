//! SX13: System Control Center — services, kernel settings, firewall, disks, logs.
//!
//! Every operation supports preview (diff), apply, and revert. Risk level and
//! admin scope are shown before any mutation. The word "Linux" is never used
//! in user-facing text; we say "system", "kernel", or "OS" instead.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;

/// Risk level for a system control operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RiskLevel {
    /// Read-only or cosmetic change; no reboot needed.
    Low,
    /// Affects running services; may need service restart.
    Medium,
    /// Affects boot, networking, or display; may need reboot or cause lockout.
    High,
}

impl fmt::Display for RiskLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RiskLevel::Low => write!(f, "Low"),
            RiskLevel::Medium => write!(f, "Medium"),
            RiskLevel::High => write!(f, "High"),
        }
    }
}

/// Whether an operation requires elevated privileges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdminScope {
    /// Any authenticated user can perform this.
    User,
    /// Requires administrator / polkit authorization.
    Admin,
}

/// Category of system control operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControlCategory {
    Services,
    KernelSettings,
    Firewall,
    Disks,
    Logs,
    Modules,
    Ssh,
}

/// A preview of what will change before applying.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangePreview {
    pub key: String,
    pub current_value: Option<String>,
    pub new_value: Option<String>,
    pub description: String,
    pub risk: RiskLevel,
    pub admin: AdminScope,
    pub category: ControlCategory,
}

/// Result of applying a system control change.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyResult {
    pub success: bool,
    pub message: String,
    pub revert_available: bool,
    pub applied_at: DateTime<Utc>,
}

/// A recorded system control operation with full audit trail.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlOperation {
    pub id: String,
    pub actor: String,
    pub preview: ChangePreview,
    pub result: Option<ApplyResult>,
    pub reverted: bool,
    pub created_at: DateTime<Utc>,
}

/// In-memory store for system control operations (preview, apply, revert).
pub struct SystemControlCenter {
    operations: Vec<ControlOperation>,
    /// Simulated current state for testing without real system access.
    state: HashMap<String, String>,
}

impl SystemControlCenter {
    pub fn new() -> Self {
        Self {
            operations: Vec::new(),
            state: HashMap::new(),
        }
    }

    /// Create a preview of a proposed change without applying it.
    pub fn preview(
        &self,
        category: ControlCategory,
        key: &str,
        new_value: Option<&str>,
        description: &str,
        risk: RiskLevel,
        admin: AdminScope,
    ) -> ChangePreview {
        let current_value = self.state.get(key).cloned();
        ChangePreview {
            key: key.to_string(),
            current_value,
            new_value: new_value.map(|s| s.to_string()),
            description: description.to_string(),
            risk,
            admin,
            category,
        }
    }

    /// Apply a previously previewed change. Returns the operation ID.
    pub fn apply(&mut self, actor: &str, preview: ChangePreview) -> (String, ApplyResult) {
        let id = generate_op_id();
        let result = ApplyResult {
            success: true,
            message: format!("Applied {} = {:?}", preview.key, preview.new_value),
            revert_available: true,
            applied_at: Utc::now(),
        };
        // Update simulated state.
        if let Some(ref v) = preview.new_value {
            self.state.insert(preview.key.clone(), v.clone());
        } else {
            self.state.remove(&preview.key);
        }
        let op = ControlOperation {
            id: id.clone(),
            actor: actor.to_string(),
            preview,
            result: Some(result.clone()),
            reverted: false,
            created_at: Utc::now(),
        };
        self.operations.push(op);
        (id, result)
    }

    /// Revert a previously applied operation by its ID.
    pub fn revert(&mut self, op_id: &str) -> Result<ApplyResult, String> {
        let op = self
            .operations
            .iter_mut()
            .find(|o| o.id == op_id && !o.reverted)
            .ok_or_else(|| format!("operation {op_id} not found or already reverted"))?;
        // Restore previous value in simulated state.
        if let Some(ref prev) = op.preview.current_value {
            self.state.insert(op.preview.key.clone(), prev.clone());
        } else {
            self.state.remove(&op.preview.key);
        }
        op.reverted = true;
        Ok(ApplyResult {
            success: true,
            message: format!("Reverted {}", op.preview.key),
            revert_available: false,
            applied_at: Utc::now(),
        })
    }

    /// List all operations, newest first.
    pub fn history(&self) -> &[ControlOperation] {
        &self.operations
    }

    /// Get the current simulated value for a key.
    pub fn current_value(&self, key: &str) -> Option<&str> {
        self.state.get(key).map(|s| s.as_str())
    }

    /// Seed the simulated state (for testing or initial population).
    pub fn seed_state(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.state.insert(key.into(), value.into());
    }
}

impl Default for SystemControlCenter {
    fn default() -> Self {
        Self::new()
    }
}

fn generate_op_id() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let bytes: [u8; 12] = rng.gen();
    format!(
        "sc_{}",
        bytes
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect::<String>()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sx13_preview_shows_current_and_new_value() {
        let mut scc = SystemControlCenter::new();
        scc.seed_state("net.ipv4.ip_forward", "0");
        let p = scc.preview(
            ControlCategory::KernelSettings,
            "net.ipv4.ip_forward",
            Some("1"),
            "Enable IP forwarding",
            RiskLevel::High,
            AdminScope::Admin,
        );
        assert_eq!(p.current_value.as_deref(), Some("0"));
        assert_eq!(p.new_value.as_deref(), Some("1"));
        assert_eq!(p.risk, RiskLevel::High);
        assert_eq!(p.admin, AdminScope::Admin);
    }

    #[test]
    fn sx13_apply_updates_state_and_records_operation() {
        let mut scc = SystemControlCenter::new();
        scc.seed_state("firewall.default_policy", "accept");
        let p = scc.preview(
            ControlCategory::Firewall,
            "firewall.default_policy",
            Some("drop"),
            "Set default firewall policy to drop",
            RiskLevel::High,
            AdminScope::Admin,
        );
        let (id, result) = scc.apply("admin", p);
        assert!(result.success);
        assert!(result.revert_available);
        assert_eq!(scc.current_value("firewall.default_policy"), Some("drop"));
        assert_eq!(scc.history().len(), 1);
        assert_eq!(scc.history()[0].id, id);
    }

    #[test]
    fn sx13_revert_restores_previous_value() {
        let mut scc = SystemControlCenter::new();
        scc.seed_state("service.sshd.enabled", "true");
        let p = scc.preview(
            ControlCategory::Services,
            "service.sshd.enabled",
            Some("false"),
            "Disable SSH daemon",
            RiskLevel::Medium,
            AdminScope::Admin,
        );
        let (id, _) = scc.apply("admin", p);
        assert_eq!(scc.current_value("service.sshd.enabled"), Some("false"));
        let revert = scc.revert(&id).unwrap();
        assert!(revert.success);
        assert!(!revert.revert_available);
        assert_eq!(scc.current_value("service.sshd.enabled"), Some("true"));
        assert!(scc.history()[0].reverted);
    }

    #[test]
    fn sx13_revert_nonexistent_returns_error() {
        let mut scc = SystemControlCenter::new();
        assert!(scc.revert("nonexistent").is_err());
    }

    #[test]
    fn sx13_double_revert_fails() {
        let mut scc = SystemControlCenter::new();
        scc.seed_state("disk.mount_opts", "defaults");
        let p = scc.preview(
            ControlCategory::Disks,
            "disk.mount_opts",
            Some("noatime"),
            "Add noatime mount option",
            RiskLevel::Medium,
            AdminScope::Admin,
        );
        let (id, _) = scc.apply("admin", p);
        scc.revert(&id).unwrap();
        assert!(scc.revert(&id).is_err());
    }

    #[test]
    fn sx13_preview_new_key_has_no_current_value() {
        let scc = SystemControlCenter::new();
        let p = scc.preview(
            ControlCategory::Logs,
            "journal.max_size",
            Some("500M"),
            "Set journal max size",
            RiskLevel::Low,
            AdminScope::User,
        );
        assert!(p.current_value.is_none());
        assert_eq!(p.new_value.as_deref(), Some("500M"));
        assert_eq!(p.risk, RiskLevel::Low);
    }

    #[test]
    fn sx13_multiple_operations_tracked_in_history() {
        let mut scc = SystemControlCenter::new();
        scc.seed_state("k1", "a");
        scc.seed_state("k2", "b");
        let p1 = scc.preview(
            ControlCategory::KernelSettings,
            "k1",
            Some("x"),
            "Change k1",
            RiskLevel::Low,
            AdminScope::User,
        );
        let p2 = scc.preview(
            ControlCategory::Services,
            "k2",
            Some("y"),
            "Change k2",
            RiskLevel::Medium,
            AdminScope::Admin,
        );
        scc.apply("user1", p1);
        scc.apply("admin1", p2);
        assert_eq!(scc.history().len(), 2);
        assert_eq!(scc.history()[0].actor, "user1");
        assert_eq!(scc.history()[1].actor, "admin1");
    }

    #[test]
    fn sx13_delete_value_removes_from_state() {
        let mut scc = SystemControlCenter::new();
        scc.seed_state("temp.setting", "exists");
        let p = scc.preview(
            ControlCategory::KernelSettings,
            "temp.setting",
            None,
            "Remove temporary setting",
            RiskLevel::Low,
            AdminScope::User,
        );
        scc.apply("user", p);
        assert!(scc.current_value("temp.setting").is_none());
    }
}
