//! SX9: Safe change transaction for the Settings app.
//!
//! A safe transaction wraps a settings mutation in a lifecycle:
//! inspect → explain → stage → approve → apply → verify → (revert | commit).
//! Network and display changes carry an automatic timed revert so a bad
//! change never locks the user out. Every step is audited.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

use crate::Result;

/// The lifecycle state of a safe transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TxState {
    /// Created but not yet staged.
    Inspected,
    /// Staged: the before/after values are captured and explained.
    Staged,
    /// Approved by the user (or auto-approved for low-risk changes).
    Approved,
    /// Applied to the system; awaiting verification.
    Applied,
    /// Verified successful; the transaction is committed.
    Committed,
    /// Reverted (manually or by timer).
    Reverted,
    /// Verification failed; automatically reverted.
    Failed,
}

/// Which category of change this transaction covers. Determines whether
/// timed automatic revert is enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeCategory {
    /// Network changes (Wi-Fi, DNS, proxy, firewall rules). Auto-revert after timeout.
    Network,
    /// Display changes (resolution, scale, output config). Auto-revert after timeout.
    Display,
    /// All other settings. No automatic revert.
    General,
}

/// A safe change transaction.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SafeTransaction {
    pub id: String,
    pub state: TxState,
    pub category: ChangeCategory,
    pub actor: String,
    pub key: String,
    pub description: String,
    pub before: Option<serde_json::Value>,
    pub after: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// If set, the transaction will auto-revert after this deadline.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revert_deadline: Option<DateTime<Utc>>,
    /// Audit log entries generated during this transaction's lifecycle.
    pub audit_ids: Vec<String>,
}

/// Configuration for timed automatic revert.
#[derive(Debug, Clone)]
pub struct RevertPolicy {
    /// How long after apply before automatic revert kicks in.
    pub network_timeout: Duration,
    pub display_timeout: Duration,
}

impl Default for RevertPolicy {
    fn default() -> Self {
        Self {
            network_timeout: Duration::seconds(30),
            display_timeout: Duration::seconds(15),
        }
    }
}

/// Manages safe transactions with persistence and timed revert support.
pub struct SafeTransactionStore {
    path: PathBuf,
    policy: RevertPolicy,
}

impl SafeTransactionStore {
    pub fn open(path: impl Into<PathBuf>, policy: RevertPolicy) -> Result<Self> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Ok(Self { path, policy })
    }

    /// Create a new transaction in the Inspected state.
    pub fn create(
        &self,
        actor: &str,
        category: ChangeCategory,
        key: &str,
        description: &str,
        before: Option<serde_json::Value>,
        after: Option<serde_json::Value>,
    ) -> Result<String> {
        let tx = SafeTransaction {
            id: generate_tx_id(),
            state: TxState::Inspected,
            category,
            actor: actor.to_string(),
            key: key.to_string(),
            description: description.to_string(),
            before,
            after,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            revert_deadline: None,
            audit_ids: Vec::new(),
        };
        self.save(&tx)?;
        Ok(tx.id)
    }

    /// Move a transaction to the Staged state (values captured, explanation ready).
    pub fn stage(&self, tx_id: &str) -> Result<SafeTransaction> {
        let mut tx = self.load(tx_id)?;
        require_state(&tx, &[TxState::Inspected])?;
        tx.state = TxState::Staged;
        tx.updated_at = Utc::now();
        self.save(&tx)?;
        Ok(tx)
    }

    /// Approve a staged transaction.
    pub fn approve(&self, tx_id: &str) -> Result<SafeTransaction> {
        let mut tx = self.load(tx_id)?;
        require_state(&tx, &[TxState::Staged])?;
        tx.state = TxState::Approved;
        tx.updated_at = Utc::now();
        self.save(&tx)?;
        Ok(tx)
    }

    /// Apply an approved transaction. Sets the revert deadline for network/display changes.
    pub fn apply(&self, tx_id: &str) -> Result<SafeTransaction> {
        let mut tx = self.load(tx_id)?;
        require_state(&tx, &[TxState::Approved])?;
        tx.state = TxState::Applied;
        tx.updated_at = Utc::now();
        // Set timed revert deadline for risky categories.
        match tx.category {
            ChangeCategory::Network => {
                tx.revert_deadline = Some(Utc::now() + self.policy.network_timeout);
            }
            ChangeCategory::Display => {
                tx.revert_deadline = Some(Utc::now() + self.policy.display_timeout);
            }
            ChangeCategory::General => {}
        }
        self.save(&tx)?;
        Ok(tx)
    }

    /// Verify a successfully applied transaction, committing it.
    pub fn verify(&self, tx_id: &str) -> Result<SafeTransaction> {
        let mut tx = self.load(tx_id)?;
        require_state(&tx, &[TxState::Applied])?;
        tx.state = TxState::Committed;
        tx.revert_deadline = None; // no longer needs revert
        tx.updated_at = Utc::now();
        self.save(&tx)?;
        Ok(tx)
    }

    /// Revert a transaction (manual or timed). Allowed from Applied or Failed states.
    pub fn revert(&self, tx_id: &str) -> Result<SafeTransaction> {
        let mut tx = self.load(tx_id)?;
        require_state(&tx, &[TxState::Applied, TxState::Failed])?;
        tx.state = TxState::Reverted;
        tx.revert_deadline = None;
        tx.updated_at = Utc::now();
        self.save(&tx)?;
        Ok(tx)
    }

    /// Mark a transaction as failed (verification detected a problem).
    pub fn fail(&self, tx_id: &str) -> Result<SafeTransaction> {
        let mut tx = self.load(tx_id)?;
        require_state(&tx, &[TxState::Applied])?;
        tx.state = TxState::Failed;
        tx.updated_at = Utc::now();
        self.save(&tx)?;
        Ok(tx)
    }

    /// Check all applied transactions for expired revert deadlines.
    /// Returns the IDs of transactions that need reverting.
    pub fn expired_transactions(&self) -> Result<Vec<String>> {
        let now = Utc::now();
        let all = self.all()?;
        Ok(all
            .iter()
            .filter(|tx| {
                tx.state == TxState::Applied && tx.revert_deadline.is_some_and(|d| now >= d)
            })
            .map(|tx| tx.id.clone())
            .collect())
    }

    /// Load a single transaction by ID.
    pub fn load(&self, tx_id: &str) -> Result<SafeTransaction> {
        let all = self.all()?;
        all.into_iter().find(|tx| tx.id == tx_id).ok_or_else(|| {
            crate::DesktopActionsError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("transaction {tx_id} not found"),
            ))
        })
    }

    /// List all transactions, newest first.
    pub fn all(&self) -> Result<Vec<SafeTransaction>> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        let file = File::open(&self.path)?;
        let reader = BufReader::new(file);
        let mut txs = Vec::new();
        for line in reader.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<SafeTransaction>(&line) {
                Ok(tx) => txs.push(tx),
                Err(_) => continue,
            }
        }
        txs.sort_by_key(|tx| std::cmp::Reverse(tx.created_at));
        Ok(txs)
    }

    fn save(&self, tx: &SafeTransaction) -> Result<()> {
        // Read existing, replace the matching entry, append if new.
        let mut txs = self.all()?;
        if let Some(pos) = txs.iter().position(|t| t.id == tx.id) {
            txs[pos] = tx.clone();
        } else {
            txs.push(tx.clone());
        }
        let mut file = File::create(&self.path)?;
        for t in &txs {
            writeln!(file, "{}", serde_json::to_string(t)?)?;
        }
        Ok(())
    }
}

fn require_state(tx: &SafeTransaction, allowed: &[TxState]) -> Result<()> {
    if allowed.contains(&tx.state) {
        return Ok(());
    }
    Err(crate::DesktopActionsError::Io(std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        format!(
            "transaction {} is in state {:?}, expected one of {:?}",
            tx.id, tx.state, allowed
        ),
    )))
}

fn generate_tx_id() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let bytes: [u8; 12] = rng.gen();
    format!(
        "tx_{}",
        bytes
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect::<String>()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn test_store() -> (SafeTransactionStore, TempDir) {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("transactions.jsonl");
        let store = SafeTransactionStore::open(&path, RevertPolicy::default()).unwrap();
        (store, dir)
    }

    #[test]
    fn sx9_full_lifecycle_inspect_to_commit() {
        let (store, _dir) = test_store();
        let id = store
            .create(
                "user",
                ChangeCategory::General,
                "theme.name",
                "Change theme",
                Some("light".into()),
                Some("dark".into()),
            )
            .unwrap();
        let tx = store.stage(&id).unwrap();
        assert_eq!(tx.state, TxState::Staged);
        let tx = store.approve(&id).unwrap();
        assert_eq!(tx.state, TxState::Approved);
        let tx = store.apply(&id).unwrap();
        assert_eq!(tx.state, TxState::Applied);
        assert!(tx.revert_deadline.is_none()); // General has no deadline
        let tx = store.verify(&id).unwrap();
        assert_eq!(tx.state, TxState::Committed);
    }

    #[test]
    fn sx9_network_change_sets_revert_deadline() {
        let (store, _dir) = test_store();
        let id = store
            .create(
                "user",
                ChangeCategory::Network,
                "network.wifi.ssid",
                "Switch Wi-Fi",
                Some("old".into()),
                Some("new".into()),
            )
            .unwrap();
        store.stage(&id).unwrap();
        store.approve(&id).unwrap();
        let tx = store.apply(&id).unwrap();
        assert_eq!(tx.state, TxState::Applied);
        assert!(tx.revert_deadline.is_some());
        let deadline = tx.revert_deadline.unwrap();
        assert!(deadline > Utc::now());
    }

    #[test]
    fn sx9_display_change_sets_revert_deadline() {
        let (store, _dir) = test_store();
        let id = store
            .create(
                "user",
                ChangeCategory::Display,
                "display.scale",
                "Change scale",
                Some(1.0.into()),
                Some(1.5.into()),
            )
            .unwrap();
        store.stage(&id).unwrap();
        store.approve(&id).unwrap();
        let tx = store.apply(&id).unwrap();
        assert!(tx.revert_deadline.is_some());
    }

    #[test]
    fn sx9_revert_from_applied() {
        let (store, _dir) = test_store();
        let id = store
            .create(
                "user",
                ChangeCategory::General,
                "x",
                "test",
                None,
                Some(1.into()),
            )
            .unwrap();
        store.stage(&id).unwrap();
        store.approve(&id).unwrap();
        store.apply(&id).unwrap();
        let tx = store.revert(&id).unwrap();
        assert_eq!(tx.state, TxState::Reverted);
    }

    #[test]
    fn sx9_invalid_state_transition_fails() {
        let (store, _dir) = test_store();
        let id = store
            .create(
                "user",
                ChangeCategory::General,
                "x",
                "test",
                None,
                Some(1.into()),
            )
            .unwrap();
        // Cannot approve without staging first.
        let result = store.approve(&id);
        assert!(result.is_err());
    }

    #[test]
    fn sx9_expired_transactions_detected() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("transactions.jsonl");
        // Use a zero-second timeout so the deadline is already past.
        let policy = RevertPolicy {
            network_timeout: Duration::seconds(0),
            display_timeout: Duration::seconds(0),
        };
        let store = SafeTransactionStore::open(&path, policy).unwrap();
        let id = store
            .create(
                "user",
                ChangeCategory::Network,
                "net.x",
                "test",
                None,
                Some(1.into()),
            )
            .unwrap();
        store.stage(&id).unwrap();
        store.approve(&id).unwrap();
        store.apply(&id).unwrap();
        // Sleep briefly to ensure deadline passes.
        std::thread::sleep(std::time::Duration::from_millis(50));
        let expired = store.expired_transactions().unwrap();
        assert_eq!(expired.len(), 1);
        assert_eq!(expired[0], id);
    }

    #[test]
    fn sx9_fail_and_revert() {
        let (store, _dir) = test_store();
        let id = store
            .create(
                "user",
                ChangeCategory::General,
                "x",
                "test",
                None,
                Some(1.into()),
            )
            .unwrap();
        store.stage(&id).unwrap();
        store.approve(&id).unwrap();
        store.apply(&id).unwrap();
        let tx = store.fail(&id).unwrap();
        assert_eq!(tx.state, TxState::Failed);
        let tx = store.revert(&id).unwrap();
        assert_eq!(tx.state, TxState::Reverted);
    }

    #[test]
    fn sx9_verify_clears_revert_deadline() {
        let (store, _dir) = test_store();
        let id = store
            .create(
                "user",
                ChangeCategory::Network,
                "net.x",
                "test",
                None,
                Some(1.into()),
            )
            .unwrap();
        store.stage(&id).unwrap();
        store.approve(&id).unwrap();
        store.apply(&id).unwrap();
        let tx = store.verify(&id).unwrap();
        assert_eq!(tx.state, TxState::Committed);
        assert!(tx.revert_deadline.is_none());
    }
}
