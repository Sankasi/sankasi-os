//! BL9890 (owner/settings-mac-menu-bar): the two menu bar choices the bar itself owns, read from
//! `~/.config/sankasi/desktop.json` where Settings > Appearance > Menu bar writes them:
//!
//! - `menu_bar_background`: whether the bar paints its own background (the person can turn it off and the bar's ink
//!   then sits straight on the desktop),
//! - `menu_bar_recent_items`: how many recent documents, applications and servers the launcher keeps.
//!
//! The third choice, `menu_bar_auto_hide`, is the compositor's (it hides the bar surface and brings it back from the top
//! reveal strip); see `compositor/src/state.rs`.

/// The bar paints its background unless the file says false.
pub const DEFAULT_BACKGROUND: bool = true;
/// Ten recent items unless the file says otherwise.
pub const DEFAULT_RECENT_ITEMS: u32 = 10;
/// The most the setting may ask for (the launcher's shelf and grid are sized for this).
pub const MAX_RECENT_ITEMS: u32 = 50;

/// What the bar reads out of desktop.json.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuBarPrefs {
    /// "Show menu bar background".
    pub background: bool,
    /// "Recent documents, applications, and servers".
    pub recent_items: u32,
}

impl Default for MenuBarPrefs {
    fn default() -> Self {
        Self { background: DEFAULT_BACKGROUND, recent_items: DEFAULT_RECENT_ITEMS }
    }
}

/// The text value of a top-level `"key": true|false`.
fn json_bool(json: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{key}\"");
    let at = json.find(&needle)? + needle.len();
    let after = json[at..].trim_start().strip_prefix(':')?;
    let t = after.trim_start();
    if t.starts_with("true") {
        Some(true)
    } else if t.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

/// The text value of a top-level `"key": <number>`.
fn json_u32(json: &str, key: &str) -> Option<u32> {
    let needle = format!("\"{key}\"");
    let at = json.find(&needle)? + needle.len();
    let after = json[at..].trim_start().strip_prefix(':')?.trim_start();
    let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// What desktop.json's text says; the defaults for anything absent or unreadable.
pub fn parse(text: &str) -> MenuBarPrefs {
    let recent = json_u32(text, "menu_bar_recent_items").unwrap_or(DEFAULT_RECENT_ITEMS);
    MenuBarPrefs {
        background: json_bool(text, "menu_bar_background").unwrap_or(DEFAULT_BACKGROUND),
        recent_items: recent.min(MAX_RECENT_ITEMS),
    }
}

/// Read `~/.config/sankasi/desktop.json` (or `$XDG_CONFIG_HOME`); the defaults when it is missing.
pub fn load() -> MenuBarPrefs {
    load_from(&crate::dbus::desktop_json_path())
}

/// Read the choices from the file at `path`; the defaults when it is missing or unreadable.
pub fn load_from(path: &std::path::Path) -> MenuBarPrefs {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text),
        Err(_) => MenuBarPrefs::default(),
    }
}

/// Keep at most `limit` recent items, newest first (0 keeps none).
pub fn limit_recents(recents: &mut Vec<String>, limit: u32) {
    recents.truncate(limit as usize);
}

#[cfg(test)]
mod bl9890_tests {
    use super::*;

    #[test]
    fn bl9890_defaults_without_the_keys() {
        let p = parse("{}");
        assert!(p.background);
        assert_eq!(p.recent_items, 10);
        assert_eq!(MenuBarPrefs::default(), p);
    }

    #[test]
    fn bl9890_reads_the_settings_choice() {
        let text = r#"{"menu_bar_background": false, "menu_bar_recent_items": 5, "clock_format": "system"}"#;
        let p = parse(text);
        assert!(!p.background, "the background card was switched off");
        assert_eq!(p.recent_items, 5);
    }

    #[test]
    fn bl9890_a_background_true_is_read_too() {
        assert!(parse(r#"{"menu_bar_background":true}"#).background);
        assert!(parse(r#"{"menu_bar_background": true }"#).background);
    }

    #[test]
    fn bl9890_an_out_of_range_count_is_capped() {
        assert_eq!(parse(r#"{"menu_bar_recent_items": 9999}"#).recent_items, MAX_RECENT_ITEMS);
        assert_eq!(parse(r#"{"menu_bar_recent_items": 0}"#).recent_items, 0);
    }

    #[test]
    fn bl9890_the_limit_keeps_the_newest_first() {
        let mut r: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        limit_recents(&mut r, 2);
        assert_eq!(r, vec!["a".to_string(), "b".to_string()]);
        limit_recents(&mut r, 0);
        assert!(r.is_empty(), "None keeps no recent item");
        let mut r2: Vec<String> = vec!["x".to_string()];
        limit_recents(&mut r2, 10);
        assert_eq!(r2, vec!["x".to_string()]);
    }

    #[test]
    fn bl9890_load_reads_the_file_the_settings_wrote() {
        let dir = std::env::temp_dir().join(format!("bl9890-topbar-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sankasi")).unwrap();
        std::fs::write(
            dir.join("sankasi").join("desktop.json"),
            r#"{"menu_bar_background": false, "menu_bar_recent_items": 15}"#,
        )
        .unwrap();
        let p = load_from(&dir.join("sankasi").join("desktop.json"));
        assert!(!p.background);
        assert_eq!(p.recent_items, 15);
        let missing = load_from(&dir.join("sankasi").join("nothing.json"));
        assert_eq!(missing, MenuBarPrefs::default(), "a missing file leaves the defaults");
        std::fs::remove_dir_all(&dir).ok();
    }
}