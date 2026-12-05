//! BL2779: Focus mode presets — user-editable JSON in `~/.config/sankasi/focus-modes.json`.
//!
//! Built-in modes (Work, Personal, Do Not Disturb) plus user-created modes.
//! Each mode stores a name, allowed-apps list, allowed-contacts list, and
//! notification behaviour (silence all / allow priority). Selecting a mode
//! activates it immediately.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// BL2783: Auto-enable Do Not Disturb during screen sharing.
pub mod screen_share_dnd;

/// Notification behaviour for a focus mode.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotificationBehaviour {
    /// Silence all notifications.
    SilenceAll,
    /// Allow only priority contacts/apps.
    AllowPriority,
}

impl Default for NotificationBehaviour {
    fn default() -> Self {
        NotificationBehaviour::SilenceAll
    }
}

/// A single focus mode definition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FocusMode {
    /// Display name of the mode.
    pub name: String,
    /// Whether this is a built-in mode (cannot be deleted).
    #[serde(default)]
    pub builtin: bool,
    /// Apps allowed to send notifications in this mode.
    #[serde(default)]
    pub allowed_apps: Vec<String>,
    /// Contacts allowed to send notifications in this mode.
    #[serde(default)]
    pub allowed_contacts: Vec<String>,
    /// How notifications are handled.
    #[serde(default)]
    pub notification_behaviour: NotificationBehaviour,
}

/// The complete set of focus modes and the currently active one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FocusConfig {
    /// All available modes (built-in + user-created).
    pub modes: Vec<FocusMode>,
    /// Name of the currently active mode (None = no focus mode active).
    pub active_mode: Option<String>,
}

impl Default for FocusConfig {
    fn default() -> Self {
        Self {
            modes: builtin_modes(),
            active_mode: None,
        }
    }
}

/// The three built-in focus modes.
pub fn builtin_modes() -> Vec<FocusMode> {
    vec![
        FocusMode {
            name: "Work".into(),
            builtin: true,
            allowed_apps: vec!["slack".into(), "email".into()],
            allowed_contacts: Vec::new(),
            notification_behaviour: NotificationBehaviour::AllowPriority,
        },
        FocusMode {
            name: "Personal".into(),
            builtin: true,
            allowed_apps: vec!["messages".into(), "phone".into()],
            allowed_contacts: Vec::new(),
            notification_behaviour: NotificationBehaviour::AllowPriority,
        },
        FocusMode {
            name: "Do Not Disturb".into(),
            builtin: true,
            allowed_apps: Vec::new(),
            allowed_contacts: Vec::new(),
            notification_behaviour: NotificationBehaviour::SilenceAll,
        },
    ]
}

/// Default config file path: `~/.config/sankasi/focus-modes.json`.
pub fn default_config_path() -> Option<PathBuf> {
    dirs_or_fallback().map(|d| d.join("focus-modes.json"))
}

fn dirs_or_fallback() -> Option<PathBuf> {
    // Try XDG_CONFIG_HOME first, then HOME/.config
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg).join("sankasi"));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() {
            return Some(PathBuf::from(home).join(".config").join("sankasi"));
        }
    }
    None
}

impl FocusConfig {
    /// Load from a specific path (for testing). Returns default if file doesn't exist.
    pub fn load_from(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let data = std::fs::read_to_string(path)
            .map_err(|e| format!("read {}: {}", path.display(), e))?;
        serde_json::from_str(&data)
            .map_err(|e| format!("parse {}: {}", path.display(), e))
    }

    /// Save to a specific path.
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("mkdir {}: {}", parent.display(), e))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("serialize: {}", e))?;
        std::fs::write(path, json)
            .map_err(|e| format!("write {}: {}", path.display(), e))
    }

    /// Find a mode by name (case-insensitive).
    pub fn find_mode(&self, name: &str) -> Option<&FocusMode> {
        self.modes.iter().find(|m| m.name.eq_ignore_ascii_case(name))
    }

    /// Add a user-created mode. Returns error if name already exists.
    pub fn add_mode(&mut self, mode: FocusMode) -> Result<(), String> {
        if self.find_mode(&mode.name).is_some() {
            return Err(format!("mode '{}' already exists", mode.name));
        }
        self.modes.push(mode);
        Ok(())
    }

    /// Remove a user-created mode. Cannot remove built-in modes.
    pub fn remove_mode(&mut self, name: &str) -> Result<(), String> {
        let idx = self.modes.iter().position(|m| m.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| format!("mode '{}' not found", name))?;
        if self.modes[idx].builtin {
            return Err(format!("cannot remove built-in mode '{}'", name));
        }
        self.modes.remove(idx);
        // If the removed mode was active, deactivate.
        if self.active_mode.as_deref().map(|a| a.eq_ignore_ascii_case(name)).unwrap_or(false) {
            self.active_mode = None;
        }
        Ok(())
    }

    /// Activate a mode by name. Returns error if mode doesn't exist.
    pub fn activate(&mut self, name: &str) -> Result<(), String> {
        if self.find_mode(name).is_none() {
            return Err(format!("mode '{}' not found", name));
        }
        self.active_mode = Some(name.to_string());
        Ok(())
    }

    /// Deactivate the current mode.
    pub fn deactivate(&mut self) {
        self.active_mode = None;
    }

    /// Get the currently active mode (if any).
    pub fn active(&self) -> Option<&FocusMode> {
        self.active_mode.as_deref().and_then(|n| self.find_mode(n))
    }

    /// Check whether a given app is allowed under the current active mode.
    /// Returns true if no mode is active or if the app is in the allowed list.
    pub fn is_app_allowed(&self, app: &str) -> bool {
        match self.active() {
            None => true,
            Some(mode) => mode.allowed_apps.iter().any(|a| a.eq_ignore_ascii_case(app)),
        }
    }

    /// Check whether a given contact is allowed under the current active mode.
    pub fn is_contact_allowed(&self, contact: &str) -> bool {
        match self.active() {
            None => true,
            Some(mode) => mode.allowed_contacts.iter().any(|c| c.eq_ignore_ascii_case(contact)),
        }
    }
}

// ---------------------------------------------------------------------------
// BL2780: App picker and allowed-apps editor for focus modes
// ---------------------------------------------------------------------------

/// An installed application discovered from .desktop entries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppEntry {
    /// Application ID (basename of .desktop file without extension).
    pub id: String,
    /// Human-readable display name.
    pub name: String,
    /// Icon name from the .desktop entry.
    pub icon: Option<String>,
}

impl FocusConfig {
    /// BL2780: Toggle an app in a mode's allowed list. Adds if absent, removes if present.
    pub fn toggle_allowed_app(&mut self, mode_name: &str, app_id: &str) -> Result<(), String> {
        let idx = self.modes.iter().position(|m| m.name.eq_ignore_ascii_case(mode_name))
            .ok_or_else(|| format!("mode '{}' not found", mode_name))?;
        let mode = &mut self.modes[idx];
        if let Some(pos) = mode.allowed_apps.iter().position(|a| a == app_id) {
            mode.allowed_apps.remove(pos);
        } else {
            mode.allowed_apps.push(app_id.to_string());
        }
        Ok(())
    }

    /// BL2780: Search installed apps by query string (case-insensitive substring match on id or name).
    /// Returns matching AppEntries sorted by relevance (exact prefix match first).
    pub fn search_apps(query: &str, apps: &[AppEntry]) -> Vec<AppEntry> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return apps.to_vec();
        }
        let mut results: Vec<AppEntry> = apps.iter()
            .filter(|a| a.id.to_lowercase().contains(&q) || a.name.to_lowercase().contains(&q))
            .cloned()
            .collect();
        // Sort: exact prefix matches first, then alphabetical
        results.sort_by(|a, b| {
            let a_prefix = a.id.to_lowercase().starts_with(&q) || a.name.to_lowercase().starts_with(&q);
            let b_prefix = b.id.to_lowercase().starts_with(&q) || b.name.to_lowercase().starts_with(&q);
            match (a_prefix, b_prefix) {
                (true, false) => std::cmp::Ordering::Less,
                (false, true) => std::cmp::Ordering::Greater,
                _ => a.name.cmp(&b.name),
            }
        });
        results
    }

    /// BL2780: Simulate sending a test notification from an app under the current active mode.
    /// Returns true if the notification would pass through (app is allowed or no mode active).
    pub fn test_notification(&self, app_id: &str) -> bool {
        self.is_app_allowed(app_id)
    }

    /// BL2780: Discover installed applications from .desktop files in standard XDG directories.
    /// Falls back to an empty list if no directories are found.
    pub fn discover_installed_apps() -> Vec<AppEntry> {
        let mut apps = Vec::new();
        let mut seen_ids = std::collections::HashSet::new();

        let dirs: Vec<PathBuf> = [
            "/usr/share/applications",
            "/usr/local/share/applications",
        ].iter().map(PathBuf::from)
            .chain(dirs_or_fallback().map(|d| d.parent().unwrap_or(&d).join("applications")))
            .collect();

        for dir in dirs {
            if !dir.exists() { continue; }
            let entries = match std::fs::read_dir(&dir) {
                Ok(e) => e,
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                let content = match std::fs::read_to_string(&path) {
                    Ok(c) => c,
                    Err(_) => continue,
                };
                let id = path.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string();
                if id.is_empty() || !seen_ids.insert(id.clone()) {
                    continue;
                }
                let name = parse_desktop_field(&content, "Name")
                    .unwrap_or_else(|| id.clone());
                let icon = parse_desktop_field(&content, "Icon");
                // Skip hidden/no-display entries
                if parse_desktop_field(&content, "NoDisplay").as_deref() == Some("true") {
                    continue;
                }
                apps.push(AppEntry { id, name, icon });
            }
        }
        apps.sort_by(|a, b| a.name.cmp(&b.name));
        apps
    }
}

/// Parse a simple key=value field from .desktop file content.
fn parse_desktop_field(content: &str, key: &str) -> Option<String> {
    for line in content.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix(key) {
            if let Some(value) = rest.strip_prefix('=') {
                return Some(value.trim().to_string());
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// BL2779: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2779_tests {
    use super::*;
    use std::fs;

    fn temp_config_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bl2779_{}", name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("focus-modes.json")
    }

    #[test]
    fn bl2779_builtin_modes_present_by_default() {
        let cfg = FocusConfig::default();
        assert_eq!(cfg.modes.len(), 3, "BL2779: must have 3 built-in modes");
        assert!(cfg.find_mode("Work").is_some());
        assert!(cfg.find_mode("Personal").is_some());
        assert!(cfg.find_mode("Do Not Disturb").is_some());
        assert!(cfg.active_mode.is_none(), "BL2779: no mode active by default");
    }

    #[test]
    fn bl2779_create_custom_coding_mode_and_activate() {
        let mut cfg = FocusConfig::default();
        let coding = FocusMode {
            name: "Coding".into(),
            builtin: false,
            allowed_apps: vec!["terminal".into(), "vscode".into()],
            allowed_contacts: vec!["alice".into()],
            notification_behaviour: NotificationBehaviour::AllowPriority,
        };
        cfg.add_mode(coding).expect("BL2779: must add custom mode");
        assert_eq!(cfg.modes.len(), 4);

        cfg.activate("Coding").expect("BL2779: must activate Coding mode");
        assert_eq!(cfg.active_mode.as_deref(), Some("Coding"));

        let active = cfg.active().unwrap();
        assert_eq!(active.name, "Coding");
        assert_eq!(active.allowed_apps, vec!["terminal", "vscode"]);
        assert_eq!(active.allowed_contacts, vec!["alice"]);
        assert_eq!(active.notification_behaviour, NotificationBehaviour::AllowPriority);
    }

    #[test]
    fn bl2779_active_mode_filters_apps_and_contacts() {
        let mut cfg = FocusConfig::default();
        let coding = FocusMode {
            name: "Coding".into(),
            builtin: false,
            allowed_apps: vec!["terminal".into(), "vscode".into()],
            allowed_contacts: vec!["alice".into()],
            notification_behaviour: NotificationBehaviour::AllowPriority,
        };
        cfg.add_mode(coding).unwrap();
        cfg.activate("Coding").unwrap();

        assert!(cfg.is_app_allowed("terminal"), "BL2779: terminal must be allowed");
        assert!(cfg.is_app_allowed("vscode"), "BL2779: vscode must be allowed");
        assert!(!cfg.is_app_allowed("slack"), "BL2779: slack must be blocked");
        assert!(cfg.is_contact_allowed("alice"), "BL2779: alice must be allowed");
        assert!(!cfg.is_contact_allowed("bob"), "BL2779: bob must be blocked");
    }

    #[test]
    fn bl2779_no_active_mode_allows_everything() {
        let cfg = FocusConfig::default();
        assert!(cfg.active_mode.is_none());
        assert!(cfg.is_app_allowed("anything"));
        assert!(cfg.is_contact_allowed("anyone"));
    }

    #[test]
    fn bl2779_do_not_disturb_silences_all() {
        let mut cfg = FocusConfig::default();
        cfg.activate("Do Not Disturb").unwrap();
        let active = cfg.active().unwrap();
        assert_eq!(active.notification_behaviour, NotificationBehaviour::SilenceAll);
        assert!(active.allowed_apps.is_empty());
        assert!(active.allowed_contacts.is_empty());
    }

    #[test]
    fn bl2779_cannot_remove_builtin_mode() {
        let mut cfg = FocusConfig::default();
        assert!(cfg.remove_mode("Work").is_err(), "BL2779: must not remove built-in mode");
        assert_eq!(cfg.modes.len(), 3);
    }

    #[test]
    fn bl2779_remove_custom_mode_deactivates_if_active() {
        let mut cfg = FocusConfig::default();
        cfg.add_mode(FocusMode {
            name: "Gaming".into(),
            builtin: false,
            allowed_apps: vec!["steam".into()],
            allowed_contacts: Vec::new(),
            notification_behaviour: NotificationBehaviour::SilenceAll,
        }).unwrap();
        cfg.activate("Gaming").unwrap();
        assert_eq!(cfg.active_mode.as_deref(), Some("Gaming"));

        cfg.remove_mode("Gaming").unwrap();
        assert!(cfg.active_mode.is_none(), "BL2779: removing active mode must deactivate");
        assert_eq!(cfg.modes.len(), 3);
    }

    #[test]
    fn bl2779_duplicate_mode_name_rejected() {
        let mut cfg = FocusConfig::default();
        cfg.add_mode(FocusMode {
            name: "Coding".into(),
            builtin: false,
            allowed_apps: Vec::new(),
            allowed_contacts: Vec::new(),
            notification_behaviour: NotificationBehaviour::SilenceAll,
        }).unwrap();
        assert!(
            cfg.add_mode(FocusMode {
                name: "Coding".into(),
                builtin: false,
                allowed_apps: Vec::new(),
                allowed_contacts: Vec::new(),
                notification_behaviour: NotificationBehaviour::SilenceAll,
            }).is_err(),
            "BL2779: duplicate mode name must be rejected"
        );
    }

    #[test]
    fn bl2779_json_roundtrip_preserves_all_fields() {
        let path = temp_config_path("roundtrip");
        let mut cfg = FocusConfig::default();
        cfg.add_mode(FocusMode {
            name: "Coding".into(),
            builtin: false,
            allowed_apps: vec!["terminal".into(), "vscode".into()],
            allowed_contacts: vec!["alice".into(), "bob".into()],
            notification_behaviour: NotificationBehaviour::AllowPriority,
        }).unwrap();
        cfg.activate("Coding").unwrap();

        cfg.save_to(&path).expect("BL2779: must save config");
        let loaded = FocusConfig::load_from(&path).expect("BL2779: must load config");

        assert_eq!(loaded.modes.len(), 4);
        assert_eq!(loaded.active_mode.as_deref(), Some("Coding"));
        let coding = loaded.find_mode("Coding").unwrap();
        assert_eq!(coding.allowed_apps, vec!["terminal", "vscode"]);
        assert_eq!(coding.allowed_contacts, vec!["alice", "bob"]);
        assert_eq!(coding.notification_behaviour, NotificationBehaviour::AllowPriority);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn bl2779_load_missing_file_returns_default() {
        let path = std::env::temp_dir().join("bl2779_nonexistent_focus.json");
        let _ = fs::remove_file(&path);
        let cfg = FocusConfig::load_from(&path).unwrap();
        assert_eq!(cfg.modes.len(), 3, "BL2779: missing file must return default config");
        assert!(cfg.active_mode.is_none());
    }

    #[test]
    fn bl2779_activate_nonexistent_mode_returns_error() {
        let mut cfg = FocusConfig::default();
        assert!(cfg.activate("Nonexistent").is_err(), "BL2779: activating unknown mode must fail");
        assert!(cfg.active_mode.is_none());
    }
}
// ---------------------------------------------------------------------------
// BL2780: headless tests for allowed-apps editor, app picker, test notification
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2780_tests {
    use super::*;

    fn sample_apps() -> Vec<AppEntry> {
        vec![
            AppEntry { id: "firefox".into(), name: "Firefox".into(), icon: Some("firefox".into()) },
            AppEntry { id: "thunderbird".into(), name: "Thunderbird".into(), icon: Some("thunderbird".into()) },
            AppEntry { id: "vscode".into(), name: "Visual Studio Code".into(), icon: Some("code".into()) },
            AppEntry { id: "terminal".into(), name: "Terminal".into(), icon: Some("utilities-terminal".into()) },
            AppEntry { id: "files".into(), name: "Files".into(), icon: Some("system-file-manager".into()) },
        ]
    }

    #[test]
    fn bl2780_add_firefox_to_work_allowed_list() {
        let mut cfg = FocusConfig::default();
        // Work mode starts with slack and email
        let work = cfg.find_mode("Work").unwrap();
        assert!(!work.allowed_apps.contains(&"firefox".to_string()));

        cfg.toggle_allowed_app("Work", "firefox").unwrap();
        let work = cfg.find_mode("Work").unwrap();
        assert!(work.allowed_apps.contains(&"firefox".to_string()),
            "BL2780: Firefox must be in Work's allowed list after toggle");
    }

    #[test]
    fn bl2780_toggle_removes_already_present_app() {
        let mut cfg = FocusConfig::default();
        // slack is already in Work's allowed list
        assert!(cfg.find_mode("Work").unwrap().allowed_apps.contains(&"slack".to_string()));

        cfg.toggle_allowed_app("Work", "slack").unwrap();
        let work = cfg.find_mode("Work").unwrap();
        assert!(!work.allowed_apps.contains(&"slack".to_string()),
            "BL2780: toggling an already-present app must remove it");
    }

    #[test]
    fn bl2780_test_notification_passes_for_allowed_app() {
        let mut cfg = FocusConfig::default();
        cfg.activate("Work").unwrap();
        cfg.toggle_allowed_app("Work", "firefox").unwrap();

        assert!(cfg.test_notification("firefox"),
            "BL2780: Firefox notification must pass when in Work's allowed list");
        assert!(cfg.test_notification("slack"),
            "BL2780: Slack notification must pass (built-in allowed)");
        assert!(!cfg.test_notification("steam"),
            "BL2780: Steam notification must be blocked under Work mode");
    }

    #[test]
    fn bl2780_test_notification_blocked_when_not_in_allowlist() {
        let mut cfg = FocusConfig::default();
        cfg.activate("Do Not Disturb").unwrap();

        assert!(!cfg.test_notification("firefox"),
            "BL2780: no apps allowed under DND");
        assert!(!cfg.test_notification("slack"),
            "BL2780: no apps allowed under DND");
    }

    #[test]
    fn bl2780_search_apps_filters_by_name_and_id() {
        let apps = sample_apps();

        let results = FocusConfig::search_apps("fire", &apps);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "firefox");

        let results = FocusConfig::search_apps("visual", &apps);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "vscode");

        let results = FocusConfig::search_apps("term", &apps);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "terminal");
    }

    #[test]
    fn bl2780_search_apps_empty_query_returns_all() {
        let apps = sample_apps();
        let results = FocusConfig::search_apps("", &apps);
        assert_eq!(results.len(), apps.len());
    }

    #[test]
    fn bl2780_search_apps_prefix_match_sorted_first() {
        let apps = vec![
            AppEntry { id: "z-firefox-ext".into(), name: "Z Firefox Extension".into(), icon: None },
            AppEntry { id: "firefox".into(), name: "Firefox".into(), icon: Some("firefox".into()) },
            AppEntry { id: "a-firefox-tool".into(), name: "A Firefox Tool".into(), icon: None },
        ];
        let results = FocusConfig::search_apps("firefox", &apps);
        assert_eq!(results.len(), 3);
        // Prefix matches (firefox, a-firefox-tool) should come before z-firefox-ext
        assert_eq!(results[0].id, "firefox", "BL2780: exact prefix match must sort first");
    }

    #[test]
    fn bl2780_parse_desktop_field_extracts_values() {
        let content = "[Desktop Entry]\nName=Firefox Web Browser\nIcon=firefox\nNoDisplay=false\nExec=firefox %u\n";
        assert_eq!(parse_desktop_field(content, "Name"), Some("Firefox Web Browser".into()));
        assert_eq!(parse_desktop_field(content, "Icon"), Some("firefox".into()));
        assert_eq!(parse_desktop_field(content, "NoDisplay"), Some("false".into()));
        assert_eq!(parse_desktop_field(content, "Missing"), None);
    }

    #[test]
    fn bl2780_toggle_nonexistent_mode_returns_error() {
        let mut cfg = FocusConfig::default();
        assert!(cfg.toggle_allowed_app("Nonexistent", "firefox").is_err(),
            "BL2780: toggling app in nonexistent mode must fail");
    }

    #[test]
    fn bl2780_full_workflow_add_firefox_activate_test() {
        let mut cfg = FocusConfig::default();

        // Step 1: Add Firefox to Work mode's allowed list
        cfg.toggle_allowed_app("Work", "firefox").unwrap();
        let work = cfg.find_mode("Work").unwrap();
        assert!(work.allowed_apps.contains(&"firefox".to_string()));

        // Step 2: Activate Work mode
        cfg.activate("Work").unwrap();
        assert_eq!(cfg.active_mode.as_deref(), Some("Work"));

        // Step 3: Test notification from Firefox passes
        assert!(cfg.test_notification("firefox"),
            "BL2780: Firefox notification must pass while Work is active and Firefox is allowed");

        // Step 4: Test notification from non-allowed app is blocked
        assert!(!cfg.test_notification("steam"),
            "BL2780: Steam notification must be blocked while Work is active");

        // Step 5: Verify JSON roundtrip preserves the change
        let path = std::env::temp_dir().join("bl2780_workflow_test.json");
        cfg.save_to(&path).unwrap();
        let loaded = FocusConfig::load_from(&path).unwrap();
        assert!(loaded.find_mode("Work").unwrap().allowed_apps.contains(&"firefox".to_string()));
        assert_eq!(loaded.active_mode.as_deref(), Some("Work"));
        assert!(loaded.test_notification("firefox"));
        let _ = std::fs::remove_file(&path);
    }
}
