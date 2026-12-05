//! Object change events and subscription primitives.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A state-change event emitted by any system object.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectEvent {
    /// Always `"object.changed"` for now; reserved for future event kinds.
    #[serde(rename = "type")]
    pub kind: String,
    /// The object type that changed (e.g. `"Window"`, `"Setting"`).
    pub object_type: String,
    /// The object ID within its type namespace.
    pub id: String,
    /// Fields that were modified in this change.
    pub fields_changed: Vec<String>,
    /// Who made the change (agent ID, user UID, or system service name).
    pub actor: String,
    /// When the change occurred.
    pub timestamp: DateTime<Utc>,
    /// Immutable audit record ID linking to the full audit log entry.
    pub audit_id: String,
}

impl ObjectEvent {
    /// Construct a new change event with a fresh audit ID.
    pub fn new(
        object_type: impl Into<String>,
        id: impl Into<String>,
        fields_changed: Vec<String>,
        actor: impl Into<String>,
    ) -> Self {
        Self {
            kind: "object.changed".into(),
            object_type: object_type.into(),
            id: id.into(),
            fields_changed,
            actor: actor.into(),
            timestamp: Utc::now(),
            audit_id: Uuid::new_v4().to_string(),
        }
    }
}

/// A filtered subscription to object change events.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subscription {
    /// Unique subscription ID.
    pub id: String,
    /// Object type filter (e.g. `"Window"`); `None` means all types.
    pub object_type: Option<String>,
    /// Optional ID prefix filter (e.g. `"win-"` for window objects).
    pub id_prefix: Option<String>,
    /// Only deliver events where at least one of these fields changed.
    pub fields: Vec<String>,
}

impl Subscription {
    /// Create a subscription matching all changes to a given object type.
    pub fn for_type(object_type: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            object_type: Some(object_type.into()),
            id_prefix: None,
            fields: Vec::new(),
        }
    }

    /// Returns true if the given event matches this subscription's filters.
    pub fn matches(&self, event: &ObjectEvent) -> bool {
        if let Some(ref t) = self.object_type {
            if &event.object_type != t {
                return false;
            }
        }
        if let Some(ref prefix) = self.id_prefix {
            if !event.id.starts_with(prefix.as_str()) {
                return false;
            }
        }
        if !self.fields.is_empty() {
            let dominated = self.fields.iter().any(|f| event.fields_changed.contains(f));
            if !dominated {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscription_matches_type_filter() {
        let sub = Subscription::for_type("Window");
        let evt = ObjectEvent::new("Window", "win-1", vec!["focused".into()], "test");
        assert!(sub.matches(&evt));

        let other = ObjectEvent::new("Setting", "dark_mode", vec!["value".into()], "test");
        assert!(!sub.matches(&other));
    }

    #[test]
    fn subscription_matches_field_filter() {
        let mut sub = Subscription::for_type("Window");
        sub.fields = vec!["geometry".into()];

        let geo = ObjectEvent::new("Window", "win-1", vec!["geometry".into()], "test");
        assert!(sub.matches(&geo));

        let focus = ObjectEvent::new("Window", "win-1", vec!["focused".into()], "test");
        assert!(!sub.matches(&focus));
    }

    #[test]
    fn event_has_audit_id() {
        let evt = ObjectEvent::new("App", "browser", vec!["launched".into()], "assistant");
        assert!(!evt.audit_id.is_empty());
        assert_eq!(evt.kind, "object.changed");
    }

    #[test]
    fn event_serialization_roundtrip() {
        let evt = ObjectEvent::new("Window", "win-1", vec!["focused".into(), "geometry".into()], "agent:test");
        let json = serde_json::to_string(&evt).expect("serialize");
        let back: ObjectEvent = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.object_type, "Window");
        assert_eq!(back.id, "win-1");
        assert_eq!(back.fields_changed, vec!["focused", "geometry"]);
        assert_eq!(back.actor, "agent:test");
        assert_eq!(back.kind, "object.changed");
        assert_eq!(back.audit_id, evt.audit_id);
    }

    #[test]
    fn subscription_wildcard_matches_all_types() {
        let sub = Subscription {
            id: "test".into(),
            object_type: None,
            id_prefix: None,
            fields: vec![],
        };
        let evt1 = ObjectEvent::new("Window", "w1", vec!["f".into()], "t");
        let evt2 = ObjectEvent::new("Setting", "s1", vec!["v".into()], "t");
        assert!(sub.matches(&evt1));
        assert!(sub.matches(&evt2));
    }

    #[test]
    fn subscription_id_prefix_only_filter() {
        let sub = Subscription {
            id: "test".into(),
            object_type: None,
            id_prefix: Some("win-".into()),
            fields: vec![],
        };
        let match_evt = ObjectEvent::new("Window", "win-1", vec!["f".into()], "t");
        let no_match = ObjectEvent::new("Window", "app-1", vec!["f".into()], "t");
        assert!(sub.matches(&match_evt));
        assert!(!sub.matches(&no_match));
    }

    #[test]
    fn subscription_combined_type_and_field_filter() {
        let sub = Subscription {
            id: "test".into(),
            object_type: Some("Window".into()),
            id_prefix: None,
            fields: vec!["geometry".into()],
        };
        let match_evt = ObjectEvent::new("Window", "w1", vec!["geometry".into()], "t");
        let wrong_type = ObjectEvent::new("Setting", "s1", vec!["geometry".into()], "t");
        let wrong_field = ObjectEvent::new("Window", "w1", vec!["focused".into()], "t");
        assert!(sub.matches(&match_evt));
        assert!(!sub.matches(&wrong_type));
        assert!(!sub.matches(&wrong_field));
    }

    #[test]
    fn subscription_serialization_roundtrip() {
        let sub = Subscription::for_type("App");
        let json = serde_json::to_string(&sub).expect("serialize");
        let back: Subscription = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.object_type, Some("App".into()));
        assert!(back.id_prefix.is_none());
        assert!(back.fields.is_empty());
    }
}
