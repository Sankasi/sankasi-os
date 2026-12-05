//! Core traits for system objects: schema introspection, queries and actions.

use async_trait::async_trait;
use serde_json::Value;

use crate::error::ObjectError;
use crate::events::ObjectEvent;

/// Metadata describing a single field on an object type.
#[derive(Debug, Clone)]
pub struct FieldDef {
    /// Field name as exposed in queries and events.
    pub name: &'static str,
    /// Human-readable description.
    pub description: &'static str,
    /// Whether this field is indexable for filtered list queries.
    pub indexed: bool,
    /// Whether this field is sensitive (redacted in responses unless explicitly granted).
    pub sensitive: bool,
    /// Whether this field is write-only (accepts input but never returned).
    pub write_only: bool,
}

/// Metadata describing an action available on an object type.
#[derive(Debug, Clone)]
pub struct ActionSpec {
    /// Action name (e.g. `"focus"`, `"close"`, `"launch"`).
    pub name: &'static str,
    /// Human-readable description.
    pub description: &'static str,
    /// Whether user confirmation is required before execution.
    pub requires_confirmation: bool,
    /// Whether the action supports undo within the configured TTL.
    pub undoable: bool,
}

/// A structured filter predicate for list queries.
#[derive(Debug, Clone)]
pub struct QueryFilter {
    /// Field name to filter on.
    pub field: String,
    /// Comparison operator: `"eq"`, `"ne"`, `"gt"`, `"lt"`, `"contains"`, `"starts_with"`.
    pub op: String,
    /// Value to compare against (JSON-encoded).
    pub value: Value,
}

impl QueryFilter {
    /// Create an equality filter.
    pub fn eq(field: impl Into<String>, value: impl Into<Value>) -> Self {
        Self {
            field: field.into(),
            op: "eq".into(),
            value: value.into(),
        }
    }
}

/// The core trait that every system object type must implement.
///
/// Adapters in the trusted core (compositor, session, drivers, etc.) implement
/// this trait for their respective object types and register them with the
/// [`ObjectRegistry`](crate::ObjectRegistry).
#[async_trait]
pub trait Object: Send + Sync {
    /// Canonical type name (e.g. `"Window"`, `"Workspace"`, `"App"`, `"Setting"`).
    fn type_name(&self) -> &'static str;

    /// Schema: the fields this object type exposes.
    fn fields(&self) -> &'static [FieldDef];

    /// Actions available on this object type.
    fn actions(&self) -> &'static [ActionSpec];

    /// Retrieve a single object by ID, returning its permitted fields as JSON.
    async fn get(&self, id: &str) -> Result<Value, ObjectError>;

    /// List objects matching the given filters, with pagination.
    ///
    /// Returns a JSON array of objects. Unindexed filter fields produce
    /// [`ObjectError::InvalidFilter`] rather than scanning.
    async fn list(
        &self,
        filters: &[QueryFilter],
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Value>, ObjectError>;

    /// Execute a named action on an object, returning the resulting event.
    ///
    /// Implementations must check permissions and emit confirmation errors
    /// when `requires_confirmation` is true and no approval token is present.
    async fn action(
        &self,
        id: &str,
        action_name: &str,
        params: &Value,
    ) -> Result<ObjectEvent, ObjectError>;
}

/// Type-erased wrapper so the registry can hold heterogeneous object types.
pub struct RegisteredObject {
    inner: Box<dyn Object>,
}

impl RegisteredObject {
    pub fn new(obj: impl Object + 'static) -> Self {
        Self {
            inner: Box::new(obj),
        }
    }

    pub fn type_name(&self) -> &'static str {
        self.inner.type_name()
    }

    pub fn fields(&self) -> &'static [FieldDef] {
        self.inner.fields()
    }

    pub fn actions(&self) -> &'static [ActionSpec] {
        self.inner.actions()
    }

    pub async fn get(&self, id: &str) -> Result<Value, ObjectError> {
        self.inner.get(id).await
    }

    pub async fn list(
        &self,
        filters: &[QueryFilter],
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Value>, ObjectError> {
        self.inner.list(filters, limit, offset).await
    }

    pub async fn action(
        &self,
        id: &str,
        action_name: &str,
        params: &Value,
    ) -> Result<ObjectEvent, ObjectError> {
        self.inner.action(id, action_name, params).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    #[test]
    fn field_def_construction() {
        let field = FieldDef {
            name: "device_id",
            description: "Unique device identifier",
            indexed: true,
            sensitive: false,
            write_only: false,
        };
        assert_eq!(field.name, "device_id");
        assert_eq!(field.description, "Unique device identifier");
        assert!(field.indexed);
        assert!(!field.sensitive);
        assert!(!field.write_only);
    }

    #[test]
    fn field_def_sensitive_write_only() {
        let field = FieldDef {
            name: "api_key",
            description: "API key for authentication",
            indexed: false,
            sensitive: true,
            write_only: true,
        };
        assert!(field.sensitive);
        assert!(field.write_only);
        assert!(!field.indexed);
    }

    #[test]
    fn action_spec_construction() {
        let action = ActionSpec {
            name: "focus",
            description: "Bring window to front",
            requires_confirmation: false,
            undoable: false,
        };
        assert_eq!(action.name, "focus");
        assert_eq!(action.description, "Bring window to front");
        assert!(!action.requires_confirmation);
        assert!(!action.undoable);
    }

    #[test]
    fn action_spec_destructive_with_undo() {
        let action = ActionSpec {
            name: "close",
            description: "Close the window",
            requires_confirmation: true,
            undoable: true,
        };
        assert!(action.requires_confirmation);
        assert!(action.undoable);
    }

    #[test]
    fn query_filter_eq_constructor() {
        let filter = QueryFilter::eq("status", "active");
        assert_eq!(filter.field, "status");
        assert_eq!(filter.op, "eq");
        assert_eq!(filter.value, Value::String("active".into()));
    }

    #[test]
    fn query_filter_eq_numeric_value() {
        let filter = QueryFilter::eq("port", serde_json::json!(8080));
        assert_eq!(filter.field, "port");
        assert_eq!(filter.op, "eq");
        assert_eq!(filter.value, serde_json::json!(8080));
    }

    #[test]
    fn query_filter_manual_construction() {
        let filter = QueryFilter {
            field: "name".into(),
            op: "contains".into(),
            value: Value::String("robin".into()),
        };
        assert_eq!(filter.field, "name");
        assert_eq!(filter.op, "contains");
        assert_eq!(filter.value, Value::String("robin".into()));
    }

    #[test]
    fn registered_object_type_name_delegation() {
        struct StubObject;

        #[async_trait]
        impl Object for StubObject {
            fn type_name(&self) -> &'static str {
                "Stub"
            }
            fn fields(&self) -> &'static [FieldDef] {
                &[]
            }
            fn actions(&self) -> &'static [ActionSpec] {
                &[]
            }
            async fn get(&self, _id: &str) -> Result<Value, ObjectError> {
                Ok(Value::Null)
            }
            async fn list(
                &self,
                _filters: &[QueryFilter],
                _limit: usize,
                _offset: usize,
            ) -> Result<Vec<Value>, ObjectError> {
                Ok(vec![])
            }
            async fn action(
                &self,
                _id: &str,
                _action_name: &str,
                _params: &Value,
            ) -> Result<ObjectEvent, ObjectError> {
                Err(ObjectError::NotFound {
                    type_name: "Stub".to_string(),
                    id: "stub".into(),
                })
            }
        }

        let registered = RegisteredObject::new(StubObject);
        assert_eq!(registered.type_name(), "Stub");
        assert!(registered.fields().is_empty());
        assert!(registered.actions().is_empty());
    }

    #[tokio::test]
    async fn registered_object_delegates_get_list_action() {
        struct DelegatingObject;

        #[async_trait]
        impl Object for DelegatingObject {
            fn type_name(&self) -> &'static str { "Delegating" }
            fn fields(&self) -> &'static [FieldDef] { &[] }
            fn actions(&self) -> &'static [ActionSpec] { &[] }
            async fn get(&self, id: &str) -> Result<Value, ObjectError> {
                Ok(json!({"got": id}))
            }
            async fn list(&self, _f: &[QueryFilter], limit: usize, offset: usize) -> Result<Vec<Value>, ObjectError> {
                Ok(vec![json!({"limit": limit, "offset": offset})])
            }
            async fn action(&self, id: &str, action_name: &str, _p: &Value) -> Result<ObjectEvent, ObjectError> {
                Ok(ObjectEvent::new("Delegating", id, vec![action_name.into()], "test"))
            }
        }

        let reg = RegisteredObject::new(DelegatingObject);
        let val = reg.get("x").await.unwrap();
        assert_eq!(val["got"], "x");

        let list = reg.list(&[], 5, 2).await.unwrap();
        assert_eq!(list[0]["limit"], 5);
        assert_eq!(list[0]["offset"], 2);

        let evt = reg.action("y", "do", &Value::Null).await.unwrap();
        assert_eq!(evt.id, "y");
        assert_eq!(evt.fields_changed, vec!["do"]);
    }

    #[test]
    fn query_filter_clone() {
        let f = QueryFilter::eq("status", "active");
        let cloned = f.clone();
        assert_eq!(cloned.field, f.field);
        assert_eq!(cloned.op, f.op);
        assert_eq!(cloned.value, f.value);
    }

    #[test]
    fn field_def_clone() {
        let f = FieldDef {
            name: "test",
            description: "desc",
            indexed: true,
            sensitive: false,
            write_only: false,
        };
        let cloned = f.clone();
        assert_eq!(cloned.name, "test");
        assert_eq!(cloned.indexed, true);
    }

    #[test]
    fn action_spec_clone() {
        let a = ActionSpec {
            name: "focus",
            description: "Focus window",
            requires_confirmation: false,
            undoable: false,
        };
        let cloned = a.clone();
        assert_eq!(cloned.name, "focus");
        assert_eq!(cloned.undoable, false);
    }
}
