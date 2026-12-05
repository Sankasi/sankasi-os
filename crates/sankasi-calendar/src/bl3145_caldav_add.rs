//! BL3145: Calendar "Add Account" sheet — CalDAV account addition model.
//!
//! Collects CalDAV URL, username, password; validates connectivity with
//! PROPFIND before saving credentials to libsecret; success adds account
//! to sidebar with geometry.quick animation (fluid.md Appendix B).

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Duration of the sidebar entry slide-in animation (geometry.quick per fluid.md Appendix B).
pub const SIDEBAR_ANIMATION_MS: u64 = 280;

/// Maximum time to wait for initial sync after adding an account.
pub const INITIAL_SYNC_TIMEOUT_SECS: u64 = 10;

/// PROPFIND request body for CalDAV connectivity validation.
pub const PROPFIND_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
  <d:prop>
    <d:displayname/>
    <c:supported-calendar-component-set/>
  </d:prop>
</d:propfind>"#;

/// Expected HTTP status code for a successful PROPFIND on a CalDAV endpoint.
pub const PROPFIND_SUCCESS_STATUS: u16 = 207;

/// libsecret schema name for CalDAV credentials.
pub const SECRET_SCHEMA_NAME: &str = "org.sankasi.calendar.caldav";

// ---------------------------------------------------------------------------
// Account model
// ---------------------------------------------------------------------------

/// A CalDAV account configured by the user.
#[derive(Clone, Debug, PartialEq)]
pub struct CalDavAccount {
    /// Display name for the sidebar (derived from server or user input).
    pub display_name: String,
    /// The CalDAV server URL.
    pub url: String,
    /// Username for authentication.
    pub username: String,
    /// Whether this account is currently enabled.
    pub enabled: bool,
}

/// Result of validating a CalDAV connection via PROPFIND.
#[derive(Clone, Debug, PartialEq)]
pub enum ValidationResult {
    /// Connection succeeded; server responded with expected status.
    Success { display_name: Option<String> },
    /// Authentication failed (401/403).
    AuthFailed,
    /// Server unreachable or timed out.
    Unreachable,
    /// Server responded but is not a valid CalDAV endpoint.
    InvalidEndpoint,
}

/// State of the Add Account sheet.
#[derive(Clone, Debug, PartialEq)]
pub enum AddAccountState {
    /// User is filling in the form fields.
    Editing,
    /// PROPFIND validation is in progress.
    Validating,
    /// Validation succeeded; credentials saved, sidebar entry animating in.
    Saved,
    /// Validation or save failed with an error message.
    Error(String),
}

// ---------------------------------------------------------------------------
// Validation logic
// ---------------------------------------------------------------------------

/// Validate that a URL looks like a plausible CalDAV endpoint.
///
/// Checks: non-empty, starts with http:// or https://, has a host component.
pub fn validate_url(url: &str) -> Result<(), &'static str> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("URL is required");
    }
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err("URL must start with http:// or https://");
    }
    // Must have something after the scheme.
    let after_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or("");
    if after_scheme.is_empty() || !after_scheme.contains('.') {
        return Err("URL must contain a valid hostname");
    }
    Ok(())
}

/// Check whether all required fields are non-empty for submission.
pub fn fields_complete(url: &str, username: &str, password: &str) -> bool {
    !url.trim().is_empty() && !username.trim().is_empty() && !password.is_empty()
}

/// Interpret an HTTP status code from a PROPFIND response as a validation result.
pub fn interpret_propfind_status(status: u16, body: &str) -> ValidationResult {
    match status {
        207 => {
            // Try to extract display name from the multistatus XML response.
            let display_name = extract_display_name(body);
            ValidationResult::Success { display_name }
        }
        401 | 403 => ValidationResult::AuthFailed,
        404 => ValidationResult::InvalidEndpoint,
        _ if status >= 500 => ValidationResult::Unreachable,
        _ => ValidationResult::InvalidEndpoint,
    }
}

/// Extract the display name from a CalDAV PROPFIND multistatus XML body.
///
/// Looks for `<d:displayname>` or `<displayname>` tags. Returns None if not found.
pub fn extract_display_name(xml_body: &str) -> Option<String> {
    // Simple tag extraction without pulling in an XML parser dependency.
    let markers = ["<d:displayname>", "<displayname>"];
    let end_markers = ["</d:displayname>", "</displayname>"];

    for (start, end) in markers.iter().zip(end_markers.iter()) {
        if let Some(start_pos) = xml_body.find(start) {
            let content_start = start_pos + start.len();
            if let Some(end_pos) = xml_body[content_start..].find(end) {
                let name = xml_body[content_start..content_start + end_pos]
                    .trim()
                    .to_string();
                if !name.is_empty() {
                    return Some(name);
                }
            }
        }
    }
    None
}

/// Generate the sidebar entry key for a CalDAV account.
pub fn sidebar_key(url: &str, username: &str) -> String {
    format!("caldav:{}@{}", username.trim(), url.trim().trim_end_matches('/'))
}

// ---------------------------------------------------------------------------
// BL3145 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3145_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3145_sidebar_animation_is_geometry_quick() {
        assert_eq!(
            SIDEBAR_ANIMATION_MS, 280,
            "BL3145: sidebar animation must be geometry.quick (280 ms) per fluid.md Appendix B"
        );
    }

    #[test]
    fn bl3145_initial_sync_timeout_is_10s() {
        assert_eq!(
            INITIAL_SYNC_TIMEOUT_SECS, 10,
            "BL3145: initial sync must complete within 10 s"
        );
    }

    #[test]
    fn bl3145_propfind_success_status_is_207() {
        assert_eq!(PROPFIND_SUCCESS_STATUS, 207);
    }

    #[test]
    fn bl3145_secret_schema_name() {
        assert_eq!(
            SECRET_SCHEMA_NAME, "org.sankasi.calendar.caldav",
            "BL3145: credentials must be stored under org.sankasi.calendar.caldav schema"
        );
    }

    // -- URL validation ---------------------------------------------------

    #[test]
    fn bl3145_valid_https_url() {
        assert!(validate_url("https://caldav.example.com/dav").is_ok());
    }

    #[test]
    fn bl3145_valid_http_url() {
        assert!(validate_url("http://local.server.test/caldav").is_ok());
    }

    #[test]
    fn bl3145_empty_url_rejected() {
        assert!(validate_url("").is_err());
        assert!(validate_url("   ").is_err());
    }

    #[test]
    fn bl3145_no_scheme_rejected() {
        assert!(validate_url("caldav.example.com").is_err());
    }

    #[test]
    fn bl3145_ftp_scheme_rejected() {
        assert!(validate_url("ftp://example.com").is_err());
    }

    #[test]
    fn bl3145_scheme_only_rejected() {
        assert!(validate_url("https://").is_err());
    }

    // -- Field completeness -----------------------------------------------

    #[test]
    fn bl3145_all_fields_present() {
        assert!(fields_complete("https://example.com", "user", "pass"));
    }

    #[test]
    fn bl3145_missing_password() {
        assert!(!fields_complete("https://example.com", "user", ""));
    }

    #[test]
    fn bl3145_missing_username() {
        assert!(!fields_complete("https://example.com", "", "pass"));
    }

    #[test]
    fn bl3145_missing_url() {
        assert!(!fields_complete("", "user", "pass"));
    }

    // -- PROPFIND interpretation ------------------------------------------

    #[test]
    fn bl3145_propfind_207_is_success() {
        let result = interpret_propfind_status(207, "");
        assert!(matches!(result, ValidationResult::Success { .. }));
    }

    #[test]
    fn bl3145_propfind_401_is_auth_failed() {
        assert_eq!(interpret_propfind_status(401, ""), ValidationResult::AuthFailed);
    }

    #[test]
    fn bl3145_propfind_403_is_auth_failed() {
        assert_eq!(interpret_propfind_status(403, ""), ValidationResult::AuthFailed);
    }

    #[test]
    fn bl3145_propfind_404_is_invalid_endpoint() {
        assert_eq!(
            interpret_propfind_status(404, ""),
            ValidationResult::InvalidEndpoint
        );
    }

    #[test]
    fn bl3145_propfind_500_is_unreachable() {
        assert_eq!(interpret_propfind_status(500, ""), ValidationResult::Unreachable);
    }

    #[test]
    fn bl3145_propfind_503_is_unreachable() {
        assert_eq!(interpret_propfind_status(503, ""), ValidationResult::Unreachable);
    }

    // -- Display name extraction ------------------------------------------

    #[test]
    fn bl3145_extract_display_name_from_dav_namespace() {
        let xml = r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:"><d:response><d:propstat><d:prop><d:displayname>My Calendar</d:displayname></d:prop></d:propstat></d:response></d:multistatus>"#;
        assert_eq!(extract_display_name(xml), Some("My Calendar".to_string()));
    }

    #[test]
    fn bl3145_extract_display_name_without_namespace() {
        let xml = "<response><prop><displayname>Work</displayname></prop></response>";
        assert_eq!(extract_display_name(xml), Some("Work".to_string()));
    }

    #[test]
    fn bl3145_extract_display_name_not_found() {
        let xml = "<response><prop><resourcetype><collection/></resourcetype></prop></response>";
        assert_eq!(extract_display_name(xml), None);
    }

    #[test]
    fn bl3145_extract_display_name_empty_body() {
        assert_eq!(extract_display_name(""), None);
    }

    #[test]
    fn bl3145_propfind_207_with_display_name() {
        let xml = "<d:multistatus><d:response><d:prop><d:displayname>Personal</d:displayname></d:prop></d:response></d:multistatus>";
        let result = interpret_propfind_status(207, xml);
        match result {
            ValidationResult::Success { display_name } => {
                assert_eq!(display_name, Some("Personal".to_string()));
            }
            other => panic!("Expected Success, got {:?}", other),
        }
    }

    // -- Sidebar key generation -------------------------------------------

    #[test]
    fn bl3145_sidebar_key_format() {
        let key = sidebar_key("https://caldav.example.com/dav/", "alice");
        assert_eq!(key, "caldav:alice@https://caldav.example.com/dav");
    }

    #[test]
    fn bl3145_sidebar_key_trims_whitespace() {
        let key = sidebar_key("  https://example.com/  ", "  bob  ");
        assert_eq!(key, "caldav:bob@https://example.com");
    }

    // -- Account model ----------------------------------------------------

    #[test]
    fn bl3145_account_creation() {
        let account = CalDavAccount {
            display_name: "Work Calendar".to_string(),
            url: "https://caldav.example.com/dav".to_string(),
            username: "alice".to_string(),
            enabled: true,
        };
        assert_eq!(account.display_name, "Work Calendar");
        assert!(account.enabled);
    }

    // -- Add account state machine ----------------------------------------

    #[test]
    fn bl3145_state_transitions() {
        // Verify all states are constructible.
        let editing = AddAccountState::Editing;
        let validating = AddAccountState::Validating;
        let saved = AddAccountState::Saved;
        let error = AddAccountState::Error("Connection failed".to_string());

        assert_eq!(editing, AddAccountState::Editing);
        assert_eq!(validating, AddAccountState::Validating);
        assert_eq!(saved, AddAccountState::Saved);
        assert!(matches!(error, AddAccountState::Error(_)));
    }

    // -- PROPFIND body constant -------------------------------------------

    #[test]
    fn bl3145_propfind_body_contains_required_props() {
        assert!(
            PROPFIND_BODY.contains("displayname"),
            "BL3145: PROPFIND must request displayname"
        );
        assert!(
            PROPFIND_BODY.contains("supported-calendar-component-set"),
            "BL3145: PROPFIND must request supported-calendar-component-set"
        );
        assert!(
            PROPFIND_BODY.contains("propfind"),
            "BL3145: PROPFIND body must be a propfind request"
        );
    }
}