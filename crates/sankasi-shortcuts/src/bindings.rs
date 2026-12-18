//! The shortcut bindings the compositor applies: the table's defaults, overlaid with what the user set in
//! `~/.config/sankasi/desktop.json` (`shortcuts`, written by Settings > Keyboard). One validation (`binding_problem`) is
//! used by the compositor when it loads the file and by Settings when it records a new binding, so a binding is accepted
//! in both places or in neither.

use crate::{evdev_code, parse_chord, SHORTCUTS};
use std::collections::BTreeMap;

/// The actions whose binding the compositor reads from desktop.json and applies live. Others are fixed for now.
// BL4000: added settings, quick_panel, run_dialog, emoji_picker, clipboard_history
// for Windows shell shortcut bindings (Super+I/A/R/./V).
// BL4005: added system-monitor for Ctrl+Shift+Esc (Windows WI-8).
pub const LIVE_ACTIONS: &[&str] = &[
    "terminal", "files", "settings", "quick_panel", "run_dialog",
    "emoji_picker", "clipboard_history", "lock", "window_close",
    "system-monitor", "launcher",
];

/// One key combination: an evdev keycode and the modifiers that must be held (no others).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    pub key: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub super_key: bool,
}

impl Binding {
    /// "Ctrl+Alt+T" style text.
    pub fn display(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.super_key {
            parts.push("Super");
        }
        parts.push(key_label(self.key).unwrap_or("?"));
        parts.join("+")
    }
}

/// The name of an evdev keycode when the editor knows it (letters, digits, F-keys, Print, the common named keys).
pub fn key_label(key: u32) -> Option<&'static str> {
    Some(match key {
        1 => "Escape", 14 => "Backspace", 15 => "Tab", 28 => "Enter", 57 => "Space", 41 => "`", 52 => ".", 53 => "/", 13 => "=",
        2 => "1", 3 => "2", 4 => "3", 5 => "4", 6 => "5", 7 => "6", 8 => "7", 9 => "8", 10 => "9", 11 => "0",
        16 => "Q", 17 => "W", 18 => "E", 19 => "R", 20 => "T", 21 => "Y", 22 => "U", 23 => "I", 24 => "O", 25 => "P",
        30 => "A", 31 => "S", 32 => "D", 33 => "F", 34 => "G", 35 => "H", 36 => "J", 37 => "K", 38 => "L",
        44 => "Z", 45 => "X", 46 => "C", 47 => "V", 48 => "B", 49 => "N", 50 => "M",
        59 => "F1", 60 => "F2", 61 => "F3", 62 => "F4", 63 => "F5", 64 => "F6", 65 => "F7", 66 => "F8", 67 => "F9",
        68 => "F10", 87 => "F11", 88 => "F12", 99 => "Print",
        103 => "Up", 104 => "PageUp", 105 => "Left", 106 => "Right", 108 => "Down", 109 => "PageDown",
        _ => return None,
    })
}

/// Why `b` cannot be the binding of `action`, or None. `others` are the other actions' current bindings.
/// Rules: a key the editor names; a modifier (Ctrl, Alt or Super) unless the key is an F-key or Print (a bare letter, or
/// Shift plus a letter, would take every keystroke from every app); no equality with a chord of the shared table that
/// belongs to another action; no equality with another action's binding.
pub fn binding_problem(action: &str, b: &Binding, others: &[(String, Binding)]) -> Option<String> {
    let Some(name) = key_label(b.key) else {
        return Some(format!("key code {} is not a key the editor knows", b.key));
    };
    let standalone_ok = name == "Print" || name.starts_with('F') && name.len() <= 3 && name[1..].chars().all(|c| c.is_ascii_digit());
    if !(b.ctrl || b.alt || b.super_key) && !standalone_ok {
        return Some(format!("{name} needs Ctrl, Alt or Super with it (a bare key would be taken from every app)"));
    }
    for sc in SHORTCUTS {
        if sc.action_id == action {
            continue;
        }
        let Some(c) = parse_chord(sc.chord) else { continue };
        if evdev_code(&c.key) == Some(b.key) && c.ctrl == b.ctrl && c.shift == b.shift && c.super_key == b.super_key && c.alt == b.alt {
            return Some(if sc.action_id.is_empty() {
                format!("clashes with {} ({})", sc.action, sc.chord)
            } else {
                format!("conflicts with {}: {} ({})", sc.action_id, sc.action, sc.chord)
            });
        }
    }
    others.iter().find(|(a, o)| a != action && o == b).map(|(a, _)| format!("conflicts with {a}"))
}

/// The bindings in force.
#[derive(Debug, Clone, PartialEq)]
pub struct Bindings {
    map: BTreeMap<String, Binding>,
}

impl Default for Bindings {
    fn default() -> Self {
        Self::defaults()
    }
}

impl Bindings {
    /// The table's chord for every live action.
    pub fn defaults() -> Self {
        let mut map = BTreeMap::new();
        for a in LIVE_ACTIONS {
            if let Some(b) = default_binding(a) {
                map.insert((*a).to_string(), b);
            }
        }
        Bindings { map }
    }

    /// The defaults overlaid with the `shortcuts` array of a desktop.json text. An entry that is not a live action, cannot
    /// be parsed or is refused by `binding_problem` (a bare letter, a clash) keeps the action's default and is reported.
    /// Returns the bindings and the problems (one line each, for the log and for Settings).
    pub fn from_desktop_json(text: &str) -> (Bindings, Vec<String>) {
        let mut out = Bindings::defaults();
        let mut problems = Vec::new();
        let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return (out, problems) };
        let Some(list) = v.get("shortcuts").and_then(|s| s.as_array()) else { return (out, problems) };
        for e in list {
            let Some(action) = e.get("action").and_then(|a| a.as_str()) else { continue };
            if !LIVE_ACTIONS.contains(&action) {
                continue; // other actions are fixed to the table for now
            }
            let flag = |k: &str| e.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
            let Some(key) = e.get("key").and_then(|k| k.as_u64()) else {
                problems.push(format!("{action}: no key"));
                continue;
            };
            let b = Binding { key: key as u32, ctrl: flag("ctrl"), shift: flag("shift"), alt: flag("alt"), super_key: flag("super_key") };
            let others: Vec<(String, Binding)> = out.map.iter().filter(|(a, _)| a.as_str() != action).map(|(a, o)| (a.clone(), *o)).collect();
            match binding_problem(action, &b, &others) {
                None => {
                    out.map.insert(action.to_string(), b);
                }
                Some(p) => problems.push(format!("{action} = {}: {p}; its default stays", b.display())),
            }
        }
        (out, problems)
    }

    /// The binding of `action`.
    pub fn get(&self, action: &str) -> Option<Binding> {
        self.map.get(action).copied()
    }

    /// Whether this key press (evdev code and exact modifiers) is the binding of `action`.
    pub fn matches(&self, action: &str, key: u32, ctrl: bool, shift: bool, alt: bool, super_key: bool) -> bool {
        self.map.get(action).is_some_and(|b| *b == Binding { key, ctrl, shift, alt, super_key })
    }

    /// Whether `action` still has its default chord.
    pub fn is_default(&self, action: &str) -> bool {
        self.map.get(action).copied() == default_binding(action)
    }

    /// All live bindings.
    pub fn all(&self) -> impl Iterator<Item = (&String, &Binding)> {
        self.map.iter()
    }
}

/// The table's default chord of a live action as a binding.
pub fn default_binding(action: &str) -> Option<Binding> {
    let chord = crate::default_chord_for_action(action)?;
    let c = parse_chord(chord)?;
    Some(Binding { key: evdev_code(&c.key)?, ctrl: c.ctrl, shift: c.shift, alt: c.alt, super_key: c.super_key })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(list: &str) -> String {
        format!(r#"{{"shortcuts": {list}}}"#)
    }

    #[test]
    fn defaults_are_the_tables_chords_for_every_live_action() {
        let b = Bindings::defaults();
        assert!(b.matches("terminal", 20, true, false, true, false), "Ctrl+Alt+T");
        assert!(b.matches("files", 18, false, false, false, true), "Super+E");
        assert!(b.matches("lock", 38, false, false, false, true), "Super+L");
        assert!(b.matches("window_close", 16, false, false, false, true), "Super+Q");
        assert!(LIVE_ACTIONS.iter().all(|a| b.is_default(a) && b.get(a).is_some()));
        // modifiers must be exact
        assert!(!b.matches("terminal", 20, true, true, true, false), "Ctrl+Alt+Shift+T is not Ctrl+Alt+T");
    }

    /// BL4000: the seven Windows shell shortcuts (Super+E/I/A/N/R/./V) all
    /// have valid default bindings with correct evdev codes and Super modifier.
    #[test]
    fn bl4000_windows_shell_shortcuts_have_valid_defaults() {
        let b = Bindings::defaults();
        // Win+E → Files (key 18, Super)
        assert!(b.matches("files", 18, false, false, false, true), "BL4000: Super+E = files");
        // Win+I → Settings (key 23, Super)
        assert!(b.matches("settings", 23, false, false, false, true), "BL4000: Super+I = settings");
        // Win+A → Quick Panel (key 30, Super)
        assert!(b.matches("quick_panel", 30, false, false, false, true), "BL4000: Super+A = quick_panel");
        // Win+N → Notification Centre (key 49, Super) — already in SHORTCUTS table
        // Win+R → Run dialog (key 19, Super)
        assert!(b.matches("run_dialog", 19, false, false, false, true), "BL4000: Super+R = run_dialog");
        // Win+. → Emoji picker (key 52, Super)
        assert!(b.matches("emoji_picker", 52, false, false, false, true), "BL4000: Super+. = emoji_picker");
        // Win+V → Clipboard history (key 47, Super)
        assert!(b.matches("clipboard_history", 47, false, false, false, true), "BL4000: Super+V = clipboard_history");
    }

    #[test]
    fn no_file_or_garbage_means_the_defaults() {
        assert_eq!(Bindings::from_desktop_json("").0, Bindings::defaults());
        assert_eq!(Bindings::from_desktop_json("not json").0, Bindings::defaults());
        assert_eq!(Bindings::from_desktop_json("{}").0, Bindings::defaults());
        assert_eq!(Bindings::from_desktop_json(&json("[]")).0, Bindings::defaults());
    }

    /// Rebinding Terminal to Ctrl+Alt+Y: the new chord launches it and the old one does not.
    #[test]
    fn a_valid_override_replaces_the_default() {
        let (b, problems) = Bindings::from_desktop_json(&json(r#"[{"action":"terminal","key":21,"ctrl":true,"shift":false,"super_key":false,"alt":true}]"#));
        assert!(problems.is_empty(), "{problems:?}");
        assert!(b.matches("terminal", 21, true, false, true, false), "Ctrl+Alt+Y");
        assert!(!b.matches("terminal", 20, true, false, true, false), "Ctrl+Alt+T is no longer the terminal");
        assert!(!b.is_default("terminal"));
        assert!(b.is_default("files"), "the others are untouched");
    }

    #[test]
    fn unusable_overrides_keep_the_default_and_are_reported() {
        // a bare L, Shift+W, an unknown key, a clash with the lock chord, a clash with Alt+Tab
        for (entry, why) in [
            (r#"{"action":"terminal","key":38}"#, "needs Ctrl, Alt or Super"),
            (r#"{"action":"terminal","key":17,"shift":true}"#, "needs Ctrl, Alt or Super"),
            (r#"{"action":"terminal","key":200,"ctrl":true}"#, "not a key"),
            (r#"{"action":"terminal","key":38,"super_key":true}"#, "lock"),
            (r#"{"action":"terminal","key":15,"alt":true}"#, "Alt+Tab"),
        ] {
            let (b, problems) = Bindings::from_desktop_json(&json(&format!("[{entry}]")));
            assert!(b.is_default("terminal"), "{entry}: default stays");
            assert_eq!(problems.len(), 1, "{entry}: {problems:?}");
            assert!(problems[0].contains(why), "{entry}: {}", problems[0]);
        }
    }

    #[test]
    fn two_actions_cannot_share_a_chord() {
        let (b, problems) = Bindings::from_desktop_json(&json(
            r#"[{"action":"terminal","key":21,"ctrl":true,"alt":true},{"action":"files","key":21,"ctrl":true,"alt":true}]"#,
        ));
        assert!(b.matches("terminal", 21, true, false, true, false), "the first wins");
        assert!(b.is_default("files"), "the second keeps its default");
        assert!(problems[0].contains("conflicts with terminal"), "{problems:?}");
    }

    #[test]
    fn actions_that_are_not_live_are_ignored() {
        let (b, problems) = Bindings::from_desktop_json(&json(r#"[{"action":"workspace_next","key":109,"ctrl":true},{"action":"screenshot","key":59,"ctrl":true,"alt":true}]"#));
        assert_eq!(b, Bindings::defaults());
        assert!(problems.is_empty());
    }

    #[test]
    fn binding_display_and_labels() {
        assert_eq!(default_binding("terminal").unwrap().display(), "Ctrl+Alt+T");
        assert_eq!(default_binding("lock").unwrap().display(), "Super+L");
        assert_eq!(key_label(99), Some("Print"));
        assert_eq!(key_label(200), None);
    }
}
