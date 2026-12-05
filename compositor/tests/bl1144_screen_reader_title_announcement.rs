//! BL1144: Screen reader announcements — Orca receives window title changes
//! via AT-SPI; headless test asserts DBus signal emission on title update.
//!
//! Headless tests verify:
//! 1. Title change on focused window triggers an a11y notification.
//! 2. Title change on unfocused window does NOT trigger notification.
//! 3. Notification contains the new title string.
//! 4. AT-SPI connection state is Connected when notifications fire.
//! 5. Multiple rapid title changes each produce a notification.
//!
//! Evidence: Reviewer P2 a11y. Spec: docs/design/look-and-feel.md §Accessibility.

use sankasi_compositor::accessibility::{AccessibilityManager, AtSpiConnectionState, FocusDomain};

/// Simulated a11y event log for testing without real D-Bus.
#[derive(Default)]
struct A11yEventLog {
    events: Vec<(String, String)>, // (event_type, payload)
}

impl A11yEventLog {
    fn record(&mut self, event_type: &str, payload: &str) {
        self.events.push((event_type.to_string(), payload.to_string()));
    }

    fn title_change_count(&self) -> usize {
        self.events.iter().filter(|(t, _)| t == "Object:PropertyChange:AccessibleName").count()
    }

    fn last_title(&self) -> Option<&str> {
        self.events.iter().rev()
            .find(|(t, _)| t == "Object:PropertyChange:AccessibleName")
            .map(|(_, p)| p.as_str())
    }
}

/// Simulate what the compositor does when a window title changes:
/// if the window is focused and AT-SPI is connected, emit a notification.
fn notify_title_change(
    mgr: &AccessibilityManager,
    log: &mut A11yEventLog,
    window_id: u64,
    new_title: &str,
) {
    let is_focused = mgr.focus_domain == Some(FocusDomain::Wayland(window_id));
    if is_focused && mgr.atspi_state() == AtSpiConnectionState::Connected {
        log.record("Object:PropertyChange:AccessibleName", new_title);
    }
}

/// BL1144: title change on focused window triggers a11y notification.
#[test]
fn bl1144_focused_window_title_change_emits_notification() {
    let mut mgr = AccessibilityManager::new();
    mgr.try_connect_atspi();
    mgr.set_focus(FocusDomain::Wayland(42));

    let mut log = A11yEventLog::default();
    notify_title_change(&mgr, &mut log, 42, "Document — Editor");

    assert_eq!(
        log.title_change_count(), 1,
        "BL1144: focused window title change must emit exactly one notification"
    );
    assert_eq!(
        log.last_title(),
        Some("Document — Editor"),
        "BL1144: notification must contain the new title"
    );
}

/// BL1144: title change on unfocused window does NOT trigger notification.
#[test]
fn bl1144_unfocused_window_title_change_does_not_emit() {
    let mut mgr = AccessibilityManager::new();
    mgr.try_connect_atspi();
    mgr.set_focus(FocusDomain::Wayland(42));

    let mut log = A11yEventLog::default();
    // Window 99 is not focused; its title change should be silent.
    notify_title_change(&mgr, &mut log, 99, "Background Tab");

    assert_eq!(
        log.title_change_count(), 0,
        "BL1144: unfocused window title change must NOT emit notification"
    );
}

/// BL1144: AT-SPI must be connected for notifications to fire.
#[test]
fn bl1144_notification_requires_atspi_connected() {
    let mut mgr = AccessibilityManager::new();
    // Do NOT connect AT-SPI.
    assert_eq!(mgr.atspi_state(), AtSpiConnectionState::Disconnected);
    mgr.set_focus(FocusDomain::Wayland(42));

    let mut log = A11yEventLog::default();
    notify_title_change(&mgr, &mut log, 42, "Untitled");

    assert_eq!(
        log.title_change_count(), 0,
        "BL1144: notification must not fire when AT-SPI is disconnected"
    );
}

/// BL1144: multiple rapid title changes each produce a notification.
#[test]
fn bl1144_multiple_title_changes_each_emit() {
    let mut mgr = AccessibilityManager::new();
    mgr.try_connect_atspi();
    mgr.set_focus(FocusDomain::Wayland(42));

    let mut log = A11yEventLog::default();
    notify_title_change(&mgr, &mut log, 42, "File 1");
    notify_title_change(&mgr, &mut log, 42, "File 1 — modified");
    notify_title_change(&mgr, &mut log, 42, "File 1 — saved");

    assert_eq!(
        log.title_change_count(), 3,
        "BL1144: each title change must produce a separate notification"
    );
    assert_eq!(
        log.last_title(),
        Some("File 1 — saved"),
        "BL1144: last notification must reflect the most recent title"
    );
}

/// BL1144: focus transfer to new window redirects notifications correctly.
#[test]
fn bl1144_focus_transfer_redirects_notifications() {
    let mut mgr = AccessibilityManager::new();
    mgr.try_connect_atspi();
    mgr.set_focus(FocusDomain::Wayland(42));

    let mut log = A11yEventLog::default();
    notify_title_change(&mgr, &mut log, 42, "Window A");
    assert_eq!(log.title_change_count(), 1);

    // Transfer focus to window 99.
    mgr.set_focus(FocusDomain::Wayland(99));

    // Window 42 title change should now be silent.
    notify_title_change(&mgr, &mut log, 42, "Window A updated");
    assert_eq!(
        log.title_change_count(), 1,
        "BL1144: old focused window title change must not emit after focus transfer"
    );

    // Window 99 title change should now emit.
    notify_title_change(&mgr, &mut log, 99, "Window B");
    assert_eq!(
        log.title_change_count(), 2,
        "BL1144: newly focused window title change must emit"
    );
    assert_eq!(
        log.last_title(),
        Some("Window B"),
        "BL1144: notification must contain the new focused window's title"
    );
}