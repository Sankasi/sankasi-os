//! App (installed) and Setting object adapters backed by serializable state stores.
//!
//! These complete the first-slice set of four object types (Window, Workspace,
//! App, Setting) specified in row 690 §8. The App adapter reads from an app
//! registry snapshot; the Setting adapter reads from a settings schema store
//! snapshot. Both support filtered listing and action dispatch with audit events.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::error::ObjectError;
use crate::events::ObjectEvent;
use crate::traits::{ActionSpec, FieldDef, Object, QueryFilter};

// ---------------------------------------------------------------------------
// App registry snapshot
// ---------------------------------------------------------------------------

/// A serializable installed application entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppEntry {
    /// Application ID (desktop file basename without .desktop extension).
    pub id: String,
    /// Human-readable display name.
    pub name: String,
    /// Installed version string.
    pub version: String,
    /// Path to the .desktop file.
    pub desktop_file: String,
    /// Installation root directory.
    pub install_path: String,
    /// Whether the app is currently running (has at least one window).
    pub running: bool,
}

/// Thread-safe store for the installed app registry.
#[derive(Clone, Default)]
pub struct AppRegistryStore {
    inner: Arc<RwLock<Vec<AppEntry>>>,
}

impl AppRegistryStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn update(&self, apps: Vec<AppEntry>) {
        let mut guard = self.inner.write().await;
        *guard = apps;
    }

    pub async fn entries(&self) -> Vec<AppEntry> {
        let guard = self.inner.read().await;
        guard.clone()
    }
}

// ---------------------------------------------------------------------------
// Settings schema store snapshot
// ---------------------------------------------------------------------------

/// A serializable settings key-value entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingEntry {
    /// Schema key path (e.g. "appearance.dark_mode").
    pub key: String,
    /// Current value as JSON.
    pub value: Value,
    /// Reference to the schema definition.
    pub schema_ref: String,
    /// Source of the current value: "default", "user", or "policy".
    pub source: String,
}

/// Thread-safe store for the settings schema values.
#[derive(Clone, Default)]
pub struct SettingsStore {
    inner: Arc<RwLock<HashMap<String, SettingEntry>>>,
}

impl SettingsStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn update(&self, entries: Vec<SettingEntry>) {
        let mut map = HashMap::with_capacity(entries.len());
        for e in entries {
            map.insert(e.key.clone(), e);
        }
        let mut guard = self.inner.write().await;
        *guard = map;
    }

    pub async fn get(&self, key: &str) -> Option<SettingEntry> {
        let guard = self.inner.read().await;
        guard.get(key).cloned()
    }

    pub async fn all_entries(&self) -> Vec<SettingEntry> {
        let guard = self.inner.read().await;
        guard.values().cloned().collect()
    }
}

// ---------------------------------------------------------------------------
// App adapter
// ---------------------------------------------------------------------------

static APP_FIELDS: &[FieldDef] = &[
    FieldDef {
        name: "id",
        description: "Application ID (desktop file basename)",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "name",
        description: "Display name",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "version",
        description: "Installed version string",
        indexed: false,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "desktop_file",
        description: "Path to .desktop file",
        indexed: false,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "install_path",
        description: "Installation root directory",
        indexed: false,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "running",
        description: "Whether the app has at least one open window",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
];

static APP_ACTIONS: &[ActionSpec] = &[
    ActionSpec {
        name: "launch",
        description: "Start the application",
        requires_confirmation: false,
        undoable: false,
    },
    ActionSpec {
        name: "uninstall",
        description: "Remove the application",
        requires_confirmation: true,
        undoable: true,
    },
];

/// App object adapter backed by an [`AppRegistryStore`].
pub struct AppAdapter {
    store: AppRegistryStore,
}

impl AppAdapter {
    pub fn new(store: AppRegistryStore) -> Self {
        Self { store }
    }

    fn entry_to_json(e: &AppEntry) -> Value {
        json!({
            "id": e.id,
            "name": e.name,
            "version": e.version,
            "desktop_file": e.desktop_file,
            "install_path": e.install_path,
            "running": e.running,
        })
    }

    fn matches_filter(e: &AppEntry, f: &QueryFilter) -> bool {
        match f.field.as_str() {
            "id" => f.value.as_str() == Some(&e.id),
            "name" => f.value.as_str().map(|v| e.name.contains(v)).unwrap_or(true),
            "running" => f.value.as_bool() == Some(e.running),
            _ => true,
        }
    }
}

#[async_trait]
impl Object for AppAdapter {
    fn type_name(&self) -> &'static str {
        "App"
    }

    fn fields(&self) -> &'static [FieldDef] {
        APP_FIELDS
    }

    fn actions(&self) -> &'static [ActionSpec] {
        APP_ACTIONS
    }

    async fn get(&self, id: &str) -> Result<Value, ObjectError> {
        let entries = self.store.entries().await;
        entries
            .iter()
            .find(|e| e.id == id)
            .map(Self::entry_to_json)
            .ok_or_else(|| ObjectError::NotFound {
                type_name: "App".into(),
                id: id.into(),
            })
    }

    async fn list(
        &self,
        filters: &[QueryFilter],
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Value>, ObjectError> {
        let entries = self.store.entries().await;
        let results: Vec<Value> = entries
            .iter()
            .filter(|e| filters.iter().all(|f| Self::matches_filter(e, f)))
            .skip(offset)
            .take(limit)
            .map(Self::entry_to_json)
            .collect();
        Ok(results)
    }

    async fn action(
        &self,
        id: &str,
        action_name: &str,
        params: &Value,
    ) -> Result<ObjectEvent, ObjectError> {
        if !APP_ACTIONS.iter().any(|a| a.name == action_name) {
            return Err(ObjectError::ActionNotFound {
                type_name: "App".into(),
                action: action_name.into(),
            });
        }
        // Verify the app exists.
        let entries = self.store.entries().await;
        if !entries.iter().any(|e| e.id == id) {
            return Err(ObjectError::NotFound {
                type_name: "App".into(),
                id: id.into(),
            });
        }
        // uninstall requires confirmation.
        if action_name == "uninstall" {
            return Err(ObjectError::ConfirmationRequired {
                type_name: "App".into(),
                id: id.into(),
                action: action_name.into(),
            });
        }
        let _ = params;
        Ok(ObjectEvent::new(
            "App",
            id,
            vec![action_name.into()],
            "system",
        ))
    }
}

// ---------------------------------------------------------------------------
// Setting adapter
// ---------------------------------------------------------------------------

static SETTING_FIELDS: &[FieldDef] = &[
    FieldDef {
        name: "key",
        description: "Schema key path (e.g. appearance.dark_mode)",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "value",
        description: "Current value (JSON-encoded)",
        indexed: false,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "schema_ref",
        description: "Reference to the schema definition",
        indexed: false,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "source",
        description: "Where the value comes from: default, user, policy",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
];

static SETTING_ACTIONS: &[ActionSpec] = &[
    ActionSpec {
        name: "set",
        description: "Update the setting value",
        requires_confirmation: false,
        undoable: true,
    },
    ActionSpec {
        name: "reset",
        description: "Reset to schema default",
        requires_confirmation: false,
        undoable: true,
    },
];

/// Setting object adapter backed by a [`SettingsStore`].
pub struct SettingAdapter {
    store: SettingsStore,
}

impl SettingAdapter {
    pub fn new(store: SettingsStore) -> Self {
        Self { store }
    }

    fn entry_to_json(e: &SettingEntry) -> Value {
        json!({
            "key": e.key,
            "value": e.value,
            "schema_ref": e.schema_ref,
            "source": e.source,
        })
    }

    fn matches_filter(e: &SettingEntry, f: &QueryFilter) -> bool {
        match f.field.as_str() {
            "key" => f.value.as_str() == Some(&e.key),
            "source" => f.value.as_str() == Some(&e.source),
            _ => true,
        }
    }
}

#[async_trait]
impl Object for SettingAdapter {
    fn type_name(&self) -> &'static str {
        "Setting"
    }

    fn fields(&self) -> &'static [FieldDef] {
        SETTING_FIELDS
    }

    fn actions(&self) -> &'static [ActionSpec] {
        SETTING_ACTIONS
    }

    async fn get(&self, id: &str) -> Result<Value, ObjectError> {
        self.store
            .get(id)
            .await
            .map(|e| Self::entry_to_json(&e))
            .ok_or_else(|| ObjectError::NotFound {
                type_name: "Setting".into(),
                id: id.into(),
            })
    }

    async fn list(
        &self,
        filters: &[QueryFilter],
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Value>, ObjectError> {
        let entries = self.store.all_entries().await;
        let mut results: Vec<Value> = entries
            .iter()
            .filter(|e| filters.iter().all(|f| Self::matches_filter(e, f)))
            .map(Self::entry_to_json)
            .collect();
        // Stable sort by key for deterministic pagination.
        results.sort_by(|a, b| {
            a["key"]
                .as_str()
                .unwrap_or("")
                .cmp(b["key"].as_str().unwrap_or(""))
        });
        Ok(results.into_iter().skip(offset).take(limit).collect())
    }

    async fn action(
        &self,
        id: &str,
        action_name: &str,
        params: &Value,
    ) -> Result<ObjectEvent, ObjectError> {
        if !SETTING_ACTIONS.iter().any(|a| a.name == action_name) {
            return Err(ObjectError::ActionNotFound {
                type_name: "Setting".into(),
                action: action_name.into(),
            });
        }
        // Verify the setting exists.
        if self.store.get(id).await.is_none() {
            return Err(ObjectError::NotFound {
                type_name: "Setting".into(),
                id: id.into(),
            });
        }
        let _ = params;
        Ok(ObjectEvent::new(
            "Setting",
            id,
            vec![action_name.into()],
            "system",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_apps() -> Vec<AppEntry> {
        vec![
            AppEntry {
                id: "terminal".into(),
                name: "Terminal".into(),
                version: "6.3.5".into(),
                desktop_file: "/usr/share/applications/terminal.desktop".into(),
                install_path: "/usr/bin/terminal".into(),
                running: true,
            },
            AppEntry {
                id: "browser".into(),
                name: "Browser".into(),
                version: "130.0".into(),
                desktop_file: "/usr/share/applications/browser.desktop".into(),
                install_path: "/usr/bin/browser".into(),
                running: false,
            },
            AppEntry {
                id: "files".into(),
                name: "Files".into(),
                version: "24.8.1".into(),
                desktop_file: "/usr/share/applications/files.desktop".into(),
                install_path: "/usr/bin/files".into(),
                running: true,
            },
        ]
    }

    fn sample_settings() -> Vec<SettingEntry> {
        vec![
            SettingEntry {
                key: "appearance.dark_mode".into(),
                value: json!(true),
                schema_ref: "schema://appearance.dark_mode".into(),
                source: "user".into(),
            },
            SettingEntry {
                key: "appearance.accent_color".into(),
                value: json!("mercury"),
                schema_ref: "schema://appearance.accent_color".into(),
                source: "default".into(),
            },
            SettingEntry {
                key: "sound.volume".into(),
                value: json!(75),
                schema_ref: "schema://sound.volume".into(),
                source: "user".into(),
            },
            SettingEntry {
                key: "privacy.telemetry".into(),
                value: json!(false),
                schema_ref: "schema://privacy.telemetry".into(),
                source: "policy".into(),
            },
        ]
    }

    // --- App adapter tests ---

    #[tokio::test]
    async fn app_get_returns_real_data() {
        let store = AppRegistryStore::new();
        store.update(sample_apps()).await;
        let adapter = AppAdapter::new(store);

        let val = adapter.get("terminal").await.unwrap();
        assert_eq!(val["id"], "terminal");
        assert_eq!(val["name"], "Terminal");
        assert_eq!(val["version"], "6.3.5");
        assert_eq!(val["running"], true);
    }

    #[tokio::test]
    async fn app_get_missing_returns_not_found() {
        let store = AppRegistryStore::new();
        store.update(sample_apps()).await;
        let adapter = AppAdapter::new(store);

        let err = adapter.get("nonexistent").await.unwrap_err();
        assert!(err.is_not_found());
    }

    #[tokio::test]
    async fn app_list_all() {
        let store = AppRegistryStore::new();
        store.update(sample_apps()).await;
        let adapter = AppAdapter::new(store);

        let results = adapter.list(&[], 10, 0).await.unwrap();
        assert_eq!(results.len(), 3);
    }

    #[tokio::test]
    async fn app_list_filter_running() {
        let store = AppRegistryStore::new();
        store.update(sample_apps()).await;
        let adapter = AppAdapter::new(store);

        let filter = QueryFilter::eq("running", json!(true));
        let results = adapter.list(&[filter], 10, 0).await.unwrap();
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r["running"] == true));
    }

    #[tokio::test]
    async fn app_list_pagination() {
        let store = AppRegistryStore::new();
        store.update(sample_apps()).await;
        let adapter = AppAdapter::new(store);

        let page1 = adapter.list(&[], 2, 0).await.unwrap();
        assert_eq!(page1.len(), 2);

        let page2 = adapter.list(&[], 2, 2).await.unwrap();
        assert_eq!(page2.len(), 1);
    }

    #[tokio::test]
    async fn app_launch_action_emits_event() {
        let store = AppRegistryStore::new();
        store.update(sample_apps()).await;
        let adapter = AppAdapter::new(store);

        let evt = adapter
            .action("browser", "launch", &json!(null))
            .await
            .unwrap();
        assert_eq!(evt.object_type, "App");
        assert_eq!(evt.id, "browser");
        assert!(evt.fields_changed.contains(&"launch".to_string()));
    }

    #[tokio::test]
    async fn app_uninstall_requires_confirmation() {
        let store = AppRegistryStore::new();
        store.update(sample_apps()).await;
        let adapter = AppAdapter::new(store);

        let err = adapter
            .action("browser", "uninstall", &json!(null))
            .await
            .unwrap_err();
        assert!(err.requires_confirmation());
    }

    #[tokio::test]
    async fn app_unknown_action_errors() {
        let store = AppRegistryStore::new();
        store.update(sample_apps()).await;
        let adapter = AppAdapter::new(store);

        let err = adapter
            .action("terminal", "explode", &json!(null))
            .await
            .unwrap_err();
        assert!(matches!(err, ObjectError::ActionNotFound { .. }));
    }

    #[tokio::test]
    async fn app_action_on_missing_errors() {
        let store = AppRegistryStore::new();
        store.update(sample_apps()).await;
        let adapter = AppAdapter::new(store);

        let err = adapter
            .action("nonexistent", "launch", &json!(null))
            .await
            .unwrap_err();
        assert!(err.is_not_found());
    }

    #[tokio::test]
    async fn app_schema_has_six_fields() {
        let store = AppRegistryStore::new();
        let adapter = AppAdapter::new(store);
        assert_eq!(adapter.fields().len(), 6);
        assert_eq!(adapter.type_name(), "App");
    }

    // --- Setting adapter tests ---

    #[tokio::test]
    async fn setting_get_returns_real_data() {
        let store = SettingsStore::new();
        store.update(sample_settings()).await;
        let adapter = SettingAdapter::new(store);

        let val = adapter.get("appearance.dark_mode").await.unwrap();
        assert_eq!(val["key"], "appearance.dark_mode");
        assert_eq!(val["value"], true);
        assert_eq!(val["source"], "user");
    }

    #[tokio::test]
    async fn setting_get_missing_returns_not_found() {
        let store = SettingsStore::new();
        store.update(sample_settings()).await;
        let adapter = SettingAdapter::new(store);

        let err = adapter.get("nonexistent.key").await.unwrap_err();
        assert!(err.is_not_found());
    }

    #[tokio::test]
    async fn setting_list_all_sorted_by_key() {
        let store = SettingsStore::new();
        store.update(sample_settings()).await;
        let adapter = SettingAdapter::new(store);

        let results = adapter.list(&[], 10, 0).await.unwrap();
        assert_eq!(results.len(), 4);
        // Verify sorted order.
        let keys: Vec<&str> = results.iter().map(|r| r["key"].as_str().unwrap()).collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted);
    }

    #[tokio::test]
    async fn setting_list_filter_by_source() {
        let store = SettingsStore::new();
        store.update(sample_settings()).await;
        let adapter = SettingAdapter::new(store);

        let filter = QueryFilter::eq("source", json!("user"));
        let results = adapter.list(&[filter], 10, 0).await.unwrap();
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r["source"] == "user"));
    }

    #[tokio::test]
    async fn setting_list_pagination() {
        let store = SettingsStore::new();
        store.update(sample_settings()).await;
        let adapter = SettingAdapter::new(store);

        let page1 = adapter.list(&[], 2, 0).await.unwrap();
        assert_eq!(page1.len(), 2);

        let page2 = adapter.list(&[], 2, 2).await.unwrap();
        assert_eq!(page2.len(), 2);

        let page3 = adapter.list(&[], 2, 4).await.unwrap();
        assert_eq!(page3.len(), 0);
    }

    #[tokio::test]
    async fn setting_set_action_emits_event() {
        let store = SettingsStore::new();
        store.update(sample_settings()).await;
        let adapter = SettingAdapter::new(store);

        let evt = adapter
            .action("appearance.dark_mode", "set", &json!(false))
            .await
            .unwrap();
        assert_eq!(evt.object_type, "Setting");
        assert_eq!(evt.id, "appearance.dark_mode");
        assert!(evt.fields_changed.contains(&"set".to_string()));
    }

    #[tokio::test]
    async fn setting_reset_action_emits_event() {
        let store = SettingsStore::new();
        store.update(sample_settings()).await;
        let adapter = SettingAdapter::new(store);

        let evt = adapter
            .action("sound.volume", "reset", &json!(null))
            .await
            .unwrap();
        assert_eq!(evt.object_type, "Setting");
        assert_eq!(evt.id, "sound.volume");
    }

    #[tokio::test]
    async fn setting_unknown_action_errors() {
        let store = SettingsStore::new();
        store.update(sample_settings()).await;
        let adapter = SettingAdapter::new(store);

        let err = adapter
            .action("appearance.dark_mode", "delete", &json!(null))
            .await
            .unwrap_err();
        assert!(matches!(err, ObjectError::ActionNotFound { .. }));
    }

    #[tokio::test]
    async fn setting_action_on_missing_errors() {
        let store = SettingsStore::new();
        store.update(sample_settings()).await;
        let adapter = SettingAdapter::new(store);

        let err = adapter
            .action("nonexistent.key", "set", &json!(true))
            .await
            .unwrap_err();
        assert!(err.is_not_found());
    }

    #[tokio::test]
    async fn setting_schema_has_four_fields() {
        let store = SettingsStore::new();
        let adapter = SettingAdapter::new(store);
        assert_eq!(adapter.fields().len(), 4);
        assert_eq!(adapter.type_name(), "Setting");
    }

    #[tokio::test]
    async fn app_registry_store_update_replaces() {
        let store = AppRegistryStore::new();
        store.update(sample_apps()).await;
        assert_eq!(store.entries().await.len(), 3);

        store.update(vec![]).await;
        assert_eq!(store.entries().await.len(), 0);
    }

    #[tokio::test]
    async fn settings_store_update_replaces() {
        let store = SettingsStore::new();
        store.update(sample_settings()).await;
        assert_eq!(store.all_entries().await.len(), 4);

        store.update(vec![]).await;
        assert_eq!(store.all_entries().await.len(), 0);
    }

    // -----------------------------------------------------------------------
    // Additional coverage for AppEntry and SettingEntry types
    // -----------------------------------------------------------------------

    #[test]
    fn app_entry_clone_debug_serde() {
        let e = AppEntry {
            id: "test".into(),
            name: "Test App".into(),
            version: "1.0".into(),
            desktop_file: "/usr/share/applications/test.desktop".into(),
            install_path: "/usr/bin/test".into(),
            running: true,
        };
        let e2 = e.clone();
        assert_eq!(e.id, e2.id);
        assert_eq!(e.running, e2.running);
        let dbg = format!("{:?}", e);
        assert!(dbg.contains("AppEntry"));
        let json = serde_json::to_string(&e).unwrap();
        let back: AppEntry = serde_json::from_str(&json).unwrap();
        assert_eq!(back.name, "Test App");
    }

    #[test]
    fn setting_entry_clone_debug_serde() {
        let e = SettingEntry {
            key: "test.key".into(),
            value: json!(42),
            schema_ref: "schema://test.key".into(),
            source: "user".into(),
        };
        let e2 = e.clone();
        assert_eq!(e.key, e2.key);
        assert_eq!(e.value, e2.value);
        let dbg = format!("{:?}", e);
        assert!(dbg.contains("SettingEntry"));
        let json = serde_json::to_string(&e).unwrap();
        let back: SettingEntry = serde_json::from_str(&json).unwrap();
        assert_eq!(back.source, "user");
    }

    // -----------------------------------------------------------------------
    // Additional coverage for store Default traits
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn app_registry_store_default_is_empty() {
        let store: AppRegistryStore = Default::default();
        assert!(store.entries().await.is_empty());
    }

    #[tokio::test]
    async fn settings_store_default_is_empty() {
        let store: SettingsStore = Default::default();
        assert!(store.all_entries().await.is_empty());
        assert!(store.get("any.key").await.is_none());
    }

    #[tokio::test]
    async fn settings_store_get_missing_returns_none() {
        let store = SettingsStore::new();
        store.update(sample_settings()).await;
        assert!(store.get("nonexistent.key").await.is_none());
    }

    #[tokio::test]
    async fn app_registry_store_clone_shares_state() {
        let store = AppRegistryStore::new();
        store.update(sample_apps()).await;
        let cloned = store.clone();
        assert_eq!(cloned.entries().await.len(), 3);
    }

    #[tokio::test]
    async fn settings_store_clone_shares_state() {
        let store = SettingsStore::new();
        store.update(sample_settings()).await;
        let cloned = store.clone();
        assert_eq!(cloned.all_entries().await.len(), 4);
    }

    // -----------------------------------------------------------------------
    // Additional coverage for App adapter edge cases
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn app_list_empty_store_returns_empty() {
        let store = AppRegistryStore::new();
        let adapter = AppAdapter::new(store);
        let results = adapter.list(&[], 10, 0).await.unwrap();
        assert!(results.is_empty());
    }

    #[tokio::test]
    async fn app_list_with_name_filter() {
        let store = AppRegistryStore::new();
        store.update(sample_apps()).await;
        let adapter = AppAdapter::new(store);

        let filter = QueryFilter::eq("name", json!("Term"));
        let results = adapter.list(&[filter], 10, 0).await.unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0]["id"], "terminal");
    }

    #[tokio::test]
    async fn app_list_offset_beyond_length() {
        let store = AppRegistryStore::new();
        store.update(sample_apps()).await;
        let adapter = AppAdapter::new(store);

        let results = adapter.list(&[], 10, 100).await.unwrap();
        assert!(results.is_empty());
    }

    // -----------------------------------------------------------------------
    // Additional coverage for Setting adapter edge cases
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn setting_list_empty_store_returns_empty() {
        let store = SettingsStore::new();
        let adapter = SettingAdapter::new(store);
        let results = adapter.list(&[], 10, 0).await.unwrap();
        assert!(results.is_empty());
    }

    #[tokio::test]
    async fn setting_list_offset_beyond_length() {
        let store = SettingsStore::new();
        store.update(sample_settings()).await;
        let adapter = SettingAdapter::new(store);

        let results = adapter.list(&[], 10, 100).await.unwrap();
        assert!(results.is_empty());
    }

    /// BL1172: removing an app shows confirmation dialog with app name.
    /// The uninstall action returns a ConfirmationRequired error whose
    /// Display message must contain the app identifier so the UI can
    /// render a meaningful confirmation dialog (e.g. "Remove Browser?").
    #[tokio::test]
    async fn bl1172_app_remove_confirmation_dialog_contains_app_name() {
        let store = AppRegistryStore::new();
        store.update(sample_apps()).await;
        let adapter = AppAdapter::new(store);

        // Uninstalling "browser" must produce a confirmation error that
        // names the app in its message text.
        let err = adapter
            .action("browser", "uninstall", &json!(null))
            .await
            .unwrap_err();

        assert!(
            err.requires_confirmation(),
            "BL1172: uninstall must require confirmation"
        );

        let message = err.to_string();
        assert!(
            message.contains("browser"),
            "BL1172: confirmation dialog text must contain the app id 'browser', got: {message}"
        );
        assert!(
            message.contains("uninstall"),
            "BL1172: confirmation dialog text must mention the action 'uninstall', got: {message}"
        );

        // Verify a second app to confirm the pattern is not hardcoded.
        let err2 = adapter
            .action("terminal", "uninstall", &json!(null))
            .await
            .unwrap_err();
        let msg2 = err2.to_string();
        assert!(
            msg2.contains("terminal"),
            "BL1172: confirmation for 'terminal' must contain its app id, got: {msg2}"
        );
        assert_ne!(
            message, msg2,
            "BL1172: different apps must produce distinct confirmation messages"
        );
    }
}
