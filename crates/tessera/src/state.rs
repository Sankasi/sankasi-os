//! TS27: Arrangement state as named versioned records + dock manifest migration table.
//!
//! Each contributor to the arrangement (workspace order, per-display tiling, stage, mode
//! preferences, focus history) exposes its state as a **named versioned record**. The name
//! identifies the contributor; the version is a monotonic counter bumped on every write.
//! Persisted state is serialisable; diagnostic state is human-readable but not persisted.
//!
//! The dock manifest migration is modelled as a data table keyed by `(app_id, display)` with
//! a schema version so old manifests can be upgraded without data loss.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A named, versioned record of arrangement state from one contributor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VersionedRecord {
    /// Contributor name (e.g. "workspace-order", "display-eDP-1", "focus-history").
    pub name: String,
    /// Monotonic version counter; starts at 1 for the first write.
    pub version: u64,
    /// The persistable payload — opaque to Tessera, interpreted by the contributor.
    pub data: serde_json::Value,
}

impl VersionedRecord {
    /// Create a new record at version 1.
    pub fn new(name: impl Into<String>, data: serde_json::Value) -> Self {
        Self {
            name: name.into(),
            version: 1,
            data,
        }
    }

    /// Produce the next version of this record with updated data.
    pub fn bump(&self, data: serde_json::Value) -> Self {
        Self {
            name: self.name.clone(),
            version: self.version + 1,
            data,
        }
    }

    /// Whether this record is newer than `other` (same name required).
    pub fn is_newer_than(&self, other: &Self) -> bool {
        self.name == other.name && self.version > other.version
    }
}

/// Diagnostic snapshot of a contributor's state — not persisted, used for debugging.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiagnosticState {
    /// Contributor name matching the corresponding [`VersionedRecord`].
    pub name: String,
    /// Human-readable summary of current state.
    pub summary: String,
    /// Optional structured details for programmatic inspection.
    pub details: Option<serde_json::Value>,
}

/// Schema version for the dock manifest migration table.
pub const DOCK_MANIFEST_SCHEMA_VERSION: u32 = 1;

/// A single row in the dock manifest migration table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DockManifestEntry {
    /// Application identifier (desktop file id or equivalent).
    pub app_id: String,
    /// Display connector name this entry applies to ("*" for all displays).
    pub display: String,
    /// Pinned position index (0-based); None means unpinned / auto-placed.
    pub pinned_position: Option<u32>,
    /// Whether this entry was migrated from a legacy format.
    pub migrated: bool,
}

/// The dock manifest migration table: keyed by `(app_id, display)`, versioned as a whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DockManifestTable {
    /// Schema version for forward-compatible migration.
    pub schema_version: u32,
    /// Entries indexed by `"app_id\0display"` composite key.
    pub entries: BTreeMap<String, DockManifestEntry>,
}

impl DockManifestTable {
    /// Create an empty table at the current schema version.
    pub fn new() -> Self {
        Self {
            schema_version: DOCK_MANIFEST_SCHEMA_VERSION,
            entries: BTreeMap::new(),
        }
    }

    /// Composite key for indexing.
    fn key(app_id: &str, display: &str) -> String {
        format!("{app_id}\0{display}")
    }

    /// Insert or update an entry.
    pub fn upsert(&mut self, entry: DockManifestEntry) {
        let k = Self::key(&entry.app_id, &entry.display);
        self.entries.insert(k, entry);
    }

    /// Look up an entry by app and display.
    pub fn get(&self, app_id: &str, display: &str) -> Option<&DockManifestEntry> {
        self.entries.get(&Self::key(app_id, display))
    }

    /// Remove an entry. Returns true if it existed.
    pub fn remove(&mut self, app_id: &str, display: &str) -> bool {
        self.entries.remove(&Self::key(app_id, display)).is_some()
    }

    /// Migrate a legacy entry list into this table, marking each row as migrated.
    pub fn migrate_from_legacy(legacy: Vec<DockManifestEntry>) -> Self {
        let mut table = Self::new();
        for mut entry in legacy {
            entry.migrated = true;
            table.upsert(entry);
        }
        table
    }

    /// Number of entries in the table.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the table is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl Default for DockManifestTable {
    fn default() -> Self {
        Self::new()
    }
}

/// Well-known record names for built-in contributors.
pub mod record_names {
    pub const WORKSPACE_ORDER: &str = "workspace-order";
    pub const FOCUS_HISTORY: &str = "focus-history";
    pub const MODE_PREFS: &str = "mode-prefs";
    pub const STAGE: &str = "stage";

    /// Per-display arrangement record name derived from the connector.
    pub fn display_arrangement(connector: &str) -> String {
        format!("display-{connector}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ts27_versioned_record_bump_increments_version() {
        let r1 = VersionedRecord::new("workspace-order", json!([1, 2, 3]));
        assert_eq!(r1.version, 1);
        let r2 = r1.bump(json!([1, 2, 3, 4]));
        assert_eq!(r2.version, 2);
        assert_eq!(r2.name, "workspace-order");
        assert_eq!(r2.data, json!([1, 2, 3, 4]));
    }

    #[test]
    fn ts27_versioned_record_is_newer_requires_same_name() {
        let a = VersionedRecord::new("a", json!(1));
        let b_v2 = VersionedRecord::new("b", json!(1)).bump(json!(2));
        // Different names: never newer even if version is higher.
        assert!(!b_v2.is_newer_than(&a));
        let a_v2 = a.bump(json!(2));
        assert!(a_v2.is_newer_than(&a));
        assert!(!a.is_newer_than(&a_v2));
    }

    #[test]
    fn ts27_dock_manifest_upsert_and_get() {
        let mut table = DockManifestTable::new();
        assert!(table.is_empty());
        table.upsert(DockManifestEntry {
            app_id: "firefox.desktop".into(),
            display: "*".into(),
            pinned_position: Some(0),
            migrated: false,
        });
        assert_eq!(table.len(), 1);
        let e = table.get("firefox.desktop", "*").unwrap();
        assert_eq!(e.pinned_position, Some(0));
        assert!(!e.migrated);
    }

    #[test]
    fn ts27_dock_manifest_remove() {
        let mut table = DockManifestTable::new();
        table.upsert(DockManifestEntry {
            app_id: "term.desktop".into(),
            display: "eDP-1".into(),
            pinned_position: None,
            migrated: false,
        });
        assert!(table.remove("term.desktop", "eDP-1"));
        assert!(table.is_empty());
        assert!(!table.remove("term.desktop", "eDP-1"));
    }

    #[test]
    fn ts27_dock_manifest_migrate_marks_entries() {
        let legacy = vec![
            DockManifestEntry {
                app_id: "a.desktop".into(),
                display: "*".into(),
                pinned_position: Some(0),
                migrated: false,
            },
            DockManifestEntry {
                app_id: "b.desktop".into(),
                display: "HDMI-A-1".into(),
                pinned_position: Some(1),
                migrated: false,
            },
        ];
        let table = DockManifestTable::migrate_from_legacy(legacy);
        assert_eq!(table.schema_version, DOCK_MANIFEST_SCHEMA_VERSION);
        assert_eq!(table.len(), 2);
        assert!(table.get("a.desktop", "*").unwrap().migrated);
        assert!(table.get("b.desktop", "HDMI-A-1").unwrap().migrated);
    }

    #[test]
    fn ts27_display_arrangement_record_name() {
        assert_eq!(record_names::display_arrangement("eDP-1"), "display-eDP-1");
        assert_eq!(
            record_names::display_arrangement("HDMI-A-1"),
            "display-HDMI-A-1"
        );
    }

    #[test]
    fn ts27_versioned_record_serialises_roundtrip() {
        let r = VersionedRecord::new("focus-history", json!({"last": 42, "stack": [41, 42]}));
        let json_str = serde_json::to_string(&r).unwrap();
        let r2: VersionedRecord = serde_json::from_str(&json_str).unwrap();
        assert_eq!(r, r2);
    }

    #[test]
    fn ts27_dock_manifest_table_serialises_roundtrip() {
        let mut table = DockManifestTable::new();
        table.upsert(DockManifestEntry {
            app_id: "x.desktop".into(),
            display: "*".into(),
            pinned_position: Some(2),
            migrated: true,
        });
        let json_str = serde_json::to_string(&table).unwrap();
        let table2: DockManifestTable = serde_json::from_str(&json_str).unwrap();
        assert_eq!(table, table2);
    }
}
