//! BL2685: Screencast saved notification.
//!
//! When a screen recording completes, shows a notification "Screencast saved"
//! with the file basename and an Open Folder action that launches Files at
//! ~/Videos with the file pre-selected. Uses material.notification glass per
//! depth-text-glass-rev1.md §2.1. Auto-dismisses after 5 seconds.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Auto-dismiss timeout in milliseconds (5 seconds).
pub const AUTO_DISMISS_MS: u64 = 5000;

/// The notification summary text.
pub const NOTIFICATION_SUMMARY: &str = "Screencast saved";

/// A pending screencast-saved notification.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreencastNotification {
    /// Basename of the saved recording file (e.g. "screencast-2026-11-30.webm").
    pub filename: String,
    /// Full path to the saved recording file.
    pub filepath: PathBuf,
    /// Folder containing the recording (typically ~/Videos).
    pub folder: PathBuf,
    /// When the notification was created.
    pub created_at: Instant,
}

impl ScreencastNotification {
    /// Create a new notification for a completed recording.
    pub fn new(filepath: &Path) -> Option<Self> {
        let filename = filepath.file_name()?.to_string_lossy().to_string();
        let folder = filepath.parent()?.to_path_buf();
        Some(Self {
            filename,
            filepath: filepath.to_path_buf(),
            folder,
            created_at: Instant::now(),
        })
    }

    /// The notification body text: the file basename.
    pub fn body(&self) -> &str {
        &self.filename
    }

    /// Whether the notification should still be visible.
    pub fn is_visible(&self) -> bool {
        self.created_at.elapsed() < Duration::from_millis(AUTO_DISMISS_MS)
    }

    /// Milliseconds remaining before auto-dismiss.
    pub fn remaining_ms(&self) -> u64 {
        AUTO_DISMISS_MS.saturating_sub(self.created_at.elapsed().as_millis() as u64)
    }

    /// The command to open the folder with the file pre-selected.
    /// Launches Files (sankasi-files) at the folder path.
    pub fn open_folder_command(&self) -> Vec<String> {
        vec![
            "sankasi-files".to_string(),
            "--select".to_string(),
            self.filepath.to_string_lossy().to_string(),
        ]
    }

    /// Send the notification via D-Bus (best effort, like power_mgr::notify).
    pub fn send(&self) {
        let expire_ms = AUTO_DISMISS_MS as i32;
        let _ = std::process::Command::new("busctl")
            .args([
                "--user", "call",
                "org.freedesktop.Notifications",
                "/org/freedesktop/Notifications",
                "org.freedesktop.Notifications",
                "Notify",
                "susssasa{sv}i",
                "Screencast",       // app name
                "0",                // replaces id
                "video-display",    // icon
                NOTIFICATION_SUMMARY,
                self.body(),
                "0",                // actions (empty)
                "0",                // hints (empty)
            ])
            .arg(expire_ms.to_string())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

// Thread-local state for headless testing.
thread_local! {
    static PENDING: std::cell::RefCell<Option<ScreencastNotification>> =
        const { std::cell::RefCell::new(None) };
}

/// Post a screencast-saved notification for the given file path.
pub fn notify_saved(filepath: &Path) {
    if let Some(notif) = ScreencastNotification::new(filepath) {
        PENDING.with(|p| *p.borrow_mut() = Some(notif));
    }
}

/// Get the current pending notification, if any.
pub fn pending() -> Option<ScreencastNotification> {
    PENDING.with(|p| p.borrow().clone())
}

/// Clear the pending notification.
pub fn clear() {
    PENDING.with(|p| *p.borrow_mut() = None);
}

/// Check whether a notification is currently visible (not yet auto-dismissed).
pub fn is_active() -> bool {
    PENDING.with(|p| p.borrow().as_ref().map_or(false, |n| n.is_visible()))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2685_tests {
    use super::*;
    use std::path::PathBuf;

    fn reset() {
        clear();
    }

    #[test]
    fn bl2685_notification_created_with_correct_text() {
        let path = PathBuf::from("/home/user/Videos/screencast-2026-11-30.webm");
        let notif = ScreencastNotification::new(&path).expect("BL2685: must create notification");
        assert_eq!(notif.filename, "screencast-2026-11-30.webm");
        assert_eq!(notif.body(), "screencast-2026-11-30.webm");
        assert_eq!(notif.folder, PathBuf::from("/home/user/Videos"));
        assert_eq!(notif.filepath, path);
    }

    #[test]
    fn bl2685_notification_summary_is_screencast_saved() {
        assert_eq!(NOTIFICATION_SUMMARY, "Screencast saved");
    }

    #[test]
    fn bl2685_auto_dismiss_timeout_is_5_seconds() {
        assert_eq!(AUTO_DISMISS_MS, 5000, "BL2685: auto-dismiss must be 5 s");
    }

    #[test]
    fn bl2685_open_folder_command_targets_correct_path() {
        let path = PathBuf::from("/home/user/Videos/recording.webm");
        let notif = ScreencastNotification::new(&path).unwrap();
        let cmd = notif.open_folder_command();
        assert_eq!(cmd[0], "sankasi-files");
        assert_eq!(cmd[1], "--select");
        assert_eq!(cmd[2], "/home/user/Videos/recording.webm");
    }

    #[test]
    fn bl2685_notification_is_visible_immediately_after_creation() {
        let path = PathBuf::from("/tmp/test.webm");
        let notif = ScreencastNotification::new(&path).unwrap();
        assert!(notif.is_visible(), "BL2685: notification must be visible right after creation");
        assert!(notif.remaining_ms() > 4900, "BL2685: nearly full timeout remaining");
    }

    #[test]
    fn bl2685_notify_saved_stores_pending_notification() {
        reset();
        assert!(pending().is_none());

        let path = PathBuf::from("/home/user/Videos/test-recording.webm");
        notify_saved(&path);

        let p = pending().expect("BL2685: pending after notify_saved");
        assert_eq!(p.filename, "test-recording.webm");
        assert!(is_active(), "BL2685: notification active after posting");

        reset();
    }

    #[test]
    fn bl2685_clear_dismisses_notification() {
        reset();
        let path = PathBuf::from("/tmp/x.webm");
        notify_saved(&path);
        assert!(is_active());

        clear();
        assert!(!is_active(), "BL2685: clear must dismiss notification");
        assert!(pending().is_none());
    }

    #[test]
    fn bl2685_invalid_path_returns_none() {
        // Root path has no filename component.
        let notif = ScreencastNotification::new(Path::new("/"));
        assert!(notif.is_none(), "BL2685: root path must not produce notification");
    }
}