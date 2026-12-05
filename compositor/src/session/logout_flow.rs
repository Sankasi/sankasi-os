//! BL331: Logout/restart/shutdown flow with logind inhibitor awareness.
//!
//! Before executing a power action, this module queries logind for active
//! inhibitors and reports which apps are blocking the action. Apps holding
//! `shutdown` or `sleep` inhibitors (depending on the action) are listed so
//! the compositor can show them to the user or force-close them.
//!
//! The `LogindBackend` trait abstracts over real D-Bus and fake implementations
//! so tests run without a system bus.

use std::time::Duration;

/// An inhibitor reported by logind's ListInhibitors method.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InhibitorInfo {
    /// What is inhibited: "shutdown", "sleep", "idle", "handle-lid-switch", etc.
    pub what: String,
    /// Who holds the inhibitor (application name).
    pub who: String,
    /// Why the inhibitor is held (human-readable reason).
    pub why: String,
    /// Mode: "block" or "delay".
    pub mode: String,
    /// PID of the process holding the inhibitor, if available.
    pub pid: Option<u32>,
}

impl InhibitorInfo {
    /// Whether this inhibitor blocks the given power action.
    pub fn blocks_action(&self, action: &super::logind::PowerAction) -> bool {
        use super::logind::PowerAction;
        match action {
            PowerAction::Logout => self.what.contains("shutdown") || self.what.contains(":shutdown"),
            PowerAction::PowerOff => self.what.contains("shutdown") || self.what.contains(":shutdown"),
            PowerAction::Reboot => self.what.contains("shutdown") || self.what.contains(":shutdown"),
        }
    }
}

/// The logout sound, as a logout starts (a restart or shut down is silent).
fn announce(action: super::logind::PowerAction) {
    if matches!(action, super::logind::PowerAction::Logout) {
        crate::sounds::logout();
    }
}

/// Result of querying inhibitors before a power action.
#[derive(Debug, Clone)]
pub struct PreActionCheck {
    /// All active inhibitors at query time.
    pub all_inhibitors: Vec<InhibitorInfo>,
    /// Inhibitors that block the requested action.
    pub blocking: Vec<InhibitorInfo>,
}

impl PreActionCheck {
    /// Whether any inhibitors block the requested action.
    pub fn has_blockers(&self) -> bool {
        !self.blocking.is_empty()
    }

    /// Human-readable summary of blocking apps for display.
    pub fn blocking_summary(&self) -> String {
        if self.blocking.is_empty() {
            return String::new();
        }
        self.blocking
            .iter()
            .map(|i| format!("{} ({})", i.who, i.why))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Trait abstracting logind operations needed for the logout flow.
/// Real implementation uses D-Bus; tests use `FakeLogindBackend`.
pub trait LogindBackend: Send + Sync {
    /// List all active inhibitors from logind.
    fn list_inhibitors(&self) -> Result<Vec<InhibitorInfo>, String>;

    /// Execute a power action via logind.
    fn execute_power_action(
        &self,
        action: super::logind::PowerAction,
    ) -> Result<(), String>;
}

/// Check inhibitors before a power action using the given backend.
/// Returns the pre-action check result without executing the action.
pub fn check_before_action<B: LogindBackend>(
    backend: &B,
    action: super::logind::PowerAction,
) -> Result<PreActionCheck, String> {
    let all = backend.list_inhibitors()?;
    let blocking = all
        .iter()
        .filter(|i| i.blocks_action(&action))
        .cloned()
        .collect();
    Ok(PreActionCheck {
        all_inhibitors: all,
        blocking,
    })
}

/// Perform the full logout flow: check inhibitors, optionally wait for blockers
/// to clear, then execute the power action.
///
/// Returns `Ok(true)` if the action was executed, `Ok(false)` if cancelled due
/// to persistent blockers after the timeout.
pub fn perform_logout_flow<B: LogindBackend>(
    backend: &B,
    action: super::logind::PowerAction,
    blocker_timeout: Duration,
) -> Result<bool, String> {
    let check = check_before_action(backend, action)?;

    if !check.has_blockers() {
        announce(action);
        backend.execute_power_action(action)?;
        return Ok(true);
    }

    tracing::info!(
        blockers = check.blocking_summary(),
        action = action.label(),
        "BL331: power action blocked by inhibitors, waiting up to {:?}",
        blocker_timeout
    );

    // Poll until blockers clear or timeout expires.
    let deadline = std::time::Instant::now() + blocker_timeout;
    while std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
        let recheck = check_before_action(backend, action)?;
        if !recheck.has_blockers() {
            tracing::info!(action = action.label(), "BL331: blockers cleared, executing power action");
            announce(action);
            backend.execute_power_action(action)?;
            return Ok(true);
        }
    }

    tracing::warn!(
        blockers = check.blocking_summary(),
        action = action.label(),
        "BL331: blocker timeout expired, forcing power action"
    );
    // Force the action even with blockers present — logind will handle it.
    announce(action);
    backend.execute_power_action(action)?;
    Ok(true)
}

/// BL3077: logind's inhibitor list from `busctl --json=short call ... ListInhibitors` (`a(ssssuu)`: what, who, why, mode, uid, pid),
/// each with the uid that holds it.
pub fn parse_inhibitors_json(text: &str) -> Vec<(InhibitorInfo, u32)> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return vec![] };
    let rows = v["data"][0].as_array().cloned().unwrap_or_default();
    rows.iter()
        .filter_map(|r| {
            let r = r.as_array()?;
            let s = |i: usize| r.get(i).and_then(|x| x.as_str()).unwrap_or("").to_string();
            Some((
                InhibitorInfo { what: s(0), who: s(1), why: s(2), mode: s(3), pid: r.get(5).and_then(|x| x.as_u64()).map(|p| p as u32) },
                r.get(4).and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            ))
        })
        .collect()
}

/// BL3077: the apps of the person `uid` that hold a blocking `shutdown` inhibitor: the apps that have unsaved work (an editor with a
/// modified file, a download) and ask to be waited for. Each name once, in the order logind lists them.
pub fn apps_with_unsaved_work(list: &[(InhibitorInfo, u32)], uid: u32) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (i, holder) in list {
        let name = i.who.trim();
        if *holder == uid && i.mode == "block" && i.what.split(':').any(|w| w == "shutdown") && !name.is_empty() && !out.iter().any(|o| o == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// BL3077: the running apps of this session that hold unsaved work, from logind (`busctl` on the system bus); empty when it cannot be asked.
pub fn unsaved_apps_now() -> Vec<String> {
    let out = std::process::Command::new("busctl")
        .args(["--system", "--json=short", "call", "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", "ListInhibitors"])
        .output();
    let Ok(out) = out else { return vec![] };
    if !out.status.success() {
        return vec![];
    }
    // SAFETY: getuid(2) has no preconditions
    let uid = unsafe { libc::getuid() };
    apps_with_unsaved_work(&parse_inhibitors_json(&String::from_utf8_lossy(&out.stdout)), uid)
}

/// Fake logind backend for testing without D-Bus.
#[cfg(test)]
pub mod fake {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Configurable fake logind backend for unit tests.
    #[derive(Clone)]
    pub struct FakeLogindBackend {
        inhibitors: Arc<Mutex<Vec<InhibitorInfo>>>,
        action_log: Arc<Mutex<Vec<super::super::logind::PowerAction>>>,
        /// If set, `execute_power_action` returns this error instead of succeeding.
        action_error: Arc<Mutex<Option<String>>>,
        /// If set, `list_inhibitors` returns this error instead of the current list.
        list_error: Arc<Mutex<Option<String>>>,
    }

    impl FakeLogindBackend {
        pub fn new() -> Self {
            Self {
                inhibitors: Arc::new(Mutex::new(Vec::new())),
                action_log: Arc::new(Mutex::new(Vec::new())),
                action_error: Arc::new(Mutex::new(None)),
                list_error: Arc::new(Mutex::new(None)),
            }
        }

        /// Add an inhibitor to the fake backend.
        pub fn add_inhibitor(&self, info: InhibitorInfo) {
            self.inhibitors.lock().unwrap().push(info);
        }

        /// Remove all inhibitors matching a predicate.
        pub fn remove_inhibitors_where<F: Fn(&InhibitorInfo) -> bool>(&self, pred: F) {
            self.inhibitors.lock().unwrap().retain(|i| !pred(i));
        }

        /// Clear all inhibitors.
        pub fn clear_inhibitors(&self) {
            self.inhibitors.lock().unwrap().clear();
        }

        /// Set an error to return from `execute_power_action`.
        pub fn set_action_error(&self, err: Option<String>) {
            *self.action_error.lock().unwrap() = err;
        }

        /// Set an error to return from `list_inhibitors`.
        pub fn set_list_error(&self, err: Option<String>) {
            *self.list_error.lock().unwrap() = err;
        }

        /// Get the list of power actions that were executed.
        pub fn executed_actions(&self) -> Vec<super::super::logind::PowerAction> {
            self.action_log.lock().unwrap().clone()
        }
    }

    impl LogindBackend for FakeLogindBackend {
        fn list_inhibitors(&self) -> Result<Vec<InhibitorInfo>, String> {
            if let Some(err) = self.list_error.lock().unwrap().as_ref() {
                return Err(err.clone());
            }
            Ok(self.inhibitors.lock().unwrap().clone())
        }

        fn execute_power_action(
            &self,
            action: super::super::logind::PowerAction,
        ) -> Result<(), String> {
            if let Some(err) = self.action_error.lock().unwrap().as_ref() {
                return Err(err.clone());
            }
            self.action_log.lock().unwrap().push(action);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::fake::FakeLogindBackend;
    use crate::session::logind::PowerAction;

    fn make_inhibitor(what: &str, who: &str, why: &str) -> InhibitorInfo {
        InhibitorInfo {
            what: what.to_string(),
            who: who.to_string(),
            why: why.to_string(),
            mode: "block".to_string(),
            pid: Some(1234),
        }
    }

    /// BL sound: a logout plays `desktop-logout` as it starts (once, also after waiting for blockers); a restart and a shut
    /// down are silent; the sound-effects setting off silences a logout.
    #[test]
    #[serial_test::serial]
    fn bl_sound_logout_plays_the_logout_sound_and_power_actions_do_not() {
        use sankasi_sound::{testing::FakePlayer, SoundSettings};
        let fp = FakePlayer::install();
        let _on = crate::sounds::tests_enable();
        let backend = FakeLogindBackend::new();
        assert_eq!(perform_logout_flow(&backend, PowerAction::Reboot, Duration::from_millis(10)), Ok(true));
        assert_eq!(perform_logout_flow(&backend, PowerAction::PowerOff, Duration::from_millis(10)), Ok(true));
        assert!(fp.played().is_empty(), "restart and shut down are silent");
        assert_eq!(perform_logout_flow(&backend, PowerAction::Logout, Duration::from_millis(10)), Ok(true));
        assert_eq!(fp.played_n(1, Duration::from_secs(3)), ["0.70 desktop-logout.wav"]);
        fp.set(SoundSettings { enabled: false, volume: 0.7 });
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(perform_logout_flow(&backend, PowerAction::Logout, Duration::from_millis(10)), Ok(true));
        assert_eq!(fp.played().len(), 1, "muted");
    }

    #[test]
    fn bl331_no_inhibitors_executes_immediately() {
        let backend = FakeLogindBackend::new();
        let result = perform_logout_flow(&backend, PowerAction::Logout, Duration::from_secs(1));
        assert!(result.is_ok());
        assert_eq!(backend.executed_actions(), vec![PowerAction::Logout]);
    }

    #[test]
    fn bl331_non_blocking_inhibitor_does_not_delay() {
        let backend = FakeLogindBackend::new();
        // "idle" inhibitor does not block Logout/PowerOff/Reboot.
        backend.add_inhibitor(make_inhibitor("idle", "music-player", "playing audio"));

        let check = check_before_action(&backend, PowerAction::Logout).unwrap();
        assert!(!check.has_blockers());
        assert_eq!(check.all_inhibitors.len(), 1);
        assert!(check.blocking.is_empty());
    }

    #[test]
    fn bl331_shutdown_inhibitor_blocks_logout() {
        let backend = FakeLogindBackend::new();
        backend.add_inhibitor(make_inhibitor(
            "shutdown",
            "unsaved-editor",
            "document has unsaved changes",
        ));

        let check = check_before_action(&backend, PowerAction::Logout).unwrap();
        assert!(check.has_blockers());
        assert_eq!(check.blocking.len(), 1);
        assert_eq!(check.blocking[0].who, "unsaved-editor");
    }

    #[test]
    fn bl331_multiple_blockers_all_reported() {
        let backend = FakeLogindBackend::new();
        backend.add_inhibitor(make_inhibitor("shutdown", "editor-a", "unsaved file A"));
        backend.add_inhibitor(make_inhibitor("shutdown:sleep", "downloader", "download in progress"));
        backend.add_inhibitor(make_inhibitor("idle", "music", "playing"));

        let check = check_before_action(&backend, PowerAction::PowerOff).unwrap();
        assert!(check.has_blockers());
        assert_eq!(check.blocking.len(), 2);
        assert_eq!(check.all_inhibitors.len(), 3);

        let summary = check.blocking_summary();
        assert!(summary.contains("editor-a"));
        assert!(summary.contains("downloader"));
        assert!(!summary.contains("music"));
    }

    #[test]
    fn bl331_blocker_clears_before_timeout() {
        let backend = FakeLogindBackend::new();
        backend.add_inhibitor(make_inhibitor("shutdown", "editor", "saving..."));

        // Spawn a thread that clears the inhibitor after 300ms.
        let b = backend.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            b.clear_inhibitors();
        });

        let result = perform_logout_flow(&backend, PowerAction::Reboot, Duration::from_secs(5));
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), true);
        assert_eq!(backend.executed_actions(), vec![PowerAction::Reboot]);
    }

    #[test]
    fn bl331_blocker_timeout_forces_action() {
        let backend = FakeLogindBackend::new();
        backend.add_inhibitor(make_inhibitor("shutdown", "stubborn-app", "refusing to close"));

        let result = perform_logout_flow(&backend, PowerAction::Logout, Duration::from_millis(400));
        assert!(result.is_ok());
        // Action should still execute after timeout (forced).
        assert_eq!(backend.executed_actions(), vec![PowerAction::Logout]);
    }

    #[test]
    fn bl331_list_inhibitors_error_propagates() {
        let backend = FakeLogindBackend::new();
        backend.set_list_error(Some("D-Bus connection lost".into()));

        let result = check_before_action(&backend, PowerAction::Logout);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("D-Bus"));
    }

    #[test]
    fn bl331_power_action_error_propagates() {
        let backend = FakeLogindBackend::new();
        backend.set_action_error(Some("permission denied".into()));

        let result = perform_logout_flow(&backend, PowerAction::PowerOff, Duration::from_secs(1));
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("permission denied"));
        assert!(backend.executed_actions().is_empty());
    }

    #[test]
    fn bl331_reboot_blocked_by_shutdown_inhibitor() {
        let backend = FakeLogindBackend::new();
        backend.add_inhibitor(make_inhibitor("shutdown", "updater", "installing updates"));

        let check = check_before_action(&backend, PowerAction::Reboot).unwrap();
        assert!(check.has_blockers());
        assert_eq!(check.blocking[0].who, "updater");
    }

    #[test]
    fn bl331_inhibitor_info_blocks_action_correctness() {
        let shutdown = make_inhibitor("shutdown", "a", "b");
        let sleep = make_inhibitor("sleep", "a", "b");
        let idle = make_inhibitor("idle", "a", "b");
        let combined = make_inhibitor("shutdown:sleep:idle", "a", "b");

        assert!(shutdown.blocks_action(&PowerAction::Logout));
        assert!(shutdown.blocks_action(&PowerAction::PowerOff));
        assert!(shutdown.blocks_action(&PowerAction::Reboot));

        assert!(!sleep.blocks_action(&PowerAction::Logout));
        assert!(!sleep.blocks_action(&PowerAction::PowerOff));
        assert!(!sleep.blocks_action(&PowerAction::Reboot));

        assert!(!idle.blocks_action(&PowerAction::Logout));

        assert!(combined.blocks_action(&PowerAction::Logout));
        assert!(combined.blocks_action(&PowerAction::PowerOff));
    }

    #[test]
    fn bl331_empty_blocking_summary() {
        let check = PreActionCheck {
            all_inhibitors: vec![],
            blocking: vec![],
        };
        assert!(check.blocking_summary().is_empty());
    }

    #[test]
    fn bl331_blocking_summary_format() {
        let check = PreActionCheck {
            all_inhibitors: vec![],
            blocking: vec![
                make_inhibitor("shutdown", "editor", "unsaved"),
                make_inhibitor("shutdown", "browser", "downloading"),
            ],
        };
        let summary = check.blocking_summary();
        assert_eq!(summary, "editor (unsaved), browser (downloading)");
    }

    /// BL3077: logind's list through busctl's JSON, and which of it is this person's unsaved work.
    #[test]
    fn bl3077_the_apps_with_unsaved_work_come_from_the_blocking_shutdown_inhibitors_of_this_user() {
        let json = r#"{"type":"a(ssssuu)","data":[[
            ["shutdown","Text Editor","1 file is modified","block",1000,4242],
            ["sleep:shutdown","Notes","unsaved note","block",1000,4243],
            ["shutdown","Text Editor","second window","block",1000,4244],
            ["idle","Video Player","playing","block",1000,4245],
            ["shutdown","NetworkManager","Activating connection","delay",0,900],
            ["shutdown","Other User App","x","block",1001,5000],
            ["shutdown","Downloader","delay only","delay",1000,4246]
        ]]}"#;
        let list = parse_inhibitors_json(json);
        assert_eq!(list.len(), 7);
        assert_eq!(list[1].0.what, "sleep:shutdown");
        assert_eq!(list[0].1, 1000);
        assert_eq!(apps_with_unsaved_work(&list, 1000), ["Text Editor", "Notes"]);
        assert!(apps_with_unsaved_work(&list, 4).is_empty());
        assert!(parse_inhibitors_json("not json").is_empty());
    }
}
