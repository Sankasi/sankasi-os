//! Notifications settings: do-not-disturb toggle and per-app on/off.
//!
//! Settings are stored in desktop.json and read by sankasi-notifications
//! on each notification delivery. This module provides the public API for
//! the Settings UI to read/write these preferences.

use std::collections::HashMap;

/// Get the current do-not-disturb state from desktop.json.
pub fn is_do_not_disturb() -> bool {
    crate::desktop_config::load().do_not_disturb
}

/// Set do-not-disturb mode. Persists to desktop.json so sankasi-notifications
/// picks up the change on next notification delivery.
pub fn set_do_not_disturb(enabled: bool) -> Result<(), String> {
    crate::desktop_config::set_do_not_disturb(enabled)
}

/// Get the per-app notification enable map from desktop.json.
/// Apps not listed default to enabled (true).
pub fn notification_apps() -> HashMap<String, bool> {
    crate::desktop_config::load().notification_apps.into_iter().map(|(k, p)| (k, p.banners)).collect()
}

/// Check whether notifications are enabled for a specific app.
/// Returns true if the app is not listed (default enabled) or explicitly enabled.
pub fn is_app_enabled(app_id: &str) -> bool {
    let apps = notification_apps();
    apps.get(app_id).copied().unwrap_or(true)
}

/// Enable or disable notifications for a specific app. Persists to desktop.json.
pub fn set_app_enabled(app_id: &str, enabled: bool) -> Result<(), String> {
    crate::desktop_config::set_notification_app(app_id, enabled)
}

/// The key Settings and the notification daemon share for an app (see apps/notifications/src/prefs.rs).
pub fn app_key(name: &str) -> String {
    let n = name.trim().to_lowercase();
    let n = n.strip_suffix(".desktop").unwrap_or(&n);
    n.split_whitespace().collect::<Vec<_>>().join("-")
}

/// App names that have sent notifications, most recent first, from the daemon's history
/// (`~/.config/sankasi/notifications.json`). Empty when there is no history.
pub fn history_apps() -> Vec<String> {
    let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let text = std::fs::read_to_string(std::path::Path::new(&home).join(".config/sankasi/notifications.json")).unwrap_or_default();
    history_apps_from(&text)
}

/// `history_apps` from the file's text.
pub fn history_apps_from(text: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return Vec::new() };
    let mut out: Vec<String> = Vec::new();
    for n in v.get("history").and_then(|h| h.as_array()).into_iter().flatten() {
        if let Some(name) = n.get("app_name").and_then(|a| a.as_str()) {
            let name = name.trim();
            if !name.is_empty() && !out.iter().any(|o| app_key(o) == app_key(name)) {
                out.push(name.to_string());
            }
        }
    }
    out
}

/// The rows of the per-app list: (key, label, icon name). The apps that have sent notifications come first (the daemon's
/// history, once each), then the apps a person would launch (not NoDisplay or helper launchers: no ImageMagick `display`, no
/// GTK demos) by name, without duplicates, at most `max` rows. Nothing invented: no history and no apps means no rows.
pub fn notification_app_entries(max: usize) -> Vec<(String, String, String)> {
    let apps = crate::default_apps::user_apps();
    let mut rows: Vec<(String, String, String)> = Vec::new();
    let icon_of = |key: &str, name: &str| {
        apps.iter().find(|a| app_key(&a.filename) == key || app_key(&a.name) == app_key(name)).map(|a| a.icon.clone()).unwrap_or_default()
    };
    for name in history_apps() {
        let key = app_key(&name);
        if !key.is_empty() && !rows.iter().any(|(k, _, _)| *k == key) {
            let icon = icon_of(&key, &name);
            rows.push((key, name, icon));
        }
    }
    for app in &apps {
        let key = app_key(&app.filename);
        // an installed app whose display name already sent notifications is the same app
        if !key.is_empty() && !rows.iter().any(|(k, n, _)| *k == key || app_key(n) == app_key(&app.name)) {
            rows.push((key, app.name.clone(), app.icon.clone()));
        }
    }
    rows.truncate(max);
    rows
}

/// The rows of the per-app list: (key, label) (see `notification_app_entries`).
pub fn notification_app_rows(max: usize) -> Vec<(String, String)> {
    notification_app_entries(max).into_iter().map(|(k, n, _)| (k, n)).collect()
}

/// List of well-known app IDs that commonly send notifications (not used by the pane any more: it lists real apps).
/// The Settings UI can show these as toggles even if not yet configured.
pub fn known_notification_apps() -> Vec<(&'static str, &'static str)> {
    vec![
        ("firefox", "Firefox"),
        ("thunderbird", "Thunderbird"),
        ("chromium", "Chromium"),
        ("slack", "Slack"),
        ("discord", "Discord"),
        ("telegram-desktop", "Telegram"),
        ("gnome-calendar", "Calendar"),
        ("evolution", "Evolution Mail"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Helper: create a temp XDG config dir and set HOME so desktop_config
    /// reads/writes there instead of the real user's config.
    fn with_temp_xdg<F: FnOnce()>(f: F) {
        use std::time::{SystemTime, UNIX_EPOCH};
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("notif-test-{}", unique));
        let _ = fs::create_dir_all(tmp.join(".config").join("sankasi"));
        let home_str = tmp.to_string_lossy().to_string();
        crate::tenv::set_var("HOME", &home_str);
        f();
        crate::tenv::remove_var("HOME");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// Logic test: DND defaults to false on a fresh config.
    #[test]
    fn dnd_defaults_to_false() {
        with_temp_xdg(|| {
            assert!(!is_do_not_disturb(), "DND must default to false");
        });
    }

    /// Logic test: set_do_not_disturb persists and reads back correctly.
    #[test]
    fn dnd_roundtrips_through_desktop_json() {
        with_temp_xdg(|| {
            set_do_not_disturb(true).unwrap();
            assert!(is_do_not_disturb(), "DND must be true after set");
            set_do_not_disturb(false).unwrap();
            assert!(!is_do_not_disturb(), "DND must be false after unset");
        });
    }

    /// Logic test: per-app enable defaults to true for unlisted apps.
    #[test]
    fn unlisted_app_defaults_to_enabled() {
        with_temp_xdg(|| {
            assert!(is_app_enabled("unknown-app"), "unlisted app must default to enabled");
        });
    }

    /// Logic test: set_app_enabled persists and reads back correctly.
    #[test]
    fn per_app_enable_roundtrips() {
        with_temp_xdg(|| {
            set_app_enabled("firefox", false).unwrap();
            assert!(!is_app_enabled("firefox"), "firefox must be disabled after set");
            // Other apps remain enabled.
            assert!(is_app_enabled("thunderbird"), "thunderbird must still be enabled");
            set_app_enabled("firefox", true).unwrap();
            assert!(is_app_enabled("firefox"), "firefox must be re-enabled");
        });
    }

    /// Logic test: known_notification_apps returns at least 4 entries.
    #[test]
    fn known_apps_has_variety() {
        let apps = known_notification_apps();
        assert!(apps.len() >= 4, "must have at least 4 known apps");
        assert!(apps.iter().any(|(id, _)| *id == "firefox"));
    }

    /// Real-data test: notification_apps() returns a valid HashMap without panicking.
    /// On a fresh system this is empty; on a configured system it reflects user choices.
    #[test]
    fn real_notification_apps_does_not_panic() {
        let _apps = super::notification_apps();
        // No assertion on content — just verify no panic.
    }

    /// Real-data test: is_do_not_disturb returns a bool without panicking.
    #[test]
    fn real_dnd_does_not_panic() {
        let _dnd = super::is_do_not_disturb();
    }
}