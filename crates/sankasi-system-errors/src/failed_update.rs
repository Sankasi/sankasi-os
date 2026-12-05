//! BL2571: a system update that did not install. The notification centre keeps one persistent item with a danger stripe: "Update
//! Failed", the version, the specific error, and a "Retry Update" button. It cannot be dismissed; it goes away when an update
//! succeeds or when the person resets it in Settings > Updates. The record survives a restart (JSON in the state directory).

use crate::Action;
use std::path::Path;

pub const TITLE: &str = "Update Failed";
pub const ACTION: &str = "Retry Update";
/// The item's accent stripe is the `danger` token.
pub const STRIPE_TOKEN: &str = "danger";

/// "ENOSPC (no space left on device)" for an errno: its name and what it means, or "errno N" for one not in the list.
pub fn errno_text(errno: i32) -> String {
    let (name, what) = match errno {
        libc::ENOSPC => ("ENOSPC", "no space left on device"),
        libc::EDQUOT => ("EDQUOT", "disk quota exceeded"),
        libc::EIO => ("EIO", "input/output error"),
        libc::EACCES => ("EACCES", "permission denied"),
        libc::EPERM => ("EPERM", "operation not permitted"),
        libc::ENOMEM => ("ENOMEM", "out of memory"),
        libc::EROFS => ("EROFS", "read-only file system"),
        libc::ENOENT => ("ENOENT", "no such file or directory"),
        libc::EEXIST => ("EEXIST", "file exists"),
        libc::ETIMEDOUT => ("ETIMEDOUT", "connection timed out"),
        libc::ENETUNREACH => ("ENETUNREACH", "network is unreachable"),
        libc::ECONNRESET => ("ECONNRESET", "connection reset by peer"),
        libc::ECONNREFUSED => ("ECONNREFUSED", "connection refused"),
        libc::EBUSY => ("EBUSY", "device or resource busy"),
        libc::EINTR => ("EINTR", "interrupted"),
        other => return format!("errno {other}"),
    };
    format!("{name} ({what})")
}

/// Where the record lives: `$XDG_STATE_HOME/sankasi/update-failure.json`, else `~/.local/state/sankasi/update-failure.json`.
pub fn state_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    base.join("sankasi/update-failure.json")
}

/// Settings > Updates > reset: clear the record saved at `path`. True when there was a failure to clear.
pub fn reset_saved(path: &Path) -> bool {
    let mut state = State::load(path);
    let had = state.item().is_some();
    state.manual_reset();
    if had {
        let _ = state.save(path);
    }
    had
}

/// The errno that best names what PackageKit's error text says (it gives text, not a number).
pub fn errno_from_text(text: &str) -> i32 {
    let t = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if has(&["no space", "disk full", "not enough space", "enospc"]) {
        libc::ENOSPC
    } else if has(&["quota"]) {
        libc::EDQUOT
    } else if has(&["read-only", "read only"]) {
        libc::EROFS
    } else if has(&["permission", "denied", "not authorized", "not authorised"]) {
        libc::EACCES
    } else if has(&["out of memory", "cannot allocate", "enomem"]) {
        libc::ENOMEM
    } else if has(&["timed out", "timeout"]) {
        libc::ETIMEDOUT
    } else if has(&["unreachable", "no network", "could not resolve", "cannot resolve", "temporary failure in name"]) {
        libc::ENETUNREACH
    } else if has(&["connection refused"]) {
        libc::ECONNREFUSED
    } else if has(&["connection reset"]) {
        libc::ECONNRESET
    } else if has(&["lock", "busy"]) {
        libc::EBUSY
    } else {
        libc::EIO
    }
}

/// The system version an update installs: `VERSION_ID` of the image being installed (`/var/lib/sankasi/update-target` when the updater
/// wrote one, else `/etc/os-release`).
pub fn target_version() -> String {
    let from = |path: &str| std::fs::read_to_string(path).ok();
    if let Some(v) = from("/var/lib/sankasi/update-target").map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
        return v;
    }
    from("/etc/os-release")
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("VERSION_ID=").map(|v| v.trim_matches('"').to_string())))
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "update".to_string())
}

/// Record a failed install in the state saved at `path` (the updater calls this when a step fails).
pub fn record_saved(path: &Path, version: &str, errno: i32, now: u64) {
    let mut state = State::load(path);
    state.record_failure(version, errno, now);
    let _ = state.save(path);
}

/// A retry started: the item saved at `path` shows its in-progress button.
pub fn begin_retry_saved(path: &Path) {
    let mut state = State::load(path);
    if state.item().is_some() {
        state.begin_retry();
        let _ = state.save(path);
    }
}

/// One failed install.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub version: String,
    pub errno: i32,
    /// How many times this version has failed in a row.
    pub attempts: u32,
    pub failed_at: u64,
    /// A retry is running: the item's button shows "Retrying…".
    pub retrying: bool,
}

/// After this many failures of one version the button is disabled (docs/design/system-errors.md 3.4: "after max retries").
pub const MAX_ATTEMPTS: u32 = 5;

/// How the item's button looks and acts now (docs/design/system-errors.md 3.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonState {
    Idle,
    InProgress,
    Disabled,
}

impl Failure {
    /// "Version 24.12.1 could not be installed. Error: ENOSPC (no space left on device). Try again or check storage."
    pub fn body(&self) -> String {
        format!("Version {} could not be installed. Error: {}. Try again or check storage.", self.version, errno_text(self.errno))
    }

    /// The body with the attempt count after it from the second failure on: "... check storage. (attempt 3)".
    pub fn body_with_attempts(&self) -> String {
        if self.attempts > 1 { format!("{} (attempt {})", self.body(), self.attempts) } else { self.body() }
    }

    /// Idle, in progress (a retry runs) or disabled (the version failed `MAX_ATTEMPTS` times).
    pub fn button_state(&self) -> ButtonState {
        if self.retrying {
            ButtonState::InProgress
        } else if self.attempts >= MAX_ATTEMPTS {
            ButtonState::Disabled
        } else {
            ButtonState::Idle
        }
    }

    /// The label of the button now: "Retry Update", or "Retrying…" while a retry runs.
    pub fn button_label(&self) -> &'static str {
        if self.retrying { "Retrying\u{2026}" } else { ACTION }
    }

    /// The item's one button.
    pub fn action(&self) -> (&'static str, Action) {
        (ACTION, Action::RetryUpdate { version: self.version.clone() })
    }

    /// Always false: the item cannot be dismissed by hand.
    pub fn dismissible(&self) -> bool {
        false
    }
}

/// Why a request to clear the item was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    NotDismissible,
}

/// The notification centre's record of a failed update: none, or the failure that is showing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    current: Option<Failure>,
}

impl State {
    pub fn new() -> Self {
        Self::default()
    }

    /// The failure the item shows, if any.
    pub fn item(&self) -> Option<&Failure> {
        self.current.as_ref()
    }

    /// An install of `version` failed with `errno`. A second failure of the same version counts up; a different version replaces it.
    pub fn record_failure(&mut self, version: &str, errno: i32, now: u64) {
        let attempts = match &self.current {
            Some(f) if f.version == version => f.attempts + 1,
            _ => 1,
        };
        self.current = Some(Failure { version: version.to_string(), errno, attempts, failed_at: now, retrying: false });
    }

    /// A retry started: the button shows its in-progress state until it fails again (`record_failure`) or succeeds (`on_success`).
    pub fn begin_retry(&mut self) {
        if let Some(f) = self.current.as_mut() {
            f.retrying = true;
        }
    }

    /// An update installed: the item clears.
    pub fn on_success(&mut self) {
        self.current = None;
    }

    /// Settings > Updates > reset: the item clears.
    pub fn manual_reset(&mut self) {
        self.current = None;
    }

    /// The person tries to dismiss the item: refused, the item stays.
    pub fn dismiss(&mut self) -> Result<(), Refused> {
        if self.current.is_some() {
            Err(Refused::NotDismissible)
        } else {
            Ok(())
        }
    }

    /// The JSON written to the state file.
    pub fn to_json(&self) -> String {
        match &self.current {
            None => "{}".to_string(),
            Some(f) => serde_json::json!({"version": f.version, "errno": f.errno, "attempts": f.attempts, "failed_at": f.failed_at, "retrying": f.retrying}).to_string(),
        }
    }

    /// Read a state file's text; anything unreadable is "no failure".
    pub fn from_json(text: &str) -> State {
        let v: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
        let current = (|| {
            Some(Failure {
                version: v.get("version")?.as_str()?.to_string(),
                errno: v.get("errno")?.as_i64()? as i32,
                attempts: v.get("attempts").and_then(|a| a.as_u64()).unwrap_or(1) as u32,
                failed_at: v.get("failed_at").and_then(|a| a.as_u64()).unwrap_or(0),
                retrying: v.get("retrying").and_then(|a| a.as_bool()).unwrap_or(false),
            })
        })();
        State { current }
    }

    /// Write the state to `path` (a temporary file renamed over it).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let dir = path.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(dir)?;
        let tmp = tempfile::NamedTempFile::new_in(dir)?;
        std::fs::write(tmp.path(), self.to_json())?;
        tmp.persist(path).map(|_| ()).map_err(|e| e.error)
    }

    /// Read the state from `path`; a missing file is no failure.
    pub fn load(path: &Path) -> State {
        std::fs::read_to_string(path).map(|t| State::from_json(&t)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_item_words_are_exact_and_name_the_specific_error() {
        let mut s = State::new();
        s.record_failure("24.12.1", libc::ENOSPC, 1000);
        let f = s.item().unwrap();
        assert_eq!(TITLE, "Update Failed");
        assert_eq!(f.body(), "Version 24.12.1 could not be installed. Error: ENOSPC (no space left on device). Try again or check storage.");
        assert_eq!(f.action(), ("Retry Update", Action::RetryUpdate { version: "24.12.1".into() }));
        assert_eq!(STRIPE_TOKEN, "danger");
    }

    #[test]
    fn errnos_have_names_and_unknown_ones_are_numbered() {
        assert_eq!(errno_text(libc::EIO), "EIO (input/output error)");
        assert_eq!(errno_text(libc::EACCES), "EACCES (permission denied)");
        assert_eq!(errno_text(libc::ETIMEDOUT), "ETIMEDOUT (connection timed out)");
        assert_eq!(errno_text(9999), "errno 9999");
    }

    #[test]
    fn the_item_cannot_be_dismissed_and_clears_only_on_success_or_a_manual_reset() {
        let mut s = State::new();
        assert!(s.dismiss().is_ok(), "nothing showing: nothing to refuse");
        s.record_failure("24.12.1", libc::EIO, 1);
        assert!(!s.item().unwrap().dismissible());
        assert_eq!(s.dismiss(), Err(Refused::NotDismissible));
        assert!(s.item().is_some(), "still there after the attempt");
        s.on_success();
        assert!(s.item().is_none());
        s.record_failure("24.12.1", libc::EIO, 2);
        s.manual_reset();
        assert!(s.item().is_none());
    }

    #[test]
    fn repeated_failures_of_one_version_count_up_and_a_new_version_starts_again() {
        let mut s = State::new();
        s.record_failure("24.12.1", libc::EIO, 1);
        s.record_failure("24.12.1", libc::ENOSPC, 2);
        assert_eq!(s.item().unwrap().attempts, 2);
        assert_eq!(s.item().unwrap().errno, libc::ENOSPC, "the newest error is shown");
        s.record_failure("24.12.2", libc::EIO, 3);
        assert_eq!((s.item().unwrap().version.as_str(), s.item().unwrap().attempts), ("24.12.2", 1));
    }

    #[test]
    fn bl2571_the_attempt_count_the_button_states_and_the_errno_from_packagekit_text() {
        let mut s = State::new();
        s.record_failure("24.12.1", libc::ENOSPC, 1);
        assert_eq!(s.item().unwrap().body_with_attempts(), s.item().unwrap().body(), "no count on the first failure");
        assert_eq!((s.item().unwrap().button_state(), s.item().unwrap().button_label()), (ButtonState::Idle, "Retry Update"));
        s.record_failure("24.12.1", libc::ENOSPC, 2);
        s.record_failure("24.12.1", libc::ENOSPC, 3);
        assert_eq!(s.item().unwrap().body_with_attempts(), "Version 24.12.1 could not be installed. Error: ENOSPC (no space left on device). Try again or check storage. (attempt 3)");
        s.begin_retry();
        assert_eq!((s.item().unwrap().button_state(), s.item().unwrap().button_label()), (ButtonState::InProgress, "Retrying\u{2026}"));
        s.record_failure("24.12.1", libc::ENOSPC, 4);
        assert_eq!(s.item().unwrap().button_state(), ButtonState::Idle, "a retry that failed again is idle once more");
        s.record_failure("24.12.1", libc::ENOSPC, 5);
        s.record_failure("24.12.1", libc::ENOSPC, 6);
        assert_eq!(s.item().unwrap().attempts, 6);
        assert_eq!(s.item().unwrap().button_state(), ButtonState::Disabled, "after {MAX_ATTEMPTS} failures");
        assert_eq!(errno_from_text("No space left on device"), libc::ENOSPC);
        assert_eq!(errno_from_text("Failed to resolve host"), libc::EIO);
        assert_eq!(errno_from_text("could not resolve host"), libc::ENETUNREACH);
        assert_eq!(errno_from_text("Permission denied"), libc::EACCES);
        assert_eq!(errno_from_text("something odd"), libc::EIO);
    }

    #[test]
    fn the_item_survives_a_restart() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("state/update-failure.json");
        let mut s = State::new();
        s.record_failure("24.12.1", libc::ENOSPC, 1234);
        s.begin_retry();
        s.save(&path).unwrap();
        assert_eq!(State::load(&path), s);
        // cleared and saved: nothing comes back
        s.on_success();
        s.save(&path).unwrap();
        assert!(State::load(&path).item().is_none());
        // a missing or damaged file is no failure
        assert!(State::load(&d.path().join("nope.json")).item().is_none());
        assert!(State::from_json("not json").item().is_none());
        assert!(State::from_json("{\"version\":\"1\"}").item().is_none(), "no errno: not a failure record");
    }
}
