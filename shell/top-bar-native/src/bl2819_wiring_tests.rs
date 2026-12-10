//! BL2819: wiring tests — the a11y helpers must be reachable from the shipped
//! top-bar binary's real state paths: notification arrivals queue announcements
//! through the 500 ms poll, the tray open queues its summary, and the a11y
//! tree carries alert nodes, "Dismiss notification" buttons and Status rows.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::bl2819_notif_a11y::{NotificationA11y, TrayA11y};
#[allow(unused_imports)] // BL4845 warnings sweep
use crate::state::{NotificationInfo, State};

fn notif(id: u32, app: &str, summary: &str, urgency: &str, read: bool) -> NotificationInfo {
    NotificationInfo {
        id,
        app_name: app.to_string(),
        summary: summary.to_string(),
        body: "body".into(),
        icon: String::new(),
        urgency: urgency.to_string(),
        timestamp: 0,
        read,
        actions: vec![],
    }
}

/// BL2819: an unread critical arrival queues an assertive announcement; a
/// normal one queues polite. This drives the same helper the shipped 500 ms
/// poll calls when new notifications appear.
#[test]
fn bl2819_wiring_arrival_announcements_match_urgency() {
    let mut ann = crate::bl2819_notif_a11y::NotifLiveAnnouncer::new();
    let critical = NotificationA11y::new(1, "Mail", "Disk full", "body", "critical", false);
    let normal = NotificationA11y::new(2, "Chat", "Hello", "body", "normal", false);
    ann.announce_notification(&critical);
    ann.announce_notification(&normal);
    let q = ann.drain();
    assert_eq!(q.len(), 2, "both arrivals must queue an announcement");
    assert_eq!(q[0].politeness, "assertive", "critical arrivals are assertive");
    assert_eq!(q[1].politeness, "polite", "normal arrivals are polite");
    assert_eq!(q[0].text, "Mail, Disk full");
}

/// BL2819: the tray-open summary says the unread count (the shipped popup open
/// path calls announce_tray_open before marking everything read).
#[test]
fn bl2819_wiring_tray_open_summary_counts_unread() {
    let mut ann = crate::bl2819_notif_a11y::NotifLiveAnnouncer::new();
    ann.announce_tray_open(&TrayA11y::new(3, true));
    let q = ann.drain();
    assert_eq!(q.len(), 1);
    assert_eq!(q[0].text, "3 unread notifications");
    assert_eq!(q[0].politeness, "polite");
    // zero unread: still announced, with the empty phrasing
    let mut ann = crate::bl2819_notif_a11y::NotifLiveAnnouncer::new();
    ann.announce_tray_open(&TrayA11y::new(0, true));
    assert_eq!(ann.drain()[0].text, "No unread notifications");
}

/// BL2819: the shipped paths are wired. State cannot be built headlessly (it
/// needs a Wayland LoopHandle), so the wiring is verified against the real
/// shipped sources: the 500 ms poll announces arrivals, the tray open announces
/// its summary, and the a11y tree emits alert nodes, "Dismiss notification"
/// buttons and drained Status rows.
#[test]
fn bl2819_wiring_shipped_paths_call_the_announcer() {
    // the shipped poll announces arrivals and groups (main.rs)
    let main = include_str!("main.rs");
    assert!(main.contains("state.notif_announcer.announce_notification"),
        "BL2819: the shipped notification poll must queue arrival announcements");
    assert!(main.contains("announce_group"),
        "BL2819: the shipped poll must queue group announcements");
    // the tray open path announces the unread summary before marking read (popup.rs)
    let popup = include_str!("popup.rs");
    assert!(popup.contains("announce_tray_open"),
        "BL2819: read_notification_centre_on_open must queue the tray summary");
    assert!(popup.find("announce_tray_open").unwrap() < popup.find("mark_notifications_read(ids)").unwrap(),
        "BL2819: the summary is queued before the open marks everything read");
    // the a11y tree carries alerts, dismiss buttons and drained Status rows (a11y.rs)
    let a11y = include_str!("a11y.rs");
    assert!(a11y.contains("notif-alert-"), "BL2819: the tree has per-notification alert nodes");
    assert!(a11y.contains("notif-dismiss-"), "BL2819: the tree has per-notification dismiss buttons");
    assert!(a11y.contains("notif-live-"), "BL2819: the tree carries the drained Status announcements");
    // and the provider pump can activate a dismiss button (a11y.rs)
    assert!(a11y.contains("clear_one"), "BL2819: dismiss activation clears the notification");
    // the module is compiled into the shipped binary, not only under cfg(test)
    let main_decl = main.find("mod bl2819_notif_a11y").map(|i| &main[i.saturating_sub(20)..i]).unwrap();
    assert!(!main_decl.contains("#[cfg(test)]"),
        "BL2819: bl2819_notif_a11y must not be behind cfg(test): the shipped binary must reach it");
}

/// BL2819: grouped arrivals announce "Group of N from App" (the shipped poll
/// groups arrivals per app).
#[test]
fn bl2819_wiring_group_announcement_text() {
    let arrivals = vec![
        NotificationA11y::new(1, "Mail", "a", "", "normal", false),
        NotificationA11y::new(2, "Mail", "b", "", "normal", false),
        NotificationA11y::new(3, "Chat", "c", "", "normal", false),
    ];
    let groups = crate::bl2819_notif_a11y::group_by_app(&arrivals);
    assert_eq!(groups.len(), 1, "only Mail has more than one arrival");
    assert_eq!(groups[0].announcement(), "Group of 2 from Mail");
}
