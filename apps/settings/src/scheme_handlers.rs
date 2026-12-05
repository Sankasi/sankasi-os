//! BL2797: URL scheme handler defaults for the Default Apps pane.
//!
//! Settings → Default Apps includes a Schemes section listing http, https,
//! mailto, tel, and custom schemes; each shows the current handler app.
//! Changing a scheme updates `x-scheme-handler/<scheme>` via xdg-mime.
//!
//! Design decision: scheme handlers are distinct from file MIME types and
//! deserve their own section per popup-review.md §3.

use std::process::Command;

/// Well-known URL schemes shown in the Schemes section.
pub const WELL_KNOWN_SCHEMES: [&str; 4] = ["http", "https", "mailto", "tel"];

/// The xdg-mime type prefix for URL scheme handlers.
pub const SCHEME_MIME_PREFIX: &str = "x-scheme-handler/";

/// Build the full MIME type for a URL scheme (e.g., "x-scheme-handler/mailto").
pub fn scheme_mime_type(scheme: &str) -> String {
    format!("{}{}", SCHEME_MIME_PREFIX, scheme)
}

/// Extract the scheme name from a MIME type like "x-scheme-handler/http".
/// Returns None if the string doesn't start with the prefix.
pub fn mime_to_scheme(mime: &str) -> Option<&str> {
    mime.strip_prefix(SCHEME_MIME_PREFIX)
}

/// Query the current default handler for a URL scheme via xdg-mime.
/// Returns the .desktop file name (e.g., "thunderbird.desktop") or None.
pub fn query_scheme_handler(scheme: &str) -> Option<String> {
    let mime = scheme_mime_type(scheme);
    let output = Command::new("xdg-mime")
        .args(["query", "default", &mime])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Set the default handler for a URL scheme via xdg-mime.
/// Returns Ok(()) on success, Err with diagnostic message on failure.
pub fn set_scheme_handler(scheme: &str, desktop_file: &str) -> Result<(), String> {
    if scheme.is_empty() || desktop_file.is_empty() {
        return Err("scheme and desktop file must not be empty".into());
    }
    if !desktop_file.ends_with(".desktop") {
        return Err(format!(
            "desktop file must end with .desktop: {}",
            desktop_file
        ));
    }
    let mime = scheme_mime_type(scheme);
    let output = Command::new("xdg-mime")
        .args(["default", desktop_file, &mime])
        .output()
        .map_err(|e| format!("failed to run xdg-mime: {}", e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("xdg-mime default failed: {}", stderr.trim()));
    }
    Ok(())
}

/// Information about one scheme handler row for the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemeEntry {
    /// The URL scheme (e.g., "mailto").
    pub scheme: String,
    /// Human-readable label for the scheme.
    pub label: String,
    /// Current handler .desktop file, or None if unset.
    pub handler: Option<String>,
}

impl SchemeEntry {
    /// Build entries for all well-known schemes by querying xdg-mime.
    pub fn query_all() -> Vec<SchemeEntry> {
        WELL_KNOWN_SCHEMES
            .iter()
            .map(|&scheme| SchemeEntry {
                scheme: scheme.to_string(),
                label: scheme_label(scheme),
                handler: query_scheme_handler(scheme),
            })
            .collect()
    }
}

/// Human-readable label for a well-known scheme.
pub fn scheme_label(scheme: &str) -> String {
    match scheme {
        "http" => "HTTP (Web Links)".to_string(),
        "https" => "HTTPS (Secure Web Links)".to_string(),
        "mailto" => "Mail (mailto)".to_string(),
        "tel" => "Telephone (tel)".to_string(),
        other => other.to_uppercase(),
    }
}

/// Validate that a scheme string is safe for use in xdg-mime commands.
/// Allows alphanumeric, hyphens, dots, and plus signs only.
pub fn valid_scheme(scheme: &str) -> bool {
    !scheme.is_empty()
        && scheme.len() <= 64
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == '+')
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2797_tests {
    use super::*;

    #[test]
    fn bl2797_well_known_schemes_are_four() {
        assert_eq!(
            WELL_KNOWN_SCHEMES.len(),
            4,
            "BL2797: must list 4 well-known schemes"
        );
        assert_eq!(WELL_KNOWN_SCHEMES[0], "http");
        assert_eq!(WELL_KNOWN_SCHEMES[1], "https");
        assert_eq!(WELL_KNOWN_SCHEMES[2], "mailto");
        assert_eq!(WELL_KNOWN_SCHEMES[3], "tel");
    }

    #[test]
    fn bl2797_scheme_mime_type_format() {
        assert_eq!(scheme_mime_type("http"), "x-scheme-handler/http");
        assert_eq!(scheme_mime_type("mailto"), "x-scheme-handler/mailto");
        assert_eq!(scheme_mime_type("tel"), "x-scheme-handler/tel");
    }

    #[test]
    fn bl2797_mime_to_scheme_extracts_correctly() {
        assert_eq!(mime_to_scheme("x-scheme-handler/http"), Some("http"));
        assert_eq!(mime_to_scheme("x-scheme-handler/mailto"), Some("mailto"));
        assert_eq!(mime_to_scheme("text/html"), None);
        assert_eq!(mime_to_scheme(""), None);
    }

    #[test]
    fn bl2797_scheme_labels_are_human_readable() {
        assert_eq!(scheme_label("http"), "HTTP (Web Links)");
        assert_eq!(scheme_label("https"), "HTTPS (Secure Web Links)");
        assert_eq!(scheme_label("mailto"), "Mail (mailto)");
        assert_eq!(scheme_label("tel"), "Telephone (tel)");
        // Unknown schemes get uppercased.
        assert_eq!(scheme_label("custom"), "CUSTOM");
    }

    #[test]
    fn bl2797_valid_scheme_accepts_standard_names() {
        assert!(valid_scheme("http"), "BL2797: http must be valid");
        assert!(valid_scheme("https"), "BL2797: https must be valid");
        assert!(valid_scheme("mailto"), "BL2797: mailto must be valid");
        assert!(valid_scheme("tel"), "BL2797: tel must be valid");
        assert!(
            valid_scheme("my-custom.scheme+ext"),
            "BL2797: hyphens, dots, plus allowed"
        );
    }

    #[test]
    fn bl2797_valid_scheme_rejects_unsafe_characters() {
        assert!(!valid_scheme(""), "BL2797: empty scheme must be invalid");
        assert!(
            !valid_scheme("has space"),
            "BL2797: spaces must be rejected"
        );
        assert!(
            !valid_scheme("has/slash"),
            "BL2797: slashes must be rejected"
        );
        assert!(
            !valid_scheme("has;semicolon"),
            "BL2797: semicolons must be rejected"
        );
        assert!(
            !valid_scheme("has=equals"),
            "BL2797: equals must be rejected"
        );
    }

    #[test]
    fn bl2797_valid_scheme_rejects_overlong() {
        let long = "a".repeat(65);
        assert!(
            !valid_scheme(&long),
            "BL2797: scheme > 64 chars must be rejected"
        );
        let max = "a".repeat(64);
        assert!(valid_scheme(&max), "BL2797: 64-char scheme must be valid");
    }

    #[test]
    fn bl2797_set_handler_rejects_empty_inputs() {
        assert!(
            set_scheme_handler("", "app.desktop").is_err(),
            "BL2797: empty scheme must be rejected"
        );
        assert!(
            set_scheme_handler("http", "").is_err(),
            "BL2797: empty desktop file must be rejected"
        );
    }

    #[test]
    fn bl2797_set_handler_rejects_non_desktop_file() {
        let result = set_scheme_handler("http", "not-a-desktop-file");
        assert!(
            result.is_err(),
            "BL2797: non-.desktop file must be rejected"
        );
        assert!(
            result.unwrap_err().contains(".desktop"),
            "BL2797: error must mention .desktop requirement"
        );
    }

    #[test]
    fn bl2797_scheme_entry_query_all_returns_four_entries() {
        // This test queries real xdg-mime; it should always return 4 entries
        // even if handlers are unset (handler will be None).
        let entries = SchemeEntry::query_all();
        assert_eq!(
            entries.len(),
            4,
            "BL2797: query_all must return 4 entries"
        );
        assert_eq!(entries[0].scheme, "http");
        assert_eq!(entries[1].scheme, "https");
        assert_eq!(entries[2].scheme, "mailto");
        assert_eq!(entries[3].scheme, "tel");
        // Labels must be populated.
        for entry in &entries {
            assert!(
                !entry.label.is_empty(),
                "BL2797: label must not be empty for {}",
                entry.scheme
            );
        }
    }

    #[test]
    fn bl2797_scheme_mime_prefix_is_correct() {
        assert_eq!(
            SCHEME_MIME_PREFIX, "x-scheme-handler/",
            "BL2797: prefix must be x-scheme-handler/"
        );
    }
}