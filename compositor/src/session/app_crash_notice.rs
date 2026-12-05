//! BL164: App crash notice — when an app crashes, notify with Restart option.
//!
//! When a Wayland client disconnects unexpectedly (not via normal close),
//! this module records the crash and provides a notification with a
//! "Restart" action that re-launches the app via its original exec command.
//!
//! ## Detection
//! A client disconnect is considered a crash if:
//! - The client had at least one mapped window, AND
//! - The disconnect was not preceded by an xdg_toplevel::close request
//!   (i.e., the user didn't click X or press Alt+F4).
//!
//! ## Restart
//! The restart action uses the app's `.desktop` file `Exec=` line, resolved
//! via the installed app registry. If no matching app is found, the restart
//! button is disabled and the notice shows "Cannot restart: app not found".

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Record of a crashed application.
#[derive(Clone, Debug)]
pub struct CrashRecord {
    /// The app_id from the Wayland client (usually the .desktop file stem).
    pub app_id: String,
    /// Human-readable app name (from .desktop Name= or app_id fallback).
    pub app_name: String,
    /// When the crash was detected.
    pub crashed_at: Instant,
    /// Whether a restart has been attempted.
    pub restart_attempted: bool,
}

/// Manages crash notices for the current session.
///
/// Thread-safe: can be accessed from the Wayland client disconnect callback
/// and from the main loop's notification rendering path.
#[derive(Clone)]
pub struct CrashNoticeManager {
    state: Arc<Mutex<CrashNoticeState>>,
}

struct CrashNoticeState {
    /// Active crash notices, keyed by app_id.
    notices: HashMap<String, CrashRecord>,
    /// Maximum number of concurrent crash notices (oldest evicted).
    max_notices: usize,
}

impl CrashNoticeManager {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(CrashNoticeState {
                notices: HashMap::new(),
                max_notices: 5,
            })),
        }
    }

    /// Record a crash for the given app. Returns true if a new notice was created.
    pub fn record_crash(&self, app_id: &str, app_name: &str) -> bool {
        let mut state = self.state.lock().unwrap();

        // Don't duplicate notices for the same app within 30 seconds.
        if let Some(existing) = state.notices.get(app_id) {
            if existing.crashed_at.elapsed().as_secs() < 30 {
                return false;
            }
        }

        let record = CrashRecord {
            app_id: app_id.to_string(),
            app_name: app_name.to_string(),
            crashed_at: Instant::now(),
            restart_attempted: false,
        };

        // Evict oldest if at capacity.
        if state.notices.len() >= state.max_notices {
            if let Some(oldest_key) = state
                .notices
                .iter()
                .min_by_key(|(_, v)| v.crashed_at)
                .map(|(k, _)| k.clone())
            {
                state.notices.remove(&oldest_key);
            }
        }

        state.notices.insert(app_id.to_string(), record);
        true
    }

    /// Get all active crash notices.
    pub fn active_notices(&self) -> Vec<CrashRecord> {
        let state = self.state.lock().unwrap();
        let mut notices: Vec<_> = state.notices.values().cloned().collect();
        notices.sort_by(|a, b| b.crashed_at.cmp(&a.crashed_at));
        notices
    }

    /// Mark a crash notice as having had a restart attempted.
    pub fn mark_restart_attempted(&self, app_id: &str) {
        let mut state = self.state.lock().unwrap();
        if let Some(record) = state.notices.get_mut(app_id) {
            record.restart_attempted = true;
        }
    }

    /// Dismiss a crash notice.
    pub fn dismiss(&self, app_id: &str) {
        let mut state = self.state.lock().unwrap();
        state.notices.remove(app_id);
    }

    /// Dismiss all crash notices older than the given duration.
    pub fn expire_old(&self, max_age: std::time::Duration) {
        let mut state = self.state.lock().unwrap();
        state.notices.retain(|_, record| record.crashed_at.elapsed() < max_age);
    }

    /// Number of active crash notices.
    pub fn count(&self) -> usize {
        self.state.lock().unwrap().notices.len()
    }

    /// Attempt to restart a crashed app using the installed app registry.
    /// Returns Ok(()) if the launch was initiated, Err if the app wasn't found.
    pub fn restart_app(&self, app_id: &str) -> Result<(), String> {
        self.mark_restart_attempted(app_id);

        // Look up the app in the installed app registry.
        let apps = crate::installed_app::all_apps();
        let app = apps.iter().find(|(id, _, _, _)| id == app_id);

        if let Some((_id, _name, _icon, exec)) = app {
            // Launch the app asynchronously.
            let exec_cmd = exec.to_string();
            let app_id_owned = app_id.to_string();
            std::thread::spawn(move || {
                tracing::info!(app_id = %app_id_owned, exec = %exec_cmd, "BL164: restarting crashed app");
                let _ = std::process::Command::new("sh")
                    .arg("-c")
                    .arg(&exec_cmd)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
            });
            Ok(())
        } else {
            Err(format!("App '{}' not found in installed apps", app_id))
        }
    }
}

impl Default for CrashNoticeManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_crash_creates_notice() {
        let mgr = CrashNoticeManager::new();
        assert!(mgr.record_crash("firefox", "Firefox"));
        assert_eq!(mgr.count(), 1);
        let notices = mgr.active_notices();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].app_id, "firefox");
        assert_eq!(notices[0].app_name, "Firefox");
        assert!(!notices[0].restart_attempted);
    }

    #[test]
    fn duplicate_crash_within_30s_is_suppressed() {
        let mgr = CrashNoticeManager::new();
        assert!(mgr.record_crash("firefox", "Firefox"));
        // Second record within 30s should be suppressed.
        assert!(!mgr.record_crash("firefox", "Firefox"));
        assert_eq!(mgr.count(), 1);
    }

    #[test]
    fn different_apps_get_separate_notices() {
        let mgr = CrashNoticeManager::new();
        assert!(mgr.record_crash("firefox", "Firefox"));
        assert!(mgr.record_crash("thunderbird", "Thunderbird"));
        assert_eq!(mgr.count(), 2);
    }

    #[test]
    fn dismiss_removes_notice() {
        let mgr = CrashNoticeManager::new();
        mgr.record_crash("firefox", "Firefox");
        assert_eq!(mgr.count(), 1);
        mgr.dismiss("firefox");
        assert_eq!(mgr.count(), 0);
    }

    #[test]
    fn mark_restart_attempted_updates_record() {
        let mgr = CrashNoticeManager::new();
        mgr.record_crash("firefox", "Firefox");
        assert!(!mgr.active_notices()[0].restart_attempted);
        mgr.mark_restart_attempted("firefox");
        assert!(mgr.active_notices()[0].restart_attempted);
    }

    #[test]
    fn max_notices_evicts_oldest() {
        let mgr = CrashNoticeManager::new();
        // Fill to capacity (5).
        for i in 0..5 {
            mgr.record_crash(&format!("app{}", i), &format!("App {}", i));
            // Small sleep to ensure distinct timestamps.
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(mgr.count(), 5);

        // Adding a 6th should evict the oldest (app0).
        mgr.record_crash("app5", "App 5");
        assert_eq!(mgr.count(), 5);
        let notices = mgr.active_notices();
        let ids: Vec<&str> = notices.iter().map(|n| n.app_id.as_str()).collect();
        assert!(!ids.contains(&"app0"), "oldest notice must be evicted");
        assert!(ids.contains(&"app5"), "newest notice must be present");
    }

    #[test]
    fn expire_old_removes_stale_notices() {
        let mgr = CrashNoticeManager::new();
        mgr.record_crash("firefox", "Firefox");
        assert_eq!(mgr.count(), 1);

        // Expire with 0 duration removes everything.
        mgr.expire_old(std::time::Duration::from_secs(0));
        assert_eq!(mgr.count(), 0);
    }

    #[test]
    fn active_notices_sorted_newest_first() {
        let mgr = CrashNoticeManager::new();
        mgr.record_crash("app1", "App 1");
        std::thread::sleep(std::time::Duration::from_millis(10));
        mgr.record_crash("app2", "App 2");
        std::thread::sleep(std::time::Duration::from_millis(10));
        mgr.record_crash("app3", "App 3");

        let notices = mgr.active_notices();
        assert_eq!(notices[0].app_id, "app3");
        assert_eq!(notices[1].app_id, "app2");
        assert_eq!(notices[2].app_id, "app1");
    }

    #[test]
    fn restart_nonexistent_app_returns_error() {
        let mgr = CrashNoticeManager::new();
        let result = mgr.restart_app("nonexistent-app-xyz");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("not found"));
    }

    #[test]
    fn crash_record_fields_are_correct() {
        let mgr = CrashNoticeManager::new();
        mgr.record_crash("org.gimp.GIMP", "GNU Image Manipulation Program");
        let record = &mgr.active_notices()[0];
        assert_eq!(record.app_id, "org.gimp.GIMP");
        assert_eq!(record.app_name, "GNU Image Manipulation Program");
        assert!(record.crashed_at.elapsed().as_secs() < 5);
        assert!(!record.restart_attempted);
    }
}