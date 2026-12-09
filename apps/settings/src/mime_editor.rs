//! BL2794: Per-MIME-type default app editor for Settings → Default Apps.
//!
//! Lists common MIME types with their current default app icon and name;
//! clicking a row opens an app picker filtered to apps declaring that MIME
//! type; selecting one sets it as default via `xdg-mime default`.
//!
//! Design decision: explicit MIME list covers 95% of user needs without
//! exposing raw MIME database.

use std::process::Command;

/// A well-known MIME type shown in the per-MIME editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MimeEntry {
    /// The MIME type string (e.g., "application/pdf").
    pub mime_type: &'static str,
    /// Human-readable label for the UI row.
    pub label: &'static str,
}

/// Common MIME types listed in the editor, covering ~95% of user needs.
pub const COMMON_MIME_TYPES: [MimeEntry; 8] = [
    MimeEntry { mime_type: "text/plain", label: "Plain Text" },
    MimeEntry { mime_type: "application/pdf", label: "PDF Documents" },
    MimeEntry { mime_type: "image/png", label: "PNG Images" },
    MimeEntry { mime_type: "image/jpeg", label: "JPEG Images" },
    MimeEntry { mime_type: "video/mp4", label: "MP4 Videos" },
    MimeEntry { mime_type: "audio/mpeg", label: "MP3 Audio" },
    MimeEntry { mime_type: "x-scheme-handler/http", label: "Web Links (HTTP)" },
    MimeEntry { mime_type: "x-scheme-handler/mailto", label: "Email (mailto)" },
];

/// Information about the current default handler for a MIME type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultHandler {
    /// The .desktop file name (e.g., "evince.desktop").
    pub desktop_file: String,
    /// Human-readable application name extracted from the .desktop file.
    pub app_name: String,
}

/// Query the current default handler for a MIME type via xdg-mime.
/// Returns None if no default is set or xdg-mime is unavailable.
pub fn query_default_handler(mime_type: &str) -> Option<DefaultHandler> {
    let output = Command::new("xdg-mime")
        .args(["query", "default", mime_type])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let desktop_file = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if desktop_file.is_empty() {
        return None;
    }
    let app_name = read_desktop_entry_name(&desktop_file).unwrap_or_else(|| desktop_file.clone());
    Some(DefaultHandler { desktop_file, app_name })
}

/// Read the Name= field from a .desktop file found via standard XDG paths.
fn read_desktop_entry_name(desktop_file: &str) -> Option<String> {
    let search_dirs = [
        dirs_or_home("XDG_DATA_HOME", ".local/share"),
        "/usr/share".to_string(),
        "/usr/local/share".to_string(),
    ];
    for base in &search_dirs {
        let path = format!("{}/applications/{}", base, desktop_file);
        if let Ok(content) = std::fs::read_to_string(&path) {
            for line in content.lines() {
                if let Some(name) = line.strip_prefix("Name=") {
                    return Some(name.trim().to_string());
                }
            }
        }
    }
    None
}

/// Resolve a config/data directory from an env var or fallback.
fn dirs_or_home(env_var: &str, fallback_subdir: &str) -> String {
    dirs_or_home_with(&|name| std::env::var(name).ok(), env_var, fallback_subdir)
}

/// `dirs_or_home` with the environment given (this module is in the library, which has no per-thread test environment).
fn dirs_or_home_with(env: &dyn Fn(&str) -> Option<String>, env_var: &str, fallback_subdir: &str) -> String {
    env(env_var).unwrap_or_else(|| {
        let home = env("HOME").unwrap_or_else(|| "/tmp".to_string());
        format!("{}/{}", home, fallback_subdir)
    })
}

/// Set the default handler for a MIME type via xdg-mime.
/// Returns Ok(()) on success, Err with diagnostic message on failure.
pub fn set_default_handler(mime_type: &str, desktop_file: &str) -> Result<(), String> {
    // BL4902: plain-language errors with the next step, no jargon or raw tool output.
    if mime_type.is_empty() || desktop_file.is_empty() {
        return Err("Choose a file type and an app first.".into());
    }
    if !desktop_file.ends_with(".desktop") {
        return Err("Pick one of the apps in the list, then try again.".into());
    }
    let output = Command::new("xdg-mime")
        .args(["default", desktop_file, mime_type])
        .output()
        .map_err(|_| "Could not save the change. Restart the computer and try again.".to_string())?;
    if !output.status.success() {
        return Err("Could not save the change. Check the app is still installed, then try again.".to_string());
    }
    Ok(())
}

/// Discover installed applications that declare support for a given MIME type.
/// Parses .desktop files from standard XDG application directories.
/// Returns a list of (desktop_file, app_name) pairs.
pub fn apps_for_mime_type(mime_type: &str) -> Vec<(String, String)> {
    let mut results = Vec::new();
    let search_dirs = [
        dirs_or_home("XDG_DATA_HOME", ".local/share"),
        "/usr/share".to_string(),
        "/usr/local/share".to_string(),
    ];
    for base in &search_dirs {
        let apps_dir = format!("{}/applications", base);
        let entries = match std::fs::read_dir(&apps_dir) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = match path.file_name().and_then(|n| n.to_str()) {
                Some(n) if n.ends_with(".desktop") => n.to_string(),
                _ => continue,
            };
            if let Ok(content) = std::fs::read_to_string(&path) {
                if declares_mime_type(&content, mime_type) {
                    let app_name = content
                        .lines()
                        .find_map(|l| l.strip_prefix("Name=").map(str::trim))
                        .unwrap_or(&name)
                        .to_string();
                    // Avoid duplicates across search dirs.
                    if !results.iter().any(|(f, _): &(String, String)| f == &name) {
                        results.push((name, app_name));
                    }
                }
            }
        }
    }
    results.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    results
}

/// Check whether a .desktop file content declares support for a MIME type.
fn declares_mime_type(content: &str, mime_type: &str) -> bool {
    for line in content.lines() {
        if let Some(mimes) = line.strip_prefix("MimeType=") {
            if mimes.split(';').any(|m| m.trim() == mime_type) {
                return true;
            }
        }
    }
    false
}

/// Build the full list of MIME entries with their current handlers for UI display.
pub fn mime_entries_with_handlers() -> Vec<(MimeEntry, Option<DefaultHandler>)> {
    COMMON_MIME_TYPES
        .iter()
        .map(|entry| {
            let handler = query_default_handler(entry.mime_type);
            (entry.clone(), handler)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2794_tests {
    use super::*;

    #[test]
    fn bl2794_common_mime_types_has_eight_entries() {
        assert_eq!(COMMON_MIME_TYPES.len(), 8, "BL2794: must have 8 common MIME types");
    }

    #[test]
    fn bl2794_common_mime_types_include_required_types() {
        let mimes: Vec<&str> = COMMON_MIME_TYPES.iter().map(|e| e.mime_type).collect();
        assert!(mimes.contains(&"text/plain"), "BL2794: must include text/plain");
        assert!(mimes.contains(&"application/pdf"), "BL2794: must include application/pdf");
        assert!(mimes.contains(&"image/png"), "BL2794: must include image/png");
        assert!(mimes.contains(&"video/mp4"), "BL2794: must include video/mp4");
        assert!(mimes.contains(&"x-scheme-handler/http"), "BL2794: must include x-scheme-handler/http");
    }

    #[test]
    fn bl2794_all_mime_entries_have_nonempty_labels() {
        for entry in &COMMON_MIME_TYPES {
            assert!(!entry.label.is_empty(), "BL2794: label must not be empty for {}", entry.mime_type);
            assert!(!entry.mime_type.is_empty(), "BL2794: mime_type must not be empty");
        }
    }

    #[test]
    fn bl2794_set_handler_rejects_empty_inputs() {
        assert!(set_default_handler("", "app.desktop").is_err(), "BL2794: empty MIME must fail");
        assert!(set_default_handler("text/plain", "").is_err(), "BL2794: empty desktop file must fail");
    }

    #[test]
    fn bl2794_set_handler_rejects_non_desktop_file() {
        let result = set_default_handler("text/plain", "not-a-desktop");
        assert!(result.is_err(), "BL2794: non-.desktop file must be rejected");
        assert!(result.is_err(), "BL2794: non-.desktop file must still be rejected");
    }

    #[test]
    fn bl2794_declares_mime_type_matches_exact() {
        let content = "[Desktop Entry]\nName=Test\nMimeType=text/plain;application/pdf;\n";
        assert!(declares_mime_type(content, "text/plain"));
        assert!(declares_mime_type(content, "application/pdf"));
        assert!(!declares_mime_type(content, "image/png"));
    }

    #[test]
    fn bl2794_declares_mime_type_handles_whitespace() {
        let content = "MimeType= text/plain ; application/pdf \n";
        assert!(declares_mime_type(content, "text/plain"));
        assert!(declares_mime_type(content, "application/pdf"));
    }

    #[test]
    fn bl2794_declares_mime_type_no_match_without_mimetype_line() {
        let content = "[Desktop Entry]\nName=Test\nExec=test\n";
        assert!(!declares_mime_type(content, "text/plain"));
    }

    #[test]
    fn bl2794_query_default_returns_some_or_none() {
        // This queries real xdg-mime; should not panic regardless of system state.
        let result = query_default_handler("text/plain");
        // We can't assert Some or None since it depends on the test environment,
        // but we verify it doesn't panic and returns a valid structure if present.
        if let Some(handler) = &result {
            assert!(!handler.desktop_file.is_empty(), "BL2794: handler desktop_file must not be empty");
            assert!(!handler.app_name.is_empty(), "BL2794: handler app_name must not be empty");
        }
    }

    #[test]
    fn bl2794_apps_for_mime_returns_sorted_list() {
        // This scans real .desktop files; should not panic.
        let apps = apps_for_mime_type("text/plain");
        // Verify sorting: each app name should be <= the next (case-insensitive).
        for window in apps.windows(2) {
            assert!(
                window[0].1.to_lowercase() <= window[1].1.to_lowercase(),
                "BL2794: apps must be sorted alphabetically, got {:?} before {:?}",
                window[0].1, window[1].1
            );
        }
    }

    #[test]
    fn bl2794_mime_entries_with_handlers_returns_eight_entries() {
        let entries = mime_entries_with_handlers();
        assert_eq!(entries.len(), 8, "BL2794: must return 8 entries with handlers");
        for (entry, _) in &entries {
            assert!(!entry.mime_type.is_empty());
            assert!(!entry.label.is_empty());
        }
    }

    #[test]
    fn bl2794_dirs_or_home_respects_env_var() {
        // When XDG_DATA_HOME is set, dirs_or_home should use it.
        let with = |name: &str| (name == "XDG_DATA_HOME").then(|| "/custom/data".to_string());
        assert_eq!(dirs_or_home_with(&with, "XDG_DATA_HOME", ".local/share"), "/custom/data");
        let without = |name: &str| (name == "HOME").then(|| "/home/u".to_string());
        assert_eq!(dirs_or_home_with(&without, "XDG_DATA_HOME", ".local/share"), "/home/u/.local/share", "falls back to HOME");
    }
}