//! BL2819: Notification popup accessibility — live regions and dismiss controls.
//!
//! Notification popups expose live regions and dismiss controls:
//! - Each notification uses role="alert" with aria-live="assertive" for urgent
//!   or aria-live="polite" for informational
//! - Close button has aria-label "Dismiss notification"
//! - Notification tray summary reads "N unread notifications" on open
//! - Grouped notifications announce "Group of N from AppName"

/// ARIA role for notification popups.
pub const NOTIFICATION_ROLE: &str = "alert";

/// Aria-live value for urgent notifications (interrupts current speech).
pub const LIVE_ASSERTIVE: &str = "assertive";

/// Aria-live value for informational notifications (waits for current speech).
pub const LIVE_POLITE: &str = "polite";

/// Aria-label for the notification close/dismiss button.
pub const DISMISS_BUTTON_LABEL: &str = "Dismiss notification";

/// Urgency level determining the aria-live politeness.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotificationUrgency {
    /// Urgent: interrupts current speech immediately.
    Urgent,
    /// Informational: waits for current speech to finish.
    Informational,
}

impl NotificationUrgency {
    /// The aria-live attribute value for this urgency level.
    pub fn aria_live(&self) -> &'static str {
        match self {
            NotificationUrgency::Urgent => LIVE_ASSERTIVE,
            NotificationUrgency::Informational => LIVE_POLITE,
        }
    }
}

/// Accessible properties for a single notification popup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationA11y {
    /// Application name that sent the notification.
    pub app_name: String,
    /// Notification summary/title text.
    pub summary: String,
    /// Urgency level determining aria-live behaviour.
    pub urgency: NotificationUrgency,
}

impl NotificationA11y {
    /// Create a new notification accessibility descriptor.
    pub fn new(
        app_name: impl Into<String>,
        summary: impl Into<String>,
        urgency: NotificationUrgency,
    ) -> Self {
        Self {
            app_name: app_name.into(),
            summary: summary.into(),
            urgency,
        }
    }

    /// The ARIA role for this notification.
    pub fn role(&self) -> &'static str {
        NOTIFICATION_ROLE
    }

    /// The aria-live value based on urgency.
    pub fn aria_live(&self) -> &'static str {
        self.urgency.aria_live()
    }

    /// The accessible label for the dismiss button.
    pub fn dismiss_label(&self) -> &'static str {
        DISMISS_BUTTON_LABEL
    }

    /// The full announcement text spoken when the notification appears.
    pub fn announcement_text(&self) -> String {
        format!("{}: {}", self.app_name, self.summary)
    }
}

/// Format the notification tray summary for N unread notifications.
pub fn tray_summary(unread_count: usize) -> String {
    if unread_count == 1 {
        "1 unread notification".to_string()
    } else {
        format!("{} unread notifications", unread_count)
    }
}

/// Format the grouped notification announcement.
pub fn group_announcement(count: usize, app_name: &str) -> String {
    format!("Group of {} from {}", count, app_name)
}

// ---------------------------------------------------------------------------
// BL2819: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2819_tests {
    use super::*;

    #[test]
    fn bl2819_notification_uses_role_alert() {
        assert_eq!(NOTIFICATION_ROLE, "alert", "BL2819: notifications must use role='alert'");
    }

    #[test]
    fn bl2819_urgent_notification_uses_assertive_live_region() {
        let n = NotificationA11y::new("Files", "Download complete", NotificationUrgency::Urgent);
        assert_eq!(n.role(), "alert");
        assert_eq!(n.aria_live(), "assertive", "BL2819: urgent must use aria-live='assertive'");
    }

    #[test]
    fn bl2819_informational_notification_uses_polite_live_region() {
        let n = NotificationA11y::new("Updates", "System up to date", NotificationUrgency::Informational);
        assert_eq!(n.role(), "alert");
        assert_eq!(n.aria_live(), "polite", "BL2819: informational must use aria-live='polite'");
    }

    #[test]
    fn bl2819_dismiss_button_has_correct_aria_label() {
        let n = NotificationA11y::new("App", "Test", NotificationUrgency::Urgent);
        assert_eq!(
            n.dismiss_label(),
            "Dismiss notification",
            "BL2819: close button must have aria-label 'Dismiss notification'"
        );
        assert_eq!(DISMISS_BUTTON_LABEL, "Dismiss notification");
    }

    #[test]
    fn bl2819_tray_summary_singular() {
        assert_eq!(tray_summary(1), "1 unread notification", "BL2819: singular form");
    }

    #[test]
    fn bl2819_tray_summary_plural() {
        assert_eq!(tray_summary(0), "0 unread notifications", "BL2819: zero is plural");
        assert_eq!(tray_summary(3), "3 unread notifications", "BL2819: plural form");
        assert_eq!(tray_summary(42), "42 unread notifications");
    }

    #[test]
    fn bl2819_grouped_notification_announcement() {
        let ann = group_announcement(5, "Messages");
        assert_eq!(ann, "Group of 5 from Messages", "BL2819: grouped announcement format");
    }

    #[test]
    fn bl2819_grouped_notification_single_item() {
        let ann = group_announcement(1, "Calendar");
        assert_eq!(ann, "Group of 1 from Calendar");
    }

    #[test]
    fn bl2819_announcement_text_includes_app_and_summary() {
        let n = NotificationA11y::new("Terminal", "Build failed", NotificationUrgency::Urgent);
        assert_eq!(n.announcement_text(), "Terminal: Build failed");
    }

    #[test]
    fn bl2819_urgency_enum_maps_to_correct_live_values() {
        assert_eq!(NotificationUrgency::Urgent.aria_live(), "assertive");
        assert_eq!(NotificationUrgency::Informational.aria_live(), "polite");
    }

    #[test]
    fn bl2819_full_notification_flow_urgent() {
        // Simulate: urgent notification arrives → screen reader announces immediately
        let n = NotificationA11y::new("Security", "Unauthorised access detected", NotificationUrgency::Urgent);

        // Verify all accessible properties
        assert_eq!(n.role(), "alert");
        assert_eq!(n.aria_live(), "assertive");
        assert_eq!(n.dismiss_label(), "Dismiss notification");
        assert_eq!(n.announcement_text(), "Security: Unauthorised access detected");
    }

    #[test]
    fn bl2819_full_notification_flow_informational() {
        // Simulate: informational notification → screen reader waits
        let n = NotificationA11y::new("Store", "Update available", NotificationUrgency::Informational);

        assert_eq!(n.role(), "alert");
        assert_eq!(n.aria_live(), "polite");
        assert_eq!(n.dismiss_label(), "Dismiss notification");
        assert_eq!(n.announcement_text(), "Store: Update available");
    }

    #[test]
    fn bl2819_tray_open_with_keyboard_announces_summary() {
        // When user opens tray with keyboard, the summary is announced
        let count = 7;
        let summary = tray_summary(count);
        assert_eq!(summary, "7 unread notifications", "BL2819: tray open announces count");
    }
}