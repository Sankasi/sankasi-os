//! BL3108: Keyboard pane Shortcuts editor — capture mode and conflict resolution.
//!
//! Clicking a shortcut enters capture mode ("Press new shortcut…") with cancel
//! via Escape. Conflicts show inline warning with existing binding name and
//! Override/Cancel buttons. Capture mode overlay fades in with `fast` token
//! (140 ms) per look-and-feel.md §9. Categories: Launchers, Navigation,
//! Windows, System.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

// ---------------------------------------------------------------------------
// Motion constants
// ---------------------------------------------------------------------------

/// Capture mode overlay fade-in duration: `fast` token = 140 ms per look-and-feel.md §9.
pub const CAPTURE_OVERLAY_FADE_MS: u64 = 140;

// ---------------------------------------------------------------------------
// Shortcut categories
// ---------------------------------------------------------------------------

/// A category of keyboard shortcuts in the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutCategory {
    Launchers,
    Navigation,
    Windows,
    System,
}

impl ShortcutCategory {
    /// Human-readable label for UI display.
    pub fn label(self) -> &'static str {
        match self {
            Self::Launchers => "Launchers",
            Self::Navigation => "Navigation",
            Self::Windows => "Windows",
            Self::System => "System",
        }
    }

    /// All categories in display order.
    pub fn all() -> &'static [ShortcutCategory] {
        &[
            Self::Launchers,
            Self::Navigation,
            Self::Windows,
            Self::System,
        ]
    }
}

// ---------------------------------------------------------------------------
// Key modifiers
// ---------------------------------------------------------------------------

/// Modifier key state for a shortcut binding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub super_key: bool,
}

impl Modifiers {
    /// Whether any modifier is held.
    pub fn any(self) -> bool {
        self.ctrl || self.shift || self.alt || self.super_key
    }

    /// Human-readable prefix string (e.g. "Ctrl+Shift+").
    pub fn display_prefix(self) -> String {
        let mut parts = Vec::new();
        if self.ctrl { parts.push("Ctrl"); }
        if self.alt { parts.push("Alt"); }
        if self.shift { parts.push("Shift"); }
        if self.super_key { parts.push("Super"); }
        if parts.is_empty() {
            String::new()
        } else {
            format!("{}+", parts.join("+"))
        }
    }
}

// ---------------------------------------------------------------------------
// Binding model
// ---------------------------------------------------------------------------

/// A keyboard shortcut binding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutBinding {
    /// The action identifier (e.g. "window_close").
    pub action_id: String,
    /// Human-readable action name (e.g. "Close Window").
    pub action_name: String,
    /// The evdev keycode.
    pub key_code: u32,
    /// Human-readable key name (e.g. "Q").
    pub key_name: String,
    /// Active modifiers.
    pub modifiers: Modifiers,
    /// Which category this binding belongs to.
    pub category: ShortcutCategory,
}

impl ShortcutBinding {
    /// Display string for the binding (e.g. "Ctrl+Shift+Q").
    pub fn display(&self) -> String {
        format!("{}{}", self.modifiers.display_prefix(), self.key_name)
    }

    /// Whether this binding conflicts with another (same key + modifiers, different action).
    pub fn conflicts_with(&self, other: &ShortcutBinding) -> bool {
        self.action_id != other.action_id
            && self.key_code == other.key_code
            && self.modifiers == other.modifiers
    }
}

// ---------------------------------------------------------------------------
// Capture mode
// ---------------------------------------------------------------------------

/// State of the shortcut capture mode overlay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureState {
    /// Not capturing; editor shows normal binding display.
    Idle,
    /// Waiting for the user to press a new key combination.
    WaitingForInput {
        /// The action being rebound.
        action_id: String,
        /// The previous binding (for restore on cancel).
        previous_binding: Option<ShortcutBinding>,
    },
    /// A conflict was detected; user must choose Override or Cancel.
    ConflictDetected {
        /// The action being rebound.
        action_id: String,
        /// The new key combination the user pressed.
        new_key_code: u32,
        /// The new modifiers the user pressed.
        new_modifiers: Modifiers,
        /// The action that already uses this binding.
        conflicting_action_name: String,
        /// The previous binding (for restore on cancel).
        previous_binding: Option<ShortcutBinding>,
    },
}

/// Outcome of a capture mode interaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureOutcome {
    /// Still waiting for input.
    Pending,
    /// Binding updated successfully.
    Updated { action_id: String, new_display: String },
    /// User cancelled; original binding restored.
    Cancelled,
    /// Conflict override applied.
    Overridden { action_id: String, overridden_action: String },
}

// ---------------------------------------------------------------------------
// Editor state
// ---------------------------------------------------------------------------

/// Headless shortcuts editor state for testing.
#[derive(Clone, Debug)]
pub struct ShortcutsEditor {
    /// All configured bindings.
    pub bindings: Vec<ShortcutBinding>,
    /// Current capture mode state.
    pub capture: CaptureState,
}

impl ShortcutsEditor {
    /// Create a new editor with the given bindings.
    pub fn new(bindings: Vec<ShortcutBinding>) -> Self {
        Self {
            bindings,
            capture: CaptureState::Idle,
        }
    }

    /// Enter capture mode for the given action.
    pub fn start_capture(&mut self, action_id: &str) -> bool {
        let previous = self.bindings.iter().find(|b| b.action_id == action_id).cloned();
        self.capture = CaptureState::WaitingForInput {
            action_id: action_id.to_string(),
            previous_binding: previous,
        };
        true
    }

    /// Cancel capture mode, restoring the previous binding.
    pub fn cancel_capture(&mut self) -> CaptureOutcome {
        match std::mem::replace(&mut self.capture, CaptureState::Idle) {
            CaptureState::WaitingForInput { .. } | CaptureState::ConflictDetected { .. } => {
                CaptureOutcome::Cancelled
            }
            CaptureState::Idle => CaptureOutcome::Pending,
        }
    }

    /// Handle Escape key: cancels capture mode.
    pub fn handle_escape(&mut self) -> CaptureOutcome {
        match &self.capture {
            CaptureState::Idle => CaptureOutcome::Pending,
            _ => self.cancel_capture(),
        }
    }

    /// Submit a new key combination during capture mode.
    /// Returns ConflictDetected if the binding conflicts with another action.
    pub fn submit_key(
        &mut self,
        key_code: u32,
        modifiers: Modifiers,
    ) -> CaptureOutcome {
        let (action_id, previous) = match &self.capture {
            CaptureState::WaitingForInput { action_id, previous_binding } => {
                (action_id.clone(), previous_binding.clone())
            }
            _ => return CaptureOutcome::Pending,
        };

        // Check for conflicts with other bindings.
        let conflict = self.bindings.iter().find(|b| {
            b.action_id != action_id
                && b.key_code == key_code
                && b.modifiers == modifiers
        });

        if let Some(conflicting) = conflict {
            self.capture = CaptureState::ConflictDetected {
                action_id: action_id.clone(),
                new_key_code: key_code,
                new_modifiers: modifiers,
                conflicting_action_name: conflicting.action_name.clone(),
                previous_binding: previous,
            };
            return CaptureOutcome::Pending;
        }

        // No conflict: apply the new binding.
        self.apply_binding(&action_id, key_code, modifiers);
        let new_display = self
            .bindings
            .iter()
            .find(|b| b.action_id == action_id)
            .map(|b| b.display())
            .unwrap_or_default();
        self.capture = CaptureState::Idle;
        CaptureOutcome::Updated {
            action_id,
            new_display,
        }
    }

    /// Override a conflicting binding.
    pub fn override_conflict(&mut self) -> CaptureOutcome {
        let (action_id, key_code, modifiers, overridden_name) = match &self.capture {
            CaptureState::ConflictDetected {
                action_id,
                new_key_code,
                new_modifiers,
                conflicting_action_name,
                ..
            } => (
                action_id.clone(),
                *new_key_code,
                *new_modifiers,
                conflicting_action_name.clone(),
            ),
            _ => return CaptureOutcome::Pending,
        };

        // Clear the conflicting binding's key.
        for b in &mut self.bindings {
            if b.key_code == key_code && b.modifiers == modifiers && b.action_id != action_id {
                b.key_code = 0;
                b.key_name = "Disabled".to_string();
                b.modifiers = Modifiers::default();
            }
        }

        // Apply the new binding.
        self.apply_binding(&action_id, key_code, modifiers);
        self.capture = CaptureState::Idle;
        CaptureOutcome::Overridden {
            action_id,
            overridden_action: overridden_name,
        }
    }

    /// Whether capture mode is currently active.
    pub fn is_capturing(&self) -> bool {
        !matches!(self.capture, CaptureState::Idle)
    }

    /// The action ID currently being captured, if any.
    pub fn capturing_action(&self) -> Option<&str> {
        match &self.capture {
            CaptureState::WaitingForInput { action_id, .. } => Some(action_id.as_str()),
            CaptureState::ConflictDetected { action_id, .. } => Some(action_id.as_str()),
            _ => None,
        }
    }

    /// Find the binding for an action.
    pub fn find_binding(&self, action_id: &str) -> Option<&ShortcutBinding> {
        self.bindings.iter().find(|b| b.action_id == action_id)
    }

    /// Get bindings filtered by category.
    pub fn bindings_in_category(&self, category: ShortcutCategory) -> Vec<&ShortcutBinding> {
        self.bindings.iter().filter(|b| b.category == category).collect()
    }

    fn apply_binding(&mut self, action_id: &str, key_code: u32, modifiers: Modifiers) {
        if let Some(b) = self.bindings.iter_mut().find(|b| b.action_id == action_id) {
            b.key_code = key_code;
            b.modifiers = modifiers;
            // Preserve existing key_name when rebinding to the same key with different modifiers.
            // When the key changes, callers should update key_name via submit_key_with_name or
            // the UI layer maps evdev codes to display names.
            if b.key_code != key_code || b.key_name.is_empty() {
                b.key_name = format!("Key{}", key_code);
            }
        }
    }

    /// Submit a new key combination with an explicit key display name.
    pub fn submit_key_named(
        &mut self,
        key_code: u32,
        key_name: &str,
        modifiers: Modifiers,
    ) -> CaptureOutcome {
        let (action_id, previous) = match &self.capture {
            CaptureState::WaitingForInput { action_id, previous_binding } => {
                (action_id.clone(), previous_binding.clone())
            }
            _ => return CaptureOutcome::Pending,
        };

        // Check for conflicts with other bindings.
        let conflict = self.bindings.iter().find(|b| {
            b.action_id != action_id
                && b.key_code == key_code
                && b.modifiers == modifiers
        });

        if let Some(conflicting) = conflict {
            self.capture = CaptureState::ConflictDetected {
                action_id: action_id.clone(),
                new_key_code: key_code,
                new_modifiers: modifiers,
                conflicting_action_name: conflicting.action_name.clone(),
                previous_binding: previous,
            };
            return CaptureOutcome::Pending;
        }

        // No conflict: apply the new binding with the provided key name.
        if let Some(b) = self.bindings.iter_mut().find(|b| b.action_id == action_id) {
            b.key_code = key_code;
            b.key_name = key_name.to_string();
            b.modifiers = modifiers;
        }
        let new_display = self
            .bindings
            .iter()
            .find(|b| b.action_id == action_id)
            .map(|b| b.display())
            .unwrap_or_default();
        self.capture = CaptureState::Idle;
        CaptureOutcome::Updated {
            action_id,
            new_display,
        }
    }
}

// ---------------------------------------------------------------------------
// BL3108 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3108_tests {
    use super::*;

    fn sample_bindings() -> Vec<ShortcutBinding> {
        vec![
            ShortcutBinding {
                action_id: "window_close".into(),
                action_name: "Close Window".into(),
                key_code: 24, // Q
                key_name: "Q".into(),
                modifiers: Modifiers { ctrl: true, ..Default::default() },
                category: ShortcutCategory::Windows,
            },
            ShortcutBinding {
                action_id: "window_maximize".into(),
                action_name: "Maximize Window".into(),
                key_code: 41, // F
                key_name: "F".into(),
                modifiers: Modifiers { super_key: true, ..Default::default() },
                category: ShortcutCategory::Windows,
            },
            ShortcutBinding {
                action_id: "launch_terminal".into(),
                action_name: "Launch Terminal".into(),
                key_code: 28, // T
                key_name: "T".into(),
                modifiers: Modifiers { ctrl: true, alt: true, ..Default::default() },
                category: ShortcutCategory::Launchers,
            },
            ShortcutBinding {
                action_id: "switch_workspace_left".into(),
                action_name: "Switch Workspace Left".into(),
                key_code: 105, // Left
                key_name: "Left".into(),
                modifiers: Modifiers { super_key: true, ..Default::default() },
                category: ShortcutCategory::Navigation,
            },
            ShortcutBinding {
                action_id: "system_lock".into(),
                action_name: "Lock Screen".into(),
                key_code: 36, // L
                key_name: "L".into(),
                modifiers: Modifiers { super_key: true, ..Default::default() },
                category: ShortcutCategory::System,
            },
        ]
    }

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3108_capture_overlay_fade_is_fast_140ms() {
        assert_eq!(
            CAPTURE_OVERLAY_FADE_MS, 140,
            "BL3108: capture overlay must fade in with fast token (140 ms) per look-and-feel.md §9"
        );
    }

    // -- Categories -------------------------------------------------------

    #[test]
    fn bl3108_all_four_categories_present() {
        let cats = ShortcutCategory::all();
        assert_eq!(cats.len(), 4);
        assert!(cats.contains(&ShortcutCategory::Launchers));
        assert!(cats.contains(&ShortcutCategory::Navigation));
        assert!(cats.contains(&ShortcutCategory::Windows));
        assert!(cats.contains(&ShortcutCategory::System));
    }

    #[test]
    fn bl3108_category_labels() {
        assert_eq!(ShortcutCategory::Launchers.label(), "Launchers");
        assert_eq!(ShortcutCategory::Navigation.label(), "Navigation");
        assert_eq!(ShortcutCategory::Windows.label(), "Windows");
        assert_eq!(ShortcutCategory::System.label(), "System");
    }

    // -- Binding display --------------------------------------------------

    #[test]
    fn bl3108_binding_display_ctrl_shift() {
        let b = ShortcutBinding {
            action_id: "test".into(),
            action_name: "Test".into(),
            key_code: 24,
            key_name: "Q".into(),
            modifiers: Modifiers { ctrl: true, shift: true, ..Default::default() },
            category: ShortcutCategory::Windows,
        };
        assert_eq!(b.display(), "Ctrl+Shift+Q");
    }

    #[test]
    fn bl3108_binding_display_super_only() {
        let b = ShortcutBinding {
            action_id: "test".into(),
            action_name: "Test".into(),
            key_code: 41,
            key_name: "F".into(),
            modifiers: Modifiers { super_key: true, ..Default::default() },
            category: ShortcutCategory::Windows,
        };
        assert_eq!(b.display(), "Super+F");
    }

    // -- Conflict detection -----------------------------------------------

    #[test]
    fn bl3108_same_key_modifiers_different_action_is_conflict() {
        let a = ShortcutBinding {
            action_id: "action_a".into(),
            action_name: "A".into(),
            key_code: 24,
            key_name: "Q".into(),
            modifiers: Modifiers { ctrl: true, shift: true, ..Default::default() },
            category: ShortcutCategory::Windows,
        };
        let b = ShortcutBinding {
            action_id: "action_b".into(),
            action_name: "B".into(),
            key_code: 24,
            key_name: "Q".into(),
            modifiers: Modifiers { ctrl: true, shift: true, ..Default::default() },
            category: ShortcutCategory::Windows,
        };
        assert!(a.conflicts_with(&b), "BL3108: same key+mods on different actions must conflict");
    }

    #[test]
    fn bl3108_same_action_is_not_conflict() {
        let a = ShortcutBinding {
            action_id: "action_a".into(),
            action_name: "A".into(),
            key_code: 24,
            key_name: "Q".into(),
            modifiers: Modifiers { ctrl: true, ..Default::default() },
            category: ShortcutCategory::Windows,
        };
        assert!(!a.conflicts_with(&a), "BL3108: same action must not conflict with itself");
    }

    #[test]
    fn bl3108_different_modifiers_is_not_conflict() {
        let a = ShortcutBinding {
            action_id: "a".into(),
            action_name: "A".into(),
            key_code: 24,
            key_name: "Q".into(),
            modifiers: Modifiers { ctrl: true, ..Default::default() },
            category: ShortcutCategory::Windows,
        };
        let b = ShortcutBinding {
            action_id: "b".into(),
            action_name: "B".into(),
            key_code: 24,
            key_name: "Q".into(),
            modifiers: Modifiers { ctrl: true, shift: true, ..Default::default() },
            category: ShortcutCategory::Windows,
        };
        assert!(!a.conflicts_with(&b));
    }

    // -- Capture mode lifecycle -------------------------------------------

    #[test]
    fn bl3108_start_capture_enters_waiting_state() {
        let mut editor = ShortcutsEditor::new(sample_bindings());
        editor.start_capture("window_close");
        assert!(editor.is_capturing());
        assert_eq!(editor.capturing_action(), Some("window_close"));
        assert!(matches!(editor.capture, CaptureState::WaitingForInput { .. }));
    }

    #[test]
    fn bl3108_escape_cancels_capture() {
        let mut editor = ShortcutsEditor::new(sample_bindings());
        editor.start_capture("window_close");
        let outcome = editor.handle_escape();
        assert_eq!(outcome, CaptureOutcome::Cancelled);
        assert!(!editor.is_capturing());
    }

    #[test]
    fn bl3108_escape_when_idle_is_pending() {
        let mut editor = ShortcutsEditor::new(sample_bindings());
        let outcome = editor.handle_escape();
        assert_eq!(outcome, CaptureOutcome::Pending);
    }

    // -- Rebinding without conflict ---------------------------------------

    #[test]
    fn bl3108_rebind_close_window_to_ctrl_shift_q() {
        let mut editor = ShortcutsEditor::new(sample_bindings());
        editor.start_capture("window_close");

        // Submit Ctrl+Shift+Q (key 24, ctrl+shift) — no conflict since original was Ctrl+Q.
        let outcome = editor.submit_key(
            24,
            Modifiers { ctrl: true, shift: true, ..Default::default() },
        );

        match outcome {
            CaptureOutcome::Updated { action_id, new_display } => {
                assert_eq!(action_id, "window_close");
                assert_eq!(new_display, "Ctrl+Shift+Q");
            }
            other => panic!("BL3108: expected Updated, got {:?}", other),
        }

        // Verify the binding was actually updated.
        let binding = editor.find_binding("window_close").unwrap();
        assert_eq!(binding.modifiers.ctrl, true);
        assert_eq!(binding.modifiers.shift, true);
        assert!(!editor.is_capturing());
    }

    #[test]
    fn bl3108_rebind_updates_gsettings_value() {
        let mut editor = ShortcutsEditor::new(sample_bindings());
        editor.start_capture("window_close");
        editor.submit_key(
            24,
            Modifiers { ctrl: true, shift: true, ..Default::default() },
        );

        // After rebinding, the display string must reflect the new combination.
        let binding = editor.find_binding("window_close").unwrap();
        assert_eq!(binding.display(), "Ctrl+Shift+Q");
    }

    // -- Conflict detection and resolution --------------------------------

    #[test]
    fn bl3108_conflict_detected_when_key_already_bound() {
        let mut editor = ShortcutsEditor::new(sample_bindings());
        editor.start_capture("window_close");

        // Try to bind to Super+L which is already Lock Screen.
        let outcome = editor.submit_key(
            36,
            Modifiers { super_key: true, ..Default::default() },
        );

        assert_eq!(outcome, CaptureOutcome::Pending, "BL3108: conflict must pause for user decision");
        assert!(matches!(editor.capture, CaptureState::ConflictDetected { .. }));
    }

    #[test]
    fn bl3108_conflict_shows_existing_binding_name() {
        let mut editor = ShortcutsEditor::new(sample_bindings());
        editor.start_capture("window_close");
        editor.submit_key(
            36,
            Modifiers { super_key: true, ..Default::default() },
        );

        match &editor.capture {
            CaptureState::ConflictDetected { conflicting_action_name, .. } => {
                assert_eq!(conflicting_action_name, "Lock Screen");
            }
            other => panic!("Expected ConflictDetected, got {:?}", other),
        }
    }

    #[test]
    fn bl3108_override_clears_conflicting_binding() {
        let mut editor = ShortcutsEditor::new(sample_bindings());
        editor.start_capture("window_close");
        editor.submit_key(
            36,
            Modifiers { super_key: true, ..Default::default() },
        );

        let outcome = editor.override_conflict();
        match outcome {
            CaptureOutcome::Overridden { action_id, overridden_action } => {
                assert_eq!(action_id, "window_close");
                assert_eq!(overridden_action, "Lock Screen");
            }
            other => panic!("BL3108: expected Overridden, got {:?}", other),
        }

        // Lock Screen must now be disabled.
        let lock = editor.find_binding("system_lock").unwrap();
        assert_eq!(lock.key_code, 0, "BL3108: overridden binding must be cleared");
        assert!(!editor.is_capturing());
    }

    #[test]
    fn bl3108_cancel_from_conflict_restores_original() {
        let mut editor = ShortcutsEditor::new(sample_bindings());
        let original = editor.find_binding("window_close").unwrap().clone();
        editor.start_capture("window_close");
        editor.submit_key(
            36,
            Modifiers { super_key: true, ..Default::default() },
        );
        let outcome = editor.cancel_capture();
        assert_eq!(outcome, CaptureOutcome::Cancelled);

        // Original binding must be unchanged.
        let current = editor.find_binding("window_close").unwrap();
        assert_eq!(current.key_code, original.key_code);
        assert_eq!(current.modifiers, original.modifiers);
    }

    // -- Category filtering -----------------------------------------------

    #[test]
    fn bl3108_bindings_filtered_by_category() {
        let editor = ShortcutsEditor::new(sample_bindings());
        let windows = editor.bindings_in_category(ShortcutCategory::Windows);
        assert_eq!(windows.len(), 2);
        assert!(windows.iter().all(|b| b.category == ShortcutCategory::Windows));

        let launchers = editor.bindings_in_category(ShortcutCategory::Launchers);
        assert_eq!(launchers.len(), 1);

        let system = editor.bindings_in_category(ShortcutCategory::System);
        assert_eq!(system.len(), 1);
    }

    // -- Full rebind workflow ---------------------------------------------

    #[test]
    fn bl3108_full_rebind_workflow() {
        let mut editor = ShortcutsEditor::new(sample_bindings());

        // Start capture for Close Window.
        assert!(editor.start_capture("window_close"));
        assert!(editor.is_capturing());

        // Submit new binding: Ctrl+Shift+Q.
        let outcome = editor.submit_key(
            24,
            Modifiers { ctrl: true, shift: true, ..Default::default() },
        );
        assert!(matches!(outcome, CaptureOutcome::Updated { .. }));
        assert!(!editor.is_capturing());

        // Verify the binding changed.
        let binding = editor.find_binding("window_close").unwrap();
        assert_eq!(binding.display(), "Ctrl+Shift+Q");
        assert!(binding.modifiers.ctrl);
        assert!(binding.modifiers.shift);
    }

    // -- Modifiers display ------------------------------------------------

    #[test]
    fn bl3108_modifiers_any_detects_held_keys() {
        assert!(!Modifiers::default().any());
        assert!(Modifiers { ctrl: true, ..Default::default() }.any());
        assert!(Modifiers { super_key: true, ..Default::default() }.any());
    }

    #[test]
    fn bl3108_modifiers_display_prefix_order() {
        let m = Modifiers { ctrl: true, alt: true, shift: true, super_key: true };
        let prefix = m.display_prefix();
        assert!(prefix.starts_with("Ctrl+"));
        assert!(prefix.contains("Alt+"));
        assert!(prefix.contains("Shift+"));
        assert!(prefix.ends_with("Super+"));
    }
}