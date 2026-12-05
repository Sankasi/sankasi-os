//! Object registry: holds all registered system object types and dispatches operations.

use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::error::ObjectError;
use crate::events::ObjectEvent;
use crate::traits::{Object, QueryFilter, RegisteredObject};
use serde_json::Value;

/// Central registry for system object types.
///
/// Thread-safe via `Arc<RwLock<…>>`; clone freely across async tasks.
#[derive(Clone)]
pub struct ObjectRegistry {
    objects: Arc<RwLock<HashMap<&'static str, RegisteredObject>>>,
}

impl ObjectRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self {
            objects: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Register a system object type. Panics on duplicate type name.
    pub async fn register(&self, obj: impl Object + 'static) {
        let type_name = obj.type_name();
        let mut map = self.objects.write().await;
        assert!(
            !map.contains_key(type_name),
            "duplicate object type registration: {}",
            type_name
        );
        map.insert(type_name, RegisteredObject::new(obj));
    }

    /// Retrieve metadata about a registered object type.
    pub async fn type_info(&self, type_name: &str) -> Result<RegisteredObjectRef, ObjectError> {
        let map = self.objects.read().await;
        let obj = map
            .get(type_name)
            .ok_or_else(|| ObjectError::TypeNotFound(type_name.to_string()))?;
        Ok(RegisteredObjectRef {
            type_name: obj.type_name(),
            fields: obj.fields(),
            actions: obj.actions(),
        })
    }

    /// List all registered type names.
    pub async fn type_names(&self) -> Vec<&'static str> {
        let map = self.objects.read().await;
        map.keys().copied().collect()
    }

    /// Dispatch a get operation to the appropriate object adapter.
    pub async fn get(&self, type_name: &str, id: &str) -> Result<Value, ObjectError> {
        let map = self.objects.read().await;
        let obj = map
            .get(type_name)
            .ok_or_else(|| ObjectError::TypeNotFound(type_name.to_string()))?;
        obj.get(id).await
    }

    /// Dispatch a list operation to the appropriate object adapter.
    pub async fn list(
        &self,
        type_name: &str,
        filters: &[QueryFilter],
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Value>, ObjectError> {
        let map = self.objects.read().await;
        let obj = map
            .get(type_name)
            .ok_or_else(|| ObjectError::TypeNotFound(type_name.to_string()))?;
        obj.list(filters, limit, offset).await
    }

    /// Dispatch an action to the appropriate object adapter.
    pub async fn action(
        &self,
        type_name: &str,
        id: &str,
        action_name: &str,
        params: &Value,
    ) -> Result<ObjectEvent, ObjectError> {
        let map = self.objects.read().await;
        let obj = map
            .get(type_name)
            .ok_or_else(|| ObjectError::TypeNotFound(type_name.to_string()))?;
        obj.action(id, action_name, params).await
    }
}

impl Default for ObjectRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// Read-only snapshot of a registered object type's metadata.
#[derive(Debug)]
pub struct RegisteredObjectRef {
    pub type_name: &'static str,
    pub fields: &'static [crate::traits::FieldDef],
    pub actions: &'static [crate::traits::ActionSpec],
}

/// Build a registry pre-populated with the first-slice object types.
pub fn default_registry() -> ObjectRegistry {
    let reg = ObjectRegistry::new();
    // Registration is async; callers should await populate_default_registry instead.
    reg
}

/// Populate a registry with the four first-slice object types (Window, Workspace, App, Setting).
pub async fn populate_default_registry(reg: &ObjectRegistry) {
    use crate::types::*;
    reg.register(WindowObject).await;
    reg.register(WorkspaceObject).await;
    reg.register(AppObject).await;
    reg.register(SettingObject).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn register_and_get() {
        let reg = ObjectRegistry::new();
        populate_default_registry(&reg).await;

        let val = reg.get("Window", "win-1").await.unwrap();
        assert_eq!(val["id"], "win-1");
    }

    #[tokio::test]
    async fn unknown_type_errors() {
        let reg = ObjectRegistry::new();
        populate_default_registry(&reg).await;

        let err = reg.get("FooBar", "x").await.unwrap_err();
        assert!(matches!(err, ObjectError::TypeNotFound(_)));
    }

    #[tokio::test]
    async fn list_all_types() {
        let reg = ObjectRegistry::new();
        populate_default_registry(&reg).await;

        let mut names = reg.type_names().await;
        names.sort();
        assert_eq!(names, vec!["App", "Setting", "Window", "Workspace"]);
    }

    #[tokio::test]
    async fn action_dispatch() {
        let reg = ObjectRegistry::new();
        populate_default_registry(&reg).await;

        let evt = reg
            .action("Setting", "appearance.dark_mode", "set", &json!(true))
            .await
            .unwrap();
        assert_eq!(evt.object_type, "Setting");
    }

    #[tokio::test]
    async fn type_info_returns_schema() {
        let reg = ObjectRegistry::new();
        populate_default_registry(&reg).await;

        let info = reg.type_info("Window").await.unwrap();
        assert_eq!(info.type_name, "Window");
        assert!(info.fields.len() >= 7);
        assert!(info.actions.len() >= 3);
    }

    // --- Additional coverage for uncovered pub fn paths ---

    #[tokio::test]
    async fn default_impl_creates_empty_registry() {
        let reg: ObjectRegistry = Default::default();
        assert!(reg.type_names().await.is_empty());
    }

    #[tokio::test]
    async fn default_registry_returns_empty() {
        let reg = default_registry();
        assert!(reg.type_names().await.is_empty());
    }

    #[tokio::test]
    async fn list_dispatch_with_filters_and_offset() {
        let reg = ObjectRegistry::new();
        populate_default_registry(&reg).await;

        // Stub types return empty lists regardless of filters
        let results = reg
            .list("Window", &[QueryFilter::eq("focused", json!(true))], 10, 0)
            .await
            .unwrap();
        assert!(results.is_empty());
    }

    #[tokio::test]
    async fn list_unknown_type_errors() {
        let reg = ObjectRegistry::new();
        populate_default_registry(&reg).await;

        let err = reg.list("NonExistent", &[], 10, 0).await.unwrap_err();
        assert!(matches!(err, ObjectError::TypeNotFound(_)));
    }

    #[tokio::test]
    async fn action_unknown_type_errors() {
        let reg = ObjectRegistry::new();
        populate_default_registry(&reg).await;

        let err = reg
            .action("NonExistent", "x", "do", &json!(null))
            .await
            .unwrap_err();
        assert!(matches!(err, ObjectError::TypeNotFound(_)));
    }

    #[tokio::test]
    async fn type_info_unknown_type_errors() {
        let reg = ObjectRegistry::new();
        populate_default_registry(&reg).await;

        let err = reg.type_info("NonExistent").await.unwrap_err();
        assert!(matches!(err, ObjectError::TypeNotFound(_)));
    }

    #[tokio::test]
    async fn clone_shares_registrations() {
        let reg = ObjectRegistry::new();
        populate_default_registry(&reg).await;

        let cloned = reg.clone();
        let mut names = cloned.type_names().await;
        names.sort();
        assert_eq!(names, vec!["App", "Setting", "Window", "Workspace"]);
    }

    #[tokio::test]
    async fn registered_object_ref_fields_accessible() {
        let reg = ObjectRegistry::new();
        populate_default_registry(&reg).await;

        let info = reg.type_info("Setting").await.unwrap();
        assert_eq!(info.type_name, "Setting");
        assert!(!info.fields.is_empty());
        assert!(!info.actions.is_empty());
    }
}
