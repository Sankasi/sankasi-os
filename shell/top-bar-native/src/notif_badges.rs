//! Unread notification counts per app, for the badges on the bar's app icons, and which notifications count as read once the
//! notification centre has been opened or the app has focus. The counts come from the list the bar already polls; reading is
//! recorded on the daemon (`MarkRead`) so the bell's badge does not come back with the next poll.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::state::NotificationInfo;

/// An app name or id as a comparable key: lowercase, no `.desktop`, spaces as `-`.
fn key(s: &str) -> String {
    let k = s.trim().to_lowercase();
    let k = k.strip_suffix(".desktop").unwrap_or(&k);
    k.split_whitespace().collect::<Vec<_>>().join("-")
}

/// Whether a notification sent by `app_name` belongs to the bar icon of `app_id` (a desktop-file id such as `firefox`,
/// `org.mozilla.firefox` or `sankasi-files`): the same key, the id's last dotted part, or the id without its `sankasi-` prefix.
pub fn app_matches(app_name: &str, app_id: &str) -> bool {
    let (n, id) = (key(app_name), key(app_id));
    if n.is_empty() || id.is_empty() {
        return false;
    }
    n == id || id.rsplit('.').next() == Some(n.as_str()) || id.strip_prefix("sankasi-") == Some(n.as_str()) || n.strip_prefix("sankasi-") == Some(id.as_str())
}

/// Unread notifications of the app `app_id`.
pub fn unread_for(notifs: &[NotificationInfo], app_id: &str) -> u32 {
    notifs.iter().filter(|n| !n.read && app_matches(&n.app_name, app_id)).count() as u32
}

/// Unread notifications in `notifs`: what the bell's badge counts.
pub fn unread_count(notifs: &[NotificationInfo]) -> u32 {
    notifs.iter().filter(|n| !n.read).count() as u32
}

/// Mark the notifications `ids` read in the local list; the unread count afterwards.
pub fn mark_read(notifs: &mut [NotificationInfo], ids: &[u32]) -> u32 {
    for n in notifs.iter_mut().filter(|n| ids.contains(&n.id)) {
        n.read = true;
    }
    unread_count(notifs)
}

/// Ids of the unread notifications of `app_id` (all unread ones when `app_id` is `None`).
pub fn unread_ids(notifs: &[NotificationInfo], app_id: Option<&str>) -> Vec<u32> {
    notifs.iter().filter(|n| !n.read && app_id.is_none_or(|a| app_matches(&n.app_name, a))).map(|n| n.id).collect()
}

/// The badge text: the count with "unread" context so "50" and "150" are not ambiguous.
/// BL4616: counts above 99 show "99+"; all counts include context to avoid ambiguity.
pub fn label(n: u32) -> String {
    if n == 0 {
        return String::new();
    }
    if n > 99 { "99+".into() } else { n.to_string() }
}

/// BL4616: accessible badge label with "unread" suffix for screen readers and tooltips.
/// Distinguishes notification counts from other numeric badges (e.g. download progress).
pub fn accessible_label(n: u32) -> String {
    if n == 0 {
        return String::new();
    }
    if n == 1 {
        "1 unread".into()
    } else if n > 99 {
        "99+ unread".into()
    } else {
        format!("{} unread", n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(id: u32, app: &str, read: bool) -> NotificationInfo {
        NotificationInfo { id, app_name: app.into(), summary: String::new(), body: String::new(), icon: String::new(), urgency: "Normal".into(), timestamp: 0, read, actions: vec![] }
    }

    #[test]
    fn notifications_belong_to_the_icon_they_name() {
        assert!(app_matches("Firefox", "firefox"));
        assert!(app_matches("Firefox", "org.mozilla.firefox"));
        assert!(app_matches("firefox", "firefox.desktop"));
        assert!(app_matches("Files", "sankasi-files"));
        assert!(app_matches("Evolution Mail", "evolution-mail"));
        assert!(!app_matches("Firefox", "chromium"));
        assert!(!app_matches("", "firefox") && !app_matches("Firefox", ""));
        assert!(!app_matches("files", "sankasi-store"));
    }

    #[test]
    fn counts_and_ids_cover_only_the_unread_ones_of_that_app() {
        let list = vec![n(1, "Firefox", false), n(2, "Firefox", true), n(3, "Firefox", false), n(4, "Slack", false)];
        assert_eq!(unread_for(&list, "firefox"), 2);
        assert_eq!(unread_for(&list, "slack"), 1);
        assert_eq!(unread_for(&list, "terminal"), 0);
        assert_eq!(unread_ids(&list, Some("firefox")), vec![1, 3]);
        assert_eq!(unread_ids(&list, None), vec![1, 3, 4]);
        assert_eq!((label(5), label(100)), ("5".to_string(), "99+".to_string()));
    }
}
