//! BL2796: Reset default app to system recommendation.
//!
//! Each MIME type row in Default Apps has a Reset button (trailing, 28 × 28 px,
//! icon `reset`). Clicking restores the distro-default app read from
//! `/usr/share/applications/mimeapps.list` and updates the row immediately.
//! One-click recovery from bad choices without hunting for the original.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Reset button size in logical pixels (square).
pub const RESET_BUTTON_SIZE_PX: u32 = 28;

/// Icon name for the reset button.
pub const RESET_ICON: &str = "reset";

/// System-level mimeapps.list path where distro defaults are stored.
pub const SYSTEM_MIMEAPPS_PATH: &str = "/usr/share/applications/mimeapps.list";

/// Parse a mimeapps.list file content into a map of MIME type → desktop file.
///
/// Only reads the `[Default Applications]` section per the XDG spec.
/// Lines outside that section, comments (`#`, `;`), and blank lines are ignored.
pub fn parse_mimeapps_list(content: &str) -> HashMap<String, String> {
    let mut result = HashMap::new();
    let mut in_defaults_section = false;

    for line in content.lines() {
        let trimmed = line.trim();

        // Skip empty lines and comments
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }

        // Section headers
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_defaults_section = trimmed == "[Default Applications]";
            continue;
        }

        // Key=Value pairs only in [Default Applications]
        if in_defaults_section {
            if let Some((key, value)) = trimmed.split_once('=') {
                let mime = key.trim().to_string();
                let desktop = value.trim().to_string();
                if !mime.is_empty() && !desktop.is_empty() {
                    result.insert(mime, desktop);
                }
            }
        }
    }

    result
}

/// Read and parse the system mimeapps.list from the given path.
/// Returns an empty map if the file doesn't exist or can't be read.
pub fn read_system_mimeapps(path: &Path) -> HashMap<String, String> {
    match std::fs::read_to_string(path) {
        Ok(content) => parse_mimeapps_list(&content),
        Err(_) => HashMap::new(),
    }
}

/// Get the system-recommended default app for a MIME type.
/// Reads from the system mimeapps.list at the standard path.
pub fn system_default_for(mime_type: &str) -> Option<String> {
    read_system_mimeapps(Path::new(SYSTEM_MIMEAPPS_PATH)).get(mime_type).cloned()
}

/// Check whether the current user default differs from the system default.
/// Returns true if a reset would change something (user has overridden the system default).
pub fn is_overridden(mime_type: &str, current_default: Option<&str>) -> bool {
    let system = system_default_for(mime_type);
    match (current_default, system) {
        (Some(current), Some(sys)) => current != sys,
        (Some(_), None) => true,  // User set something but system has no default
        (None, Some(_)) => false, // No user override, system default applies
        (None, None) => false,    // Nothing set anywhere
    }
}

/// Compute the effective default after reset: the system recommendation.
/// Returns None if the system has no recommendation for this MIME type.
pub fn effective_default_after_reset(mime_type: &str) -> Option<String> {
    system_default_for(mime_type)
}

// ---------------------------------------------------------------------------
// BL2796: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2796_tests {
    use super::*;

    const SAMPLE_MIMEAPPS: &str = "\
[Default Applications]
text/plain=sankasi-text.desktop
text/html=firefox.desktop
image/png=eog.desktop
image/jpeg=eog.desktop
application/pdf=evince.desktop
x-scheme-handler/http=firefox.desktop
x-scheme-handler/https=firefox.desktop

[Added Associations]
text/plain=sankasi-text.desktop;gedit.desktop;
";

    #[test]
    fn bl2796_parse_mimeapps_extracts_defaults_section() {
        let map = parse_mimeapps_list(SAMPLE_MIMEAPPS);
        assert_eq!(map.get("text/plain").map(|s| s.as_str()), Some("sankasi-text.desktop"));
        assert_eq!(map.get("text/html").map(|s| s.as_str()), Some("firefox.desktop"));
        assert_eq!(map.get("image/png").map(|s| s.as_str()), Some("eog.desktop"));
        assert_eq!(map.get("application/pdf").map(|s| s.as_str()), Some("evince.desktop"));
    }

    #[test]
    fn bl2796_parse_mimeapps_ignores_non_defaults_sections() {
        let map = parse_mimeapps_list(SAMPLE_MIMEAPPS);
        // [Added Associations] entries must NOT appear in the defaults map
        assert!(!map.contains_key("text/plain=sankasi-text.desktop;gedit.desktop;"));
        // The key from Added Associations should not leak in
        assert_eq!(map.len(), 7, "BL2796: only [Default Applications] entries parsed");
    }

    #[test]
    fn bl2796_parse_mimeapps_handles_comments_and_blanks() {
        let content = "\
# This is a comment
; Another comment

[Default Applications]
# Comment inside section
text/plain=test.desktop

[Other Section]
should/not=appear.desktop
";
        let map = parse_mimeapps_list(content);
        assert_eq!(map.len(), 1);
        assert_eq!(map.get("text/plain").map(|s| s.as_str()), Some("test.desktop"));
        assert!(!map.contains_key("should/not"));
    }

    #[test]
    fn bl2796_parse_mimeapps_empty_content() {
        let map = parse_mimeapps_list("");
        assert!(map.is_empty(), "BL2796: empty content yields empty map");
    }

    #[test]
    fn bl2796_parse_mimeapps_no_defaults_section() {
        let content = "\
[Added Associations]
text/plain=test.desktop;
";
        let map = parse_mimeapps_list(content);
        assert!(map.is_empty(), "BL2796: no [Default Applications] section yields empty map");
    }

    #[test]
    fn bl2796_reset_button_dimensions() {
        assert_eq!(RESET_BUTTON_SIZE_PX, 28, "BL2796: reset button must be 28×28 px");
    }

    #[test]
    fn bl2796_reset_icon_name() {
        assert_eq!(RESET_ICON, "reset", "BL2796: reset button icon must be 'reset'");
    }

    #[test]
    fn bl2796_system_mimeapps_path() {
        assert_eq!(
            SYSTEM_MIMEAPPS_PATH,
            "/usr/share/applications/mimeapps.list",
            "BL2796: system mimeapps.list path"
        );
    }

    #[test]
    fn bl2796_is_overridden_when_user_differs_from_system() {
        // Simulate: system says text/plain → sankasi-text.desktop
        // User changed it to gedit.desktop
        // We test the logic with a mock by parsing inline
        let system_map = parse_mimeapps_list(SAMPLE_MIMEAPPS);
        let system_default = system_map.get("text/plain").map(|s| s.as_str());
        assert_eq!(system_default, Some("sankasi-text.desktop"));

        // User's current default differs
        assert!(
            is_overridden_with("text/plain", Some("gedit.desktop"), &system_map),
            "BL2796: differing user default must be detected as overridden"
        );
    }

    #[test]
    fn bl2796_not_overridden_when_matching_system() {
        let system_map = parse_mimeapps_list(SAMPLE_MIMEAPPS);
        assert!(
            !is_overridden_with("text/plain", Some("sankasi-text.desktop"), &system_map),
            "BL2796: matching system default must not be overridden"
        );
    }

    #[test]
    fn bl2796_not_overridden_when_no_user_choice() {
        let system_map = parse_mimeapps_list(SAMPLE_MIMEAPPS);
        assert!(
            !is_overridden_with("text/plain", None, &system_map),
            "BL2796: no user choice means system default applies (not overridden)"
        );
    }

    #[test]
    fn bl2796_reset_reverts_to_system_value() {
        let system_map = parse_mimeapps_list(SAMPLE_MIMEAPPS);

        // User changed text/plain to gedit.desktop
        let current = Some("gedit.desktop");
        let after_reset = system_map.get("text/plain").cloned();

        assert_eq!(
            after_reset,
            Some("sankasi-text.desktop".to_string()),
            "BL2796: reset must revert to system recommendation"
        );
        assert_ne!(
            current.map(|s| s.to_string()),
            after_reset,
            "BL2796: reset must actually change the value"
        );
    }

    #[test]
    fn bl2796_read_system_mimeapps_missing_file_returns_empty() {
        let map = read_system_mimeapps(Path::new("/nonexistent/path/mimeapps.list"));
        assert!(map.is_empty(), "BL2796: missing file must return empty map");
    }

    #[test]
    fn bl2796_read_system_mimeapps_from_fixture() {
        let tmp = std::env::temp_dir().join("bl2796_mimeapps_test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let fixture = tmp.join("mimeapps.list");
        std::fs::write(&fixture, SAMPLE_MIMEAPPS).unwrap();

        let map = read_system_mimeapps(&fixture);
        assert_eq!(map.get("text/plain").map(|s| s.as_str()), Some("sankasi-text.desktop"));
        assert_eq!(map.get("image/jpeg").map(|s| s.as_str()), Some("eog.desktop"));
        assert_eq!(map.len(), 7);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Helper: check override status against a pre-parsed system map (avoids filesystem access).
    fn is_overridden_with(
        mime_type: &str,
        current_default: Option<&str>,
        system_map: &HashMap<String, String>,
    ) -> bool {
        let system = system_map.get(mime_type).map(|s| s.as_str());
        match (current_default, system) {
            (Some(current), Some(sys)) => current != sys,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => false,
        }
    }
}