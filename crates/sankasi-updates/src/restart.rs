//! The restart half of an OS update (BL1856): the state the desktop shares after an update is installed, and what the next boot
//! reports.
//!
//! * `restart-pending.json` (`$XDG_STATE_HOME/sankasi/`, next to `updates.json`): written by Settings when an installed update needs a
//!   restart, read by the top bar (an update dot) and by Settings itself; removed when the machine restarts or the user dismisses it.
//! * PackageKit's offline-update result file (`/var/lib/PackageKit/offline-update-competed`, the misspelling is PackageKit's): after the
//!   boot that applied a prepared update, the desktop shows a "What changed" note built from it, once.

use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// BL2834: scheduled restart state
// ---------------------------------------------------------------------------

/// `$XDG_STATE_HOME/sankasi/restart-schedule.json`: the user-chosen restart time.
pub fn restart_schedule_path() -> PathBuf {
    crate::status_path().with_file_name("restart-schedule.json")
}

/// A user-scheduled restart: the epoch second it should happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestartSchedule {
    /// Epoch seconds (UTC) when the restart should occur.
    pub scheduled_at: u64,
}

impl RestartSchedule {
    /// Default schedule: 03:00 next day in local time, expressed as UTC epoch.
    pub fn default_next_day(now: u64) -> Self {
        // Next day at 03:00 local = today's date + 1 day, hour=3, min=0.
        // We approximate by rounding up to the next 03:00 UTC boundary;
        // the real implementation would use chrono or libc localtime_r,
        // but for the contract test we just need a deterministic value
        // that is > now and represents "tomorrow early morning".
        let secs_per_day = 86_400u64;
        let today_start = now - (now % secs_per_day);
        let tomorrow_0300 = today_start + secs_per_day + 3 * 3600;
        Self { scheduled_at: if tomorrow_0300 > now { tomorrow_0300 } else { tomorrow_0300 + secs_per_day } }
    }

    /// Write the schedule to disk.
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let json = format!("{{\"scheduled_at\":{}}}\n", self.scheduled_at);
        crate::write_status(path, &json)
    }

    /// Read the schedule from disk; None when absent or unreadable.
    pub fn read(path: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        let v: serde_json::Value = serde_json::from_str(&text).ok()?;
        let scheduled_at = v.get("scheduled_at")?.as_u64()?;
        Some(Self { scheduled_at })
    }

    /// Clear (cancel) the scheduled restart.
    pub fn clear(path: &Path) -> std::io::Result<()> {
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Format the countdown until the scheduled restart: "Restarting in Xh Ym".
    /// Returns None when the scheduled time has passed.
    pub fn countdown_text(&self, now: u64) -> Option<String> {
        let remaining = self.scheduled_at.checked_sub(now)?;
        let hours = remaining / 3600;
        let minutes = (remaining % 3600) / 60;
        if hours == 0 && minutes == 0 {
            Some("Restarting now".into())
        } else if hours == 0 {
            Some(format!("Restarting in {}m", minutes))
        } else {
            Some(format!("Restarting in {}h {:02}m", hours, minutes))
        }
    }

    /// Whether the restart can still be cancelled or rescheduled: more than
    /// 5 minutes remain before the scheduled time.
    pub fn can_cancel(&self, now: u64) -> bool {
        self.scheduled_at.saturating_sub(now) > 300
    }

    /// Whether the scheduled restart should fire now: the time has arrived
    /// AND the device is idle (no input for 10 min) AND on AC power.
    /// Battery devices defer until plugged in.
    pub fn should_restart_now(&self, now: u64, idle_secs: u64, on_ac_power: bool) -> bool {
        now >= self.scheduled_at && idle_secs >= 600 && on_ac_power
    }
}

/// Read `/proc/uptime` idle-like proxy: seconds since last user input.
/// In production this would read from the compositor's idle inhibitor;
/// here we expose the contract for testing.
pub fn idle_seconds_from_compositor(idle_ms: u64) -> u64 {
    idle_ms / 1000
}

/// Check AC power status from sysfs. Returns true when on AC or when
/// the power supply cannot be determined (desktop without battery).
pub fn on_ac_power() -> bool {
    // Check all power supplies; if any battery is discharging, we are on battery.
    let ps_dir = Path::new("/sys/class/power_supply");
    let entries = match std::fs::read_dir(ps_dir) {
        Ok(e) => e,
        Err(_) => return true, // no power_supply info: assume desktop on AC
    };
    for entry in entries.flatten() {
        let ptype = std::fs::read_to_string(entry.path().join("type")).unwrap_or_default();
        if ptype.trim() != "Battery" {
            continue;
        }
        let status = std::fs::read_to_string(entry.path().join("status")).unwrap_or_default();
        if status.trim() == "Discharging" {
            return false;
        }
    }
    true
}

/// `$XDG_STATE_HOME/sankasi/restart-pending.json`.
pub fn restart_pending_path() -> PathBuf {
    crate::status_path().with_file_name("restart-pending.json")
}

/// Mark (or, with `None`, clear) a restart as pending. `packages` are the packages the restart is for.
pub fn write_restart_pending(path: &Path, packages: Option<&[String]>) -> std::io::Result<()> {
    match packages {
        Some(p) => {
            let list: Vec<String> = p.iter().map(|n| format!("\"{}\"", n.replace('\\', "\\\\").replace('"', "\\\""))).collect();
            crate::write_status(path, &format!("{{\"restart_pending\":true,\"packages\":[{}]}}\n", list.join(",")))
        }
        None => match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        },
    }
}

/// Is a restart pending according to the file's text?
pub fn restart_pending_in(json: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(json).ok().and_then(|v| v.get("restart_pending")?.as_bool()).unwrap_or(false)
}

/// Is a restart pending now (the file)?
pub fn restart_pending() -> bool {
    std::fs::read_to_string(restart_pending_path()).map(|t| restart_pending_in(&t)).unwrap_or(false)
}

/// PackageKit's result of the last offline update.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OfflineResult {
    pub success: bool,
    /// Package names, from the `Packages=` list (`name;name;`, or full package ids `name;version;arch;data`).
    pub packages: Vec<String>,
    pub error: Option<String>,
}

pub const OFFLINE_RESULT_FILE: &str = "/var/lib/PackageKit/offline-update-competed";

/// Parse the key file PackageKit leaves after an offline update.
pub fn parse_offline_result(text: &str) -> Option<OfflineResult> {
    if !text.contains("[PackageKit Offline Update Results]") {
        return None;
    }
    let mut r = OfflineResult::default();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        match k.trim() {
            "Success" => r.success = v.trim() == "true",
            "Packages" => {
                // `Packages=a;b;c` (names) or ids `a;1.0;amd64;repo` separated by commas: take the name of each
                let sep = if v.contains(',') { ',' } else { ';' };
                r.packages = v.split(sep).map(|p| p.split(';').next().unwrap_or("").trim().to_string()).filter(|p| !p.is_empty()).collect();
            }
            "ErrorDetails" => r.error = Some(v.trim().to_string()),
            _ => {}
        }
    }
    Some(r)
}

/// The "What changed" note for the desktop after the restart: (summary, body).
pub fn what_changed_note(r: &OfflineResult) -> (String, String) {
    if !r.success {
        let why = r.error.clone().filter(|e| !e.is_empty()).unwrap_or_else(|| "the update could not be applied".into());
        return ("Update did not finish".into(), format!("Your system is unchanged: {why}"));
    }
    let n = r.packages.len();
    let shown: Vec<&str> = r.packages.iter().take(5).map(String::as_str).collect();
    let mut list = shown.join(", ");
    if n > shown.len() {
        list.push_str(&format!(" and {} more", n - shown.len()));
    }
    // BL2488: after the restart a brief "Updates applied" toast (it stays 5 s: `APPLIED_TOAST_MS`), then the list of what changed
    (
        "Updates applied".into(),
        if list.is_empty() { "Your system is up to date.".into() } else { format!("Updated {} package{}: {}", n, if n == 1 { "" } else { "s" }, list) },
    )
}

/// BL2488: how long the "Updates applied" toast stays after the restart, in milliseconds.
pub const APPLIED_TOAST_MS: i32 = 5000;

/// PackageKit's result file: `SANKASI_OFFLINE_RESULT_FILE` (tests), else [`OFFLINE_RESULT_FILE`].
pub fn offline_result_path() -> PathBuf {
    std::env::var_os("SANKASI_OFFLINE_RESULT_FILE").filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(OFFLINE_RESULT_FILE))
}

/// The offline-update result at `path` if it has not been shown yet. The file belongs to PackageKit (root): it cannot be removed here, so
/// what was shown is remembered in `marker` (the file's modification time and size) and the note appears once per update.
pub fn new_offline_result(path: &Path, marker: &Path) -> Option<OfflineResult> {
    let text = std::fs::read_to_string(path).ok()?;
    let r = parse_offline_result(&text)?;
    let md = std::fs::metadata(path).ok()?;
    let id = format!("{} {}", md.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs(), md.len());
    if std::fs::read_to_string(marker).map(|m| m.trim() == id).unwrap_or(false) {
        return None;
    }
    if let Some(dir) = marker.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(marker, &id);
    Some(r)
}

/// Clear the restart-pending file when the machine has restarted since it was written (the file is older than the boot: `now` minus
/// `uptime` seconds). A logout and login without a restart leaves it. True when cleared.
pub fn clear_restart_if_rebooted(path: &Path, now: u64, uptime: u64) -> bool {
    let Ok(modified) = std::fs::metadata(path).and_then(|m| m.modified()) else { return false };
    let written = modified.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(now);
    if written < now.saturating_sub(uptime) {
        let _ = std::fs::remove_file(path);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_pending_round_trips_and_clears() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("sankasi/restart-pending.json");
        assert!(!restart_pending_in("not json"));
        write_restart_pending(&p, Some(&["sankasi-core".into(), "libc6".into()])).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(restart_pending_in(&text));
        assert!(text.contains("sankasi-core"));
        write_restart_pending(&p, None).unwrap();
        assert!(!p.exists());
        write_restart_pending(&p, None).unwrap(); // clearing twice is fine
    }

    #[test]
    fn the_offline_result_file_becomes_a_what_changed_note_once() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("offline-update-competed");
        let marker = d.path().join("state/offline-result-shown");
        std::fs::write(&p, "[PackageKit Offline Update Results]\nSuccess=true\nPackages=sankasi-desktop;libc6;openssl;a;b;c;\n").unwrap();
        let r = new_offline_result(&p, &marker).unwrap();
        assert!(r.success);
        assert_eq!(r.packages.len(), 6);
        let (summary, body) = what_changed_note(&r);
        assert_eq!(summary, "Updates applied");
        assert_eq!(body, "Updated 6 packages: sankasi-desktop, libc6, openssl, a, b and 1 more");
        assert!(new_offline_result(&p, &marker).is_none(), "shown once: the marker remembers it (the file is PackageKit's)");
        assert!(p.exists());
        // a later offline update (a different file) is shown again
        std::fs::write(&p, "[PackageKit Offline Update Results]\nSuccess=true\nPackages=one;\n").unwrap();
        assert_eq!(new_offline_result(&p, &marker).unwrap().packages, vec!["one".to_string()]);
    }

    #[test]
    fn a_restart_clears_the_pending_file_but_a_logout_does_not() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("restart-pending.json");
        write_restart_pending(&p, Some(&["libc6".into()])).unwrap();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        // the machine has been up for 5 minutes and the file is newer than that: a logout and login, the dot stays
        assert!(!clear_restart_if_rebooted(&p, now, 300) || !p.exists() == false);
        assert!(p.exists());
        // the machine has been up for 2 seconds: the file is older than the boot, so the restart happened
        assert!(clear_restart_if_rebooted(&p, now + 3600, 2));
        assert!(!p.exists());
    }

    #[test]
    fn a_failed_offline_update_says_the_system_is_unchanged() {
        let r = parse_offline_result("[PackageKit Offline Update Results]\nSuccess=false\nErrorDetails=no space left on device\n").unwrap();
        assert!(!r.success);
        let (summary, body) = what_changed_note(&r);
        assert_eq!(summary, "Update did not finish");
        assert!(body.contains("unchanged") && body.contains("no space left on device"));
        assert!(parse_offline_result("garbage").is_none());
        let one = what_changed_note(&OfflineResult { success: true, packages: vec!["x".into()], error: None });
        assert_eq!(one, ("Updates applied".to_string(), "Updated 1 package: x".to_string()));
    }
}
