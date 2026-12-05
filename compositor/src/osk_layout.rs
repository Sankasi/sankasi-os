//! BL2691: On-screen keyboard layout, sticky modifiers, and locale switching.
//!
//! Provides QWERTY (EN) and AZERTY (FR) layouts matching physical keyboard locale.
//! Special keys (Shift, Ctrl, Alt, Super) toggle sticky state with visual indicator.
//! Layout switches automatically with input source change.
//!
//! Design decision: key cap size 44×44 px minimum, gap 4 px, uses material.hud glass.

/// Minimum key cap size in logical pixels.
pub const KEY_CAP_SIZE: u32 = 44;
/// Gap between key caps in logical pixels.
pub const KEY_GAP: u32 = 4;

/// A keyboard layout identified by locale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// US English QWERTY layout.
    EnQwerty,
    /// French AZERTY layout.
    FrAzerty,
}

impl Layout {
    /// Detect layout from an input source/locale identifier string.
    pub fn from_locale(locale: &str) -> Self {
        let lower = locale.to_lowercase();
        if lower.starts_with("fr") || lower.contains("azerty") {
            Layout::FrAzerty
        } else {
            Layout::EnQwerty
        }
    }

    /// The top-row letter keys for this layout (10 keys, left to right).
    pub fn top_row(&self) -> &'static [char] {
        match self {
            Layout::EnQwerty => &['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p'],
            Layout::FrAzerty => &['a', 'z', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p'],
        }
    }

    /// The home-row letter keys for this layout (9 keys, left to right).
    pub fn home_row(&self) -> &'static [char] {
        match self {
            Layout::EnQwerty => &['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l'],
            Layout::FrAzerty => &['q', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'm'],
        }
    }

    /// The bottom-row letter keys for this layout (7 keys, left to right).
    pub fn bottom_row(&self) -> &'static [char] {
        match self {
            Layout::EnQwerty => &['z', 'x', 'c', 'v', 'b', 'n', 'm'],
            Layout::FrAzerty => &['w', 'x', 'c', 'v', 'b', 'n', ','],
        }
    }

    /// Display name for the layout.
    pub fn display_name(&self) -> &'static str {
        match self {
            Layout::EnQwerty => "English (QWERTY)",
            Layout::FrAzerty => "Français (AZERTY)",
        }
    }
}

/// Sticky modifier state. Each modifier toggles on first press and off on second.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StickyModifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub super_key: bool,
}

impl StickyModifiers {
    /// Toggle a modifier by name. Returns the new state of that modifier.
    pub fn toggle(&mut self, key: ModifierKey) -> bool {
        match key {
            ModifierKey::Shift => {
                self.shift = !self.shift;
                self.shift
            }
            ModifierKey::Ctrl => {
                self.ctrl = !self.ctrl;
                self.ctrl
            }
            ModifierKey::Alt => {
                self.alt = !self.alt;
                self.alt
            }
            ModifierKey::Super => {
                self.super_key = !self.super_key;
                self.super_key
            }
        }
    }

    /// Whether any modifier is currently active (sticky-lit).
    pub fn any_active(&self) -> bool {
        self.shift || self.ctrl || self.alt || self.super_key
    }

    /// Reset all modifiers to inactive.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// Named modifier keys that support sticky toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModifierKey {
    Shift,
    Ctrl,
    Alt,
    Super,
}

impl ModifierKey {
    /// Parse a modifier key from its label string.
    pub fn from_label(label: &str) -> Option<Self> {
        match label {
            "Shift" | "shift" | "⇧" => Some(ModifierKey::Shift),
            "Ctrl" | "ctrl" | "Control" => Some(ModifierKey::Ctrl),
            "Alt" | "alt" | "⎇" => Some(ModifierKey::Alt),
            "Super" | "super" | "Meta" | "⊞" => Some(ModifierKey::Super),
            _ => None,
        }
    }

    /// Display label for the modifier key.
    pub fn label(&self) -> &'static str {
        match self {
            ModifierKey::Shift => "Shift",
            ModifierKey::Ctrl => "Ctrl",
            ModifierKey::Alt => "Alt",
            ModifierKey::Super => "Super",
        }
    }
}

/// Full OSK state combining layout, modifiers, and current locale.
#[derive(Debug, Clone)]
pub struct OskState {
    pub layout: Layout,
    pub modifiers: StickyModifiers,
    pub locale: String,
}

impl OskState {
    pub fn new(locale: &str) -> Self {
        Self {
            layout: Layout::from_locale(locale),
            modifiers: StickyModifiers::default(),
            locale: locale.to_string(),
        }
    }

    /// Switch layout when the input source changes. Preserves modifier state.
    pub fn switch_locale(&mut self, locale: &str) {
        self.locale = locale.to_string();
        self.layout = Layout::from_locale(locale);
    }
}

// ---------------------------------------------------------------------------
// BL3561: key-at-coordinate mapping for on-screen keyboard touch feedback.
// ---------------------------------------------------------------------------

/// The letter key (if any) at `(x, y)` in output pixels within an OSK popup of size `(pw, ph)`.
/// Uses the layout's three rows of letter keys with uniform key size and gap.
pub fn key_at(layout: Layout, x: f32, y: f32, pw: u32, ph: u32) -> Option<char> {
    let ks = KEY_CAP_SIZE as f32;
    let gap = KEY_GAP as f32;
    // Three rows of letter keys, centred horizontally, stacked from bottom.
    let rows: &[&[char]] = &[layout.bottom_row(), layout.home_row(), layout.top_row()];
    let total_rows_h = rows.len() as f32 * ks + (rows.len() as f32 - 1.0) * gap;
    let base_y = ph as f32 - total_rows_h - gap; // bottom margin = gap
    for (ri, row) in rows.iter().enumerate() {
        let ry = base_y + ri as f32 * (ks + gap);
        if y < ry || y >= ry + ks {
            continue;
        }
        let row_w = row.len() as f32 * ks + (row.len() as f32 - 1.0) * gap;
        let rx = (pw as f32 - row_w) / 2.0;
        if x < rx || x >= rx + row_w {
            continue;
        }
        let col = ((x - rx) / (ks + gap)) as usize;
        if col < row.len() {
            return Some(row[col]);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2691_tests {
    use super::*;

    #[test]
    fn bl2691_en_layout_has_qwerty_top_row() {
        let layout = Layout::EnQwerty;
        assert_eq!(layout.top_row(), &['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p']);
        assert_eq!(layout.home_row(), &['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l']);
        assert_eq!(layout.bottom_row(), &['z', 'x', 'c', 'v', 'b', 'n', 'm']);
    }

    #[test]
    fn bl2691_fr_layout_has_azerty_top_row() {
        let layout = Layout::FrAzerty;
        assert_eq!(layout.top_row(), &['a', 'z', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p']);
        assert_eq!(layout.home_row(), &['q', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'm']);
        assert_eq!(layout.bottom_row(), &['w', 'x', 'c', 'v', 'b', 'n', ',']);
    }

    #[test]
    fn bl2691_locale_detection_selects_correct_layout() {
        assert_eq!(Layout::from_locale("en_US"), Layout::EnQwerty);
        assert_eq!(Layout::from_locale("en-GB"), Layout::EnQwerty);
        assert_eq!(Layout::from_locale("fr_FR"), Layout::FrAzerty);
        assert_eq!(Layout::from_locale("fr-BE"), Layout::FrAzerty);
        assert_eq!(Layout::from_locale("FR"), Layout::FrAzerty);
        // Unknown locales default to QWERTY.
        assert_eq!(Layout::from_locale("de_DE"), Layout::EnQwerty);
        assert_eq!(Layout::from_locale(""), Layout::EnQwerty);
    }

    #[test]
    fn bl2691_shift_sticky_toggles_on_and_off() {
        let mut mods = StickyModifiers::default();
        assert!(!mods.shift, "BL2691: Shift starts inactive");
        // First press: activates.
        let state = mods.toggle(ModifierKey::Shift);
        assert!(state, "BL2691: first Shift press must activate");
        assert!(mods.shift, "BL2691: Shift must be lit after first press");
        // Second press: deactivates.
        let state = mods.toggle(ModifierKey::Shift);
        assert!(!state, "BL2691: second Shift press must deactivate");
        assert!(!mods.shift, "BL2691: Shift must be unlit after second press");
    }

    #[test]
    fn bl2691_all_modifiers_toggle_independently() {
        let mut mods = StickyModifiers::default();
        mods.toggle(ModifierKey::Shift);
        mods.toggle(ModifierKey::Ctrl);
        assert!(mods.shift && mods.ctrl, "BL2691: Shift and Ctrl must both be active");
        assert!(!mods.alt && !mods.super_key, "BL2691: Alt and Super must remain inactive");
        // Toggle Shift off, Ctrl stays.
        mods.toggle(ModifierKey::Shift);
        assert!(!mods.shift && mods.ctrl, "BL2691: Shift off, Ctrl still on");
    }

    #[test]
    fn bl2691_any_active_reports_correctly() {
        let mut mods = StickyModifiers::default();
        assert!(!mods.any_active(), "BL2691: no modifiers active initially");
        mods.toggle(ModifierKey::Alt);
        assert!(mods.any_active(), "BL2691: Alt active means any_active is true");
        mods.clear();
        assert!(!mods.any_active(), "BL2691: clear resets any_active");
    }

    #[test]
    fn bl2691_key_cap_size_is_44px_minimum() {
        assert_eq!(KEY_CAP_SIZE, 44, "BL2691: key cap must be 44×44 px minimum");
    }

    #[test]
    fn bl2691_key_gap_is_4px() {
        assert_eq!(KEY_GAP, 4, "BL2691: key gap must be 4 px");
    }

    #[test]
    fn bl2691_modifier_key_from_label_parses_all_variants() {
        assert_eq!(ModifierKey::from_label("Shift"), Some(ModifierKey::Shift));
        assert_eq!(ModifierKey::from_label("⇧"), Some(ModifierKey::Shift));
        assert_eq!(ModifierKey::from_label("Ctrl"), Some(ModifierKey::Ctrl));
        assert_eq!(ModifierKey::from_label("Control"), Some(ModifierKey::Ctrl));
        assert_eq!(ModifierKey::from_label("Alt"), Some(ModifierKey::Alt));
        assert_eq!(ModifierKey::from_label("⎇"), Some(ModifierKey::Alt));
        assert_eq!(ModifierKey::from_label("Super"), Some(ModifierKey::Super));
        assert_eq!(ModifierKey::from_label("Meta"), Some(ModifierKey::Super));
        assert_eq!(ModifierKey::from_label("⊞"), Some(ModifierKey::Super));
        assert_eq!(ModifierKey::from_label("Enter"), None);
        assert_eq!(ModifierKey::from_label(""), None);
    }

    #[test]
    fn bl2691_osk_state_switches_layout_on_locale_change() {
        let mut state = OskState::new("en_US");
        assert_eq!(state.layout, Layout::EnQwerty);
        assert_eq!(state.locale, "en_US");
        // Switch to French.
        state.switch_locale("fr_FR");
        assert_eq!(state.layout, Layout::FrAzerty, "BL2691: layout must switch to AZERTY");
        assert_eq!(state.locale, "fr_FR");
        // Modifiers are preserved across locale switch.
        state.modifiers.toggle(ModifierKey::Shift);
        state.switch_locale("en_GB");
        assert_eq!(state.layout, Layout::EnQwerty);
        assert!(state.modifiers.shift, "BL2691: Shift must persist across locale switch");
    }

    #[test]
    fn bl2691_layout_display_names_are_human_readable() {
        assert_eq!(Layout::EnQwerty.display_name(), "English (QWERTY)");
        assert_eq!(Layout::FrAzerty.display_name(), "Français (AZERTY)");
    }

    #[test]
    fn bl2691_each_layout_row_has_correct_key_count() {
        for layout in [Layout::EnQwerty, Layout::FrAzerty] {
            assert_eq!(layout.top_row().len(), 10, "BL2691: {:?} top row must have 10 keys", layout);
            assert_eq!(layout.home_row().len(), 9, "BL2691: {:?} home row must have 9 keys", layout);
            assert_eq!(layout.bottom_row().len(), 7, "BL2691: {:?} bottom row must have 7 keys", layout);
        }
    }
}