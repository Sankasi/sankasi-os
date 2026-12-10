//! Notifications settings: do-not-disturb toggle and per-app on/off.
//!
//! Settings are stored in desktop.json and read by sankasi-notifications
//! on each notification delivery. This module provides the public API for
//! the Settings UI to read/write these preferences.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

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
/// BL4954: one entry of the notification history as the labelled history view shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryEntry {
    pub app_name: String,
    pub summary: String,
    pub body: String,
    pub timestamp: u64,
    pub read: bool,
}

/// BL4954: the history entries from the daemon's notifications.json text, newest first (the file stores them newest first).
pub fn history_entries_from(text: &str) -> Vec<HistoryEntry> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return Vec::new() };
    v.get("history")
        .and_then(|h| h.as_array())
        .into_iter()
        .flatten()
        .map(|n| HistoryEntry {
            app_name: n.get("app_name").and_then(|a| a.as_str()).unwrap_or_default().to_string(),
            summary: n.get("summary").and_then(|a| a.as_str()).unwrap_or_default().to_string(),
            body: n.get("body").and_then(|a| a.as_str()).unwrap_or_default().to_string(),
            timestamp: n.get("timestamp").and_then(|a| a.as_u64()).unwrap_or(0),
            read: n.get("read").and_then(|a| a.as_bool()).unwrap_or(true),
        })
        .filter(|e| !e.app_name.is_empty())
        .collect()
}

/// BL4954: the notification history entries from the daemon's file, newest first.
pub fn history_entries() -> Vec<HistoryEntry> {
    let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let text = std::fs::read_to_string(std::path::Path::new(&home).join(".config/sankasi/notifications.json")).unwrap_or_default();
    history_entries_from(&text)
}

/// BL4954: the history view's filter: the entries matching the search text (app, summary or body, case-insensitive)
/// and, when `app` is Some, only that app's.
pub fn history_filter(entries: &[HistoryEntry], query: &str, app: Option<&str>) -> Vec<HistoryEntry> {
    let q = query.trim().to_lowercase();
    entries
        .iter()
        .filter(|e| app.is_none_or(|a| app_key(&e.app_name) == app_key(a)))
        .filter(|e| {
            q.is_empty()
                || e.app_name.to_lowercase().contains(&q)
                || e.summary.to_lowercase().contains(&q)
                || e.body.to_lowercase().contains(&q)
        })
        .cloned()
        .collect()
}

/// BL4954: unread counts per app from the history text, most recent app first.
pub fn history_unread_from(text: &str) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for e in history_entries_from(text) {
        if e.read { continue; }
        match out.iter_mut().find(|(a, _)| app_key(a) == app_key(&e.app_name)) {
            Some((_, c)) => *c += 1,
            None => out.push((e.app_name.clone(), 1)),
        }
    }
    out
}

/// BL4954: unread counts per app from the daemon's file (the history view's filter chips).
pub fn history_unread() -> Vec<(String, usize)> {
    let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let text = std::fs::read_to_string(std::path::Path::new(&home).join(".config/sankasi/notifications.json")).unwrap_or_default();
    history_unread_from(&text)
}

/// BL4954: the age line the history view shows beside an entry's app name.
pub fn history_age(secs: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let age = now.saturating_sub(secs);
    if age < 60 { "just now".into() }
    else if age < 3600 { format!("{}m ago", age / 60) }
    else if age < 86400 { format!("{}h ago", age / 3600) }
    else { format!("{}d ago", age / 86400) }
}

#[cfg(test)]
mod bl4954_tests {
    use super::*;

    const SAMPLE: &str = r#"{"next_id":4,"dnd":false,"history":[
        {"id":3,"app_name":"Files","summary":"Copy complete","body":"3 files copied","icon":"","urgency":"Normal","timestamp":1800,"read":false,"actions":[],"expire_timeout":-1},
        {"id":2,"app_name":"Chat","summary":"Alice","body":"See you at 4","icon":"","urgency":"Normal","timestamp":1200,"read":true,"actions":[],"expire_timeout":-1},
        {"id":1,"app_name":"Files","summary":"Upload started","body":"report.pdf","icon":"","urgency":"Normal","timestamp":600,"read":false,"actions":[],"expire_timeout":-1}
    ]}"#;

    #[test]
    fn bl4954_history_entries_parse_newest_first() {
        let e = history_entries_from(SAMPLE);
        assert_eq!(e.len(), 3, "BL4954: all three history entries parse");
        assert_eq!(e[0].summary, "Copy complete");
        assert!(!e[0].read, "BL4954: the unread flag comes through");
        assert!(e[1].read);
    }

    #[test]
    fn bl4954_history_filter_search_and_app() {
        let e = history_entries_from(SAMPLE);
        assert_eq!(history_filter(&e, "", None).len(), 3, "BL4954: no filters keeps everything");
        assert_eq!(history_filter(&e, "files", None).len(), 2, "BL4954: search matches the app name");
        assert_eq!(history_filter(&e, "report", None).len(), 1, "BL4954: search matches the body");
        let files = history_filter(&e, "", Some("Files"));
        assert_eq!(files.len(), 2, "BL4954: the app filter keeps only that app");
        assert!(files.iter().all(|x| x.app_name == "Files"));
        assert_eq!(history_filter(&e, "", Some("Chat")).len(), 1);
    }

    #[test]
    fn bl4954_history_unread_counts_per_app() {
        let u = history_unread_from(SAMPLE);
        assert_eq!(u, vec![("Files".to_string(), 2)], "BL4954: Files has 2 unread, Chat is all read");
    }

    #[test]
    fn bl4954_history_age_lines() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        assert_eq!(history_age(now), "just now");
        assert_eq!(history_age(now - 3600), "1h ago");
        assert_eq!(history_age(now - 30), "just now");
        assert_eq!(history_age(now - 120), "2m ago");
    }
}

/// BL5103: package-update notifications carry version/epoch noise ("firefox-esr 1:140.2~1").
/// The history view's body line says it in plain words: what the notification offers (a restart
/// or N updates) instead of repeating truncated package names.
pub fn plain_summary(summary: &str, body: &str) -> String {
    let haystack = format!("{summary} {body}").to_lowercase();
    if haystack.contains("restart") && haystack.contains("required") {
        return "Updates were installed; a restart applies them.".into();
    }
    // rewrite only when the body itself carries the update machinery (the count line or
    // package names); a summary that merely says "updates available" with a plain body
    // passes through untouched
    if haystack.contains("updates in total") || body.contains("security update") || (body.contains("updates available") && body.chars().any(|c| c.is_ascii_digit())) {
        // "N updates available · 5 updates in total · 120.0 MB" -> "5 updates are ready, 120.0 MB to download."
        let total = haystack
            .split([' ', '\u{b7}'])
            .zip(haystack.split([' ', '\u{b7}']).skip(1))
            .find(|(n, w)| w.starts_with("update") && n.chars().all(|c| c.is_ascii_digit()))
            .and_then(|(n, _)| n.parse::<u32>().ok());
        let size = body.split('\u{b7}').find_map(|p| {
            let t = p.trim();
            (t.ends_with("MB") || t.ends_with("GB") || t.ends_with("KB")).then(|| t.to_string())
        });
        let count = match total {
            Some(n) => format!("{n} update{}", if n == 1 { "" } else { "s" }),
            None => "Updates".into(),
        };
        return match size {
            Some(s) => format!("{count} are ready to install ({s} to download)."),
            None => format!("{count} are ready to install."),
        };
    }
    body.to_string()
}

#[cfg(test)]
mod bl5103_tests {
    use super::*;

    #[test]
    fn bl5103_package_update_noise_is_said_in_plain_words() {
        // the checker's real wording (BL2329): packages join the body and truncate into noise
        let (t, b) = ("1 security update available", "5 updates in total \u{b7} 2 for Sankasi OS \u{b7} 120.0 MB \u{b7} firefox-esr 1:140.2~1, libc6 2.41-6");
        let plain = plain_summary(t, b);
        assert!(plain.contains("5 updates"), "{plain}");
        assert!(plain.contains("120.0 MB"), "{plain}");
        assert!(!plain.contains("1:140.2"), "no epoch/package noise: {plain}");
        assert!(!plain.contains("libc6"), "{plain}");
        // restart-required wording
        let p = plain_summary("Restart required", "Updates were installed that need a restart to take effect.");
        assert!(p.contains("restart"), "{p}");
        // a non-update notification passes its body through untouched
        assert_eq!(plain_summary("Alice", "See you at 4"), "See you at 4");
        // body used verbatim when the summary carries the update words
        assert_eq!(plain_summary("5 updates available", "plain body"), "plain body");
    }
}
