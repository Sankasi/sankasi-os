//! Error types for the System Object Model.

use thiserror::Error;

/// Errors returned by object operations.
#[derive(Debug, Error)]
pub enum ObjectError {
    #[error("object type `{0}` not registered")]
    TypeNotFound(String),

    #[error("object `{type_name}:{id}` not found")]
    NotFound { type_name: String, id: String },

    #[error("field `{field}` not found on `{type_name}`")]
    FieldNotFound { type_name: String, field: String },

    #[error("action `{action}` not available on `{type_name}`")]
    ActionNotFound { type_name: String, action: String },

    #[error("permission denied: {reason}")]
    PermissionDenied { reason: String },

    #[error("confirmation required for action `{action}` on `{type_name}:{id}`")]
    ConfirmationRequired {
        type_name: String,
        id: String,
        action: String,
    },

    #[error("invalid filter: {0}")]
    InvalidFilter(String),

    #[error("rate limit exceeded for `{type_name}`")]
    RateLimited { type_name: String },

    #[error("internal error: {0}")]
    Internal(String),
}

impl ObjectError {
    /// Returns true if this error indicates a missing object (not a permission or system failure).
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::NotFound { .. })
    }

    /// Returns true if this error requires user confirmation before proceeding.
    pub fn requires_confirmation(&self) -> bool {
        matches!(self, Self::ConfirmationRequired { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_found_detection() {
        let err = ObjectError::NotFound {
            type_name: "Window".into(),
            id: "win-1".into(),
        };
        assert!(err.is_not_found());
        assert!(!err.requires_confirmation());
    }

    #[test]
    fn confirmation_detection() {
        let err = ObjectError::ConfirmationRequired {
            type_name: "App".into(),
            id: "browser".into(),
            action: "uninstall".into(),
        };
        assert!(!err.is_not_found());
        assert!(err.requires_confirmation());
    }

    #[test]
    fn display_formatting() {
        let err = ObjectError::TypeNotFound("Foo".into());
        assert_eq!(err.to_string(), "object type `Foo` not registered");
    }

    #[test]
    fn display_formatting_all_variants() {
        let e = ObjectError::NotFound { type_name: "Window".into(), id: "w1".into() };
        assert!(e.to_string().contains("Window"));
        assert!(e.to_string().contains("w1"));

        let e = ObjectError::FieldNotFound { type_name: "App".into(), field: "icon".into() };
        assert!(e.to_string().contains("icon"));

        let e = ObjectError::ActionNotFound { type_name: "Setting".into(), action: "delete".into() };
        assert!(e.to_string().contains("delete"));

        let e = ObjectError::PermissionDenied { reason: "no token".into() };
        assert!(e.to_string().contains("no token"));

        let e = ObjectError::ConfirmationRequired { type_name: "App".into(), id: "x".into(), action: "uninstall".into() };
        assert!(e.to_string().contains("uninstall"));

        let e = ObjectError::InvalidFilter("bad op".into());
        assert!(e.to_string().contains("bad op"));

        let e = ObjectError::RateLimited { type_name: "Window".into() };
        assert!(e.to_string().contains("Window"));

        let e = ObjectError::Internal("oops".into());
        assert!(e.to_string().contains("oops"));
    }

    #[test]
    fn is_not_found_false_for_non_not_found_variants() {
        assert!(!ObjectError::TypeNotFound("X".into()).is_not_found());
        assert!(!ObjectError::PermissionDenied { reason: "r".into() }.is_not_found());
        assert!(!ObjectError::Internal("e".into()).is_not_found());
        assert!(!ObjectError::ActionNotFound { type_name: "T".into(), action: "a".into() }.is_not_found());
    }

    #[test]
    fn requires_confirmation_false_for_non_confirmation_variants() {
        assert!(!ObjectError::NotFound { type_name: "T".into(), id: "i".into() }.requires_confirmation());
        assert!(!ObjectError::TypeNotFound("X".into()).requires_confirmation());
        assert!(!ObjectError::Internal("e".into()).requires_confirmation());
        assert!(!ObjectError::RateLimited { type_name: "T".into() }.requires_confirmation());
    }
}
