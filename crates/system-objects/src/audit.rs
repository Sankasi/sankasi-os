//! Append-only audit log for system object operations (row 690 §5, §6).
//!
//! Every object read, write and action is recorded as an [`AuditEntry`] with
//! immutable fields: timestamp, actor, operation, target, outcome and optional
//! correlation ID. The log is append-only; entries are never modified or deleted.
//!
//! # Performance
//!
//! The spec targets < 1 ms p99 write latency. This implementation uses an
//! in-memory ring buffer with configurable capacity. A production deployment
//! would back this with a memory-mapped file or journald integration.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;

/// The kind of operation being audited.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditOperation {
    /// Reading a single object.
    Get,
    /// Listing objects with filters.
    List,
    /// Invoking an action on an object.
    Action,
    /// Permission check (for security auditing).
    PermissionCheck,
}

/// The outcome of an audited operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditOutcome {
    /// Operation succeeded.
    Success,
    /// Operation was denied by the permission system.
    Denied { reason: String },
    /// Operation required user confirmation.
    ConfirmationRequired { reason: String },
    /// Operation failed due to an error.
    Error { message: String },
}

impl AuditOutcome {
    pub fn is_success(&self) -> bool {
        matches!(self, Self::Success)
    }
}

/// A single immutable audit log entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    /// Unique audit record ID (matches `ObjectEvent.audit_id` for mutations).
    pub id: String,
    /// When the operation occurred.
    pub timestamp: DateTime<Utc>,
    /// Who performed the operation (user UID, agent ID, service name).
    pub actor: String,
    /// What operation was performed.
    pub operation: AuditOperation,
    /// The object type targeted (e.g. `"Window"`, `"Setting"`).
    pub object_type: String,
    /// The object ID targeted (empty for list operations).
    pub object_id: String,
    /// For actions, the action name invoked.
    pub action_name: Option<String>,
    /// Outcome of the operation.
    pub outcome: AuditOutcome,
    /// Optional correlation ID linking related operations across services.
    pub correlation_id: Option<String>,
}

impl AuditEntry {
    /// Create a new audit entry with a fresh ID and current timestamp.
    pub fn new(
        actor: impl Into<String>,
        operation: AuditOperation,
        object_type: impl Into<String>,
        object_id: impl Into<String>,
        outcome: AuditOutcome,
    ) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            timestamp: Utc::now(),
            actor: actor.into(),
            operation,
            object_type: object_type.into(),
            object_id: object_id.into(),
            action_name: None,
            outcome,
            correlation_id: None,
        }
    }

    /// Set the action name (builder pattern).
    pub fn with_action(mut self, action: impl Into<String>) -> Self {
        self.action_name = Some(action.into());
        self
    }

    /// Set the correlation ID (builder pattern).
    pub fn with_correlation(mut self, id: impl Into<String>) -> Self {
        self.correlation_id = Some(id.into());
        self
    }
}

/// Thread-safe, append-only audit log with bounded capacity.
///
/// When the buffer is full, the oldest entries are evicted (ring buffer
/// semantics). A production implementation would persist to disk before
/// eviction; this first-slice version keeps everything in memory.
#[derive(Clone)]
pub struct AuditLog {
    entries: Arc<RwLock<VecDeque<AuditEntry>>>,
    capacity: usize,
}

impl AuditLog {
    /// Create an audit log with the given maximum capacity.
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "audit log capacity must be positive");
        Self {
            entries: Arc::new(RwLock::new(VecDeque::with_capacity(capacity))),
            capacity,
        }
    }

    /// Create an audit log with default capacity (10,000 entries).
    pub fn default_capacity() -> Self {
        Self::new(10_000)
    }

    /// Append an entry to the audit log.
    ///
    /// If the buffer is at capacity, the oldest entry is evicted.
    /// Returns the audit entry's ID for correlation with events.
    pub async fn append(&self, entry: AuditEntry) -> String {
        let id = entry.id.clone();
        let mut buf = self.entries.write().await;
        if buf.len() >= self.capacity {
            buf.pop_front();
        }
        buf.push_back(entry);
        id
    }

    /// Query audit entries matching the given filter.
    pub async fn query(&self, filter: &AuditFilter) -> Vec<AuditEntry> {
        let buf = self.entries.read().await;
        let iter = buf.iter().filter(|e| filter.matches(e)).cloned();
        match filter.limit {
            Some(n) => iter.take(n).collect(),
            None => iter.collect(),
        }
    }

    /// Return the number of entries currently in the log.
    pub async fn len(&self) -> usize {
        self.entries.read().await.len()
    }

    /// Return true if the log is empty.
    pub async fn is_empty(&self) -> bool {
        self.entries.read().await.is_empty()
    }

    /// Return the configured capacity.
    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

impl Default for AuditLog {
    fn default() -> Self {
        Self::default_capacity()
    }
}

/// Filter criteria for querying the audit log.
#[derive(Debug, Clone, Default)]
pub struct AuditFilter {
    /// Match entries by actor (exact match).
    pub actor: Option<String>,
    /// Match entries by object type (exact match).
    pub object_type: Option<String>,
    /// Match entries by object ID (exact match).
    pub object_id: Option<String>,
    /// Match entries by operation type.
    pub operation: Option<AuditOperation>,
    /// Only return entries after this timestamp.
    pub since: Option<DateTime<Utc>>,
    /// Maximum number of entries to return.
    pub limit: Option<usize>,
}

impl AuditFilter {
    /// Create an empty filter that matches all entries.
    pub fn new() -> Self {
        Self::default()
    }

    /// Filter by actor.
    pub fn by_actor(mut self, actor: impl Into<String>) -> Self {
        self.actor = Some(actor.into());
        self
    }

    /// Filter by object type.
    pub fn by_object_type(mut self, object_type: impl Into<String>) -> Self {
        self.object_type = Some(object_type.into());
        self
    }

    /// Filter by object ID.
    pub fn by_object_id(mut self, object_id: impl Into<String>) -> Self {
        self.object_id = Some(object_id.into());
        self
    }

    /// Filter by operation type.
    pub fn by_operation(mut self, op: AuditOperation) -> Self {
        self.operation = Some(op);
        self
    }

    /// Only entries after this timestamp.
    pub fn since(mut self, ts: DateTime<Utc>) -> Self {
        self.since = Some(ts);
        self
    }

    /// Limit results.
    pub fn limit(mut self, n: usize) -> Self {
        self.limit = Some(n);
        self
    }

    fn matches(&self, entry: &AuditEntry) -> bool {
        if let Some(ref actor) = self.actor {
            if &entry.actor != actor {
                return false;
            }
        }
        if let Some(ref ot) = self.object_type {
            if &entry.object_type != ot {
                return false;
            }
        }
        if let Some(ref oid) = self.object_id {
            if &entry.object_id != oid {
                return false;
            }
        }
        if let Some(op) = self.operation {
            if entry.operation != op {
                return false;
            }
        }
        if let Some(since) = self.since {
            if entry.timestamp < since {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn append_and_query_by_actor() {
        let log = AuditLog::new(100);
        log.append(AuditEntry::new(
            "agent:assistant",
            AuditOperation::Get,
            "Window",
            "win-1",
            AuditOutcome::Success,
        ))
        .await;
        log.append(AuditEntry::new(
            "user:alice",
            AuditOperation::List,
            "Setting",
            "",
            AuditOutcome::Success,
        ))
        .await;

        let results = log.query(&AuditFilter::new().by_actor("agent:assistant")).await;
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].actor, "agent:assistant");
    }

    #[tokio::test]
    async fn append_and_query_by_object_type() {
        let log = AuditLog::new(100);
        log.append(AuditEntry::new(
            "agent:assistant",
            AuditOperation::Get,
            "Window",
            "win-1",
            AuditOutcome::Success,
        ))
        .await;
        log.append(
            AuditEntry::new(
                "agent:assistant",
                AuditOperation::Action,
                "App",
                "browser",
                AuditOutcome::Success,
            )
            .with_action("launch"),
        )
        .await;

        let results = log
            .query(&AuditFilter::new().by_object_type("Window"))
            .await;
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].object_type, "Window");
    }

    #[tokio::test]
    async fn ring_buffer_evicts_oldest() {
        let log = AuditLog::new(3);
        for i in 0..5 {
            log.append(AuditEntry::new(
                "test",
                AuditOperation::Get,
                "Window",
                format!("win-{}", i),
                AuditOutcome::Success,
            ))
            .await;
        }
        assert_eq!(log.len().await, 3);
        // Oldest two (win-0, win-1) should be evicted.
        let all = log.query(&AuditFilter::new()).await;
        assert_eq!(all[0].object_id, "win-2");
        assert_eq!(all[1].object_id, "win-3");
        assert_eq!(all[2].object_id, "win-4");
    }

    #[tokio::test]
    async fn query_with_limit() {
        let log = AuditLog::new(100);
        for i in 0..10 {
            log.append(AuditEntry::new(
                "test",
                AuditOperation::Get,
                "Window",
                format!("win-{}", i),
                AuditOutcome::Success,
            ))
            .await;
        }
        let results = log.query(&AuditFilter::new().limit(3)).await;
        assert_eq!(results.len(), 3);
    }

    #[tokio::test]
    async fn denied_outcome_recorded() {
        let log = AuditLog::new(100);
        log.append(AuditEntry::new(
            "agent:rogue",
            AuditOperation::Action,
            "Setting",
            "system.secret",
            AuditOutcome::Denied {
                reason: "no matching token or policy grant".into(),
            },
        ))
        .await;

        let results = log.query(&AuditFilter::new().by_actor("agent:rogue")).await;
        assert_eq!(results.len(), 1);
        assert!(!results[0].outcome.is_success());
        match &results[0].outcome {
            AuditOutcome::Denied { reason } => assert!(reason.contains("no matching")),
            _ => panic!("expected Denied outcome"),
        }
    }

    #[tokio::test]
    async fn action_entry_carries_action_name() {
        let log = AuditLog::new(100);
        let entry = AuditEntry::new(
            "user:bob",
            AuditOperation::Action,
            "Window",
            "win-1",
            AuditOutcome::Success,
        )
        .with_action("close")
        .with_correlation("corr-xyz");
        log.append(entry).await;

        let results = log.query(&AuditFilter::new()).await;
        assert_eq!(results[0].action_name.as_deref(), Some("close"));
        assert_eq!(results[0].correlation_id.as_deref(), Some("corr-xyz"));
    }

    #[tokio::test]
    async fn query_by_operation_type() {
        let log = AuditLog::new(100);
        log.append(AuditEntry::new(
            "test",
            AuditOperation::Get,
            "Window",
            "win-1",
            AuditOutcome::Success,
        ))
        .await;
        log.append(AuditEntry::new(
            "test",
            AuditOperation::PermissionCheck,
            "Window",
            "win-1",
            AuditOutcome::Success,
        ))
        .await;

        let gets = log
            .query(&AuditFilter::new().by_operation(AuditOperation::Get))
            .await;
        assert_eq!(gets.len(), 1);

        let perms = log
            .query(&AuditFilter::new().by_operation(AuditOperation::PermissionCheck))
            .await;
        assert_eq!(perms.len(), 1);
    }

    #[tokio::test]
    async fn empty_log_queries_return_empty() {
        let log = AuditLog::new(100);
        assert!(log.is_empty().await);
        let results = log.query(&AuditFilter::new()).await;
        assert!(results.is_empty());
    }

    // --- Additional coverage for uncovered pub fn paths ---

    #[tokio::test]
    async fn default_capacity_creates_log_with_10000() {
        let log = AuditLog::default_capacity();
        assert_eq!(log.capacity(), 10_000);
    }

    #[tokio::test]
    async fn default_impl_matches_default_capacity() {
        let log: AuditLog = Default::default();
        assert_eq!(log.capacity(), 10_000);
        assert!(log.is_empty().await);
    }

    #[tokio::test]
    async fn audit_entry_builder_chaining() {
        let entry = AuditEntry::new(
            "actor",
            AuditOperation::Action,
            "Window",
            "win-1",
            AuditOutcome::Success,
        )
        .with_action("focus")
        .with_correlation("corr-123");
        assert_eq!(entry.action_name.as_deref(), Some("focus"));
        assert_eq!(entry.correlation_id.as_deref(), Some("corr-123"));
        assert_eq!(entry.actor, "actor");
        assert_eq!(entry.operation, AuditOperation::Action);
    }

    #[tokio::test]
    async fn audit_entry_serialization_roundtrip() {
        let entry = AuditEntry::new(
            "agent:test",
            AuditOperation::Get,
            "Setting",
            "theme",
            AuditOutcome::Success,
        )
        .with_action("read")
        .with_correlation("c-1");
        let json = serde_json::to_string(&entry).expect("serialize");
        let back: AuditEntry = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.actor, "agent:test");
        assert_eq!(back.operation, AuditOperation::Get);
        assert_eq!(back.object_type, "Setting");
        assert_eq!(back.action_name.as_deref(), Some("read"));
        assert_eq!(back.correlation_id.as_deref(), Some("c-1"));
    }

    #[tokio::test]
    async fn audit_outcome_is_success_for_all_variants() {
        assert!(AuditOutcome::Success.is_success());
        assert!(!AuditOutcome::Denied { reason: "r".into() }.is_success());
        assert!(!AuditOutcome::ConfirmationRequired { reason: "r".into() }.is_success());
        assert!(!AuditOutcome::Error { message: "m".into() }.is_success());
    }

    #[tokio::test]
    async fn audit_outcome_serialization_roundtrip() {
        for outcome in [
            AuditOutcome::Success,
            AuditOutcome::Denied { reason: "no access".into() },
            AuditOutcome::ConfirmationRequired { reason: "confirm".into() },
            AuditOutcome::Error { message: "fail".into() },
        ] {
            let json = serde_json::to_string(&outcome).expect("serialize");
            let back: AuditOutcome = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(back, outcome);
        }
    }

    #[tokio::test]
    async fn audit_operation_serialization_roundtrip() {
        for op in [
            AuditOperation::Get,
            AuditOperation::List,
            AuditOperation::Action,
            AuditOperation::PermissionCheck,
        ] {
            let json = serde_json::to_string(&op).expect("serialize");
            let back: AuditOperation = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(back, op);
        }
    }

    #[tokio::test]
    async fn audit_filter_builder_chaining() {
        let filter = AuditFilter::new()
            .by_actor("agent:x")
            .by_object_type("Window")
            .by_object_id("win-1")
            .by_operation(AuditOperation::Get)
            .limit(5);
        assert_eq!(filter.actor.as_deref(), Some("agent:x"));
        assert_eq!(filter.object_type.as_deref(), Some("Window"));
        assert_eq!(filter.object_id.as_deref(), Some("win-1"));
        assert_eq!(filter.operation, Some(AuditOperation::Get));
        assert_eq!(filter.limit, Some(5));
    }

    #[tokio::test]
    async fn audit_filter_combined_filters() {
        let log = AuditLog::new(100);
        log.append(AuditEntry::new("a", AuditOperation::Get, "Window", "w1", AuditOutcome::Success)).await;
        log.append(AuditEntry::new("a", AuditOperation::Action, "Window", "w1", AuditOutcome::Success)).await;
        log.append(AuditEntry::new("b", AuditOperation::Get, "Window", "w1", AuditOutcome::Success)).await;

        let filter = AuditFilter::new()
            .by_actor("a")
            .by_operation(AuditOperation::Get);
        let results = log.query(&filter).await;
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].actor, "a");
        assert_eq!(results[0].operation, AuditOperation::Get);
    }

    #[tokio::test]
    async fn audit_filter_since_excludes_older_entries() {
        let log = AuditLog::new(100);
        let entry1 = AuditEntry::new("a", AuditOperation::Get, "Window", "w1", AuditOutcome::Success);
        log.append(entry1).await;

        // Use a future timestamp so all existing entries are excluded
        let future = chrono::Utc::now() + chrono::Duration::hours(1);
        let filter = AuditFilter::new().since(future);
        let results = log.query(&filter).await;
        assert!(results.is_empty());
    }
}
