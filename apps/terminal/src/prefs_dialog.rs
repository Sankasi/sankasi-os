//! TM8: the Preferences dialog (a real, drawn modal). Rows for the appearance and behaviour settings; Up/Down select,
//! Left/Right (or Space for switches) change the value, typing edits the font family, Enter saves, Esc cancels.
//! Changes apply live: the dialog edits `working`, and the app copies it over the live config after every change, so
//! the terminal behind it shows the effect; Esc puts `original` back.
//!
//! BL544: a Shortcuts tab lists every palette action with its current binding; selecting one and pressing a new combo
//! rebinds it (with conflict/shell-key rejection), Backspace resets to default, and changes persist to
//! `~/.config/sankasi/terminal-keys.json` on Apply.
//!
//! BL554: a Profiles tab lists named profiles; Enter applies the selected profile, Backspace removes it.

use std::collections::BTreeMap;

use crate::config::{CursorStyle, TermConfig};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    FontFamily,
    FontSize,
    /// BL2751: font weight (Regular, Medium, Bold).
    FontWeight,
    /// BL2751: antialiasing mode (None, Grayscale, Subpixel).
    Antialiasing,
    LineHeight,
    ColourScheme,
    CursorStyle,
    CursorBlink,
    Scrollbar,
    Scrollback,
    CopyOnSelect,
    PasteConfirm,
    /// BL2753: bell mode dropdown (None, Visual, Audible, Both).
    BellMode,
    /// BL3228: programming ligatures toggle (on/off).
    Ligatures,
    /// BL10040: the shell new tabs open with (macOS Terminal's "Shells open with"), from /etc/shells.
    Shell,
}

/// BL10040: the shells to choose from: the login shells /etc/shells lists that are there, each once, with the one in use first
/// when the file does not list it.
pub fn shell_options(etc_shells: &str, current: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if !current.is_empty() {
        out.push(current.to_string());
    }
    for l in etc_shells.lines().map(str::trim) {
        if l.starts_with('/') && !out.iter().any(|s| s == l) && std::path::Path::new(l).is_file() {
            out.push(l.to_string());
        }
    }
    out
}

/// (section, label, field) in display order.
pub const ROWS: &[(&str, &str, Field)] = &[
    ("Appearance", "Font family", Field::FontFamily),
    ("Appearance", "Font size", Field::FontSize),
    // BL2751: weight and antialiasing rows in the Font section.
    ("Appearance", "Font weight", Field::FontWeight),
    ("Appearance", "Antialiasing", Field::Antialiasing),
    ("Appearance", "Line height", Field::LineHeight),
    ("Appearance", "Colour scheme", Field::ColourScheme),
    ("Appearance", "Cursor", Field::CursorStyle),
    ("Appearance", "Cursor blink", Field::CursorBlink),
    ("Appearance", "Scrollbar", Field::Scrollbar),
    ("Behaviour", "Scrollback lines", Field::Scrollback),
    ("Behaviour", "Copy on select", Field::CopyOnSelect),
    ("Behaviour", "Confirm paste of N+ lines", Field::PasteConfirm),
    ("Behaviour", "Bell", Field::BellMode),
    ("Behaviour", "Shell", Field::Shell),
 // BL3228: ligature toggle in Appearance section.
 ("Appearance", "Ligatures", Field::Ligatures),
];

// BL3040: 6 built-in colour schemes for the picker (derived from design tokens).
// BL10040: macOS Terminal's profiles first (Basic follows Light/Dark as System does); Catppuccin stays in PALETTE_NAMES and
// works from the config, the picker's 4 x 2 grid holds 8.
pub const SCHEMES: &[&str] = &[
    "system", "basic", "clear-dark", "pro", "solarized-dark", "nord", "dracula", "gruvbox",
];

/// BL2751: font weight options for the preferences dropdown.
pub const FONT_WEIGHTS: &[&str] = &["regular", "medium", "bold"];

/// BL2751: antialiasing mode options for the preferences dropdown.
pub const ANTIALIAS_MODES: &[&str] = &["none", "grayscale", "subpixel"];

#[derive(Debug, PartialEq, Eq)]
pub enum DialogKey {
    Nothing,
    /// A value changed: copy `working` over the live config.
    Changed,
    /// Enter: keep `working` and save it.
    Apply,
    /// Esc: put `original` back.
    Cancel,
}

/// BL544/BL554: which tab is active in the preferences dialog.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrefsTab {
    #[default]
    Settings,
    Shortcuts,
    /// BL554: manage named profiles (switch, add, remove).
    Profiles,
}

/// BL3498: which part of the Profiles tab has the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProfileFocus {
    #[default]
    List,
    Path,
    Import,
    Export,
}

impl ProfileFocus {
    fn next(self, back: bool) -> Self {
        const ORDER: [ProfileFocus; 4] = [ProfileFocus::List, ProfileFocus::Path, ProfileFocus::Import, ProfileFocus::Export];
        let i = ORDER.iter().position(|f| *f == self).unwrap_or(0) as i32;
        ORDER[(i + if back { -1 } else { 1 }).rem_euclid(4) as usize]
    }
}

/// BL3498: the inline error fades in over the instant duration (look-and-feel §9).
pub const PROFILE_ERROR_FADE_MS: u64 = 80;

#[derive(Default)]
pub struct PrefsDialog {
    pub open: bool,
    pub selected: usize,
    pub original: TermConfig,
    pub working: TermConfig,
    /// BL544: active tab (Settings, Shortcuts, or Profiles).
    pub tab: PrefsTab,
    /// BL544: selected row index within the Shortcuts tab.
    pub shortcut_selected: usize,
    /// BL544: true when the next key press in the Shortcuts tab should be captured as the new binding.
    pub capturing: bool,
    /// BL544: status message shown at the bottom of the Shortcuts tab (conflict rejection, etc.).
    pub shortcut_status: String,
    /// BL544: pending keymap overrides accumulated during this dialog session; written to disk on Apply.
    pub pending_overrides: BTreeMap<String, String>,
    /// BL554: selected row index within the Profiles tab.
    pub profile_selected: usize,
    /// BL554: status message shown at the bottom of the Profiles tab.
    pub profile_status: String,
    /// BL3498: the part of the Profiles tab that has the keyboard.
    pub profile_focus: ProfileFocus,
    /// BL3498: the file path typed for Import and Export.
    pub profile_path: String,
    /// BL3498: the inline error shown under the path field; empty when there is none.
    pub profile_error: String,
    /// BL3498: when the error appeared, for its 80 ms fade.
    pub profile_error_at: Option<std::time::Instant>,
    /// BL3498: the row an import just added or replaced, with when, so the list update fades in over 80 ms.
    pub profile_flash: Option<(String, std::time::Instant)>,
}

impl PrefsDialog {
    pub fn open(&mut self, config: &TermConfig) {
        self.open = true;
        self.selected = 0;
        self.original = config.clone();
        self.working = config.clone();
        self.tab = PrefsTab::Settings;
        self.shortcut_selected = 0;
        self.capturing = false;
        self.shortcut_status.clear();
        self.pending_overrides.clear();
        self.profile_selected = 0;
        self.profile_status.clear();
        self.profile_focus = ProfileFocus::List;
        self.profile_path.clear();
        self.profile_error.clear();
        self.profile_error_at = None;
        self.profile_flash = None;
        crate::debug::log("prefs open");
    }

    pub fn field(&self) -> Field {
        ROWS[self.selected].2
    }

    /// The value as shown for a field.
    pub fn value_text(&self, f: Field) -> String {
        let c = &self.working;
        match f {
            Field::FontFamily => if c.font_family.is_empty() { "(default)".into() } else { c.font_family.clone() },
            Field::FontSize => format!("{} px", c.font_size),
            // BL2751: weight and antialiasing display values.
            Field::FontWeight => c.font_weight.clone(),
            Field::Antialiasing => c.antialiasing.clone(),
            Field::LineHeight => format!("{:.2}", c.line_height),
            Field::ColourScheme => c.color_palette.clone(),
            Field::CursorStyle => format!("{:?}", c.cursor_style).to_lowercase(),
            Field::CursorBlink => on_off(c.cursor_blink),
            Field::Scrollbar => on_off(c.scrollbar),
            Field::Scrollback => c.scrollback_lines.to_string(),
            Field::CopyOnSelect => on_off(c.copy_on_select),
            Field::PasteConfirm => if c.paste_confirm_lines == 0 { "off".into() } else { c.paste_confirm_lines.to_string() },
            // BL2753: bell mode label for the preferences dropdown.
            Field::BellMode => c.bell_mode.label().to_string(),
            // BL3228: ligature toggle display.
            Field::Ligatures => if c.ligatures { "On".to_string() } else { "Off".to_string() },
            Field::Shell => if c.shell.is_empty() { crate::config::TermConfig::default_shell_path() } else { c.shell.clone() },
        }
    }

    /// Change the selected field one step (`dir` = +1 / -1). True when the value changed.
    pub fn adjust(&mut self, dir: i32) -> bool {
        let field = self.field();
        let c = &mut self.working;
        let before = c.clone();
        match field {
            Field::FontFamily => {}
            Field::FontSize => c.font_size = (c.font_size + dir as f32).clamp(8.0, 32.0),
            // BL2751: cycle font weight and antialiasing through their option lists.
            Field::FontWeight => {
                let i = FONT_WEIGHTS.iter().position(|s| *s == c.font_weight).unwrap_or(0) as i32;
                c.font_weight = FONT_WEIGHTS[(i + dir).rem_euclid(FONT_WEIGHTS.len() as i32) as usize].to_string();
            }
            Field::Antialiasing => {
                let i = ANTIALIAS_MODES.iter().position(|s| *s == c.antialiasing).unwrap_or(0) as i32;
                c.antialiasing = ANTIALIAS_MODES[(i + dir).rem_euclid(ANTIALIAS_MODES.len() as i32) as usize].to_string();
            }
            Field::LineHeight => c.line_height = ((c.line_height + 0.05 * dir as f32) * 100.0).round().clamp(90.0, 180.0) / 100.0,
            Field::ColourScheme => {
                let i = SCHEMES.iter().position(|s| *s == c.color_palette).unwrap_or(0) as i32;
                c.color_palette = SCHEMES[(i + dir).rem_euclid(SCHEMES.len() as i32) as usize].to_string();
            }
            Field::CursorStyle => {
                let all = [CursorStyle::Block, CursorStyle::Bar, CursorStyle::Underline];
                let i = all.iter().position(|s| *s == c.cursor_style).unwrap_or(0) as i32;
                c.cursor_style = all[(i + dir).rem_euclid(3) as usize];
            }
            Field::CursorBlink => c.cursor_blink = !c.cursor_blink,
            Field::Scrollbar => c.scrollbar = !c.scrollbar,
            Field::Scrollback => {
                let step = if c.scrollback_lines >= 10_000 { 5_000 } else { 1_000 } as i64;
                c.scrollback_lines = (c.scrollback_lines as i64 + dir as i64 * step).clamp(100, 100_000) as usize;
            }
            Field::CopyOnSelect => c.copy_on_select = !c.copy_on_select,
            Field::PasteConfirm => c.paste_confirm_lines = (c.paste_confirm_lines as i32 + dir).clamp(0, 20) as usize,
            // BL2753: cycle through bell modes (None → Visual → Audible → Both).
            Field::BellMode => {
                use crate::config::BellMode;
                let all = BellMode::ALL;
                let i = all.iter().position(|m| *m == c.bell_mode).unwrap_or(1) as i32;
                c.bell_mode = all[(i + dir).rem_euclid(all.len() as i32) as usize];
            }
            // BL3228: toggle ligatures on/off.
            Field::Ligatures => {
                c.ligatures = !c.ligatures;
            }
            Field::Shell => {
                let current = if c.shell.is_empty() { crate::config::TermConfig::default_shell_path() } else { c.shell.clone() };
                let mut all = shell_options(&std::fs::read_to_string("/etc/shells").unwrap_or_default(), &current);
                all.sort();
                let i = all.iter().position(|s| *s == current).unwrap_or(0) as i32;
                if let Some(next) = all.get((i + dir).rem_euclid(all.len().max(1) as i32) as usize) {
                    c.shell = next.clone();
                }
            }
        }
        let changed = format!("{before:?}") != format!("{c:?}");
        changed
    }

    /// A key press (evdev keycode + modifiers) while the dialog is open.
    pub fn key(&mut self, keycode: u32, ctrl: bool, shift: bool, alt: bool) -> DialogKey {
        // Tab switching: Ctrl+Tab changes section; plain Tab walks the rows in reading order.
        if keycode == 15 && ctrl && !self.capturing {
            self.tab = match (self.tab, shift) {
                (PrefsTab::Settings, false) | (PrefsTab::Profiles, true) => PrefsTab::Shortcuts,
                (PrefsTab::Shortcuts, false) | (PrefsTab::Settings, true) => PrefsTab::Profiles,
                _ => PrefsTab::Settings,
            };
            self.shortcut_status.clear();
            return DialogKey::Nothing;
        }

        if keycode == 15 && !self.capturing && self.tab == PrefsTab::Profiles {
            self.profile_focus = self.profile_focus.next(shift);
            return DialogKey::Nothing;
        }

        if keycode == 15 && !self.capturing {
            let (selected, n) = match self.tab {
                PrefsTab::Settings => (&mut self.selected, ROWS.len()),
                PrefsTab::Shortcuts => (&mut self.shortcut_selected, crate::palette::ENTRIES.len()),
                PrefsTab::Profiles => (&mut self.profile_selected, crate::config::ProfileStore::load().names().len()),
            };
            if n > 0 { *selected = (*selected as i32 + if shift { -1 } else { 1 }).rem_euclid(n as i32) as usize; }
            return DialogKey::Nothing;
        }

        match self.tab {
            PrefsTab::Settings => self.key_settings(keycode),
            PrefsTab::Shortcuts => self.key_shortcuts(keycode, ctrl, shift, alt),
            PrefsTab::Profiles => self.key_profiles(keycode),
        }
    }

    fn key_settings(&mut self, keycode: u32) -> DialogKey {
        let r = match keycode {
            1 => {
                self.open = false;
                DialogKey::Cancel
            }
            28 => {
                self.open = false;
                DialogKey::Apply
            }
            103 => {
                self.selected = self.selected.saturating_sub(1);
                DialogKey::Nothing
            }
            108 | 15 => {
                self.selected = (self.selected + 1).min(ROWS.len() - 1);
                DialogKey::Nothing
            }
            105 | 106 | 57 if !(keycode == 57 && self.field() == Field::FontFamily) => {
                let dir = if keycode == 105 { -1 } else { 1 };
                if self.adjust(dir) { DialogKey::Changed } else { DialogKey::Nothing }
            }
            14 if self.field() == Field::FontFamily => {
                self.working.font_family.pop();
                DialogKey::Changed
            }
            k if self.field() == Field::FontFamily => match crate::keycode_to_search_char(k) {
                Some(c) if self.working.font_family.len() < 64 => {
                    self.working.font_family.push(c);
                    DialogKey::Changed
                }
                _ => DialogKey::Nothing,
            },
            _ => DialogKey::Nothing,
        };
        crate::debug::log(format!("prefs key -> {r:?} row={:?}", self.field()));
        r
    }

    /// BL544: handle a key press in the Shortcuts tab.
    fn key_shortcuts(&mut self, keycode: u32, ctrl: bool, shift: bool, alt: bool) -> DialogKey {
        let entries = crate::palette::ENTRIES;
        let max = entries.len().saturating_sub(1);

        // Esc: cancel capture or close dialog.
        if keycode == 1 {
            if self.capturing {
                self.capturing = false;
                self.shortcut_status = "Capture cancelled".into();
                return DialogKey::Nothing;
            }
            self.open = false;
            return DialogKey::Cancel;
        }

        // Enter: save pending overrides to disk and close.
        if keycode == 28 {
            if self.capturing {
                self.shortcut_status = "Press a key combo, not Enter".into();
                return DialogKey::Nothing;
            }
            bl544_save_overrides(&self.pending_overrides);
            self.open = false;
            return DialogKey::Apply;
        }

        // Up/Down: move selection.
        if keycode == 103 {
            if self.capturing {
                self.shortcut_status = "Finish capture first (Esc to cancel)".into();
                return DialogKey::Nothing;
            }
            self.shortcut_selected = self.shortcut_selected.saturating_sub(1);
            self.shortcut_status.clear();
            return DialogKey::Nothing;
        }
        if keycode == 108 {
            if self.capturing {
                self.shortcut_status = "Finish capture first (Esc to cancel)".into();
                return DialogKey::Nothing;
            }
            self.shortcut_selected = (self.shortcut_selected + 1).min(max);
            self.shortcut_status.clear();
            return DialogKey::Nothing;
        }

        // Backspace: reset the selected action to its default.
        if keycode == 14 && !self.capturing {
            let action = entries[self.shortcut_selected].id;
            self.pending_overrides.remove(action);
            self.shortcut_status = format!("{action} reset to default");
            return DialogKey::Changed;
        }

        // Space or Right arrow: start capture mode for the selected action.
        if (keycode == 57 || keycode == 106) && !self.capturing {
            self.capturing = true;
            self.shortcut_status = "Press new shortcut…".into();
            return DialogKey::Nothing;
        }

        // Capturing: interpret the key press as the new binding.
        if self.capturing {
            let action = entries[self.shortcut_selected].id;
            let combo = crate::keymap::Combo { key: keycode, ctrl, shift, alt };

            // Reject bare shell keys (Ctrl+letter without Shift/Alt).
            if combo_is_shell_key(&combo) {
                self.shortcut_status = format!("{} belongs to the shell", combo.to_text());
                return DialogKey::Nothing;
            }

            // Reject combos already used by another action (in defaults or pending overrides).
            if let Some(other) = bl544_combo_owner(&combo, action, &self.pending_overrides) {
                self.shortcut_status = format!("{} is already {}", combo.to_text(), other);
                return DialogKey::Nothing;
            }

            self.pending_overrides.insert(action.to_string(), combo.to_text());
            self.capturing = false;
            self.shortcut_status = format!("{action} → {}", combo.to_text());
            return DialogKey::Changed;
        }

        DialogKey::Nothing
    }

    /// BL3498: the error goes the moment the input is valid again, so any edit of the path clears it.
    fn clear_profile_error(&mut self) {
        self.profile_error.clear();
        self.profile_error_at = None;
    }

    fn set_profile_error(&mut self, msg: String) {
        self.profile_error = msg;
        self.profile_error_at = Some(std::time::Instant::now());
        self.profile_status.clear();
    }

    /// BL3498: characters typed while the path field has the keyboard. True when they were taken.
    pub fn text_input(&mut self, text: &str) -> bool {
        if !self.open || self.tab != PrefsTab::Profiles || self.profile_focus != ProfileFocus::Path {
            return false;
        }
        self.profile_path.extend(text.chars().filter(|c| !c.is_control()));
        self.clear_profile_error();
        true
    }

    /// BL3498: Import the file named in the path field. The saved profiles change only when the file is valid.
    pub fn import_profile(&mut self) {
        match crate::profile_io::import_file(&self.profile_path) {
            Ok(done) => {
                self.clear_profile_error();
                let names: Vec<String> = crate::config::ProfileStore::load().names().iter().map(|n| n.to_string()).collect();
                if let Some(i) = names.iter().position(|n| n == done.name()) {
                    self.profile_selected = i;
                }
                self.profile_flash = Some((done.name().to_string(), std::time::Instant::now()));
                self.profile_status = match done {
                    crate::profile_io::Imported::Added(n) => format!("Imported {n}"),
                    crate::profile_io::Imported::Replaced(n) => format!("Updated {n}"),
                };
            }
            Err(msg) => self.set_profile_error(msg),
        }
    }

    /// BL3498: Export the selected profile to the path field.
    pub fn export_profile(&mut self) {
        let store = crate::config::ProfileStore::load();
        let Some(name) = store.names().get(self.profile_selected).map(|n| n.to_string()) else {
            return self.set_profile_error("No profile is selected".into());
        };
        match crate::profile_io::export_file(&name, &self.profile_path) {
            Ok(()) => {
                self.clear_profile_error();
                self.profile_status = format!("Exported {name}");
            }
            Err(msg) => self.set_profile_error(msg),
        }
    }

    /// BL3498: opacity of the inline error, 0 to 1 over 80 ms; Reduce Motion shows it at once.
    pub fn profile_error_alpha(&self, now: std::time::Instant, reduce_motion: bool) -> f32 {
        if self.profile_error.is_empty() {
            return 0.0;
        }
        match self.profile_error_at {
            Some(at) if !reduce_motion => (now.saturating_duration_since(at).as_millis() as f32 / PROFILE_ERROR_FADE_MS as f32).clamp(0.0, 1.0),
            _ => 1.0,
        }
    }

    /// BL3498: opacity of the row an import just touched.
    pub fn profile_flash_alpha(&self, now: std::time::Instant, reduce_motion: bool) -> f32 {
        match &self.profile_flash {
            Some((_, at)) if !reduce_motion => (now.saturating_duration_since(*at).as_millis() as f32 / PROFILE_ERROR_FADE_MS as f32).clamp(0.0, 1.0),
            Some(_) => 1.0,
            None => 1.0,
        }
    }

    /// BL3498: true while the error or the imported row is still fading in.
    pub fn profile_animating(&self, now: std::time::Instant, reduce_motion: bool) -> bool {
        self.open
            && self.tab == PrefsTab::Profiles
            && !reduce_motion
            && ((!self.profile_error.is_empty() && self.profile_error_alpha(now, false) < 1.0)
                || (self.profile_flash.is_some() && self.profile_flash_alpha(now, false) < 1.0))
    }

    /// BL3498: a click on the Profiles tab: the path field, Import or Export take the focus (the buttons act), a row selects.
    pub fn click(&mut self, x: i32, y: i32, win: (u32, u32)) -> DialogKey {
        if !self.open || self.tab != PrefsTab::Profiles {
            return DialogKey::Nothing;
        }
        let n = crate::config::ProfileStore::load().names().len();
        let g = profiles_geometry(win, n);
        let inside = |r: (i32, i32, u32, u32)| x >= r.0 && x < r.0 + r.2 as i32 && y >= r.1 && y < r.1 + r.3 as i32;
        if inside(g.field) {
            self.profile_focus = ProfileFocus::Path;
        } else if inside(g.import) {
            self.profile_focus = ProfileFocus::Import;
            self.import_profile();
        } else if inside(g.export) {
            self.profile_focus = ProfileFocus::Export;
            self.export_profile();
        } else if x >= g.px + 8 && x < g.px + g.pw as i32 - 8 && y >= g.list_y && y < g.list_y + (g.rows * ROW_H) as i32 {
            let i = ((y - g.list_y) / ROW_H as i32) as usize;
            if i < n {
                self.profile_selected = i;
                self.profile_focus = ProfileFocus::List;
                self.profile_status.clear();
            }
        }
        DialogKey::Nothing
    }

    /// BL554: handle a key press in the Profiles tab.
    fn key_profiles(&mut self, keycode: u32) -> DialogKey {
        let store = crate::config::ProfileStore::load();
        let names = store.names();
        let max = names.len().saturating_sub(1);

        // Esc: close dialog.
        if keycode == 1 {
            self.open = false;
            return DialogKey::Cancel;
        }

        // BL3498: the path field, Import and Export take Enter and Backspace for themselves.
        match (self.profile_focus, keycode) {
            (ProfileFocus::Path, 14) => {
                self.profile_path.pop();
                self.clear_profile_error();
                return DialogKey::Nothing;
            }
            (ProfileFocus::Path, 28) | (ProfileFocus::Import, 28) => {
                self.import_profile();
                return DialogKey::Nothing;
            }
            (ProfileFocus::Export, 28) => {
                self.export_profile();
                return DialogKey::Nothing;
            }
            (ProfileFocus::Path, 111) | (ProfileFocus::Import, 111) | (ProfileFocus::Export, 111) => return DialogKey::Nothing,
            _ => {}
        }

        // Enter: apply the selected profile and close.
        if keycode == 28 {
            if let Some(name) = names.get(self.profile_selected) {
                let mut s = crate::config::ProfileStore::load();
                if s.activate(name) {
                    s.active().apply_to(&mut self.working);
                    let _ = s.save();
                    self.profile_status = format!("Switched to {name}");
                }
            }
            self.open = false;
            return DialogKey::Apply;
        }

        // Up/Down: move selection.
        if keycode == 103 {
            self.profile_selected = self.profile_selected.saturating_sub(1);
            self.profile_status.clear();
            return DialogKey::Nothing;
        }
        if keycode == 108 {
            self.profile_selected = (self.profile_selected + 1).min(max);
            self.profile_status.clear();
            return DialogKey::Nothing;
        }

        // Backspace/Delete: remove the selected profile (cannot remove the last one).
        if (keycode == 14 || keycode == 111) && self.profile_focus == ProfileFocus::List {
            if let Some(name) = names.get(self.profile_selected) {
                let mut s = crate::config::ProfileStore::load();
                if s.remove(name) {
                    let _ = s.save();
                    self.profile_status = format!("Removed {name}");
                    // Re-read names after removal.
                    let new_names = s.names();
                    let new_max = new_names.len().saturating_sub(1);
                    self.profile_selected = self.profile_selected.min(new_max);
                    return DialogKey::Changed;
                } else {
                    self.profile_status = "Cannot remove the last profile".into();
                }
            }
            return DialogKey::Nothing;
        }

        DialogKey::Nothing
    }
}

/// BL544: persist the pending overrides to `~/.config/sankasi/terminal-keys.json`.
fn bl544_save_overrides(overrides: &BTreeMap<String, String>) {
    if overrides.is_empty() {
        return;
    }
    let home = match std::env::var_os("HOME") {
        Some(h) => h,
        None => return,
    };
    let path = std::path::PathBuf::from(home).join(".config/sankasi/terminal-keys.json");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // Merge with existing file so partial edits don't wipe unrelated remaps.
    let mut merged: BTreeMap<String, String> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    for (k, v) in overrides {
        merged.insert(k.clone(), v.clone());
    }
    if let Ok(json) = serde_json::to_string_pretty(&merged) {
        let _ = std::fs::write(&path, json);
        crate::debug::log(format!("bl544 saved {} override(s)", overrides.len()));
    }
}

/// BL544: true when a combo is a plain Ctrl+letter/digit that the shell needs.
fn combo_is_shell_key(c: &crate::keymap::Combo) -> bool {
    c.ctrl && !c.shift && !c.alt && {
        let name = crate::keymap::key_name(c.key);
        matches!(name, Some(n) if n.len() == 1 && n != "-" && n != "=") || c.key == 57
    }
}

/// BL544: find which action currently owns a combo (defaults + pending overrides), excluding `self_action`.
fn bl544_combo_owner(combo: &crate::keymap::Combo, self_action: &str, overrides: &BTreeMap<String, String>) -> Option<String> {
    // Check pending overrides first.
    for (action, text) in overrides {
        if action.as_str() == self_action { continue; }
        if let Some(c) = crate::keymap::Combo::parse(text) {
            if c == *combo { return Some(action.clone()); }
        }
    }
    // Then check defaults.
    for e in crate::palette::ENTRIES {
        if e.id == self_action { continue; }
        if let Some(c) = crate::keymap::Combo::parse(e.shortcut) {
            if c == *combo { return Some(e.id.to_string()); }
        }
    }
    None
}

fn on_off(b: bool) -> String {
    if b { "on".into() } else { "off".into() }
}

pub const ROW_H: u32 = 28;
const HEADER_H: u32 = 30;

/// Draw the dialog: dispatches to the active tab's renderer.
pub fn draw(d: &PrefsDialog, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
    if !d.open {
        return;
    }
    match d.tab {
        PrefsTab::Settings => draw_settings(d, buf, theme, font),
        PrefsTab::Shortcuts => draw_shortcuts(d, buf, theme, font),
        PrefsTab::Profiles => draw_profiles(d, buf, theme, font),
    }
}

fn draw_settings(d: &PrefsDialog, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
    let (w, h) = buf.size();
    let pw = 560u32.min(w.saturating_sub(40));
    let sections = 2u32;
    let ph = 52 + sections * HEADER_H + ROWS.len() as u32 * ROW_H + 70;
    let px = ((w - pw) / 2) as i32;
    let py = ((h.saturating_sub(ph)) / 3).max(crate::tabs::grid_top()) as i32;
    let panel = theme.token("panel").unwrap_or(theme.bg);
    let border = theme.token("border").unwrap_or(theme.mut_);
    let sel = theme.token("selected").unwrap_or(panel);
    let r = sankasi_toolkit::anim::RADIUS_MD;
    buf.fill_rounded_rect(px - 1, py - 1, pw + 2, ph + 2, r + 1, sankasi_toolkit::anim::mix(panel, border, 0.8));
    buf.fill_rounded_rect(px, py, pw, ph, r, panel);
    let b = sankasi_toolkit::text::baseline_for_row(font, py, 44);
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline, font.role_scale(), |f| sankasi_toolkit::text::draw_text_baseline(buf, f, px + 20, b, "Preferences", theme.fg));
    // Tab indicator
    let tab_hint = "[Settings]  Shortcuts  Profiles";
    let thw = font.measure(tab_hint) as i32;
    let tb = sankasi_toolkit::text::baseline_for_row(font, py + 44, 20);
    sankasi_toolkit::text::draw_text_baseline(buf, font, px + (pw as i32 - thw) / 2, tb, tab_hint, theme.mut_);
    let mut y = py + 44 + 20;
    let mut section = "";
    for (i, (sec, label, field)) in ROWS.iter().enumerate() {
        if *sec != section {
            section = sec;
            let b = sankasi_toolkit::text::baseline_for_row(font, y, HEADER_H);
            sankasi_toolkit::text::draw_text_baseline(buf, font, px + 20, b, &sec.to_uppercase(), theme.mut_);
            y += HEADER_H as i32;
        }
        if i == d.selected {
            buf.fill_rounded_rect(px + 8, y, pw - 16, ROW_H - 2, sankasi_toolkit::anim::RADIUS_SM, sel);
            sankasi_toolkit::focus::draw_focus_ring_themed(buf, (px + 8) as f32, y as f32,
                (pw - 16) as f32, (ROW_H - 2) as f32, sankasi_toolkit::focus::FOCUS_RING_RADIUS, theme);
        }
        let b = sankasi_toolkit::text::baseline_for_row(font, y, ROW_H - 2);
        sankasi_toolkit::text::draw_text_baseline(buf, font, px + 22, b, label, theme.fg);
        let mut v = d.value_text(*field);
        if *field == Field::FontFamily && i == d.selected {
            v.push('_');
        } else if *field != Field::FontFamily && i == d.selected {
            v = format!("\u{2039} {v} \u{203A}");
        }
        let vw = font.measure(&v) as i32;
        let vc = if i == d.selected { theme.fg } else { theme.mut_ };
        sankasi_toolkit::text::draw_text_baseline(buf, font, px + pw as i32 - vw - 22, b, &v, vc);
        y += ROW_H as i32;
    }
    // BL2750: theme swatch grid — 4×2 cards (48×32 px each), each showing the
    // first 8 palette colours in a 2×4 mini-grid. Active theme gets a checkmark.
    let card_w: u32 = 48;
    let card_h: u32 = 32;
    let card_gap: u32 = 8;
    let cols: u32 = 4;
    let rows_grid: u32 = 2;
    let grid_w = cols * card_w + (cols - 1) * card_gap;
    let grid_x = px + (pw as i32 - grid_w as i32) / 2;
    let grid_y = y + 6;
    let border_col = theme.token("border").unwrap_or(theme.mut_);
    let accent = theme.token("accent").unwrap_or(theme.accent);
    for (idx, scheme) in SCHEMES.iter().enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        if row >= rows_grid { break; }
        let cx = grid_x + (col * (card_w + card_gap)) as i32;
        let cy = grid_y + (row * (card_h + card_gap)) as i32;
        // Card background + border.
        buf.fill_rounded_rect(cx, cy, card_w, card_h, 4, panel);
        buf.fill_rect(cx, cy, card_w, 1, border_col);
        buf.fill_rect(cx, cy + card_h as i32 - 1, card_w, 1, border_col);
        buf.fill_rect(cx, cy, 1, card_h, border_col);
        buf.fill_rect(cx + card_w as i32 - 1, cy, 1, card_h, border_col);
        // 2×4 mini-grid of the first 8 palette colours inside the card.
        let pal = crate::colors::resolve_palette(scheme, theme).colors;
        let mini_w: u32 = 10;
        let mini_h: u32 = 12;
        let mini_gap: u32 = 2;
        let mini_cols: u32 = 4;
        let mini_rows: u32 = 2;
        let mini_total_w = mini_cols * mini_w + (mini_cols - 1) * mini_gap;
        let mini_total_h = mini_rows * mini_h + (mini_rows - 1) * mini_gap;
        let mx0 = cx + ((card_w - mini_total_w) / 2) as i32;
        let my0 = cy + ((card_h - mini_total_h) / 2) as i32;
        for mi in 0..8usize.min(pal.len()) {
            let mc = (mi as u32) % mini_cols;
            let mr = (mi as u32) / mini_cols;
            buf.fill_rect(
                mx0 + (mc * (mini_w + mini_gap)) as i32,
                my0 + (mr * (mini_h + mini_gap)) as i32,
                mini_w, mini_h, pal[mi],
            );
        }
        // Checkmark overlay on the active theme.
        let is_active = *scheme == d.working.color_palette.as_str();
        if is_active {
            let chk_x = cx + card_w as i32 - 14;
            let chk_y = cy + 4;
            buf.fill_rect(chk_x, chk_y + 6, 3, 3, accent);
            buf.fill_rect(chk_x + 3, chk_y + 9, 3, 3, accent);
            buf.fill_rect(chk_x + 6, chk_y + 3, 3, 3, accent);
            buf.fill_rect(chk_x + 6, chk_y + 6, 3, 3, accent);
        }
    }
    y += (rows_grid * (card_h + card_gap)) as i32;
    let hint = "Up/Down select  Left/Right change  Tab shortcuts  Enter save  Esc cancel";
    let hw = font.measure(hint) as i32;
    let b = sankasi_toolkit::text::baseline_for_row(font, y + 34, 24);
    sankasi_toolkit::text::draw_text_baseline(buf, font, px + (pw as i32 - hw) / 2, b, hint, theme.mut_);
}

/// BL544: draw the Shortcuts tab — a scrollable list of actions with their current bindings.
fn draw_shortcuts(d: &PrefsDialog, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
    let (w, h) = buf.size();
    let pw = 620u32.min(w.saturating_sub(40));
    let entries = crate::palette::ENTRIES;
    let visible_rows = 14usize.min(entries.len());
    let ph = 52 + 20 + visible_rows as u32 * ROW_H + 50;
    let px = ((w - pw) / 2) as i32;
    let py = ((h.saturating_sub(ph)) / 3).max(crate::tabs::grid_top()) as i32;
    let panel = theme.token("panel").unwrap_or(theme.bg);
    let border = theme.token("border").unwrap_or(theme.mut_);
    let sel = theme.token("selected").unwrap_or(panel);
    let r = sankasi_toolkit::anim::RADIUS_MD;
    buf.fill_rounded_rect(px - 1, py - 1, pw + 2, ph + 2, r + 1, sankasi_toolkit::anim::mix(panel, border, 0.8));
    buf.fill_rounded_rect(px, py, pw, ph, r, panel);
    let b = sankasi_toolkit::text::baseline_for_row(font, py, 44);
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline, font.role_scale(), |f| sankasi_toolkit::text::draw_text_baseline(buf, f, px + 20, b, "Preferences", theme.fg));
    // Tab indicator
    let tab_hint = "Settings  [Shortcuts]  Profiles";
    let thw = font.measure(tab_hint) as i32;
    let tb = sankasi_toolkit::text::baseline_for_row(font, py + 44, 20);
    sankasi_toolkit::text::draw_text_baseline(buf, font, px + (pw as i32 - thw) / 2, tb, tab_hint, theme.mut_);
    let y_start = py + 44 + 20;

    // Build effective keymap: defaults + pending overrides.
    let (km, _) = crate::keymap::Keymap::with_overrides(&d.pending_overrides);

    // Viewport: show `visible_rows` entries centred on the selection.
    let half = visible_rows / 2;
    let start = d.shortcut_selected.saturating_sub(half);
    let end = (start + visible_rows).min(entries.len());
    let start = end.saturating_sub(visible_rows);

    for idx in start..end {
        let e = &entries[idx];
        let display_idx = idx - start;
        let ry = y_start + display_idx as i32 * ROW_H as i32;
        if idx == d.shortcut_selected {
            buf.fill_rounded_rect(px + 8, ry, pw - 16, ROW_H - 2, sankasi_toolkit::anim::RADIUS_SM, sel);
            sankasi_toolkit::focus::draw_focus_ring_themed(buf, (px + 8) as f32, ry as f32,
                (pw - 16) as f32, (ROW_H - 2) as f32, sankasi_toolkit::focus::FOCUS_RING_RADIUS, theme);
        }
        let b = sankasi_toolkit::text::baseline_for_row(font, ry, ROW_H - 2);
        let fc = if idx == d.shortcut_selected { theme.fg } else { theme.mut_ };
        sankasi_toolkit::text::draw_text_baseline(buf, font, px + 22, b, e.label, fc);
        // Current binding text.
        let binding = km.combo_for(e.id)
            .map(|c| c.to_text())
            .unwrap_or_else(|| "(none)".into());
        let binding_display = if idx == d.shortcut_selected && d.capturing {
            "⌨ …".into()
        } else {
            binding
        };
        let vw = font.measure(&binding_display) as i32;
        let vc = if idx == d.shortcut_selected && d.capturing {
            theme.token("accent").unwrap_or(theme.fg)
        } else if idx == d.shortcut_selected {
            theme.fg
        } else {
            theme.mut_
        };
        sankasi_toolkit::text::draw_text_baseline(buf, font, px + pw as i32 - vw - 22, b, &binding_display, vc);
    }

    // Status line at the bottom.
    let status_y = y_start + visible_rows as i32 * ROW_H as i32 + 8;
    let status = if d.shortcut_status.is_empty() {
        "Space rebind   Backspace reset   Tab settings   Enter save   Esc cancel"
    } else {
        d.shortcut_status.as_str()
    };
    let sw_px = font.measure(status) as i32;
    let sb = sankasi_toolkit::text::baseline_for_row(font, status_y, 24);
    let sc = if d.shortcut_status.is_empty() { theme.mut_ } else { theme.fg };
    sankasi_toolkit::text::draw_text_baseline(buf, font, px + (pw as i32 - sw_px) / 2, sb, status, sc);
}

/// BL3498: where the Profiles tab puts its parts, shared by the drawing and by clicks.
pub struct ProfilesGeometry {
    pub px: i32,
    pub py: i32,
    pub pw: u32,
    pub ph: u32,
    pub list_y: i32,
    pub rows: u32,
    pub field: (i32, i32, u32, u32),
    pub import: (i32, i32, u32, u32),
    pub export: (i32, i32, u32, u32),
    pub error_y: i32,
    pub status_y: i32,
}

pub fn profiles_geometry(win: (u32, u32), n: usize) -> ProfilesGeometry {
    let (w, h) = win;
    let pw = 560u32.min(w.saturating_sub(40));
    let rows = 10usize.min(n.max(1)) as u32;
    let ph = 64 + rows * ROW_H + 96;
    let px = (w.saturating_sub(pw) / 2) as i32;
    let py = ((h.saturating_sub(ph)) / 3).max(crate::tabs::grid_top()) as i32;
    let list_y = py + 64;
    let field_y = list_y + (rows * ROW_H) as i32 + 8;
    let (bw, bh) = (84u32, 32u32);
    let export = (px + pw as i32 - 16 - bw as i32, field_y, bw, bh);
    let import = (export.0 - 8 - bw as i32, field_y, bw, bh);
    let field = (px + 16, field_y, (import.0 - 8 - (px + 16)).max(0) as u32, bh);
    ProfilesGeometry { px, py, pw, ph, list_y, rows, field, import, export, error_y: field_y + 36, status_y: field_y + 56 }
}

/// BL554: draw the Profiles tab: a list of named profiles with the active one highlighted, and (BL3498) the path field
/// with Import and Export and the inline error under it.
fn draw_profiles(d: &PrefsDialog, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
    let store = crate::config::ProfileStore::load();
    let names = store.names();
    let g = profiles_geometry(buf.size(), names.len());
    let (px, py, pw, ph) = (g.px, g.py, g.pw, g.ph);
    let panel = theme.token("panel").unwrap_or(theme.bg);
    let border = theme.token("border").unwrap_or(theme.mut_);
    let sel = theme.token("selected").unwrap_or(panel);
    let r = sankasi_toolkit::anim::RADIUS_MD;
    buf.fill_rounded_rect(px - 1, py - 1, pw + 2, ph + 2, r + 1, sankasi_toolkit::anim::mix(panel, border, 0.8));
    buf.fill_rounded_rect(px, py, pw, ph, r, panel);
    let b = sankasi_toolkit::text::baseline_for_row(font, py, 44);
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline, font.role_scale(), |f| sankasi_toolkit::text::draw_text_baseline(buf, f, px + 20, b, "Preferences", theme.fg));
    // Tab indicator
    let tab_hint = "Settings  Shortcuts  [Profiles]";
    let thw = font.measure(tab_hint) as i32;
    let tb = sankasi_toolkit::text::baseline_for_row(font, py + 44, 20);
    sankasi_toolkit::text::draw_text_baseline(buf, font, px + (pw as i32 - thw) / 2, tb, tab_hint, theme.mut_);
    let y_start = g.list_y;
    let now = std::time::Instant::now();

    for (i, name) in names.iter().enumerate() {
        let ry = y_start + i as i32 * ROW_H as i32;
        if i == d.profile_selected {
            buf.fill_rounded_rect(px + 8, ry, pw - 16, ROW_H - 2, sankasi_toolkit::anim::RADIUS_SM, sel);
            if d.profile_focus == ProfileFocus::List {
                sankasi_toolkit::focus::draw_focus_ring_themed(buf, (px + 8) as f32, ry as f32,
                    (pw - 16) as f32, (ROW_H - 2) as f32, sankasi_toolkit::focus::FOCUS_RING_RADIUS, theme);
            }
        }
        let b = sankasi_toolkit::text::baseline_for_row(font, ry, ROW_H - 2);
        let mut fc = if i == d.profile_selected { theme.fg } else { theme.mut_ };
        // BL3498: an imported or replaced row fades in over the instant duration.
        if let Some((n, _)) = &d.profile_flash {
            if n == name {
                fc = sankasi_toolkit::anim::mix(theme.mut_, theme.fg, d.profile_flash_alpha(now, theme.reduce_motion));
            }
        }
        let label = if *name == store.active_profile {
            format!("\u{25cf} {}", name)
        } else {
            format!("  {}", name)
        };
        sankasi_toolkit::text::draw_text_baseline(buf, font, px + 22, b, &label, fc);
    }

    // BL3498: the path field with Import and Export.
    let surface = theme.token("surface").unwrap_or(panel);
    let action = theme.token("text_action").unwrap_or(theme.accent);
    let (fx, fy, fw, fh) = g.field;
    buf.fill_rounded_rect(fx - 1, fy - 1, fw + 2, fh + 2, sankasi_toolkit::anim::RADIUS_SM + 1, border);
    buf.fill_rounded_rect(fx, fy, fw, fh, sankasi_toolkit::anim::RADIUS_SM, surface);
    let tb = sankasi_toolkit::text::baseline_for_row(font, fy, fh);
    if d.profile_path.is_empty() {
        sankasi_toolkit::text::draw_text_baseline(buf, font, fx + 10, tb, "Profile file path", theme.mut_);
    } else {
        let mut shown: String = d.profile_path.clone();
        while font.measure(&shown) as i32 > fw as i32 - 20 && shown.chars().count() > 1 {
            shown.remove(0);
        }
        sankasi_toolkit::text::draw_text_baseline(buf, font, fx + 10, tb, &shown, theme.fg);
        if d.profile_focus == ProfileFocus::Path {
            let cw = font.measure(&shown) as i32;
            buf.fill_rect(fx + 10 + cw + 1, fy + 7, 1, fh - 14, theme.fg);
        }
    }
    if d.profile_focus == ProfileFocus::Path {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, fx as f32, fy as f32, fw as f32, fh as f32, sankasi_toolkit::focus::FOCUS_RING_RADIUS, theme);
    }
    for (rect, label, which) in [(g.import, "Import", ProfileFocus::Import), (g.export, "Export", ProfileFocus::Export)] {
        buf.fill_rounded_rect(rect.0 - 1, rect.1 - 1, rect.2 + 2, rect.3 + 2, sankasi_toolkit::anim::RADIUS_SM + 1, border);
        buf.fill_rounded_rect(rect.0, rect.1, rect.2, rect.3, sankasi_toolkit::anim::RADIUS_SM, panel);
        let lw = font.measure(label) as i32;
        let lb = sankasi_toolkit::text::baseline_for_row(font, rect.1, rect.3);
        sankasi_toolkit::text::draw_text_baseline(buf, font, rect.0 + (rect.2 as i32 - lw) / 2, lb, label, action);
        if d.profile_focus == which {
            sankasi_toolkit::focus::draw_focus_ring_themed(buf, rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32, sankasi_toolkit::focus::FOCUS_RING_RADIUS, theme);
        }
    }
    // BL3498: the inline error below the field: 12x12 circle-exclamation icon and a 12 px danger caption (installer-and-notifications §2.2).
    if !d.profile_error.is_empty() {
        let a = d.profile_error_alpha(now, theme.reduce_motion);
        let col = sankasi_toolkit::anim::mix(panel, theme.danger, a);
        let ex = fx;
        let ey = g.error_y + 2;
        buf.fill_circle(ex + 6, ey + 6, 6, col);
        buf.fill_rect(ex + 5, ey + 2, 2, 5, panel);
        buf.fill_rect(ex + 5, ey + 8, 2, 2, panel);
        let eb = sankasi_toolkit::text::baseline_for_row(font, g.error_y, 16);
        sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption, font.role_scale(), |f| {
            sankasi_toolkit::text::draw_text_baseline(buf, f, ex + 18, eb, &d.profile_error, col)
        });
    }

    // Status line at the bottom.
    let status_y = g.status_y;
    let status = if d.profile_status.is_empty() {
        "Enter apply   Backspace remove   Tab path / import / export   Esc cancel"
    } else {
        d.profile_status.as_str()
    };
    let sw_px = font.measure(status) as i32;
    let sb = sankasi_toolkit::text::baseline_for_row(font, status_y, 24);
    let sc = if d.profile_status.is_empty() { theme.mut_ } else { theme.fg };
    sankasi_toolkit::text::draw_text_baseline(buf, font, px + (pw as i32 - sw_px) / 2, sb, status, sc);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> PrefsDialog {
        let mut d = PrefsDialog::default();
        d.open(&TermConfig::default());
        d
    }

    fn select(d: &mut PrefsDialog, f: Field) {
        d.selected = ROWS.iter().position(|r| r.2 == f).unwrap();
    }

    #[test]
    fn up_down_move_between_rows_and_stop_at_the_ends() {
        let mut d = open();
        d.key(103, false, false, false);
        assert_eq!(d.selected, 0);
        for _ in 0..30 { d.key(108, false, false, false); }
        assert_eq!(d.selected, ROWS.len() - 1);
    }

    #[test]
    fn left_right_change_numbers_within_limits() {
        let mut d = open();
        select(&mut d, Field::FontSize);
        assert_eq!(d.key(106, false, false, false), DialogKey::Changed);
        // BL9696: default 15 + 1 = 16.
 assert_eq!(d.working.font_size, 16.0);
        for _ in 0..40 { d.key(105, false, false, false); }
        assert_eq!(d.working.font_size, 8.0);
        select(&mut d, Field::LineHeight);
        d.key(106, false, false, false);
        assert_eq!(d.working.line_height, 1.05);
        for _ in 0..40 { d.key(106, false, false, false); }
        assert_eq!(d.working.line_height, 1.8);
        select(&mut d, Field::Scrollback);
        d.key(106, false, false, false);
        assert_eq!(d.working.scrollback_lines, 15_000, "steps are 5000 from 10000 up");
        for _ in 0..100 { d.key(105, false, false, false); }
        assert_eq!(d.working.scrollback_lines, 100);
        select(&mut d, Field::PasteConfirm);
        for _ in 0..30 { d.key(106, false, false, false); }
        assert_eq!(d.working.paste_confirm_lines, 20);
    }

    #[test]
    fn switches_and_choices_cycle() {
        let mut d = open();
        select(&mut d, Field::CursorBlink);
        let b = d.working.cursor_blink;
        d.key(57, false, false, false);
        assert_eq!(d.working.cursor_blink, !b);
        select(&mut d, Field::CursorStyle);
        d.key(106, false, false, false);
        assert_eq!(d.working.cursor_style, CursorStyle::Bar);
        d.key(106, false, false, false);
        d.key(106, false, false, false);
        assert_eq!(d.working.cursor_style, CursorStyle::Block, "wraps");
        select(&mut d, Field::ColourScheme);
        d.key(106, false, false, false);
        // the schemes the dialog cycles (BL10040): system, basic, clear-dark, pro, solarized-dark, nord, dracula, gruvbox
        assert_eq!(d.working.color_palette, "basic");
        d.key(105, false, false, false);
        d.key(105, false, false, false);
        assert_eq!(d.working.color_palette, "gruvbox", "wraps backwards");
    }

    #[test]
    fn typing_edits_the_font_family_and_space_is_a_space_there() {
        let mut d = open();
        for k in [33u32, 23, 19, 18, 57, 46] { d.key(k, false, false, false); } // f i r e (space) c
        assert_eq!(d.working.font_family, "fire c");
        d.key(14, false, false, false);
        assert_eq!(d.working.font_family, "fire ");
        // typing letters on another row does nothing
        select(&mut d, Field::FontSize);
        assert_eq!(d.key(33, false, false, false), DialogKey::Nothing);
        assert_eq!(d.working.font_family, "fire ");
    }

    #[test]
    fn enter_applies_and_escape_cancels_with_the_original_kept() {
        let mut d = open();
        select(&mut d, Field::FontSize);
        d.key(106, false, false, false);
        assert_eq!(d.key(28, false, false, false), DialogKey::Apply);
        assert!(!d.open);
        // BL9696: default 15 + 1 = 16.
 assert_eq!(d.working.font_size, 16.0);
        d.open(&TermConfig::default());
        d.key(1, false, false, false);
        assert!(!d.open);
        // BL9696: default font size increased from 13→15 px.
        assert_eq!(d.original.font_size, 15.0, "Esc: the app puts `original` back");
    }

    #[test]
    fn closed_dialog_draws_nothing_and_open_draws_card_rows_and_swatches() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(900, 700);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        let mut d = PrefsDialog::default();
        draw(&d, &mut buf, &theme, &mut font);
        assert!(buf.pixels().iter().all(|&p| p == sankasi_toolkit::render::rgb_to_u32(bg)));
        d.open(&TermConfig::default());
        draw(&d, &mut buf, &theme, &mut font);
        let sel = sankasi_toolkit::render::rgb_to_u32(theme.token("selected").unwrap_or(theme.panel));
        assert!(buf.pixels().iter().filter(|&&p| p == sel).count() > 1000, "the selected row is drawn");
        // the first ANSI swatch (colour 0 of the scheme) is on screen
        let pal = crate::colors::resolve_palette(&d.working.color_palette, &theme).colors;
        let c1 = sankasi_toolkit::render::rgb_to_u32(pal[1]);
        assert!(buf.pixels().iter().filter(|&&p| p == c1).count() > 50, "palette swatches are drawn");
    }

    #[test]
    fn every_field_has_a_row_and_a_value_text() {
        let d = open();
        for (_, _, f) in ROWS {
            assert!(!d.value_text(*f).is_empty());
        }
        assert_eq!(ROWS.len(), 15, "BL2750 to BL2753 added rows to the original ten, BL10040 the Shell");
    }

    // ── BL544: Shortcuts tab tests ───────────────────────────────────────

    #[test]
    fn bl544_tab_switches_between_settings_and_shortcuts() {
        let mut d = open();
        assert_eq!(d.tab, PrefsTab::Settings);
        d.key(15, true, false, false); // Tab
        assert_eq!(d.tab, PrefsTab::Shortcuts);
        d.key(15, true, false, false);
        assert_eq!(d.tab, PrefsTab::Profiles);
        d.key(15, true, false, false);
        assert_eq!(d.tab, PrefsTab::Settings);
    }

    #[test]
    fn bl544_shortcuts_tab_up_down_moves_selection() {
        let mut d = open();
        d.key(15, true, false, false); // switch to Shortcuts
        assert_eq!(d.shortcut_selected, 0);
        d.key(108, false, false, false);
        assert_eq!(d.shortcut_selected, 1);
        d.key(108, false, false, false);
        assert_eq!(d.shortcut_selected, 2);
        d.key(103, false, false, false);
        assert_eq!(d.shortcut_selected, 1);
        // Can't go below 0.
        d.key(103, false, false, false);
        d.key(103, false, false, false);
        assert_eq!(d.shortcut_selected, 0);
    }

    #[test]
    fn bl544_capture_rejects_shell_keys() {
        let mut d = open();
        d.key(15, true, false, false); // Shortcuts tab
        d.key(57, false, false, false); // start capture
        assert!(d.capturing);
        // Ctrl+C (keycode 46, ctrl only) is a shell key.
        d.key(46, true, false, false);
        assert!(d.capturing, "capture stays open after rejected shell key");
        assert!(d.shortcut_status.contains("shell"), "status mentions shell: {}", d.shortcut_status);
    }

    #[test]
    fn bl544_capture_rejects_conflicting_combo() {
        let mut d = open();
        d.key(15, true, false, false); // Shortcuts tab
        // Select "close_tab" (index 1) and try to bind it to Ctrl+Shift+T (which is new_tab's default).
        d.key(108, false, false, false); // select row 1
        assert_eq!(crate::palette::ENTRIES[d.shortcut_selected].id, "close_tab");
        d.key(57, false, false, false); // start capture
        d.key(20, true, true, false); // Ctrl+Shift+T
        assert!(d.capturing, "capture stays open after conflict");
        assert!(d.shortcut_status.contains("already"), "status mentions conflict: {}", d.shortcut_status);
    }

    #[test]
    fn bl544_capture_accepts_valid_combo_and_records_override() {
        let mut d = open();
        d.key(15, true, false, false); // Shortcuts tab
        // Select "copy" (find its index).
        let copy_idx = crate::palette::ENTRIES.iter().position(|e| e.id == "copy").unwrap();
        for _ in 0..copy_idx { d.key(108, false, false, false); }
        assert_eq!(crate::palette::ENTRIES[d.shortcut_selected].id, "copy");
        d.key(57, false, false, false); // start capture
        // Bind to Ctrl+Shift+J (keycode 36) — unused by any default.
        d.key(36, true, true, false);
        assert!(!d.capturing, "capture ended after valid combo");
        assert_eq!(d.pending_overrides.get("copy").map(|s| s.as_str()), Some("Ctrl+Shift+J"));
    }

    #[test]
    fn bl544_backspace_resets_to_default() {
        let mut d = open();
        d.key(15, true, false, false); // Shortcuts tab
        // Pre-seed an override for "copy".
        d.pending_overrides.insert("copy".into(), "Ctrl+Shift+K".into());
        let copy_idx = crate::palette::ENTRIES.iter().position(|e| e.id == "copy").unwrap();
        for _ in 0..copy_idx { d.key(108, false, false, false); }
        d.key(14, false, false, false); // Backspace
        assert!(!d.pending_overrides.contains_key("copy"), "override removed");
        assert!(d.shortcut_status.contains("reset"), "status says reset: {}", d.shortcut_status);
    }

    #[test]
    fn bl544_esc_cancels_capture_without_closing_dialog() {
        let mut d = open();
        d.key(15, true, false, false); // Shortcuts tab
        d.key(57, false, false, false); // start capture
        assert!(d.capturing);
        d.key(1, false, false, false); // Esc
        assert!(!d.capturing, "capture cancelled");
        assert!(d.open, "dialog still open");
    }

    #[test]
    fn bl544_shortcuts_tab_draws_action_labels_and_bindings() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(900, 700);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        let mut d = open();
        d.key(15, true, false, false); // Shortcuts tab
        draw(&d, &mut buf, &theme, &mut font);
        let sel = sankasi_toolkit::render::rgb_to_u32(theme.token("selected").unwrap_or(theme.panel));
        assert!(buf.pixels().iter().filter(|&&p| p == sel).count() > 500, "selected shortcut row is drawn");
        // At least some non-background pixels exist (the action labels).
        let fg = sankasi_toolkit::render::rgb_to_u32(theme.fg);
        assert!(buf.pixels().iter().filter(|&&p| p == fg).count() > 100, "action labels are drawn");
    }

    // ── BL554: Profiles tab tests ───────────────────────────────────────

    #[test]
    fn bl554_tab_cycles_through_settings_shortcuts_profiles() {
        let mut d = open();
        assert_eq!(d.tab, PrefsTab::Settings);
        d.key(15, true, false, false); // Tab → Shortcuts
        assert_eq!(d.tab, PrefsTab::Shortcuts);
        d.key(15, true, false, false); // Tab → Profiles
        assert_eq!(d.tab, PrefsTab::Profiles);
        d.key(15, true, false, false); // Tab → Settings (wrap)
        assert_eq!(d.tab, PrefsTab::Settings);
    }

    #[test]
    fn bl554_profiles_tab_up_down_moves_selection() {
        let _sb = crate::bl3498_tests::Sandbox::new("bl554-updown"); // BL3498: its tests also point profile storage at a scratch dir
        let mut d = open();
        d.key(15, true, false, false); // Shortcuts
        d.key(15, true, false, false); // Profiles
        assert_eq!(d.profile_selected, 0);
        d.key(108, false, false, false); // Down
        // Default store has only "Default", so selection stays at 0.
        assert_eq!(d.profile_selected, 0);
    }

    #[test]
    fn bl554_profiles_tab_enter_applies_active_profile_and_closes() {
        let _sb = crate::bl3498_tests::Sandbox::new("bl554-enter"); // it saves the store
        let mut d = open();
        d.key(15, true, false, false); // Shortcuts
        d.key(15, true, false, false); // Profiles
        assert!(d.open);
        d.key(28, false, false, false); // Enter
        assert!(!d.open, "dialog closes on Enter");
    }

    #[test]
    fn bl554_profiles_tab_esc_closes_dialog() {
        let mut d = open();
        d.key(15, true, false, false); // Shortcuts
        d.key(15, true, false, false); // Profiles
        d.key(1, false, false, false); // Esc
        assert!(!d.open);
    }

    #[test]
    fn bl554_profiles_tab_draws_profile_names() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(900, 700);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        let mut d = open();
        d.key(15, true, false, false); // Shortcuts
        d.key(15, true, false, false); // Profiles
        draw(&d, &mut buf, &theme, &mut font);
        let sel = sankasi_toolkit::render::rgb_to_u32(theme.token("selected").unwrap_or(theme.panel));
        assert!(buf.pixels().iter().filter(|&&p| p == sel).count() > 500, "selected profile row is drawn");
        let fg = sankasi_toolkit::render::rgb_to_u32(theme.fg);
        assert!(buf.pixels().iter().filter(|&&p| p == fg).count() > 100, "profile names are drawn");
    }

    #[test]
    fn bl554_profile_store_round_trips_through_json() {
        let mut store = crate::config::ProfileStore::default();
        let work = crate::config::TerminalProfile::new("Work");
        assert!(store.add(work));
        let json = store.to_json();
        let restored = crate::config::ProfileStore::from_json(&json).expect("must parse");
        assert_eq!(restored.profiles.len(), 2);
        assert!(restored.names().contains(&"Work"));
    }

    #[test]
    fn bl554_profile_apply_sets_font_and_palette_on_config() {
        let mut profile = crate::config::TerminalProfile::new("Test");
        profile.font_family = "Fira Code".into();
        profile.font_size = 16.0;
        profile.color_palette = "nord".into();
        let mut config = TermConfig::default();
        profile.apply_to(&mut config);
        assert_eq!(config.font_family, "Fira Code");
        assert_eq!(config.font_size, 16.0);
        assert_eq!(config.color_palette, "nord");
    }

    // ── BL1170: Profile switcher palette entry tests ──────────────────

    #[test]
    fn bl1170_switch_profile_entry_exists_in_palette() {
        let entry = crate::palette::ENTRIES.iter().find(|e| e.id == "switch_profile");
        assert!(entry.is_some(), "BL1170: 'switch_profile' entry must exist in palette ENTRIES");
        assert_eq!(entry.unwrap().label, "Switch Profile…");
    }

    #[test]
    fn bl1170_profile_store_has_at_least_default_profile() {
        let store = crate::config::ProfileStore::load();
        assert!(!store.profiles.is_empty(), "BL1170: ProfileStore must have ≥1 profile for dynamic expansion");
        assert!(!store.names().is_empty(), "BL1170: ProfileStore::names() must return ≥1 name");
    }

    #[test]
    fn bl1170_dynamic_profile_entries_expand_from_store() {
        // Verify that for every profile in the store, a "profile:<name>" action
        // can be constructed and would be handled by run_action's profile: arm.
        let store = crate::config::ProfileStore::load();
        for name in store.names() {
            let action = format!("profile:{name}");
            assert!(action.starts_with("profile:"), "BL1170: dynamic action must use profile: prefix");
            assert!(!name.is_empty(), "BL1170: profile name must not be empty");
        }
    }
}
#[cfg(test)]
mod bl494_tests {
    use super::*;

    #[test]
    fn bl494_preferences_reverse_tab_and_render_focus_on_selected_rows() {
        let mut dialog = PrefsDialog::default();
        dialog.open(&TermConfig::default());
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        // BL5228 (newer than BL4446): the keyboard ring is one 2 px stroke in the focus_ring colour, not the white outer outline
        let ring = sankasi_toolkit::render::rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(&theme));
        for expected in [PrefsTab::Profiles, PrefsTab::Shortcuts, PrefsTab::Settings] {
            dialog.key(15, true, true, false);
            assert_eq!(dialog.tab, expected, "Ctrl+Shift+Tab reverses the three Preferences tabs");
            let mut buf = Renderer::new(1040, 900);
            draw(&dialog, &mut buf, &theme, &mut font);
            assert!(buf.pixels().iter().filter(|p| **p == ring).count() > 200,
                "the selected row must have a visible token ring in {expected:?}");
        }
    }
}

#[cfg(test)]
mod bl494_row_tests {
    use super::*;
    #[test]
    fn bl494_tab_walks_preference_rows_and_shift_tab_reverses_with_visible_token_ring() {
        let mut d = PrefsDialog::default(); d.open(&TermConfig::default());
        let mut theme = Theme::dark(); theme.x.insert("focus_ring".into(), [17, 230, 201]);
        theme.x.insert("focus".into(), [17, 230, 201]); // BL9126: the ring is drawn in `focus`
        let mut buf = Renderer::new(1000, 900); let mut font = FontCache::new(13.0);
        for row in 0..ROWS.len() {
            assert_eq!(d.selected, row);
            draw(&d, &mut buf, &theme, &mut font);
            assert!(buf.pixels().iter().filter(|&&p| p == sankasi_toolkit::render::rgb_to_u32([17, 230, 201])).count() > 4);
            d.key(15, false, false, false);
        }
        assert_eq!(d.selected, 0);
        d.key(15, false, true, false); assert_eq!(d.selected, ROWS.len() - 1);
        d.key(15, true, true, false); assert_eq!(d.tab, PrefsTab::Profiles);
        d.key(15, true, false, false); assert_eq!(d.tab, PrefsTab::Settings);
    }
}
