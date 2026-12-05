//! BL2695: the on-screen keyboard follows the person's accessibility choices. Reduce Motion: the preview and the menu come and go without
//! animation. High Contrast: no glass, solid key borders 2 px wide in the `text_primary` token. Screen Reader: each key is spoken as it is
//! pressed (the text goes where the screen reader reads it: the controller's `announcement`, in the inspect data); a modifier says whether
//! it is on. The login screen's toggles are the same flags in /etc/sankasi/accessibility.json (BL2109, read by `osk_autoshow::Prefs` and the greeter).
use crate::accessibility::AccessibilityPrefs;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// the preview and the accent menu animate in and out
    pub animate: bool,
    /// the keyboard's panel and keys are glass
    pub glass: bool,
    pub border_px: f32,
    /// the token of the key border
    pub border_token: &'static str,
    /// a key is spoken when pressed
    pub speak_keys: bool,
}

pub fn style(prefs: &AccessibilityPrefs) -> Style {
    let hc = prefs.high_contrast;
    Style {
        animate: !prefs.reduce_motion,
        glass: !hc,
        border_px: if hc { 2.0 } else { 1.0 },
        border_token: if hc { "text_primary" } else { "border" },
        speak_keys: prefs.screen_reader_enabled,
    }
}

/// What a screen reader says for a key: letters as they are, the named keys by name, punctuation by its name; `on` is the state of a
/// modifier that latches (Shift, Ctrl, Alt, Super, Caps Lock).
pub fn spoken(key: &str, on: Option<bool>) -> String {
    let name = match key {
        " " => "Space".to_string(),
        "\n" | "Enter" | "Return" => "Enter".to_string(),
        "\u{8}" | "Backspace" => "Backspace".to_string(),
        "." => "period".to_string(),
        "," => "comma".to_string(),
        "!" => "exclamation mark".to_string(),
        "?" => "question mark".to_string(),
        "-" => "hyphen".to_string(),
        "@" => "at".to_string(),
        k => k.to_string(),
    };
    match on {
        Some(true) => format!("{name}, on"),
        Some(false) => format!("{name}, off"),
        None => name,
    }
}

impl crate::osk_autoshow::Controller {
    /// A key was pressed: its words go where the screen reader reads, when it is on.
    pub fn key_pressed(&mut self, prefs: &AccessibilityPrefs, key: &str, on: Option<bool>) {
        if style(prefs).speak_keys {
            self.announcement = spoken(key, on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduce_motion_high_contrast_and_screen_reader_each_change_the_keyboard() {
        let plain = AccessibilityPrefs::default();
        assert_eq!(style(&plain), Style { animate: true, glass: true, border_px: 1.0, border_token: "border", speak_keys: false });
        let rm = AccessibilityPrefs { reduce_motion: true, ..Default::default() };
        assert!(!style(&rm).animate && style(&rm).glass, "no animation, still glass");
        let hc = AccessibilityPrefs { high_contrast: true, ..Default::default() };
        let s = style(&hc);
        assert!(!s.glass && s.border_px == 2.0 && s.border_token == "text_primary" && s.animate, "solid, 2 px, text_primary");
        let sr = AccessibilityPrefs { screen_reader_enabled: true, ..Default::default() };
        assert!(style(&sr).speak_keys);
        let all = AccessibilityPrefs { reduce_motion: true, high_contrast: true, screen_reader_enabled: true, ..Default::default() };
        assert_eq!(style(&all), Style { animate: false, glass: false, border_px: 2.0, border_token: "text_primary", speak_keys: true });
    }

    #[test]
    fn a_key_is_spoken_only_with_the_screen_reader_on_and_a_modifier_says_its_state() {
        let mut c = crate::osk_autoshow::Controller::default();
        let off = AccessibilityPrefs::default();
        c.key_pressed(&off, "e", None);
        assert_eq!(c.announcement, "", "silent without the screen reader");
        let on = AccessibilityPrefs { screen_reader_enabled: true, ..Default::default() };
        c.key_pressed(&on, "e", None);
        assert_eq!(c.announcement, "e");
        c.key_pressed(&on, "Shift", Some(true));
        assert_eq!(c.announcement, "Shift, on");
        c.key_pressed(&on, "Shift", Some(false));
        assert_eq!(c.announcement, "Shift, off");
        assert_eq!((spoken(" ", None).as_str(), spoken("\u{8}", None).as_str(), spoken(".", None).as_str()), ("Space", "Backspace", "period"));
    }
}
