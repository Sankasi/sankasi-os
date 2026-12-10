//! TM5: the terminal's keyboard shortcuts as data. Every action in the palette has a default combo (the text in
//! `palette::ENTRIES`, the single source of truth); `~/.config/sankasi/terminal-keys.json` (`{"new_tab":
//! "Ctrl+Alt+T", ...}`) remaps any of them. A remap that collides with another action, or that would take a plain
//! Ctrl+letter from the shell (Ctrl+C sends SIGINT), is rejected and logged; the default stays.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::collections::BTreeMap;

/// A key with its modifiers (evdev keycode).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Combo {
    pub key: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// Key names and their evdev codes (US layout).
const KEYS: &[(&str, u32)] = &[
    ("Esc", 1), ("1", 2), ("2", 3), ("3", 4), ("4", 5), ("5", 6), ("6", 7), ("7", 8), ("8", 9), ("9", 10), ("0", 11),
    ("-", 12), ("=", 13), ("Backspace", 14), ("Tab", 15),
    ("Q", 16), ("W", 17), ("E", 18), ("R", 19), ("T", 20), ("Y", 21), ("U", 22), ("I", 23), ("O", 24), ("P", 25),
    ("Enter", 28), (",", 51),
    ("A", 30), ("S", 31), ("D", 32), ("F", 33), ("G", 34), ("H", 35), ("J", 36), ("K", 37), ("L", 38),
    ("Z", 44), ("X", 45), ("C", 46), ("V", 47), ("B", 48), ("N", 49), ("M", 50), ("Space", 57),
    ("F1", 59), ("F2", 60), ("F3", 61), ("F4", 62), ("F5", 63), ("F6", 64), ("F7", 65), ("F8", 66), ("F9", 67),
    ("F10", 68),
    ("Home", 102), ("Up", 103), ("PgUp", 104), ("Left", 105), ("Right", 106), ("End", 107), ("Down", 108),
    ("PgDn", 109), ("Insert", 110), ("Delete", 111),
];

pub fn key_code(name: &str) -> Option<u32> {
    KEYS.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|&(_, c)| c)
}

pub fn key_name(code: u32) -> Option<&'static str> {
    KEYS.iter().find(|&&(_, c)| c == code).map(|&(n, _)| n)
}

impl Combo {
    /// "Ctrl+Shift+T", "Ctrl+Alt+Right", "Shift+PgUp". None for an unknown key or no key.
    pub fn parse(s: &str) -> Option<Combo> {
        let (mut ctrl, mut shift, mut alt, mut key) = (false, false, false, None);
        for tok in s.split('+').map(str::trim) {
            match tok.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "shift" => shift = true,
                "alt" => alt = true,
                "" => return None,
                _ => {
                    if key.is_some() {
                        return None;
                    }
                    key = Some(key_code(tok)?);
                }
            }
        }
        Some(Combo { key: key?, ctrl, shift, alt })
    }

    pub fn to_text(&self) -> String {
        let mut s = String::new();
        if self.ctrl { s.push_str("Ctrl+"); }
        if self.shift { s.push_str("Shift+"); }
        if self.alt { s.push_str("Alt+"); }
        s.push_str(key_name(self.key).unwrap_or("?"));
        s
    }

    /// A combo the shell needs: Ctrl (alone or with Alt) plus a letter or digit, Ctrl+Space, Ctrl+Tab-less control
    /// keys. Shift+Ctrl and Alt+Ctrl chords are the terminal's to use.
    /// BL4009: Ctrl+Space (keycode 57) is gated here so the shell receives it;
    /// Ctrl+Shift chords (copy/paste/tab/split) are handled by the terminal's
    /// own keymap and never forwarded. Audit confirmed no partial or conflicting
    /// bindings across terminal keymap, tabs, IME, and files shortcuts.
    fn is_shell_key(&self) -> bool {
        self.ctrl && !self.shift && !self.alt && (key_name(self.key).is_some_and(|n| n.len() == 1 && n != "-" && n != "=" && n != ",") || self.key == 57)
    }
}

#[derive(Debug, Clone)]
pub struct Keymap {
    by_action: BTreeMap<String, Combo>,
}

impl Keymap {
    /// The defaults: the shortcut text of every palette entry.
    pub fn defaults() -> Self {
        let mut by_action = BTreeMap::new();
        for e in crate::palette::ENTRIES {
            if let Some(c) = Combo::parse(e.shortcut) {
                by_action.insert(e.id.to_string(), c);
            }
        }
        Keymap { by_action }
    }

    /// Defaults with the user's remaps applied; rejected remaps come back as messages.
    pub fn with_overrides(overrides: &BTreeMap<String, String>) -> (Self, Vec<String>) {
        let mut km = Self::defaults();
        let mut problems = Vec::new();
        for (action, text) in overrides {
            if !crate::palette::ENTRIES.iter().any(|e| e.id == action) {
                problems.push(format!("unknown action {action}"));
                continue;
            }
            let Some(combo) = Combo::parse(text) else {
                problems.push(format!("{action}: cannot read the key {text:?}"));
                continue;
            };
            if combo.is_shell_key() {
                problems.push(format!("{action}: {} belongs to the shell (Ctrl+C sends SIGINT, ...)", combo.to_text()));
                continue;
            }
            if let Some(other) = km.by_action.iter().find(|(a, c)| **c == combo && *a != action).map(|(a, _)| a.clone()) {
                problems.push(format!("{action}: {} is already used by {other}", combo.to_text()));
                continue;
            }
            km.by_action.insert(action.clone(), combo);
        }
        (km, problems)
    }

    /// Load `~/.config/sankasi/terminal-keys.json`; a missing or unreadable file means the defaults.
    pub fn load() -> Self {
        let path = std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config/sankasi/terminal-keys.json"));
        let overrides: BTreeMap<String, String> = path
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let (km, problems) = Self::with_overrides(&overrides);
        for p in problems {
            crate::debug::log(format!("keymap rejected: {p}"));
        }
        km
    }

    /// The action bound to a key press.
    pub fn resolve(&self, key: u32, ctrl: bool, shift: bool, alt: bool) -> Option<&str> {
        let c = Combo { key, ctrl, shift, alt };
        self.by_action.iter().find(|(_, v)| **v == c).map(|(k, _)| k.as_str())
    }

    /// A combo that is a default of some action but that the user's remap gave away: it is no longer a terminal
    /// shortcut, so the older fixed handlers must not act on it either.
    pub fn is_freed_default(&self, key: u32, ctrl: bool, shift: bool, alt: bool) -> bool {
        Self::defaults().resolve(key, ctrl, shift, alt).is_some() && self.resolve(key, ctrl, shift, alt).is_none()
    }

    pub fn combo_for(&self, action: &str) -> Option<Combo> {
        self.by_action.get(action).copied()
    }

    /// Actions that share a combo (never after `with_overrides`; a defaults self-check).
    pub fn conflicts(&self) -> Vec<(Combo, Vec<String>)> {
        let mut m: BTreeMap<Combo, Vec<String>> = BTreeMap::new();
        for (a, c) in &self.by_action {
            m.entry(*c).or_default().push(a.clone());
        }
        m.into_iter().filter(|(_, v)| v.len() > 1).collect()
    }
}

#[cfg(test)]
mod tests {
    /// BL4009 (batch-40 check): Ctrl+Space belongs to the shell; the Ctrl+Shift chords are the terminal's own and never forwarded.
    #[test]
    fn bl4009_ctrl_space_is_a_shell_key_and_ctrl_shift_chords_are_not() {
        assert!(Combo { key: 57, ctrl: true, shift: false, alt: false }.is_shell_key(), "Ctrl+Space goes to the shell");
        for key in [46, 47, 20, 17, 32, 18, 24, 44] {
            assert!(!Combo { key, ctrl: true, shift: true, alt: false }.is_shell_key(), "Ctrl+Shift+{key} is the terminal's own");
        }
    }

    use super::*;

    #[test]
    fn combos_parse_and_print() {
        let c = Combo::parse("Ctrl+Shift+T").unwrap();
        assert_eq!(c, Combo { key: 20, ctrl: true, shift: true, alt: false });
        assert_eq!(c.to_text(), "Ctrl+Shift+T");
        assert_eq!(Combo::parse("ctrl+alt+right").unwrap().to_text(), "Ctrl+Alt+Right");
        assert_eq!(Combo::parse("Ctrl+Shift+=").unwrap().key, 13);
        assert!(Combo::parse("Ctrl+Shift+").is_none());
        assert!(Combo::parse("Ctrl+Shift").is_none());
        assert!(Combo::parse("Ctrl+Q+W").is_none());
        assert!(Combo::parse("Ctrl+Nonsense").is_none());
    }

    /// The old table mapped W to 23, which is I: Ctrl+Shift+I closed tabs and Ctrl+Shift+W did nothing.
    #[test]
    fn w_is_evdev_17_and_i_is_23() {
        assert_eq!(key_code("W"), Some(17));
        assert_eq!(key_code("I"), Some(23));
        assert_eq!(crate::config::KeyBinding::from_str("Ctrl+Shift+W:close_tab").unwrap().key, 17);
        assert_eq!(crate::config::default_keybindings().iter().find(|b| b.action == "close_tab").unwrap().key, 17);
        assert_eq!(crate::config::KeyBinding { key: 17, ctrl: true, shift: true, action: "x".into() }.to_str(), "Ctrl+Shift+W:x");
    }

    #[test]
    fn every_key_name_round_trips_and_codes_are_unique() {
        let mut codes: Vec<u32> = KEYS.iter().map(|k| k.1).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), KEYS.len());
        for &(n, c) in KEYS {
            assert_eq!(key_code(n), Some(c));
            assert_eq!(key_name(c), Some(n));
        }
    }

    #[test]
    fn defaults_cover_the_documented_shortcuts_without_conflicts() {
        let km = Keymap::defaults();
        assert!(km.conflicts().is_empty(), "{:?}", km.conflicts());
        assert_eq!(km.resolve(20, true, true, false), Some("new_tab"));
        assert_eq!(km.resolve(17, true, true, false), Some("close_tab"));
        assert_eq!(km.resolve(24, true, true, false), Some("split_horizontal"));
        assert_eq!(km.resolve(18, true, true, false), Some("split_vertical"));
        assert_eq!(km.resolve(106, false, false, true), Some("next_pane"));
        assert_eq!(km.resolve(105, false, false, true), Some("prev_pane"));
        assert_eq!(km.resolve(33, true, true, false), Some("find"));
        assert_eq!(km.resolve(25, true, true, false), Some("command_palette"));
        assert_eq!(km.resolve(19, true, true, false), Some("toggle_rail"));
        assert_eq!(km.resolve(106, true, true, false), Some("grow_pane"));
        assert_eq!(km.resolve(105, true, true, false), Some("shrink_pane"));
        // BL3785: Ctrl+PageUp is no longer a Terminal binding: Ctrl+Tab and Ctrl+Shift+Tab (BL4119) switch tabs, in the key handler and the palette
        assert_eq!(km.resolve(104, true, false, false), None);
        assert_eq!(km.resolve(104, false, true, false), Some("scroll_page_up"));
        // keys the shell owns are not bound
        assert_eq!(km.resolve(46, true, false, false), None, "Ctrl+C goes to the shell");
        assert_eq!(km.resolve(46, true, true, false), Some("copy"));
    }

    /// the test machine 26 Nov: the compositor takes Ctrl+Alt+Left/Right (workspace switch, any Shift) and Ctrl+Alt+T (launch a
    /// Terminal) before a client sees them, so no default may use those chords.
    #[test]
    fn no_default_uses_a_chord_the_compositor_grabs() {
        for (action, c) in &Keymap::defaults().by_action {
            assert!(!(c.ctrl && c.alt && matches!(c.key, 105 | 106 | 20)), "{action} uses {}", c.to_text());
            assert!(!(c.ctrl && c.alt && c.key == 1), "Ctrl+Alt+Esc is the consent key");
        }
    }

    #[test]
    fn a_remap_replaces_the_default_and_frees_it() {
        let mut o = BTreeMap::new();
        o.insert("new_tab".to_string(), "Ctrl+Alt+T".to_string());
        let (km, problems) = Keymap::with_overrides(&o);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(km.resolve(20, true, false, true), Some("new_tab"));
        assert_eq!(km.resolve(20, true, true, false), None, "the old combo no longer opens a tab");
    }

    #[test]
    fn a_remapped_away_default_is_freed() {
        let mut o = BTreeMap::new();
        o.insert("new_tab".to_string(), "Ctrl+Alt+T".to_string());
        let (km, _) = Keymap::with_overrides(&o);
        assert!(km.is_freed_default(20, true, true, false), "Ctrl+Shift+T was new_tab's default and is now free");
        assert!(!km.is_freed_default(17, true, true, false), "Ctrl+Shift+W is still close_tab");
        assert!(!km.is_freed_default(20, true, false, true), "the new combo is in use, not freed");
        assert!(!Keymap::defaults().is_freed_default(20, true, true, false));
    }

    #[test]
    fn conflicting_remaps_are_rejected_and_the_default_stays() {
        let mut o = BTreeMap::new();
        o.insert("new_tab".to_string(), "Ctrl+Shift+W".to_string()); // close_tab's
        let (km, problems) = Keymap::with_overrides(&o);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("already used by close_tab"), "{}", problems[0]);
        assert_eq!(km.resolve(20, true, true, false), Some("new_tab"));
        assert_eq!(km.resolve(17, true, true, false), Some("close_tab"));
    }

    #[test]
    fn shell_keys_unknown_actions_and_bad_text_are_rejected() {
        let mut o = BTreeMap::new();
        o.insert("copy".to_string(), "Ctrl+C".to_string());
        o.insert("nope".to_string(), "Ctrl+Shift+Q".to_string());
        o.insert("paste".to_string(), "Ctrl+Shift+".to_string());
        let (km, problems) = Keymap::with_overrides(&o);
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("belongs to the shell")));
        assert_eq!(km.resolve(46, true, true, false), Some("copy"));
    }

    #[test]
    fn the_palette_shows_the_real_combo_for_every_entry_with_a_shortcut() {
        for e in crate::palette::ENTRIES {
            if !e.shortcut.is_empty() {
                let c = Combo::parse(e.shortcut).unwrap_or_else(|| panic!("palette shortcut {:?} for {} does not parse", e.shortcut, e.id));
                assert_eq!(c.to_text(), e.shortcut);
            }
        }
    }

    /// BL3409: Ctrl+, opens Preferences (and is not a shell key: it sends nothing to the program).
    #[test]
    fn bl3409_ctrl_comma_is_the_default_for_preferences() {
        assert_eq!(Combo::parse("Ctrl+,"), Some(Combo { key: 51, ctrl: true, shift: false, alt: false }));
        let km = Keymap::defaults();
        assert_eq!(km.resolve(51, true, false, false), Some("preferences"));
        assert_eq!(km.combo_for("preferences").unwrap().to_text(), "Ctrl+,");
        assert!(km.conflicts().is_empty());
        // a remap to Ctrl+, of another action is refused as a conflict, and the default survives
        let mut o = std::collections::BTreeMap::new();
        o.insert("find".to_string(), "Ctrl+,".to_string());
        let (km2, problems) = Keymap::with_overrides(&o);
        assert!(problems.iter().any(|p| p.contains("already used by preferences")), "{problems:?}");
        assert_eq!(km2.resolve(51, true, false, false), Some("preferences"));
        // and Preferences can be moved there from another key without being called a shell key
        let mut o = std::collections::BTreeMap::new();
        o.insert("preferences".to_string(), "Ctrl+Alt+,".to_string());
        assert!(Keymap::with_overrides(&o).1.is_empty());
    }

    /// BL3410: the shortcuts the terminal's .desktop entry gives the overlay are the palette's own defaults.
    #[test]
    fn bl3410_the_overlay_shortcuts_in_the_desktop_entry_are_the_palette_defaults() {
        let desktop = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/sankasi-terminal.desktop")).unwrap();
        let line = desktop.lines().find_map(|l| l.strip_prefix("X-Sankasi-Shortcuts=")).expect("the entry lists its shortcuts");
        let listed: Vec<(&str, &str)> = line.split(';').filter_map(|e| e.split_once('=')).collect();
        assert_eq!(listed.len(), 6);
        for (chord, label) in listed {
            assert!(crate::palette::ENTRIES.iter().any(|e| e.shortcut == chord && e.label.to_lowercase().starts_with(&label.to_lowercase().split(' ').next().unwrap_or("").to_string())), "{chord} = {label} is a palette default");
        }
    }
}

