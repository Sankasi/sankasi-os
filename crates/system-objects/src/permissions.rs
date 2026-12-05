//! Permission model for system objects (row 690 §3, §6).
//!
//! Provides a capability-token and policy-grant based permission system that
//! integrates with the tenancy RBAC+ABAC policy engine. Every object read,
//! write and action passes through [`PermissionChecker`] before the adapter
//! executes the operation. Sensitive fields are redacted unless explicitly
//! granted. Consent-required actions produce [`PermissionDecision::Confirm`]
//! so the caller can prompt the user before proceeding.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// The result of a permission check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionDecision {
    /// The operation is allowed; proceed.
    Allow,
    /// The operation requires explicit user confirmation before proceeding.
    /// The `reason` field describes what the user should be told.
    Confirm { reason: String },
    /// The operation is denied. The `reason` field explains why.
    Deny { reason: String },
}

impl PermissionDecision {
    pub fn is_allowed(&self) -> bool {
        matches!(self, Self::Allow)
    }

    pub fn requires_confirmation(&self) -> bool {
        matches!(self, Self::Confirm { .. })
    }

    pub fn is_denied(&self) -> bool {
        matches!(self, Self::Deny { .. })
    }
}

/// Access level for an object operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessLevel {
    /// Read-only access to non-sensitive fields.
    Read,
    /// Read access including sensitive fields.
    ReadSensitive,
    /// Write/mutate access (includes read).
    Write,
    /// Administrative access (includes all other levels).
    Admin,
}

/// A capability token granting scoped access to system objects.
///
/// Tokens are short-lived, bearer-style credentials issued by the platform
/// identity service. They encode *what* the holder can do, not *who* they are
/// (identity is established separately via the tenancy layer).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityToken {
    /// Unique token ID for audit and revocation.
    pub id: Uuid,
    /// The actor (user ID, agent ID, or service name) this token represents.
    pub actor: String,
    /// Object types this token grants access to (e.g., `["Window", "Setting"]`).
    /// Empty means all types.
    pub object_types: Vec<String>,
    /// Specific object IDs this token grants access to. Empty means all objects
    /// of the allowed types.
    pub object_ids: Vec<String>,
    /// Maximum access level granted by this token.
    pub access_level: AccessLevel,
    /// Actions explicitly allowed by this token (e.g., `["focus", "close"]`).
    /// Empty means all actions up to the access level.
    pub allowed_actions: Vec<String>,
    /// Sensitive fields this token grants read access to.
    /// Only relevant when `access_level >= ReadSensitive`.
    pub sensitive_fields: Vec<String>,
    /// Whether this token allows confirmation-bypassing for actions that
    /// normally require user consent. Never true for agent-issued tokens.
    pub auto_confirm: bool,
    /// Token expiry as Unix timestamp seconds. Expired tokens are always denied.
    pub expires_at: i64,
}

impl CapabilityToken {
    /// Check whether this token has expired given the current time.
    pub fn is_expired(&self, now_unix_secs: i64) -> bool {
        now_unix_secs > self.expires_at
    }

    /// Check whether this token covers the given object type.
    pub fn covers_type(&self, object_type: &str) -> bool {
        self.object_types.is_empty() || self.object_types.iter().any(|t| t == object_type)
    }

    /// Check whether this token covers the given object ID.
    pub fn covers_id(&self, object_id: &str) -> bool {
        self.object_ids.is_empty() || self.object_ids.iter().any(|id| id == object_id)
    }

    /// Check whether this token grants at least the required access level.
    pub fn grants_level(&self, required: AccessLevel) -> bool {
        level_rank(self.access_level) >= level_rank(required)
    }

    /// Check whether this token allows the given action.
    pub fn allows_action(&self, action: &str) -> bool {
        self.allowed_actions.is_empty() || self.allowed_actions.iter().any(|a| a == action)
    }

    /// Check whether this token grants access to a specific sensitive field.
    pub fn grants_sensitive_field(&self, field: &str) -> bool {
        self.sensitive_fields.iter().any(|f| f == field)
    }
}

fn level_rank(level: AccessLevel) -> u8 {
    match level {
        AccessLevel::Read => 0,
        AccessLevel::ReadSensitive => 1,
        AccessLevel::Write => 2,
        AccessLevel::Admin => 3,
    }
}

/// A persistent policy grant stored in the platform policy store.
///
/// Unlike capability tokens (which are ephemeral bearer credentials), grants
/// are durable RBAC/ABAC rules evaluated by the tenancy policy engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyGrant {
    pub id: Uuid,
    /// Human-readable description of what this grant permits.
    pub description: String,
    /// Object type pattern (e.g., `"Window"`, `"Setting"`).
    pub object_type: String,
    /// Object ID pattern; `"*"` means all objects of the type.
    pub object_id_pattern: String,
    /// Access level granted.
    pub access_level: AccessLevel,
    /// Actions covered; empty means all actions at the granted level.
    pub actions: Vec<String>,
    /// Sensitive fields covered; empty means none.
    pub sensitive_fields: Vec<String>,
    /// Whether this grant auto-confirms consent-required actions.
    pub auto_confirm: bool,
}

impl PolicyGrant {
    /// Check whether this grant matches the given object type and ID.
    pub fn matches(&self, object_type: &str, object_id: &str) -> bool {
        if self.object_type != object_type {
            return false;
        }
        self.object_id_pattern == "*" || self.object_id_pattern == object_id
    }
}

/// Configuration for which actions require user confirmation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsentPolicy {
    /// Actions that always require confirmation regardless of token/grant.
    pub always_confirm: HashSet<String>,
    /// Per-object-type actions requiring confirmation.
    pub confirm_by_type: HashMap<String, HashSet<String>>,
}

impl Default for ConsentPolicy {
    fn default() -> Self {
        let mut always = HashSet::new();
        // Destructive or high-impact actions always need confirmation.
        always.insert("uninstall".to_string());
        always.insert("delete".to_string());

        let mut by_type = HashMap::new();
        let mut ws_actions = HashSet::new();
        ws_actions.insert("delete".to_string());
        by_type.insert("Workspace".to_string(), ws_actions);

        let mut app_actions = HashSet::new();
        app_actions.insert("uninstall".to_string());
        by_type.insert("App".to_string(), app_actions);

        Self {
            always_confirm: always,
            confirm_by_type: by_type,
        }
    }
}

impl ConsentPolicy {
    /// Returns true if the given action on the given object type requires
    /// user confirmation.
    pub fn requires_confirmation(&self, object_type: &str, action: &str) -> bool {
        if self.always_confirm.contains(action) {
            return true;
        }
        self.confirm_by_type
            .get(object_type)
            .map(|actions| actions.contains(action))
            .unwrap_or(false)
    }
}

/// Evaluates permissions for system object operations.
///
/// Combines capability tokens, policy grants and consent policies to produce
/// a [`PermissionDecision`] for each operation.
pub struct PermissionChecker {
    grants: Vec<PolicyGrant>,
    consent: ConsentPolicy,
}

impl PermissionChecker {
    /// Create a checker with the given policy grants and consent configuration.
    pub fn new(grants: Vec<PolicyGrant>, consent: ConsentPolicy) -> Self {
        Self { grants, consent }
    }

    /// Create a checker with default consent policy and no grants (default deny).
    pub fn default_deny() -> Self {
        Self {
            grants: Vec::new(),
            consent: ConsentPolicy::default(),
        }
    }

    /// Check whether a read operation is permitted.
    pub fn check_read(
        &self,
        token: Option<&CapabilityToken>,
        object_type: &str,
        object_id: &str,
        now_unix_secs: i64,
    ) -> PermissionDecision {
        // Token-based check first.
        if let Some(tok) = token {
            if tok.is_expired(now_unix_secs) {
                return PermissionDecision::Deny {
                    reason: "capability token expired".into(),
                };
            }
            if !tok.covers_type(object_type) {
                return PermissionDecision::Deny {
                    reason: format!("token does not cover object type `{}`", object_type),
                };
            }
            if !tok.covers_id(object_id) {
                return PermissionDecision::Deny {
                    reason: format!("token does not cover object `{}`", object_id),
                };
            }
            if !tok.grants_level(AccessLevel::Read) {
                return PermissionDecision::Deny {
                    reason: "token does not grant read access".into(),
                };
            }
            return PermissionDecision::Allow;
        }

        // Fall back to policy grants.
        for grant in &self.grants {
            if grant.matches(object_type, object_id)
                && level_rank(grant.access_level) >= level_rank(AccessLevel::Read)
            {
                return PermissionDecision::Allow;
            }
        }

        PermissionDecision::Deny {
            reason: "no matching token or policy grant for read access".into(),
        }
    }

    /// Check whether a write/action operation is permitted.
    ///
    /// Returns `Confirm` if the action requires user consent and the token
    /// does not have `auto_confirm` set.
    pub fn check_action(
        &self,
        token: Option<&CapabilityToken>,
        object_type: &str,
        object_id: &str,
        action: &str,
        now_unix_secs: i64,
    ) -> PermissionDecision {
        // Check consent requirement first (applies regardless of auth).
        let needs_consent = self.consent.requires_confirmation(object_type, action);

        // Token-based check.
        if let Some(tok) = token {
            if tok.is_expired(now_unix_secs) {
                return PermissionDecision::Deny {
                    reason: "capability token expired".into(),
                };
            }
            if !tok.covers_type(object_type) {
                return PermissionDecision::Deny {
                    reason: format!("token does not cover object type `{}`", object_type),
                };
            }
            if !tok.covers_id(object_id) {
                return PermissionDecision::Deny {
                    reason: format!("token does not cover object `{}`", object_id),
                };
            }
            if !tok.grants_level(AccessLevel::Write) {
                return PermissionDecision::Deny {
                    reason: "token does not grant write access".into(),
                };
            }
            if !tok.allows_action(action) {
                return PermissionDecision::Deny {
                    reason: format!("token does not allow action `{}`", action),
                };
            }
            // Token is valid; check if consent is needed and not auto-confirmed.
            if needs_consent && !tok.auto_confirm {
                return PermissionDecision::Confirm {
                    reason: format!(
                        "action `{}` on {} `{}` requires user confirmation",
                        action, object_type, object_id
                    ),
                };
            }
            return PermissionDecision::Allow;
        }

        // Fall back to policy grants.
        for grant in &self.grants {
            if grant.matches(object_type, object_id)
                && level_rank(grant.access_level) >= level_rank(AccessLevel::Write)
                && (grant.actions.is_empty() || grant.actions.iter().any(|a| a == action))
            {
                if needs_consent && !grant.auto_confirm {
                    return PermissionDecision::Confirm {
                        reason: format!(
                            "action `{}` on {} `{}` requires user confirmation",
                            action, object_type, object_id
                        ),
                    };
                }
                return PermissionDecision::Allow;
            }
        }

        PermissionDecision::Deny {
            reason: format!(
                "no matching token or policy grant for action `{}` on {} `{}`",
                action, object_type, object_id
            ),
        }
    }

    /// Filter sensitive fields from an object response based on the token's grants.
    ///
    /// Returns the set of field names that should be **redacted** (removed or
    /// replaced with null) from the response.
    pub fn redacted_fields(
        &self,
        token: Option<&CapabilityToken>,
        object_type: &str,
        sensitive_field_names: &[&str],
    ) -> Vec<String> {
        let mut redacted = Vec::new();
        for field in sensitive_field_names {
            let granted = token
                .map(|tok| {
                    tok.grants_level(AccessLevel::ReadSensitive)
                        && tok.grants_sensitive_field(field)
                })
                .unwrap_or(false);

            let grant_covers = self.grants.iter().any(|g| {
                g.object_type == object_type
                    && level_rank(g.access_level) >= level_rank(AccessLevel::ReadSensitive)
                    && g.sensitive_fields.iter().any(|f| f == *field)
            });

            if !granted && !grant_covers {
                redacted.push(field.to_string());
            }
        }
        redacted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_token(
        types: Vec<&str>,
        ids: Vec<&str>,
        level: AccessLevel,
        actions: Vec<&str>,
        auto_confirm: bool,
        ttl_secs: i64,
    ) -> CapabilityToken {
        CapabilityToken {
            id: Uuid::new_v4(),
            actor: "test-agent".into(),
            object_types: types.into_iter().map(String::from).collect(),
            object_ids: ids.into_iter().map(String::from).collect(),
            access_level: level,
            allowed_actions: actions.into_iter().map(String::from).collect(),
            sensitive_fields: Vec::new(),
            auto_confirm,
            expires_at: 1_700_000_000 + ttl_secs,
        }
    }

    fn make_grant(
        obj_type: &str,
        id_pattern: &str,
        level: AccessLevel,
        actions: Vec<&str>,
        auto_confirm: bool,
    ) -> PolicyGrant {
        PolicyGrant {
            id: Uuid::new_v4(),
            description: "test grant".into(),
            object_type: obj_type.into(),
            object_id_pattern: id_pattern.into(),
            access_level: level,
            actions: actions.into_iter().map(String::from).collect(),
            sensitive_fields: Vec::new(),
            auto_confirm,
        }
    }

    // --- Token-based checks ---

    #[test]
    fn valid_token_allows_read() {
        let checker = PermissionChecker::default_deny();
        let token = make_token(
            vec!["Window"],
            vec![],
            AccessLevel::Read,
            vec![],
            false,
            3600,
        );
        let decision = checker.check_read(Some(&token), "Window", "win-1", 1_700_000_000);
        assert!(decision.is_allowed());
    }

    #[test]
    fn expired_token_denies_read() {
        let checker = PermissionChecker::default_deny();
        let token = make_token(vec!["Window"], vec![], AccessLevel::Read, vec![], false, -1);
        let decision = checker.check_read(Some(&token), "Window", "win-1", 1_700_000_000);
        assert!(decision.is_denied());
    }

    #[test]
    fn wrong_type_denies_read() {
        let checker = PermissionChecker::default_deny();
        let token = make_token(
            vec!["Setting"],
            vec![],
            AccessLevel::Read,
            vec![],
            false,
            3600,
        );
        let decision = checker.check_read(Some(&token), "Window", "win-1", 1_700_000_000);
        assert!(decision.is_denied());
    }

    #[test]
    fn wrong_id_denies_read() {
        let checker = PermissionChecker::default_deny();
        let token = make_token(
            vec!["Window"],
            vec!["win-2"],
            AccessLevel::Read,
            vec![],
            false,
            3600,
        );
        let decision = checker.check_read(Some(&token), "Window", "win-1", 1_700_000_000);
        assert!(decision.is_denied());
    }

    #[test]
    fn no_token_no_grant_denies_read() {
        let checker = PermissionChecker::default_deny();
        let decision = checker.check_read(None, "Window", "win-1", 1_700_000_000);
        assert!(decision.is_denied());
    }

    // --- Action checks with consent ---

    #[test]
    fn action_with_auto_confirm_allows() {
        let checker = PermissionChecker::default_deny();
        let token = make_token(
            vec!["App"],
            vec![],
            AccessLevel::Write,
            vec!["uninstall"],
            true, // auto_confirm
            3600,
        );
        let decision =
            checker.check_action(Some(&token), "App", "browser", "uninstall", 1_700_000_000);
        assert!(decision.is_allowed());
    }

    #[test]
    fn action_without_auto_confirm_requires_confirmation() {
        let checker = PermissionChecker::default_deny();
        let token = make_token(
            vec!["App"],
            vec![],
            AccessLevel::Write,
            vec!["uninstall"],
            false, // no auto_confirm
            3600,
        );
        let decision =
            checker.check_action(Some(&token), "App", "browser", "uninstall", 1_700_000_000);
        assert!(decision.requires_confirmation());
    }

    #[test]
    fn non_consent_action_allows_without_auto_confirm() {
        let checker = PermissionChecker::default_deny();
        let token = make_token(
            vec!["Window"],
            vec![],
            AccessLevel::Write,
            vec!["focus"],
            false,
            3600,
        );
        let decision =
            checker.check_action(Some(&token), "Window", "win-1", "focus", 1_700_000_000);
        assert!(decision.is_allowed());
    }

    #[test]
    fn disallowed_action_denies() {
        let checker = PermissionChecker::default_deny();
        let token = make_token(
            vec!["Window"],
            vec![],
            AccessLevel::Write,
            vec!["focus"], // only focus allowed
            false,
            3600,
        );
        let decision = checker.check_action(
            Some(&token),
            "Window",
            "win-1",
            "close", // not in allowed list
            1_700_000_000,
        );
        assert!(decision.is_denied());
    }

    #[test]
    fn read_only_token_denies_write_action() {
        let checker = PermissionChecker::default_deny();
        let token = make_token(
            vec!["Window"],
            vec![],
            AccessLevel::Read,
            vec![],
            false,
            3600,
        );
        let decision =
            checker.check_action(Some(&token), "Window", "win-1", "close", 1_700_000_000);
        assert!(decision.is_denied());
    }

    // --- Policy grant fallback ---

    #[test]
    fn grant_allows_read_when_no_token() {
        let grant = make_grant("Window", "*", AccessLevel::Read, vec![], false);
        let checker = PermissionChecker::new(vec![grant], ConsentPolicy::default());
        let decision = checker.check_read(None, "Window", "win-1", 1_700_000_000);
        assert!(decision.is_allowed());
    }

    #[test]
    fn grant_allows_action_with_auto_confirm() {
        let grant = make_grant("App", "*", AccessLevel::Write, vec!["uninstall"], true);
        let checker = PermissionChecker::new(vec![grant], ConsentPolicy::default());
        let decision = checker.check_action(None, "App", "browser", "uninstall", 1_700_000_000);
        assert!(decision.is_allowed());
    }

    #[test]
    fn grant_requires_confirmation_without_auto_confirm() {
        let grant = make_grant("App", "*", AccessLevel::Write, vec!["uninstall"], false);
        let checker = PermissionChecker::new(vec![grant], ConsentPolicy::default());
        let decision = checker.check_action(None, "App", "browser", "uninstall", 1_700_000_000);
        assert!(decision.requires_confirmation());
    }

    #[test]
    fn grant_wildcard_id_matches_any_object() {
        let grant = make_grant("Setting", "*", AccessLevel::Read, vec![], false);
        let checker = PermissionChecker::new(vec![grant], ConsentPolicy::default());
        let decision = checker.check_read(None, "Setting", "appearance.dark_mode", 1_700_000_000);
        assert!(decision.is_allowed());
    }

    #[test]
    fn grant_specific_id_only_matches_that_object() {
        let grant = make_grant(
            "Setting",
            "appearance.dark_mode",
            AccessLevel::Read,
            vec![],
            false,
        );
        let checker = PermissionChecker::new(vec![grant], ConsentPolicy::default());

        let allowed = checker.check_read(None, "Setting", "appearance.dark_mode", 1_700_000_000);
        assert!(allowed.is_allowed());

        let denied = checker.check_read(None, "Setting", "sound.volume", 1_700_000_000);
        assert!(denied.is_denied());
    }

    // --- Sensitive field redaction ---

    #[test]
    fn redacts_sensitive_fields_without_grant() {
        let checker = PermissionChecker::default_deny();
        let token = make_token(
            vec!["Setting"],
            vec![],
            AccessLevel::Read,
            vec![],
            false,
            3600,
        );
        let redacted = checker.redacted_fields(Some(&token), "Setting", &["value", "source"]);
        // Read-level token doesn't grant ReadSensitive, so all sensitive fields redacted.
        assert_eq!(redacted.len(), 2);
    }

    #[test]
    fn no_redaction_with_read_sensitive_and_field_grant() {
        let checker = PermissionChecker::default_deny();
        let mut token = make_token(
            vec!["Setting"],
            vec![],
            AccessLevel::ReadSensitive,
            vec![],
            false,
            3600,
        );
        token.sensitive_fields = vec!["value".into(), "source".into()];
        let redacted = checker.redacted_fields(Some(&token), "Setting", &["value", "source"]);
        assert!(redacted.is_empty());
    }

    #[test]
    fn partial_redaction_when_only_some_fields_granted() {
        let checker = PermissionChecker::default_deny();
        let mut token = make_token(
            vec!["Setting"],
            vec![],
            AccessLevel::ReadSensitive,
            vec![],
            false,
            3600,
        );
        token.sensitive_fields = vec!["value".into()]; // only value, not source
        let redacted = checker.redacted_fields(Some(&token), "Setting", &["value", "source"]);
        assert_eq!(redacted, vec!["source"]);
    }

    // --- Consent policy ---

    #[test]
    fn default_consent_policy_flags_uninstall_and_delete() {
        let policy = ConsentPolicy::default();
        assert!(policy.requires_confirmation("App", "uninstall"));
        assert!(policy.requires_confirmation("Workspace", "delete"));
        assert!(policy.requires_confirmation("File", "delete")); // always_confirm
        assert!(!policy.requires_confirmation("Window", "focus"));
        assert!(!policy.requires_confirmation("Setting", "set"));
    }

    // --- Access level ranking ---

    #[test]
    fn admin_grants_all_lower_levels() {
        let checker = PermissionChecker::default_deny();
        let token = make_token(
            vec!["Window"],
            vec![],
            AccessLevel::Admin,
            vec![],
            false,
            3600,
        );
        assert!(checker
            .check_read(Some(&token), "Window", "win-1", 1_700_000_000)
            .is_allowed());
        assert!(checker
            .check_action(Some(&token), "Window", "win-1", "close", 1_700_000_000)
            .is_allowed());
    }

    #[test]
    fn wildcard_token_covers_all_types_and_ids() {
        let checker = PermissionChecker::default_deny();
        let token = make_token(vec![], vec![], AccessLevel::Read, vec![], false, 3600);
        assert!(checker
            .check_read(Some(&token), "Window", "win-1", 1_700_000_000)
            .is_allowed());
        assert!(checker
            .check_read(Some(&token), "Setting", "x.y", 1_700_000_000)
            .is_allowed());
    }

    // --- Additional coverage for uncovered paths ---

    #[test]
    fn permission_decision_cross_checks() {
        let allow = PermissionDecision::Allow;
        assert!(allow.is_allowed());
        assert!(!allow.requires_confirmation());
        assert!(!allow.is_denied());

        let confirm = PermissionDecision::Confirm { reason: "r".into() };
        assert!(!confirm.is_allowed());
        assert!(confirm.requires_confirmation());
        assert!(!confirm.is_denied());

        let deny = PermissionDecision::Deny { reason: "r".into() };
        assert!(!deny.is_allowed());
        assert!(!deny.requires_confirmation());
        assert!(deny.is_denied());
    }

    #[test]
    fn capability_token_is_expired_boundary() {
        let token = make_token(vec![], vec![], AccessLevel::Read, vec![], false, 100);
        // expires_at = 1_700_000_000 + 100 = 1_700_000_100
        assert!(!token.is_expired(1_700_000_099));
        assert!(!token.is_expired(1_700_000_100));
        assert!(token.is_expired(1_700_000_101));
    }

    #[test]
    fn capability_token_grants_level_ranking() {
        let read_token = make_token(vec![], vec![], AccessLevel::Read, vec![], false, 3600);
        assert!(read_token.grants_level(AccessLevel::Read));
        assert!(!read_token.grants_level(AccessLevel::ReadSensitive));
        assert!(!read_token.grants_level(AccessLevel::Write));
        assert!(!read_token.grants_level(AccessLevel::Admin));

        let admin_token = make_token(vec![], vec![], AccessLevel::Admin, vec![], false, 3600);
        assert!(admin_token.grants_level(AccessLevel::Read));
        assert!(admin_token.grants_level(AccessLevel::ReadSensitive));
        assert!(admin_token.grants_level(AccessLevel::Write));
        assert!(admin_token.grants_level(AccessLevel::Admin));
    }

    #[test]
    fn capability_token_allows_action_empty_list_means_all() {
        let token = make_token(vec![], vec![], AccessLevel::Write, vec![], false, 3600);
        assert!(token.allows_action("anything"));
        assert!(token.allows_action("focus"));
    }

    #[test]
    fn policy_grant_matches_wildcard_and_specific() {
        let wildcard = make_grant("Window", "*", AccessLevel::Read, vec![], false);
        assert!(wildcard.matches("Window", "any-id"));
        assert!(wildcard.matches("Window", "win-1"));
        assert!(!wildcard.matches("Setting", "any-id"));

        let specific = make_grant("Window", "win-1", AccessLevel::Read, vec![], false);
        assert!(specific.matches("Window", "win-1"));
        assert!(!specific.matches("Window", "win-2"));
    }

    #[test]
    fn consent_policy_custom_configuration() {
        use std::collections::{HashMap, HashSet};
        let mut always = HashSet::new();
        always.insert("dangerous".to_string());
        let mut by_type = HashMap::new();
        let mut window_actions = HashSet::new();
        window_actions.insert("resize".to_string());
        by_type.insert("Window".to_string(), window_actions);

        let policy = ConsentPolicy {
            always_confirm: always,
            confirm_by_type: by_type,
        };
        assert!(policy.requires_confirmation("AnyType", "dangerous"));
        assert!(policy.requires_confirmation("Window", "resize"));
        assert!(!policy.requires_confirmation("Window", "focus"));
        assert!(!policy.requires_confirmation("Setting", "resize"));
    }

    #[test]
    fn check_read_with_grant_fallback_for_specific_id() {
        let grant = make_grant("Window", "win-1", AccessLevel::Read, vec![], false);
        let checker = PermissionChecker::new(vec![grant], ConsentPolicy::default());
        assert!(checker.check_read(None, "Window", "win-1", 1_700_000_000).is_allowed());
        assert!(checker.check_read(None, "Window", "win-2", 1_700_000_000).is_denied());
    }

    #[test]
    fn check_action_with_grant_fallback_denied() {
        let grant = make_grant("Window", "*", AccessLevel::Read, vec![], false);
        let checker = PermissionChecker::new(vec![grant], ConsentPolicy::default());
        // Read-level grant doesn't allow write actions
        assert!(checker.check_action(None, "Window", "win-1", "close", 1_700_000_000).is_denied());
    }

    #[test]
    fn redacted_fields_with_grant_based_sensitive_access() {
        let mut grant = make_grant("Setting", "*", AccessLevel::ReadSensitive, vec![], false);
        grant.sensitive_fields = vec!["value".into()];
        let checker = PermissionChecker::new(vec![grant], ConsentPolicy::default());
        let redacted = checker.redacted_fields(None, "Setting", &["value", "source"]);
        assert_eq!(redacted, vec!["source"]);
    }

    #[test]
    fn access_level_serialization_roundtrip() {
        for level in [AccessLevel::Read, AccessLevel::ReadSensitive, AccessLevel::Write, AccessLevel::Admin] {
            let json = serde_json::to_string(&level).expect("serialize");
            let back: AccessLevel = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(back, level);
        }
    }
}
