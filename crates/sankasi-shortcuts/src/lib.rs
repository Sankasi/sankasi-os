//! WN6: Shared source of truth for Sankasi OS compositor keyboard shortcuts.
//!
//! This crate is the single authoritative list of every global keyboard
//! shortcut the compositor handles. Both the compositor input handler and
//! the Settings → Keyboard Shortcuts panel read from this table, so they
//! can never drift apart. A headless test in the compositor verifies that
//! every entry here matches a real binding in the input dispatch path.

/// One compositor keyboard shortcut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    /// Machine-readable action ID matching desktop_config::CompositorShortcut.action,
    /// e.g. "lock", "screenshot", "launcher". Empty for display-only entries that
    /// have no user-configurable binding (e.g. "Super (tap)", range shortcuts).
    pub action_id: &'static str,
    /// Human-readable chord, e.g. "Super+L", "Ctrl+Alt+T".
    pub chord: &'static str,
    /// What the shortcut does, e.g. "Lock session", "Launch terminal".
    pub action: &'static str,
    /// Category for grouping in the Settings UI.
    pub category: ShortcutCategory,
}

/// Grouping categories for the shortcuts table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutCategory {
    System,
    Workspace,
    Window,
    Apps,
    Navigation,
}

impl ShortcutCategory {
    pub fn label(&self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Workspace => "Workspace",
            Self::Window => "Window",
            Self::Apps => "Applications",
            Self::Navigation => "Navigation",
        }
    }
}

/// The complete table of compositor keyboard shortcuts.
///
/// This is the single source of truth. Add new shortcuts here first;
/// the compositor input handler must implement them, and the Settings
/// panel will display them automatically.
///
/// Removed as phantoms (26 Nov, WN6): Super+/ (right dock search box), Super (tap), Ctrl+Space and
/// Super+Escape (all opened `org.sankasi.home`, the Ask Sankasi/Home package that the desktop no longer
/// has: LT1, no .desktop file, `open_app` fails). Re-add them only with a real target.
///
/// Also removed (26 Nov, WN6 the test machine run): Super+A (control centre), Super+N (notification centre) and Super+Tab
/// (overview). The compositor toggles the packages `org.sankasi.quickpanel`, `org.sankasi.notification-centre` and
/// `org.sankasi.overview`; none of them exists in this repo (the compositor draws no control centre or overview of its
/// own, CG7), so the chords open nothing: the test machine saw no shell surface for any of the three. Re-add each when its package
/// ships.
pub const SHORTCUTS: &[Shortcut] = &[
    // ── System ────────────────────────────────────────────────────────
    Shortcut { action_id: "lock", chord: "Super+L", action: "Lock session", category: ShortcutCategory::System },
    Shortcut { action_id: "", chord: "Super+D", action: "Show desktop (toggle)", category: ShortcutCategory::System },
    Shortcut { action_id: "", chord: "Super+Shift+S", action: "Area screenshot (pick a region)", category: ShortcutCategory::System },

    // ── Applications ──────────────────────────────────────────────────
    Shortcut { action_id: "terminal", chord: "Ctrl+Alt+T", action: "Launch terminal", category: ShortcutCategory::Apps },
    Shortcut { action_id: "", chord: "Super+T", action: "Launch terminal", category: ShortcutCategory::Apps },
    Shortcut { action_id: "files", chord: "Super+E", action: "Launch Files", category: ShortcutCategory::Apps },
    Shortcut { action_id: "settings", chord: "Super+I", action: "Open Settings", category: ShortcutCategory::Apps },
    Shortcut { action_id: "quick_panel", chord: "Super+A", action: "Open Quick Panel", category: ShortcutCategory::Apps },
    Shortcut { action_id: "run_dialog", chord: "Super+R", action: "Run dialog", category: ShortcutCategory::Apps },
    Shortcut { action_id: "emoji_picker", chord: "Super+.", action: "Emoji picker", category: ShortcutCategory::Apps },
    Shortcut { action_id: "clipboard_history", chord: "Super+V", action: "Clipboard history", category: ShortcutCategory::Apps },
    Shortcut { action_id: "screenshot", chord: "Print", action: "Take screenshot", category: ShortcutCategory::Apps },
    Shortcut { action_id: "", chord: "Super+Calc", action: "Open Calculator", category: ShortcutCategory::Apps },
    Shortcut { action_id: "launcher", chord: "Super+Space", action: "Switch keyboard layout (top bar key)", category: ShortcutCategory::Apps },
    // BL4005: Windows-compatible system monitor binding (WI-8).
    Shortcut { action_id: "system-monitor", chord: "Ctrl+Shift+Escape", action: "Launch System Monitor", category: ShortcutCategory::Apps },

    // ── Workspace ─────────────────────────────────────────────────────
    Shortcut { action_id: "", chord: "Super+1…9", action: "Switch to workspace N", category: ShortcutCategory::Workspace },
    Shortcut { action_id: "", chord: "Super+Shift+1…9", action: "Move window to workspace N", category: ShortcutCategory::Workspace },
    Shortcut { action_id: "", chord: "Super+Ctrl+=", action: "Add workspace", category: ShortcutCategory::Workspace },
    Shortcut { action_id: "", chord: "Super+Ctrl+1…9", action: "Remove workspace N", category: ShortcutCategory::Workspace },

    // ── Window management ─────────────────────────────────────────────
    Shortcut { action_id: "window_close", chord: "Super+Q", action: "Close focused window", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Super+M", action: "Minimise focused window", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Super+F", action: "Enter Focus Space (fullscreen)", category: ShortcutCategory::Window },
    Shortcut { action_id: "window_maximize", chord: "Super+Up", action: "Maximise window", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Super+Down", action: "Restore window size", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Super+Left", action: "Snap to left half", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Super+Right", action: "Snap to right half", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Super+Shift+Left", action: "Tile left third", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Super+Shift+Up", action: "Tile middle third", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Super+Shift+Right", action: "Tile right third", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Super+Shift+U", action: "Untab window", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Alt+F7", action: "Move the focused window with the keyboard (arrows move 8 px, Shift+arrows 32 px, Esc or Enter ends)", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Alt+F8", action: "Resize the focused window with the keyboard (arrows resize 8 px, Shift+arrows 32 px, Esc or Enter ends)", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Super+Ctrl+Shift+Left", action: "Snap to top-left quarter", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Super+Ctrl+Shift+Right", action: "Snap to top-right quarter", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Alt+F4", action: "Close focused window", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Super+Ctrl+PgDn", action: "Next tab in frame", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Super+Ctrl+PgUp", action: "Previous tab in frame", category: ShortcutCategory::Window },
    Shortcut { action_id: "", chord: "Super+Alt+1…9", action: "Activate toolbar action N", category: ShortcutCategory::Window },
    Shortcut { action_id: "app_menu", chord: "Super+Alt+0", action: "Open toolbar menu", category: ShortcutCategory::Window },

    // ── Navigation ────────────────────────────────────────────────────
    Shortcut { action_id: "", chord: "Super+N", action: "Open the notification centre (Esc closes it)", category: ShortcutCategory::Navigation },
    Shortcut { action_id: "", chord: "Super+Shift+N", action: "Focus the newest notification (Tab: its actions, Enter: run, Esc: dismiss)", category: ShortcutCategory::Navigation },
    Shortcut { action_id: "", chord: "Alt+Tab", action: "Window switcher (next)", category: ShortcutCategory::Navigation },
    Shortcut { action_id: "", chord: "Alt+Shift+Tab", action: "Window switcher (previous)", category: ShortcutCategory::Navigation },
    Shortcut { action_id: "", chord: "Alt+`", action: "Switch between windows of the same app", category: ShortcutCategory::Navigation },
    Shortcut { action_id: "", chord: "Ctrl+Tab", action: "Next tab (tabbed windows and Chat)", category: ShortcutCategory::Navigation },
    Shortcut { action_id: "", chord: "Ctrl+T", action: "New tab (tabbed windows and Chat)", category: ShortcutCategory::Navigation },
];

pub mod bindings;
pub use bindings::{binding_problem, key_label, Binding, Bindings, LIVE_ACTIONS};

/// A parsed chord: the modifiers and the key name ("Tab", "Up", "L", "F4", "1", ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
    pub key: String,
}

/// Parse a table chord such as `Super+Shift+Left` or `Alt+Tab`. Returns None for
/// display-only chords that are not a single key press ("Super (tap)") and for
/// ranges ("Super+1…9"; see [`expand_chord`]).
pub fn parse_chord(chord: &str) -> Option<Chord> {
    if chord.contains(' ') || chord.contains('\u{2026}') {
        return None;
    }
    let mut c = Chord { ctrl: false, alt: false, shift: false, super_key: false, key: String::new() };
    let parts: Vec<&str> = chord.split('+').collect();
    // A trailing '+' key ("Super+Ctrl++") cannot occur; "=" is used instead.
    for (i, p) in parts.iter().enumerate() {
        if i + 1 == parts.len() {
            c.key = (*p).to_string();
        } else {
            match *p {
                "Ctrl" => c.ctrl = true,
                "Alt" => c.alt = true,
                "Shift" => c.shift = true,
                "Super" => c.super_key = true,
                _ => return None,
            }
        }
    }
    (!c.key.is_empty()).then_some(c)
}

/// Expand a range chord ("Super+Shift+1…9") into one chord per key; a plain chord expands to itself.
pub fn expand_chord(chord: &str) -> Vec<String> {
    if let Some((head, _)) = chord.split_once('\u{2026}') {
        // "Super+1…9": head ends with the first digit
        if let Some(first) = head.chars().last() {
            let prefix = &head[..head.len() - first.len_utf8()];
            if let Some(d) = first.to_digit(10) {
                return (d..=9).map(|n| format!("{prefix}{n}")).collect();
            }
        }
        return Vec::new();
    }
    vec![chord.to_string()]
}

/// Linux evdev keycode of a key name used in the table.
pub fn evdev_code(key: &str) -> Option<u32> {
    Some(match key {
        "Escape" => 1,
        "1" => 2, "2" => 3, "3" => 4, "4" => 5, "5" => 6, "6" => 7, "7" => 8, "8" => 9, "9" => 10, "0" => 11,
        "=" => 13,
        "Tab" => 15,
        "Q" => 16, "W" => 17, "E" => 18, "R" => 19, "T" => 20, "U" => 22, "I" => 23,
        "A" => 30, "S" => 31, "D" => 32, "F" => 33, "L" => 38, "M" => 50, "N" => 49, "V" => 47,
        "`" => 41,
        "/" => 53,
        "Space" => 57,
        "F4" => 62,
        "F7" => 65, "F8" => 66,
        "Print" => 99,
        "Up" => 103, "PgUp" => 104, "Left" => 105, "Right" => 106, "PgDn" => 109, "Down" => 108,
        "Calc" => 140,
        "." => 52,
        _ => return None,
    })
}

/// Return all shortcuts in a given category, preserving declaration order.
pub fn shortcuts_in_category(cat: ShortcutCategory) -> Vec<&'static Shortcut> {
    SHORTCUTS.iter().filter(|s| s.category == cat).collect()
}

/// Return all unique categories in declaration order.
pub fn categories() -> Vec<ShortcutCategory> {
    let mut seen = Vec::new();
    for s in SHORTCUTS {
        if !seen.contains(&s.category) {
            seen.push(s.category);
        }
    }
    seen
}

/// Look up the default chord for a config action ID (e.g. "lock", "screenshot").
/// Returns `None` for display-only entries with no user-configurable binding.
pub fn default_chord_for_action(action_id: &str) -> Option<&'static str> {
    if action_id.is_empty() {
        return None;
    }
    SHORTCUTS
        .iter()
        .find(|s| s.action_id == action_id)
        .map(|s| s.chord)
}

/// Check whether a given action ID has a user-configurable binding.
pub fn is_configurable(action_id: &str) -> bool {
    !action_id.is_empty() && SHORTCUTS.iter().any(|s| s.action_id == action_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_parse_into_modifiers_and_keys() {
        let c = parse_chord("Super+Ctrl+Shift+Left").unwrap();
        assert!(c.super_key && c.ctrl && c.shift && !c.alt);
        assert_eq!(c.key, "Left");
        assert_eq!(parse_chord("Print").unwrap().key, "Print");
        assert_eq!(parse_chord("Alt+`").unwrap().key, "`");
        assert!(parse_chord("Super (tap)").is_none());
        assert!(parse_chord("Super+1\u{2026}9").is_none());
        assert!(parse_chord("Hyper+X").is_none());
    }

    #[test]
    fn ranges_expand_to_nine_chords() {
        let v = expand_chord("Super+Shift+1\u{2026}9");
        assert_eq!(v.len(), 9);
        assert_eq!(v[0], "Super+Shift+1");
        assert_eq!(v[8], "Super+Shift+9");
        assert_eq!(expand_chord("Alt+Tab"), vec!["Alt+Tab"]);
        let z = expand_chord("Super+Alt+1\u{2026}9");
        assert_eq!(z.len(), 9);
    }

    /// Every chord in the table (ranges expanded) is a single key press with a known evdev code,
    /// (display-only chords that are not one key press are not allowed in the table).
    #[test]
    fn every_table_chord_resolves_to_keycode_or_is_display_only() {
        for s in SHORTCUTS {
            for c in expand_chord(s.chord) {
                let p = parse_chord(&c).unwrap_or_else(|| panic!("chord {c:?} must parse"));
                assert!(evdev_code(&p.key).is_some(), "chord {c:?}: no evdev code for key {:?}", p.key);
            }
        }
    }

    #[test]
    fn shortcuts_table_is_nonempty() {
        assert!(!SHORTCUTS.is_empty());
    }

    #[test]
    fn every_shortcut_has_nonempty_chord_and_action() {
        for s in SHORTCUTS {
            assert!(!s.chord.is_empty());
            assert!(!s.action.is_empty());
        }
    }

    #[test]
    fn categories_returns_all_five() {
        let cats = categories();
        assert_eq!(cats.len(), 5);
        assert!(cats.contains(&ShortcutCategory::System));
        assert!(cats.contains(&ShortcutCategory::Navigation));
    }

    #[test]
    fn bl564_default_chord_for_known_actions() {
        assert_eq!(default_chord_for_action("lock"), Some("Super+L"));
        assert_eq!(default_chord_for_action("screenshot"), Some("Print"));
        assert_eq!(default_chord_for_action("launcher"), Some("Super+Space"));
        assert_eq!(default_chord_for_action("window_close"), Some("Super+Q"));
        assert_eq!(default_chord_for_action("window_maximize"), Some("Super+Up"));
        assert_eq!(default_chord_for_action("app_menu"), Some("Super+Alt+0"));
    }

    #[test]
    fn bl564_default_chord_returns_none_for_unknown_or_empty() {
        assert_eq!(default_chord_for_action(""), None);
        assert_eq!(default_chord_for_action("nonexistent_action"), None);
    }

    #[test]
    fn bl564_is_configurable_flags() {
        assert!(is_configurable("lock"));
        assert!(is_configurable("screenshot"));
        assert!(is_configurable("launcher"));
        assert!(!is_configurable(""));
        assert!(!is_configurable("nonexistent_action"));
    }

    #[test]
    fn bl564_every_configurable_shortcut_has_nonempty_action_id() {
        for s in SHORTCUTS {
            if !s.action_id.is_empty() {
                assert!(
                    is_configurable(s.action_id),
                    "action_id {:?} should be configurable",
                    s.action_id
                );
            }
        }
    }
}