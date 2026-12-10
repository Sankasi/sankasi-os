//! BL2819: Notification popup and tray accessibility for screen readers.
//!
//! Notification popups expose live regions and dismiss controls: each
//! notification uses role="alert" with aria-live="assertive" for urgent or
//! aria-live="polite" for informational; close button has aria-label
//! "Dismiss notification"; notification tray summary reads "N unread
//! notifications" on open; grouped notifications announce "Group of N from
//! AppName".
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

// ---------------------------------------------------------------------------
// Constants — ARIA roles and attributes
// ---------------------------------------------------------------------------

/// Role for notification popups (urgent and informational).
pub const ROLE_ALERT: &str = "alert";

/// Live region politeness for urgent notifications.
pub const LIVE_ASSERTIVE: &str = "assertive";

/// Live region politeness for informational notifications.
pub const LIVE_POLITE: &str = "polite";

/// Aria-label for the notification dismiss/close button.
pub const DISMISS_LABEL: &str = "Dismiss notification";

/// Urgency level string for critical/urgent notifications.
pub const URGENCY_CRITICAL: &str = "critical";

/// Urgency level string for normal/informational notifications.
pub const URGENCY_NORMAL: &str = "normal";

/// Urgency level string for low-priority notifications.
pub const URGENCY_LOW: &str = "low";

// ---------------------------------------------------------------------------
// Notification accessibility node
// ---------------------------------------------------------------------------

/// Accessibility metadata for a single notification popup.
#[derive(Clone, Debug, PartialEq)]
pub struct NotificationA11y {
    /// Notification ID.
    pub id: u32,
    /// Application name that sent the notification.
    pub app_name: String,
    /// Notification summary (title).
    pub summary: String,
    /// Notification body text.
    pub body: String,
    /// Urgency level (critical, normal, low).
    pub urgency: String,
    /// Whether this notification has been read.
    pub read: bool,
}

impl NotificationA11y {
    /// Create from notification fields.
    pub fn new(
        id: u32,
        app_name: impl Into<String>,
        summary: impl Into<String>,
        body: impl Into<String>,
        urgency: impl Into<String>,
        read: bool,
    ) -> Self {
        Self {
            id,
            app_name: app_name.into(),
            summary: summary.into(),
            body: body.into(),
            urgency: urgency.into(),
            read,
        }
    }

    /// The WAI-ARIA role for this notification popup.
    pub fn role(&self) -> &'static str {
        ROLE_ALERT
    }

    /// The aria-live politeness level based on urgency.
    /// Critical/urgent → assertive; normal/low → polite.
    pub fn live_politeness(&self) -> &'static str {
        if self.urgency == URGENCY_CRITICAL {
            LIVE_ASSERTIVE
        } else {
            LIVE_POLITE
        }
    }

    /// Whether this notification should fire an immediate alert.
    /// Only unread notifications trigger live region announcements.
    pub fn should_announce(&self) -> bool {
        !self.read
    }

    /// The accessible name for the dismiss button.
    pub fn dismiss_label(&self) -> &'static str {
        DISMISS_LABEL
    }

    /// Full speech output when the notification appears.
    pub fn announcement(&self) -> String {
        format!("{}, {}", self.app_name, self.summary)
    }
}

// ---------------------------------------------------------------------------
// Notification group model
// ---------------------------------------------------------------------------

/// A group of notifications from the same application.
#[derive(Clone, Debug)]
pub struct NotificationGroup {
    /// Application name shared by all notifications in this group.
    pub app_name: String,
    /// Number of notifications in the group.
    pub count: usize,
    /// Individual notification IDs in this group.
    pub ids: Vec<u32>,
}

impl NotificationGroup {
    /// Create a new notification group.
    pub fn new(app_name: impl Into<String>, ids: Vec<u32>) -> Self {
        let count = ids.len();
        Self {
            app_name: app_name.into(),
            count,
            ids,
        }
    }

    /// Speech output for the group announcement.
    /// "Group of N from AppName"
    pub fn announcement(&self) -> String {
        format!("Group of {} from {}", self.count, self.app_name)
    }
}

// ---------------------------------------------------------------------------
// Tray summary model
// ---------------------------------------------------------------------------

/// Accessibility state for the notification tray panel.
#[derive(Clone, Debug)]
pub struct TrayA11y {
    /// Number of unread notifications.
    pub unread_count: usize,
    /// Whether the tray is currently open.
    pub is_open: bool,
}

impl TrayA11y {
    /// Create a new tray accessibility state.
    pub fn new(unread_count: usize, is_open: bool) -> Self {
        Self {
            unread_count,
            is_open,
        }
    }

    /// Summary announced when the tray opens.
    /// "N unread notifications" or "No unread notifications".
    pub fn open_summary(&self) -> String {
        if self.unread_count == 0 {
            "No unread notifications".to_string()
        } else if self.unread_count == 1 {
            "1 unread notification".to_string()
        } else {
            format!("{} unread notifications", self.unread_count)
        }
    }

    /// Whether the tray should announce its summary.
    pub fn should_announce_on_open(&self) -> bool {
        self.is_open
    }
}

// ---------------------------------------------------------------------------
// Live announcement queue for notifications
// ---------------------------------------------------------------------------

/// Queued live region announcements from notification events.
#[derive(Clone, Debug)]
pub struct NotifLiveAnnouncer {
    /// Pending announcements (most recent last).
    pub queue: Vec<NotifLiveMessage>,
}

/// A single notification live region announcement.
#[derive(Clone, Debug, PartialEq)]
pub struct NotifLiveMessage {
    /// The spoken text.
    pub text: String,
    /// Politeness level (assertive or polite).
    pub politeness: String,
    /// Source notification ID (if from a specific notification).
    pub source_id: Option<u32>,
}

impl NotifLiveAnnouncer {
    pub fn new() -> Self {
        Self { queue: Vec::new() }
    }

    /// Queue an announcement from a notification appearing.
    pub fn announce_notification(&mut self, notif: &NotificationA11y) {
        if notif.should_announce() {
            self.queue.push(NotifLiveMessage {
                text: notif.announcement(),
                politeness: notif.live_politeness().to_string(),
                source_id: Some(notif.id),
            });
        }
    }

    /// Queue a group announcement.
    pub fn announce_group(&mut self, group: &NotificationGroup) {
        self.queue.push(NotifLiveMessage {
            text: group.announcement(),
            politeness: LIVE_POLITE.to_string(),
            source_id: None,
        });
    }

    /// Queue a tray open summary.
    pub fn announce_tray_open(&mut self, tray: &TrayA11y) {
        if tray.should_announce_on_open() {
            self.queue.push(NotifLiveMessage {
                text: tray.open_summary(),
                politeness: LIVE_POLITE.to_string(),
                source_id: None,
            });
        }
    }

    /// Drain all pending announcements.
    pub fn drain(&mut self) -> Vec<NotifLiveMessage> {
        std::mem::take(&mut self.queue)
    }

    /// Peek at pending announcements without consuming.
    pub fn pending(&self) -> &[NotifLiveMessage] {
        &self.queue
    }

    /// Whether there are pending announcements.
    pub fn has_pending(&self) -> bool {
        !self.queue.is_empty()
    }
}

impl Default for NotifLiveAnnouncer {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Grouping helper
// ---------------------------------------------------------------------------

/// Group notifications by app_name, returning groups with count > 1.
pub fn group_by_app(notifs: &[NotificationA11y]) -> Vec<NotificationGroup> {
    use std::collections::HashMap;
    let mut map: HashMap<&str, Vec<u32>> = HashMap::new();
    for n in notifs {
        map.entry(n.app_name.as_str())
            .or_default()
            .push(n.id);
    }
    map.into_iter()
        .filter(|(_, ids)| ids.len() > 1)
        .map(|(app, ids)| NotificationGroup::new(app, ids))
        .collect()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2819_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl2819_role_alert() {
        assert_eq!(ROLE_ALERT, "alert");
    }

    #[test]
    fn bl2819_live_assertive() {
        assert_eq!(LIVE_ASSERTIVE, "assertive");
    }

    #[test]
    fn bl2819_live_polite() {
        assert_eq!(LIVE_POLITE, "polite");
    }

    #[test]
    fn bl2819_dismiss_label_text() {
        assert_eq!(DISMISS_LABEL, "Dismiss notification");
    }

    #[test]
    fn bl2819_urgency_constants() {
        assert_eq!(URGENCY_CRITICAL, "critical");
        assert_eq!(URGENCY_NORMAL, "normal");
        assert_eq!(URGENCY_LOW, "low");
    }

    // -- NotificationA11y -------------------------------------------------

    #[test]
    fn bl2819_notification_role_is_alert() {
        let n = NotificationA11y::new(1, "App", "Title", "Body", URGENCY_NORMAL, false);
        assert_eq!(n.role(), ROLE_ALERT);
    }

    #[test]
    fn bl2819_critical_notification_is_assertive() {
        let n = NotificationA11y::new(1, "System", "Battery low", "", URGENCY_CRITICAL, false);
        assert_eq!(n.live_politeness(), LIVE_ASSERTIVE);
    }

    #[test]
    fn bl2819_normal_notification_is_polite() {
        let n = NotificationA11y::new(1, "Mail", "New message", "", URGENCY_NORMAL, false);
        assert_eq!(n.live_politeness(), LIVE_POLITE);
    }

    #[test]
    fn bl2819_low_notification_is_polite() {
        let n = NotificationA11y::new(1, "Updates", "Update available", "", URGENCY_LOW, false);
        assert_eq!(n.live_politeness(), LIVE_POLITE);
    }

    #[test]
    fn bl2819_unread_notification_should_announce() {
        let n = NotificationA11y::new(1, "App", "Title", "", URGENCY_NORMAL, false);
        assert!(n.should_announce());
    }

    #[test]
    fn bl2819_read_notification_should_not_announce() {
        let n = NotificationA11y::new(1, "App", "Title", "", URGENCY_NORMAL, true);
        assert!(!n.should_announce());
    }

    #[test]
    fn bl2819_dismiss_button_label() {
        let n = NotificationA11y::new(1, "App", "Title", "", URGENCY_NORMAL, false);
        assert_eq!(n.dismiss_label(), DISMISS_LABEL);
    }

    #[test]
    fn bl2819_notification_announcement_format() {
        let n = NotificationA11y::new(1, "Thunderbird", "New email", "From Alice", URGENCY_NORMAL, false);
        assert_eq!(n.announcement(), "Thunderbird, New email");
    }

    // -- NotificationGroup ------------------------------------------------

    #[test]
    fn bl2819_group_announcement_format() {
        let g = NotificationGroup::new("Thunderbird", vec![1, 2, 3]);
        assert_eq!(g.announcement(), "Group of 3 from Thunderbird");
    }

    #[test]
    fn bl2819_group_count() {
        let g = NotificationGroup::new("App", vec![10, 20]);
        assert_eq!(g.count, 2);
        assert_eq!(g.ids.len(), 2);
    }

    #[test]
    fn bl2819_single_item_group() {
        let g = NotificationGroup::new("App", vec![1]);
        assert_eq!(g.announcement(), "Group of 1 from App");
    }

    // -- TrayA11y ---------------------------------------------------------

    #[test]
    fn bl2819_tray_zero_unread_summary() {
        let t = TrayA11y::new(0, true);
        assert_eq!(t.open_summary(), "No unread notifications");
    }

    #[test]
    fn bl2819_tray_one_unread_summary() {
        let t = TrayA11y::new(1, true);
        assert_eq!(t.open_summary(), "1 unread notification");
    }

    #[test]
    fn bl2819_tray_multiple_unread_summary() {
        let t = TrayA11y::new(5, true);
        assert_eq!(t.open_summary(), "5 unread notifications");
    }

    #[test]
    fn bl2819_tray_should_announce_when_open() {
        let t = TrayA11y::new(3, true);
        assert!(t.should_announce_on_open());
    }

    #[test]
    fn bl2819_tray_should_not_announce_when_closed() {
        let t = TrayA11y::new(3, false);
        assert!(!t.should_announce_on_open());
    }

    // -- NotifLiveAnnouncer -----------------------------------------------

    #[test]
    fn bl2819_announcer_starts_empty() {
        let a = NotifLiveAnnouncer::new();
        assert!(!a.has_pending());
        assert!(a.pending().is_empty());
    }

    #[test]
    fn bl2819_announcer_queues_unread_notification() {
        let mut a = NotifLiveAnnouncer::new();
        let n = NotificationA11y::new(42, "Slack", "New message", "", URGENCY_NORMAL, false);
        a.announce_notification(&n);
        assert_eq!(a.pending().len(), 1);
        assert_eq!(a.pending()[0].text, "Slack, New message");
        assert_eq!(a.pending()[0].politeness, LIVE_POLITE);
        assert_eq!(a.pending()[0].source_id, Some(42));
    }

    #[test]
    fn bl2819_announcer_skips_read_notification() {
        let mut a = NotifLiveAnnouncer::new();
        let n = NotificationA11y::new(1, "App", "Old", "", URGENCY_NORMAL, true);
        a.announce_notification(&n);
        assert!(!a.has_pending());
    }

    #[test]
    fn bl2819_announcer_critical_is_assertive() {
        let mut a = NotifLiveAnnouncer::new();
        let n = NotificationA11y::new(1, "System", "Disk full", "", URGENCY_CRITICAL, false);
        a.announce_notification(&n);
        assert_eq!(a.pending()[0].politeness, LIVE_ASSERTIVE);
    }

    #[test]
    fn bl2819_announcer_group_message() {
        let mut a = NotifLiveAnnouncer::new();
        let g = NotificationGroup::new("Mail", vec![1, 2, 3]);
        a.announce_group(&g);
        assert_eq!(a.pending()[0].text, "Group of 3 from Mail");
        assert_eq!(a.pending()[0].politeness, LIVE_POLITE);
    }

    #[test]
    fn bl2819_announcer_tray_open_summary() {
        let mut a = NotifLiveAnnouncer::new();
        let t = TrayA11y::new(7, true);
        a.announce_tray_open(&t);
        assert_eq!(a.pending()[0].text, "7 unread notifications");
    }

    #[test]
    fn bl2819_announcer_drain_clears_queue() {
        let mut a = NotifLiveAnnouncer::new();
        let n = NotificationA11y::new(1, "App", "Msg", "", URGENCY_NORMAL, false);
        a.announce_notification(&n);
        let drained = a.drain();
        assert_eq!(drained.len(), 1);
        assert!(!a.has_pending());
    }

    // -- Grouping helper --------------------------------------------------

    #[test]
    fn bl2819_group_by_app_finds_groups() {
        let notifs = vec![
            NotificationA11y::new(1, "Mail", "A", "", URGENCY_NORMAL, false),
            NotificationA11y::new(2, "Mail", "B", "", URGENCY_NORMAL, false),
            NotificationA11y::new(3, "Slack", "C", "", URGENCY_NORMAL, false),
        ];
        let groups = group_by_app(&notifs);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].app_name, "Mail");
        assert_eq!(groups[0].count, 2);
    }

    #[test]
    fn bl2819_group_by_app_no_singles() {
        let notifs = vec![
            NotificationA11y::new(1, "A", "X", "", URGENCY_NORMAL, false),
            NotificationA11y::new(2, "B", "Y", "", URGENCY_NORMAL, false),
        ];
        let groups = group_by_app(&notifs);
        assert!(groups.is_empty(), "BL2819: single notifications must not form groups");
    }

    // -- Full workflow: trigger notification, verify role="alert" fires ---

    #[test]
    fn bl2819_full_workflow_urgent_notification_fires_alert() {
        let mut announcer = NotifLiveAnnouncer::new();

        // Trigger a critical notification.
        let notif = NotificationA11y::new(
            100,
            "System Monitor",
            "CPU temperature critical",
            "95°C exceeded threshold",
            URGENCY_CRITICAL,
            false,
        );

        // Verify role and politeness before announcing.
        assert_eq!(notif.role(), ROLE_ALERT, "BL2819: notification must use role='alert'");
        assert_eq!(notif.live_politeness(), LIVE_ASSERTIVE, "BL2819: urgent must be assertive");

        // Announce via live region.
        announcer.announce_notification(&notif);

        // Verify the announcement fired immediately.
        let messages = announcer.drain();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].text, "System Monitor, CPU temperature critical");
        assert_eq!(messages[0].politeness, LIVE_ASSERTIVE);
        assert_eq!(messages[0].source_id, Some(100));
    }

    // -- Full workflow: open tray with keyboard, hear summary -------------

    #[test]
    fn bl2819_full_workflow_tray_open_announces_unread_count() {
        let mut announcer = NotifLiveAnnouncer::new();

        // User opens notification tray with keyboard shortcut.
        let tray = TrayA11y::new(4, true);
        announcer.announce_tray_open(&tray);

        let messages = announcer.drain();
        assert_eq!(messages.len(), 1);
        assert_eq!(
            messages[0].text, "4 unread notifications",
            "BL2819: tray must announce unread count on open"
        );
    }

    // -- Full workflow: grouped notifications announce group --------------

    #[test]
    fn bl2819_full_workflow_grouped_notifications_announce_group() {
        let mut announcer = NotifLiveAnnouncer::new();

        let notifs = vec![
            NotificationA11y::new(1, "Thunderbird", "Email 1", "", URGENCY_NORMAL, false),
            NotificationA11y::new(2, "Thunderbird", "Email 2", "", URGENCY_NORMAL, false),
            NotificationA11y::new(3, "Thunderbird", "Email 3", "", URGENCY_NORMAL, false),
        ];

        let groups = group_by_app(&notifs);
        assert_eq!(groups.len(), 1);

        announcer.announce_group(&groups[0]);

        let messages = announcer.drain();
        assert_eq!(messages.len(), 1);
        assert_eq!(
            messages[0].text, "Group of 3 from Thunderbird",
            "BL2819: grouped notifications must announce group summary"
        );
    }

    // -- Full workflow: informational notification is polite --------------

    #[test]
    fn bl2819_full_workflow_informational_notification_is_polite() {
        let mut announcer = NotifLiveAnnouncer::new();

        let notif = NotificationA11y::new(
            200,
            "Files",
            "Download complete",
            "report.pdf saved",
            URGENCY_NORMAL,
            false,
        );

        assert_eq!(notif.role(), ROLE_ALERT);
        assert_eq!(notif.live_politeness(), LIVE_POLITE);

        announcer.announce_notification(&notif);

        let messages = announcer.drain();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].politeness, LIVE_POLITE);
    }

    // -- Edge cases -------------------------------------------------------

    #[test]
    fn bl2819_empty_body_notification() {
        let n = NotificationA11y::new(1, "App", "Title only", "", URGENCY_NORMAL, false);
        assert_eq!(n.announcement(), "App, Title only");
    }

    #[test]
    fn bl2819_unknown_urgency_defaults_to_polite() {
        let n = NotificationA11y::new(1, "App", "Title", "", "unknown", false);
        assert_eq!(n.live_politeness(), LIVE_POLITE);
    }

    #[test]
    fn bl2819_tray_zero_unread_when_open() {
        let mut announcer = NotifLiveAnnouncer::new();
        let tray = TrayA11y::new(0, true);
        announcer.announce_tray_open(&tray);
        let messages = announcer.drain();
        assert_eq!(messages[0].text, "No unread notifications");
    }
}