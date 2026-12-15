//! BL9928 (security/compositor-logs-keystrokes): the only way a key may reach a log.
//!
//! The compositor wrote the code of every key to its log, passwords included. No key, its code, its text or its timing is logged now.
//! `SANKASI_DEBUG_KEYS=1` in a program's own environment (no settings file or flag file can set it) names the keys that type nothing:
//! modifiers, function keys, arrows and the like. Codes are evdev's.

/// Whether this process was started with `SANKASI_DEBUG_KEYS=1` and may name keys at all. The programs that ask for a password never may.
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let exe = std::env::current_exe().ok().and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned())).unwrap_or_default();
        allowed(crate::var("SANKASI_DEBUG_KEYS").ok().as_deref(), &exe)
    })
}

fn allowed(setting: Option<&str>, exe: &str) -> bool {
    setting == Some("1") && !["greeter", "polkit", "keyring", "lock", "wifi-enterprise"].iter().any(|p| exe.contains(p))
}

/// The name to log for a key, `None` (log nothing) unless key debugging is on and the key types nothing.
pub fn name(keycode: u32) -> Option<&'static str> {
    enabled().then(|| name_of(keycode)).flatten()
}

/// The name of a key that types nothing; `None` for every key that types, deletes or submits text.
pub fn name_of(keycode: u32) -> Option<&'static str> {
    Some(match keycode {
        1 => "Escape",
        29 | 97 => "Ctrl",
        42 | 54 => "Shift",
        56 | 100 => "Alt",
        125 | 126 => "Super",
        59 => "F1",
        60 => "F2",
        61 => "F3",
        62 => "F4",
        63 => "F5",
        64 => "F6",
        65 => "F7",
        66 => "F8",
        67 => "F9",
        68 => "F10",
        87 => "F11",
        88 => "F12",
        99 => "Print",
        102 => "Home",
        103 => "Up",
        104 => "PageUp",
        105 => "Left",
        106 => "Right",
        107 => "End",
        108 => "Down",
        109 => "PageDown",
        113 => "Mute",
        114 => "VolumeDown",
        115 => "VolumeUp",
        224 => "BrightnessDown",
        225 => "BrightnessUp",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl9928_key_names_need_the_variable_and_never_come_from_a_program_that_asks_for_a_password() {
        assert!(allowed(Some("1"), "sankasi-terminal"));
        assert!(!allowed(None, "sankasi-terminal"));
        assert!(!allowed(Some("0"), "sankasi-terminal"));
        for exe in ["sankasi-greeter", "sankasi-polkit-agent", "sankasi-wifi-enterprise", "sankasi-lock-verify"] {
            assert!(!allowed(Some("1"), exe), "{exe}");
        }
        assert_eq!(name(42), None, "off in an ordinary process");
    }

    #[test]
    fn bl9928_no_key_that_types_deletes_or_submits_has_a_name() {
        // the digits and letters with their punctuation, Backspace, Tab, Enter, Space, the keypad, the 102nd key
        for k in (2..=28).chain(30..=41).chain(43..=53).chain([55, 57, 58, 69, 70]).chain(71..=83).chain([86, 96, 98, 110, 111, 117, 121]) {
            assert_eq!(name_of(k), None, "evdev {k}");
        }
        assert_eq!(name_of(125), Some("Super"));
    }
}
