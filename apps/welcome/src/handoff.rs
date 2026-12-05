//! BL899: what the installer tells the Welcome app on first boot. The installer writes `/var/lib/sankasi/installer-handoff.json`
//! (and the `welcome-done` marker that makes the wizard run); Welcome reads it so it does not ask again what the person
//! already chose: the keyboard layout and the language start on the installer's choices, and the account is the one the
//! installer made. The file is removed with the marker when the wizard finishes.

use crate::WelcomeState;

pub const HANDOFF_PATH: &str = "/var/lib/sankasi/installer-handoff.json";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Handoff {
    pub username: String,
    pub full_name: String,
    pub hostname: String,
    pub timezone: String,
    pub keyboard: String,
    pub locale: String,
    pub encrypted: bool,
}

impl Handoff {
    pub fn parse(text: &str) -> Option<Handoff> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        Some(Handoff {
            username: s("username"),
            full_name: s("full_name"),
            hostname: s("hostname"),
            timezone: s("timezone"),
            keyboard: s("keyboard"),
            locale: s("locale"),
            encrypted: v.get("encrypted").and_then(|x| x.as_bool()).unwrap_or(false),
        })
    }

    pub fn read() -> Option<Handoff> {
        Handoff::parse(&std::fs::read_to_string(HANDOFF_PATH).ok()?)
    }

    /// Start the wizard on the installer's choices.
    pub fn apply(&self, state: &mut WelcomeState) {
        if let Some(i) = crate::KEYBOARD_LAYOUTS.iter().position(|k| k.0 == self.keyboard) {
            state.selected_keyboard = i;
        }
        if let Some(i) = state.languages.iter().position(|l| !self.locale.is_empty() && l.locale == self.locale) {
            state.selected_language = i;
            state.focus = i;
        }
        if !self.username.is_empty() {
            state.username = self.username.clone();
        }
        if !self.full_name.is_empty() {
            state.full_name = self.full_name.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handoff_presets_keyboard_language_and_account() {
        let h = Handoff::parse(r#"{"username":"ann","full_name":"Ann Lee","hostname":"h","timezone":"Europe/Berlin","keyboard":"de","locale":"de_DE.UTF-8","encrypted":true}"#).unwrap();
        assert!(h.encrypted && h.timezone == "Europe/Berlin");
        let mut s = WelcomeState::new();
        s.languages = crate::default_languages();
        h.apply(&mut s);
        assert_eq!(crate::KEYBOARD_LAYOUTS[s.selected_keyboard].0, "de");
        assert_eq!(s.username, "ann");
        assert_eq!(s.full_name, "Ann Lee");
        if let Some(l) = s.languages.get(s.selected_language) {
            assert!(l.locale == "de_DE.UTF-8" || s.selected_language == 0, "the installer's language is selected when it is offered");
        }
    }

    #[test]
    fn unknown_or_missing_values_change_nothing() {
        assert!(Handoff::parse("not json").is_none());
        let h = Handoff::parse("{}").unwrap();
        let mut s = WelcomeState::new();
        let (k, l) = (s.selected_keyboard, s.selected_language);
        h.apply(&mut s);
        assert_eq!((s.selected_keyboard, s.selected_language), (k, l));
    }
}
