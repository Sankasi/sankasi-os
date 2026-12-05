//! Named refusals for window-arrangement requests (Tessera §17).
//!
//! Every arrangement request returns either *accepted* or a **named refusal** with a subject
//! (what was refused) and whether retry is meaningful. A bare `false` is never returned: the
//! caller always knows *why* and can decide whether to show feedback, retry later, or offer an
//! alternative. This module is pure data; the decision logic that produces a refusal lives in
//! the compositor's arrangement handler (Phase 1–2) or in tessera's own decision functions
//! (Phase 3).

use serde::{Deserialize, Serialize};

/// The kind of refusal: what prevented the arrangement from being accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RefusalKind {
    /// The target workspace does not exist and cannot be created right now.
    NoWorkspace,
    /// The window is not eligible for this arrangement (e.g. a popup asked to maximize).
    IneligibleWindow,
    /// The output has no available area for the requested geometry (all space occupied by shell).
    NoAvailableArea,
    /// The request conflicts with a higher-priority hold (focus hold, drag lock).
    HoldConflict,
    /// The compositor is in a state where arrangement changes are suspended (lock screen, etc.).
    Suspended,
    /// The request is valid but the compositor chose to defer it (expected holder will release soon).
    Deferred,
}

impl RefusalKind {
    /// Whether retrying the same request later might succeed.
    pub fn retry_meaningful(self) -> bool {
        matches!(self, Self::Deferred | Self::HoldConflict | Self::Suspended)
    }

    /// A short human-readable label for diagnostics and UI feedback.
    pub fn label(self) -> &'static str {
        match self {
            Self::NoWorkspace => "no-workspace",
            Self::IneligibleWindow => "ineligible-window",
            Self::NoAvailableArea => "no-available-area",
            Self::HoldConflict => "hold-conflict",
            Self::Suspended => "suspended",
            Self::Deferred => "deferred",
        }
    }
}

/// A named refusal: what was refused, why, and whether to try again.
///
/// Supports two construction forms:
/// - `Refusal::new(name, reason, retry)` — free-form name + reason string (used by hotplug, state)
/// - `Refusal::typed(subject, kind)` — structured refusal with a `RefusalKind` enum (used by motion/arrangement)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    /// The refusal name / subject (e.g. "display-lost", "maximize", "focus-space").
    pub name: String,
    /// Human-readable reason for the refusal.
    pub reason: String,
    /// Whether retrying the same request later might succeed.
    pub retry_meaningful: bool,
    /// Optional structured kind (None for free-form refusals from hotplug/state).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<RefusalKind>,
}

impl Refusal {
    /// Create a free-form refusal with an explicit retry flag (used by hotplug, state modules).
    pub fn new(name: impl Into<String>, reason: impl Into<String>, retry: bool) -> Self {
        Refusal {
            name: name.into(),
            reason: reason.into(),
            retry_meaningful: retry,
            kind: None,
        }
    }

    /// Create a typed refusal from a `RefusalKind`; retry is derived from the kind.
    pub fn typed(subject: impl Into<String>, kind: RefusalKind) -> Self {
        let s = subject.into();
        Refusal {
            name: s.clone(),
            reason: kind.label().to_string(),
            retry_meaningful: kind.retry_meaningful(),
            kind: Some(kind),
        }
    }

    /// Backward-compatible alias for `typed()` (TS22 motion specs use this form).
    pub fn from_kind(subject: impl Into<String>, kind: RefusalKind) -> Self {
        Self::typed(subject, kind)
    }

    /// Override the retry flag (e.g. when the caller knows more context than the kind alone).
    pub fn with_retry(mut self, retry: bool) -> Self {
        self.retry_meaningful = retry;
        self
    }

    /// The subject of the refusal (alias for `name`, for backward compatibility).
    pub fn subject(&self) -> &str {
        &self.name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusal_new_free_form_is_retryable_when_flag_set() {
        let r = Refusal::new("display-lost", "window too small for fallback", true);
        assert!(r.retry_meaningful);
        assert_eq!(r.name, "display-lost");
        assert_eq!(r.reason, "window too small for fallback");
        assert_eq!(r.kind, None);
    }

    #[test]
    fn refusal_new_free_form_not_retryable_when_flag_clear() {
        let r = Refusal::new("ineligible-window", "popup cannot maximize", false);
        assert!(!r.retry_meaningful);
    }

    #[test]
    fn refusal_typed_deferred_is_retryable() {
        let r = Refusal::typed("maximize", RefusalKind::Deferred);
        assert!(r.retry_meaningful);
        assert_eq!(r.kind, Some(RefusalKind::Deferred));
    }

    #[test]
    fn refusal_typed_hold_conflict_is_retryable() {
        let r = Refusal::typed("focus-space", RefusalKind::HoldConflict);
        assert!(r.retry_meaningful);
    }

    #[test]
    fn refusal_typed_suspended_is_retryable() {
        let r = Refusal::typed("split", RefusalKind::Suspended);
        assert!(r.retry_meaningful);
    }

    #[test]
    fn refusal_typed_no_workspace_is_not_retryable() {
        let r = Refusal::typed("focus-space", RefusalKind::NoWorkspace);
        assert!(!r.retry_meaningful);
    }

    #[test]
    fn refusal_typed_ineligible_window_is_not_retryable() {
        let r = Refusal::typed("maximize", RefusalKind::IneligibleWindow);
        assert!(!r.retry_meaningful);
    }

    #[test]
    fn refusal_typed_no_available_area_is_not_retryable() {
        let r = Refusal::typed("split", RefusalKind::NoAvailableArea);
        assert!(!r.retry_meaningful);
    }

    #[test]
    fn refusal_with_retry_overrides_default() {
        let r = Refusal::typed("maximize", RefusalKind::IneligibleWindow).with_retry(true);
        assert!(r.retry_meaningful);
    }

    #[test]
    fn refusal_labels_are_stable() {
        assert_eq!(RefusalKind::NoWorkspace.label(), "no-workspace");
        assert_eq!(RefusalKind::Deferred.label(), "deferred");
        assert_eq!(RefusalKind::HoldConflict.label(), "hold-conflict");
    }

    #[test]
    fn refusal_serializes_roundtrip() {
        let r = Refusal::typed("focus-space", RefusalKind::HoldConflict);
        let json = serde_json::to_string(&r).unwrap();
        let back: Refusal = serde_json::from_str(&json).unwrap();
        assert_eq!(back.name, "focus-space");
        assert_eq!(back.kind, Some(RefusalKind::HoldConflict));
        assert!(back.retry_meaningful);
    }

    #[test]
    fn refusal_subject_alias_returns_name() {
        let r = Refusal::new("test-refusal", "some reason", false);
        assert_eq!(r.subject(), "test-refusal");
    }

    #[test]
    fn from_kind_is_equivalent_to_typed() {
        let from_typed = Refusal::typed("workspace", RefusalKind::Suspended);
        let from_kind = Refusal::from_kind("workspace", RefusalKind::Suspended);
        assert_eq!(from_kind.name, from_typed.name);
        assert_eq!(from_kind.reason, from_typed.reason);
        assert_eq!(from_kind.retry_meaningful, from_typed.retry_meaningful);
        assert_eq!(from_kind.kind, from_typed.kind);
    }
}
