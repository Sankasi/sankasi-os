//! BL2779: Focus mode presets for Settings → Focus pane.
//!
//! Built-in modes (Work, Personal, Do Not Disturb, Custom) plus user-created
//! modes. Each mode stores a name, allowed-apps list, allowed-contacts list,
//! and notification behaviour (silence all / allow priority). Selecting a
//! mode activates it immediately and shows a moon icon in the top-bar right
//! cluster. Modes are user-editable JSON in `~/.config/sankasi/focus-modes.json`.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Instant;

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Mode activation animation: fast 140 ms per look-and-feel.md §9.
pub const MODE_ACTIVATE_MS: u64 = 140;

/// Mode list item appear animation: base 220 ms per look-and-feel.md §9.
pub const LIST_ITEM_APPEAR_MS: u64 = 220;

/// Moon icon fade-in when mode active: instant 80 ms per look-and-feel.md §9.
pub const MOON_ICON_FADE_MS: u64 = 80;

/// BL2780: allowed-apps editor appear animation: base 220 ms per look-and-feel.md §9.
pub const EDITOR_APPEAR_MS: u64 = 220;

/// BL2780: toggle feedback animation: instant 80 ms per look-and-feel.md §9.
pub const TOGGLE_FEEDBACK_MS: u64 = 80;

// ---------------------------------------------------------------------------
// Constants — typography / colour
// ---------------------------------------------------------------------------

/// Mode name font role: body 14/20 per look-and-feel.md §5.
pub const MODE_NAME_FONT_SIZE: f32 = 14.0;

/// Mode name line-height.
pub const MODE_NAME_LINE_HEIGHT: f32 = 20.0;

/// Mode description font role: caption 12/16 per look-and-feel.md §5.
pub const MODE_DESC_FONT_SIZE: f32 = 12.0;

/// Mode description line-height.
pub const MODE_DESC_LINE_HEIGHT: f32 = 16.0;

/// Active mode indicator colour token.
pub const ACTIVE_INDICATOR_COLOUR_TOKEN: &str = "accent";

/// Inactive mode text colour token.
pub const INACTIVE_TEXT_COLOUR_TOKEN: &str = "text_secondary";

/// Moon icon colour when active.
pub const MOON_ICON_COLOUR_TOKEN: &str = "accent";

// ---------------------------------------------------------------------------
// Constants — config
// ---------------------------------------------------------------------------

/// Default config directory name under home.
pub const CONFIG_DIR: &str = ".config/sankasi";

/// Config file name for focus modes.
pub const CONFIG_FILE: &str = "focus-modes.json";

// ---------------------------------------------------------------------------
// Notification behaviour
// ---------------------------------------------------------------------------

/// How notifications behave when a focus mode is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotificationBehaviour {
    /// Silence all notifications.
    SilenceAll,
    /// Allow only priority contacts/apps.
    AllowPriority,
}

impl NotificationBehaviour {
    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            Self::SilenceAll => "Silence All",
            Self::AllowPriority => "Allow Priority",
        }
    }
}

impl Default for NotificationBehaviour {
    fn default() -> Self {
        Self::SilenceAll
    }
}

// ---------------------------------------------------------------------------
// Focus mode
// ---------------------------------------------------------------------------

/// A single focus mode configuration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FocusMode {
    /// Unique identifier (slug-style, e.g. "work", "personal", "custom-1").
    pub id: String,
    /// Display name.
    pub name: String,
    /// Whether this is a built-in mode (cannot be deleted).
    pub builtin: bool,
    /// Apps allowed to send notifications (app IDs or names).
    #[serde(default)]
    pub allowed_apps: Vec<String>,
    /// Contacts allowed to send notifications (contact IDs or names).
    #[serde(default)]
    pub allowed_contacts: Vec<String>,
    /// Notification behaviour when this mode is active.
    #[serde(default)]
    pub notification_behaviour: NotificationBehaviour,
}

impl FocusMode {
    /// Create a new custom mode.
    pub fn custom(name: impl Into<String>) -> Self {
        let name = name.into();
        let id = name.to_lowercase().replace(' ', "-");
        Self {
            id,
            name,
            builtin: false,
            allowed_apps: Vec::new(),
            allowed_contacts: Vec::new(),
            notification_behaviour: NotificationBehaviour::default(),
        }
    }

    /// Create a new custom mode with explicit ID.
    pub fn custom_with_id(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            builtin: false,
            allowed_apps: Vec::new(),
            allowed_contacts: Vec::new(),
            notification_behaviour: NotificationBehaviour::default(),
        }
    }

    /// Add an allowed app.
    pub fn add_allowed_app(&mut self, app: impl Into<String>) {
        let app = app.into();
        if !self.allowed_apps.contains(&app) {
            self.allowed_apps.push(app);
        }
    }

    /// Remove an allowed app.
    pub fn remove_allowed_app(&mut self, app: &str) -> bool {
        let len_before = self.allowed_apps.len();
        self.allowed_apps.retain(|a| a != app);
        self.allowed_apps.len() < len_before
    }

    /// Add an allowed contact.
    pub fn add_allowed_contact(&mut self, contact: impl Into<String>) {
        let contact = contact.into();
        if !self.allowed_contacts.contains(&contact) {
            self.allowed_contacts.push(contact);
        }
    }

    /// Remove an allowed contact.
    pub fn remove_allowed_contact(&mut self, contact: &str) -> bool {
        let len_before = self.allowed_contacts.len();
        self.allowed_contacts.retain(|c| c != contact);
        self.allowed_contacts.len() < len_before
    }

    /// Whether an app is allowed under this mode.
    pub fn is_app_allowed(&self, app: &str) -> bool {
        self.allowed_apps.is_empty() || self.allowed_apps.iter().any(|a| a == app)
    }

    /// Whether a contact is allowed under this mode.
    pub fn is_contact_allowed(&self, contact: &str) -> bool {
        self.allowed_contacts.is_empty() || self.allowed_contacts.iter().any(|c| c == contact)
    }
}

// ---------------------------------------------------------------------------
// Built-in modes
// ---------------------------------------------------------------------------

/// Return the built-in focus modes.
pub fn builtin_modes() -> Vec<FocusMode> {
    vec![
        FocusMode {
            id: "work".into(),
            name: "Work".into(),
            builtin: true,
            allowed_apps: vec!["slack".into(), "teams".into(), "email".into()],
            allowed_contacts: Vec::new(),
            notification_behaviour: NotificationBehaviour::AllowPriority,
        },
        FocusMode {
            id: "personal".into(),
            name: "Personal".into(),
            builtin: true,
            allowed_apps: vec!["messages".into(), "whatsapp".into(), "telegram".into()],
            allowed_contacts: Vec::new(),
            notification_behaviour: NotificationBehaviour::AllowPriority,
        },
        FocusMode {
            id: "do-not-disturb".into(),
            name: "Do Not Disturb".into(),
            builtin: true,
            allowed_apps: Vec::new(),
            allowed_contacts: Vec::new(),
            notification_behaviour: NotificationBehaviour::SilenceAll,
        },
    ]
}

// ---------------------------------------------------------------------------
// Focus modes store
// ---------------------------------------------------------------------------

/// Manages the collection of focus modes and the active selection.
#[derive(Clone, Debug)]
pub struct FocusModesStore {
    /// All available modes (built-in + user-created).
    pub modes: Vec<FocusMode>,
    /// ID of the currently active mode (None = no focus mode active).
    pub active_mode_id: Option<String>,
    /// When the current mode was activated (for animation timing).
    pub activated_at: Option<Instant>,
    /// Config file path.
    pub config_path: PathBuf,
}

impl FocusModesStore {
    /// Create a new store with built-in modes and default config path.
    pub fn new() -> Self {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let config_path = PathBuf::from(home).join(CONFIG_DIR).join(CONFIG_FILE);
        Self {
            modes: builtin_modes(),
            active_mode_id: None,
            activated_at: None,
            config_path,
        }
    }

    /// Create a store with explicit config path (for testing).
    pub fn with_config_path(path: impl Into<PathBuf>) -> Self {
        Self {
            modes: builtin_modes(),
            active_mode_id: None,
            activated_at: None,
            config_path: path.into(),
        }
    }

    /// Load modes from the config file, merging with built-ins.
    pub fn load(&mut self) -> Result<usize, String> {
        let data = std::fs::read_to_string(&self.config_path)
            .map_err(|e| format!("read error: {}", e))?;
        let loaded: Vec<FocusMode> = serde_json::from_str(&data)
            .map_err(|e| format!("parse error: {}", e))?;

        // Merge: keep built-ins, add user-created ones.
        let mut count = 0;
        for mode in loaded {
            if !mode.builtin && !self.modes.iter().any(|m| m.id == mode.id) {
                self.modes.push(mode);
                count += 1;
            }
        }
        Ok(count)
    }

    /// Save user-created modes to the config file.
    pub fn save(&self) -> Result<(), String> {
        let user_modes: Vec<&FocusMode> = self.modes.iter().filter(|m| !m.builtin).collect();
        let json = serde_json::to_string_pretty(&user_modes)
            .map_err(|e| format!("serialize error: {}", e))?;

        if let Some(parent) = self.config_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("mkdir error: {}", e))?;
        }
        std::fs::write(&self.config_path, json)
            .map_err(|e| format!("write error: {}", e))?;
        Ok(())
    }

    /// Get a mode by ID.
    pub fn get(&self, id: &str) -> Option<&FocusMode> {
        self.modes.iter().find(|m| m.id == id)
    }

    /// Get a mutable mode by ID.
    pub fn get_mut(&mut self, id: &str) -> Option<&mut FocusMode> {
        self.modes.iter_mut().find(|m| m.id == id)
    }

    /// Activate a mode by ID. Returns true if the mode exists.
    pub fn activate(&mut self, id: &str, now: Instant) -> bool {
        if self.modes.iter().any(|m| m.id == id) {
            self.active_mode_id = Some(id.into());
            self.activated_at = Some(now);
            true
        } else {
            false
        }
    }

    /// Deactivate the current mode (return to normal).
    pub fn deactivate(&mut self) {
        self.active_mode_id = None;
        self.activated_at = None;
    }

    /// The currently active mode, if any.
    pub fn active_mode(&self) -> Option<&FocusMode> {
        self.active_mode_id.as_ref().and_then(|id| self.get(id))
    }

    /// Whether a mode is currently active.
    pub fn is_active(&self) -> bool {
        self.active_mode_id.is_some()
    }

    /// Whether the moon icon should be visible (mode active).
    pub fn moon_icon_visible(&self) -> bool {
        self.is_active()
    }

    /// Whether the activation animation is still running.
    pub fn activation_animation_active(&self, now: Instant) -> bool {
        self.activated_at
            .map(|t| now.duration_since(t).as_millis() as u64 <= MODE_ACTIVATE_MS)
            .unwrap_or(false)
    }

    /// Add a custom mode. Returns the new mode's ID.
    pub fn add_custom_mode(&mut self, name: impl Into<String>) -> String {
        let mode = FocusMode::custom(name);
        let id = mode.id.clone();
        // Ensure unique ID.
        let mut final_id = id.clone();
        let mut suffix = 2;
        while self.modes.iter().any(|m| m.id == final_id) {
            final_id = format!("{}-{}", id, suffix);
            suffix += 1;
        }
        let mut mode = FocusMode::custom_with_id(&final_id, mode.name);
        mode.id = final_id.clone();
        self.modes.push(mode);
        final_id
    }

    /// Delete a user-created mode. Returns false if builtin or not found.
    pub fn delete_mode(&mut self, id: &str) -> bool {
        if let Some(pos) = self.modes.iter().position(|m| m.id == id) {
            if self.modes[pos].builtin {
                return false;
            }
            self.modes.remove(pos);
            // If we deleted the active mode, deactivate.
            if self.active_mode_id.as_deref() == Some(id) {
                self.deactivate();
            }
            true
        } else {
            false
        }
    }

    /// Number of modes (built-in + custom).
    pub fn count(&self) -> usize {
        self.modes.len()
    }

    /// Number of custom (non-builtin) modes.
    pub fn custom_count(&self) -> usize {
        self.modes.iter().filter(|m| !m.builtin).count()
    }
}

impl Default for FocusModesStore {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2779_tests {
    use super::*;
    use std::time::Duration;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl2779_mode_activate_is_fast_140ms() {
        assert_eq!(
            MODE_ACTIVATE_MS, 140,
            "BL2779: mode activation must use fast (140 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl2779_list_item_appear_is_base_220ms() {
        assert_eq!(LIST_ITEM_APPEAR_MS, 220);
    }

    #[test]
    fn bl2779_moon_icon_fade_is_instant_80ms() {
        assert_eq!(MOON_ICON_FADE_MS, 80);
    }

    #[test]
    fn bl2779_mode_name_font_is_body_14_20() {
        assert_eq!(MODE_NAME_FONT_SIZE, 14.0);
        assert_eq!(MODE_NAME_LINE_HEIGHT, 20.0);
    }

    #[test]
    fn bl2779_mode_desc_font_is_caption_12_16() {
        assert_eq!(MODE_DESC_FONT_SIZE, 12.0);
        assert_eq!(MODE_DESC_LINE_HEIGHT, 16.0);
    }

    #[test]
    fn bl2779_active_indicator_colour_is_accent() {
        assert_eq!(ACTIVE_INDICATOR_COLOUR_TOKEN, "accent");
    }

    #[test]
    fn bl2779_inactive_text_colour_is_text_secondary() {
        assert_eq!(INACTIVE_TEXT_COLOUR_TOKEN, "text_secondary");
    }

    #[test]
    fn bl2779_moon_icon_colour_is_accent() {
        assert_eq!(MOON_ICON_COLOUR_TOKEN, "accent");
    }

    // -- NotificationBehaviour --------------------------------------------

    #[test]
    fn bl2779_notification_behaviour_labels() {
        assert_eq!(NotificationBehaviour::SilenceAll.label(), "Silence All");
        assert_eq!(NotificationBehaviour::AllowPriority.label(), "Allow Priority");
    }

    #[test]
    fn bl2779_default_notification_behaviour_is_silence_all() {
        assert_eq!(NotificationBehaviour::default(), NotificationBehaviour::SilenceAll);
    }

    // -- Built-in modes ---------------------------------------------------

    #[test]
    fn bl2779_builtin_modes_count() {
        let modes = builtin_modes();
        assert_eq!(modes.len(), 3, "BL2779: must have Work, Personal, Do Not Disturb");
    }

    #[test]
    fn bl2779_builtin_modes_are_work_personal_dnd() {
        let modes = builtin_modes();
        assert_eq!(modes[0].id, "work");
        assert_eq!(modes[0].name, "Work");
        assert!(modes[0].builtin);

        assert_eq!(modes[1].id, "personal");
        assert_eq!(modes[1].name, "Personal");
        assert!(modes[1].builtin);

        assert_eq!(modes[2].id, "do-not-disturb");
        assert_eq!(modes[2].name, "Do Not Disturb");
        assert!(modes[2].builtin);
    }

    #[test]
    fn bl2779_work_mode_has_allowed_apps() {
        let modes = builtin_modes();
        let work = &modes[0];
        assert!(!work.allowed_apps.is_empty());
        assert!(work.allowed_apps.contains(&"slack".to_string()));
    }

    #[test]
    fn bl2779_dnd_mode_silences_all() {
        let modes = builtin_modes();
        let dnd = &modes[2];
        assert_eq!(dnd.notification_behaviour, NotificationBehaviour::SilenceAll);
        assert!(dnd.allowed_apps.is_empty());
        assert!(dnd.allowed_contacts.is_empty());
    }

    // -- FocusMode --------------------------------------------------------

    #[test]
    fn bl2779_custom_mode_creation() {
        let mode = FocusMode::custom("Coding");
        assert_eq!(mode.name, "Coding");
        assert_eq!(mode.id, "coding");
        assert!(!mode.builtin);
    }

    #[test]
    fn bl2779_custom_mode_add_allowed_app() {
        let mut mode = FocusMode::custom("Test");
        mode.add_allowed_app("vscode");
        assert_eq!(mode.allowed_apps, vec!["vscode"]);
        // Duplicate add is ignored.
        mode.add_allowed_app("vscode");
        assert_eq!(mode.allowed_apps.len(), 1);
    }

    #[test]
    fn bl2779_custom_mode_remove_allowed_app() {
        let mut mode = FocusMode::custom("Test");
        mode.add_allowed_app("vscode");
        mode.add_allowed_app("terminal");
        assert!(mode.remove_allowed_app("vscode"));
        assert_eq!(mode.allowed_apps, vec!["terminal"]);
        assert!(!mode.remove_allowed_app("nonexistent"));
    }

    #[test]
    fn bl2779_custom_mode_add_allowed_contact() {
        let mut mode = FocusMode::custom("Test");
        mode.add_allowed_contact("alice");
        assert_eq!(mode.allowed_contacts, vec!["alice"]);
    }

    #[test]
    fn bl2779_is_app_allowed_empty_list_means_all_allowed() {
        let mode = FocusMode::custom("Test");
        assert!(mode.is_app_allowed("anything"));
    }

    #[test]
    fn bl2779_is_app_allowed_with_list() {
        let mut mode = FocusMode::custom("Test");
        mode.add_allowed_app("slack");
        assert!(mode.is_app_allowed("slack"));
        assert!(!mode.is_app_allowed("discord"));
    }

    #[test]
    fn bl2779_is_contact_allowed_empty_list_means_all_allowed() {
        let mode = FocusMode::custom("Test");
        assert!(mode.is_contact_allowed("anyone"));
    }

    // -- FocusModesStore lifecycle ----------------------------------------

    #[test]
    fn bl2779_store_initially_has_builtins_only() {
        let store = FocusModesStore::with_config_path("/tmp/test-bl2779.json");
        assert_eq!(store.count(), 3);
        assert_eq!(store.custom_count(), 0);
        assert!(!store.is_active());
    }

    #[test]
    fn bl2779_store_activate_mode() {
        let mut store = FocusModesStore::with_config_path("/tmp/test-bl2779.json");
        let now = Instant::now();
        assert!(store.activate("work", now));
        assert!(store.is_active());
        assert_eq!(store.active_mode_id.as_deref(), Some("work"));
        assert_eq!(store.activated_at, Some(now));
    }

    #[test]
    fn bl2779_store_activate_nonexistent_fails() {
        let mut store = FocusModesStore::with_config_path("/tmp/test-bl2779.json");
        assert!(!store.activate("nonexistent", Instant::now()));
        assert!(!store.is_active());
    }

    #[test]
    fn bl2779_store_deactivate() {
        let mut store = FocusModesStore::with_config_path("/tmp/test-bl2779.json");
        store.activate("work", Instant::now());
        store.deactivate();
        assert!(!store.is_active());
        assert!(store.active_mode_id.is_none());
    }

    #[test]
    fn bl2779_store_active_mode_returns_correct_mode() {
        let mut store = FocusModesStore::with_config_path("/tmp/test-bl2779.json");
        store.activate("personal", Instant::now());
        let mode = store.active_mode().unwrap();
        assert_eq!(mode.id, "personal");
        assert_eq!(mode.name, "Personal");
    }

    #[test]
    fn bl2779_store_moon_icon_visible_when_active() {
        let mut store = FocusModesStore::with_config_path("/tmp/test-bl2779.json");
        assert!(!store.moon_icon_visible());
        store.activate("work", Instant::now());
        assert!(store.moon_icon_visible());
    }

    // -- Animation timing -------------------------------------------------

    #[test]
    fn bl2779_activation_animation_active_within_duration() {
        let mut store = FocusModesStore::with_config_path("/tmp/test-bl2779.json");
        let t0 = Instant::now();
        store.activate("work", t0);
        assert!(store.activation_animation_active(t0));
        assert!(store.activation_animation_active(t0 + Duration::from_millis(139)));
        assert!(!store.activation_animation_active(t0 + Duration::from_millis(141)));
    }

    #[test]
    fn bl2779_activation_animation_not_active_when_inactive() {
        let store = FocusModesStore::with_config_path("/tmp/test-bl2779.json");
        assert!(!store.activation_animation_active(Instant::now()));
    }

    // -- Custom mode management -------------------------------------------

    #[test]
    fn bl2779_store_add_custom_mode() {
        let mut store = FocusModesStore::with_config_path("/tmp/test-bl2779.json");
        let id = store.add_custom_mode("Coding");
        assert_eq!(id, "coding");
        assert_eq!(store.count(), 4);
        assert_eq!(store.custom_count(), 1);
    }

    #[test]
    fn bl2779_store_add_duplicate_custom_mode_gets_unique_id() {
        let mut store = FocusModesStore::with_config_path("/tmp/test-bl2779.json");
        let id1 = store.add_custom_mode("Coding");
        let id2 = store.add_custom_mode("Coding");
        assert_ne!(id1, id2);
        assert_eq!(id1, "coding");
        assert_eq!(id2, "coding-2");
        assert_eq!(store.custom_count(), 2);
    }

    #[test]
    fn bl2779_store_delete_custom_mode() {
        let mut store = FocusModesStore::with_config_path("/tmp/test-bl2779.json");
        let id = store.add_custom_mode("Temp");
        assert!(store.delete_mode(&id));
        assert_eq!(store.custom_count(), 0);
    }

    #[test]
    fn bl2779_store_cannot_delete_builtin_mode() {
        let mut store = FocusModesStore::with_config_path("/tmp/test-bl2779.json");
        assert!(!store.delete_mode("work"));
        assert!(!store.delete_mode("personal"));
        assert!(!store.delete_mode("do-not-disturb"));
        assert_eq!(store.count(), 3);
    }

    #[test]
    fn bl2779_store_delete_active_mode_deactivates() {
        let mut store = FocusModesStore::with_config_path("/tmp/test-bl2779.json");
        let id = store.add_custom_mode("Active");
        store.activate(&id, Instant::now());
        assert!(store.is_active());
        store.delete_mode(&id);
        assert!(!store.is_active());
    }

    // -- JSON serialization -----------------------------------------------

    #[test]
    fn bl2779_focus_mode_serializes_to_json() {
        let mode = FocusMode::custom("Test");
        let json = serde_json::to_string(&mode).unwrap();
        assert!(json.contains("\"name\":\"Test\""));
        assert!(json.contains("\"builtin\":false"));
    }

    #[test]
    fn bl2779_focus_mode_deserializes_from_json() {
        let json = r#"{"id":"gaming","name":"Gaming","builtin":false,"allowed_apps":["steam"],"allowed_contacts":[],"notification_behaviour":"SilenceAll"}"#;
        let mode: FocusMode = serde_json::from_str(json).unwrap();
        assert_eq!(mode.id, "gaming");
        assert_eq!(mode.name, "Gaming");
        assert_eq!(mode.allowed_apps, vec!["steam"]);
        assert_eq!(mode.notification_behaviour, NotificationBehaviour::SilenceAll);
    }

    #[test]
    fn bl2779_notification_behaviour_serializes() {
        let silence = serde_json::to_string(&NotificationBehaviour::SilenceAll).unwrap();
        assert_eq!(silence, "\"SilenceAll\"");
        let priority = serde_json::to_string(&NotificationBehaviour::AllowPriority).unwrap();
        assert_eq!(priority, "\"AllowPriority\"");
    }

    // -- Full workflow: create custom "Coding" mode -----------------------

    #[test]
    fn bl2779_full_workflow_create_custom_coding_mode() {
        let mut store = FocusModesStore::with_config_path("/tmp/test-bl2779-wf.json");
        let t0 = Instant::now();

        // Step 1: Create custom "Coding" mode.
        let id = store.add_custom_mode("Coding");
        assert_eq!(id, "coding");

        // Step 2: Configure allowed apps.
        let mode = store.get_mut(&id).unwrap();
        mode.add_allowed_app("vscode");
        mode.add_allowed_app("terminal");
        mode.notification_behaviour = NotificationBehaviour::SilenceAll;

        // Step 3: Activate the mode.
        assert!(store.activate(&id, t0));
        assert!(store.is_active());
        assert!(store.moon_icon_visible());

        // Step 4: Verify activation animation.
        assert!(store.activation_animation_active(t0));
        assert!(!store.activation_animation_active(t0 + Duration::from_millis(141)));

        // Step 5: Verify active mode properties.
        let active = store.active_mode().unwrap();
        assert_eq!(active.name, "Coding");
        assert_eq!(active.allowed_apps.len(), 2);
        assert_eq!(active.notification_behaviour, NotificationBehaviour::SilenceAll);
    }

    // -- Full workflow: switch between modes ------------------------------

    #[test]
    fn bl2779_full_workflow_switch_modes() {
        let mut store = FocusModesStore::with_config_path("/tmp/test-bl2779-sw.json");
        let t0 = Instant::now();

        // Activate Work mode.
        store.activate("work", t0);
        assert_eq!(store.active_mode().unwrap().name, "Work");

        // Switch to Personal mode.
        store.activate("personal", t0 + Duration::from_millis(200));
        assert_eq!(store.active_mode().unwrap().name, "Personal");

        // Switch to DND.
        store.activate("do-not-disturb", t0 + Duration::from_millis(400));
        let dnd = store.active_mode().unwrap();
        assert_eq!(dnd.name, "Do Not Disturb");
        assert_eq!(dnd.notification_behaviour, NotificationBehaviour::SilenceAll);
    }

    // -- Full workflow: deactivate returns to normal ----------------------

    #[test]
    fn bl2779_full_workflow_deactivate_returns_to_normal() {
        let mut store = FocusModesStore::with_config_path("/tmp/test-bl2779-deact.json");
        store.activate("work", Instant::now());
        assert!(store.moon_icon_visible());
        store.deactivate();
        assert!(!store.moon_icon_visible());
        assert!(store.active_mode().is_none());
    }
}
// ---------------------------------------------------------------------------
// BL2780: Storage reconciliation and test notification
// ---------------------------------------------------------------------------

/// BL2780: Sync all focus modes (built-in + custom) to desktop.json so the
/// notifications daemon reads them. Performs a targeted read-modify-write of
/// `~/.config/sankasi/desktop.json`, preserving unrelated keys.
pub fn sync_focus_profiles_to_desktop_json(modes: &[FocusMode], active_id: Option<&str>) -> Result<(), String> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let path = PathBuf::from(home).join(CONFIG_DIR).join("desktop.json");
    sync_focus_profiles_to_path(&path, modes, active_id)
}

/// BL2780: Internal sync that writes to an explicit path (for testability).
fn sync_focus_profiles_to_path(path: &Path, modes: &[FocusMode], active_id: Option<&str>) -> Result<(), String> {

    // Read existing desktop.json or start with empty object.
    let mut root: serde_json::Value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(serde_json::json!({}));

    // Convert FocusMode → Profile format expected by notifications daemon.
    let profiles: Vec<serde_json::Value> = modes.iter().map(|m| {
        let icon = match m.id.as_str() {
            "work" => "briefcase",
            "personal" => "user",
            "do-not-disturb" => "bell-off",
            _ => "moon",
        };
        serde_json::json!({
            "id": m.id,
            "name": m.name,
            "icon": icon,
            "allowed_apps": m.allowed_apps,
            "allowed_people": m.allowed_contacts,
            "allow_critical": matches!(m.notification_behaviour, NotificationBehaviour::AllowPriority),
            "schedule": null,
            "on_screen_share": false,
            "on_fullscreen": false,
        })
    }).collect();

    root["focus_profiles"] = serde_json::Value::Array(profiles);
    if let Some(id) = active_id {
        root["focus_active"] = serde_json::Value::String(id.to_string());
    } else {
        root["focus_active"] = serde_json::Value::Null;
    }

    // Atomic write: write to temp file, then rename.
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("mkdir error: {}", e))?;
    }
    let json = serde_json::to_string_pretty(&root).map_err(|e| format!("serialize error: {}", e))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &json).map_err(|e| format!("write error: {}", e))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("rename error: {}", e))?;

    // Signal the notifications daemon to re-read immediately.
    let _ = std::process::Command::new("pkill")
        .args(["-USR1", "-f", "sankasi-notifications"])
        .status();

    Ok(())
}

/// BL2780: Send a test notification from an app to verify it passes focus filtering.
/// Uses notify-send which sets the app_name field that the daemon's allows() checks.
pub fn send_test_notification(app_id: &str) {
    let _ = std::process::Command::new("notify-send")
        .args([
            "--app-name", app_id,
            "Test Notification",
            "This notification should appear while focus mode is active.",
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

// ---------------------------------------------------------------------------
// BL3582: Wire sankasi-focus crate into Settings binary
// ---------------------------------------------------------------------------

/// BL3582: Discover installed applications using the sankasi-focus crate's
/// .desktop file scanner. This bridges the crate (which has no main.rs) into
/// the Settings binary so the Focus add-app workflow is reachable.
pub fn discover_installed_apps() -> Vec<sankasi_focus::AppEntry> {
    sankasi_focus::FocusConfig::discover_installed_apps()
}

/// BL3582: Search installed apps using the sankasi-focus crate's ranked search.
pub fn search_installed_apps(query: &str, apps: &[sankasi_focus::AppEntry]) -> Vec<sankasi_focus::AppEntry> {
    sankasi_focus::FocusConfig::search_apps(query, apps)
}

#[cfg(test)]
mod bl3582_tests {
    use super::*;

    #[test]
    fn bl3582_discover_installed_apps_returns_crate_results() {
        // BL3582: the function must call through to the sankasi-focus crate,
        // not reimplement discovery locally. We verify by checking that the
        // returned type is the crate's AppEntry (compile-time proof) and that
        // the function does not panic.
        let apps = discover_installed_apps();
        // On a real system this returns .desktop entries; in CI it may be empty.
        // Either way, the call succeeded through the crate boundary.
        for app in &apps {
            assert!(!app.id.is_empty(), "BL3582: crate AppEntry.id must be non-empty");
        }
    }

    #[test]
    fn bl3582_search_installed_apps_delegates_to_crate() {
        // BL3582: verify the search wrapper delegates to the crate's ranked search.
        let sample = vec![
            sankasi_focus::AppEntry { id: "firefox".into(), name: "Firefox".into(), icon: None },
            sankasi_focus::AppEntry { id: "thunderbird".into(), name: "Thunderbird".into(), icon: None },
        ];
        let results = search_installed_apps("fire", &sample);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "firefox");
    }

    /// BL2780: sync writes focus_profiles to desktop.json preserving unrelated keys.
    #[test]
    fn bl2780_sync_writes_profiles_preserving_other_keys() {
        let dir = tempfile::tempdir().unwrap();
        let desktop_json = dir.path().join("desktop.json");
        std::fs::write(&desktop_json, r#"{"scale":2,"do_not_disturb":true}"#).unwrap();
        let modes = builtin_modes();
        sync_focus_profiles_to_path(&desktop_json, &modes, Some("work")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&desktop_json).unwrap()).unwrap();
        assert_eq!(v["scale"].as_i64(), Some(2), "BL2780: unrelated keys must be preserved");
        assert_eq!(v["do_not_disturb"].as_bool(), Some(true));
        assert_eq!(v["focus_active"].as_str(), Some("work"));
        let profiles = v["focus_profiles"].as_array().expect("focus_profiles must be an array");
        assert_eq!(profiles.len(), 3, "BL2780: all built-in modes must be synced");
        let work = profiles.iter().find(|p| p["id"] == "work").expect("work profile must exist");
        assert_eq!(work["icon"], "briefcase");
        assert_eq!(work["allow_critical"], true);
    }

    /// BL2780: sync converts allowed_apps correctly.
    #[test]
    fn bl2780_sync_converts_allowed_apps() {
        let dir = tempfile::tempdir().unwrap();
        let desktop_json = dir.path().join("desktop.json");
        std::fs::write(&desktop_json, "{}").unwrap();
        let mut modes = vec![FocusMode::custom("Test")];
        modes[0].add_allowed_app("firefox");
        modes[0].add_allowed_app("calendar");
        sync_focus_profiles_to_path(&desktop_json, &modes, None).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&desktop_json).unwrap()).unwrap();
        assert!(v.get("focus_active").is_none() || v["focus_active"].is_null());
        let profiles = v["focus_profiles"].as_array().unwrap();
        let test = &profiles[0];
        let apps: Vec<String> = test["allowed_apps"].as_array().unwrap()
            .iter().map(|a| a.as_str().unwrap().to_string()).collect();
        assert!(apps.contains(&"firefox".to_string()), "BL2780: firefox must be in allowed_apps");
        assert!(apps.contains(&"calendar".to_string()));
    }

    #[test]
    fn bl3582_crate_builtin_modes_match_local_count() {
        // BL3582: the crate and local module agree on built-in mode count,
        // confirming the wiring uses the same conceptual model.
        let crate_modes = sankasi_focus::builtin_modes();
        let local_modes = builtin_modes();
        assert_eq!(crate_modes.len(), local_modes.len(),
            "BL3582: crate and local builtin_modes must agree on count");
    }
}
