//! The Updates tab's data: what apt says is upgradable, grouped (Sankasi OS, Apps, Security), with download and installed sizes,
//! the "What's new" text from the package changelog, and whether the machine must restart. Pure parsing here, with thin wrappers that
//! run apt; the tab and the background checker (`--check-updates`) both use it.
pub mod changelog;
pub mod history;
pub mod rollback;
pub mod rollout;
pub mod notify;
pub mod offline_update;
pub mod notification_action;
pub mod preferences;
pub mod restart;
pub mod transaction;
pub use restart::{
    clear_restart_if_rebooted, new_offline_result, parse_offline_result, restart_pending, restart_pending_in, restart_pending_path, what_changed_note, write_restart_pending, OfflineResult,
    offline_result_path, APPLIED_TOAST_MS, OFFLINE_RESULT_FILE,
};
use std::collections::HashMap;

/// The three kinds of update the tab lists, in the order it shows them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UpdateGroup {
    /// Sankasi OS's own packages (`sankasi-*`, `sankasi-*`, the OS from our repository).
    SankasiOs,
    /// Everything else: apps and the libraries behind them.
    #[default]
    Apps,
    /// Updates that come from a security archive (`*-security`), whatever the package.
    Security,
}

impl UpdateGroup {
    pub const ALL: [UpdateGroup; 3] = [UpdateGroup::SankasiOs, UpdateGroup::Apps, UpdateGroup::Security];

    pub fn label(self) -> &'static str {
        match self {
            UpdateGroup::SankasiOs => "Sankasi OS updates",
            UpdateGroup::Apps => "Apps",
            UpdateGroup::Security => "Security",
        }
    }
}

/// One line of `apt list --upgradable`: `name/suite[,suite2] new-version arch [upgradable from: old-version]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawUpdate {
    pub package: String,
    /// The archive suites the new version is in (`trixie-security`, `trixie-updates`).
    pub suites: Vec<String>,
    pub new_version: String,
    pub old_version: String,
}

pub fn parse_upgradable(out: &str) -> Vec<RawUpdate> {
    let mut v = Vec::new();
    for line in out.lines() {
        let Some((head, rest)) = line.split_once(' ') else { continue };
        let Some((name, suites)) = head.split_once('/') else { continue };
        let Some(new_version) = rest.split_whitespace().next() else { continue };
        let old = line.split("upgradable from: ").nth(1).map(|s| s.trim_end_matches(']').trim().to_string()).unwrap_or_default();
        v.push(RawUpdate {
            package: name.to_string(),
            suites: suites.split(',').map(|s| s.to_string()).collect(),
            new_version: new_version.to_string(),
            old_version: old,
        });
    }
    v
}

/// Which group an update belongs to: a security archive wins (those updates are the ones to install first), then Sankasi OS's own
/// packages, then the rest.
pub fn classify(package: &str, suites: &[String]) -> UpdateGroup {
    if suites.iter().any(|s| s.contains("security")) {
        return UpdateGroup::Security;
    }
    if package.starts_with("sankasi-") || package.starts_with(sankasi_env::legacy::NAME_PREFIX) || suites.iter().any(|s| s.starts_with("sankasi")) {
        return UpdateGroup::SankasiOs;
    }
    UpdateGroup::Apps
}

/// (download bytes, installed bytes) of every package in the output of `apt-cache show --no-all-versions a b c`.
pub fn parse_package_sizes(out: &str) -> HashMap<String, (u64, u64)> {
    let mut m = HashMap::new();
    for stanza in out.split("\n\n") {
        let (mut name, mut size, mut installed) = (None, 0u64, 0u64);
        for line in stanza.lines() {
            if let Some(v) = line.strip_prefix("Package: ") {
                name = Some(v.trim().to_string());
            } else if let Some(v) = line.strip_prefix("Size: ") {
                size = v.trim().parse().unwrap_or(0);
            } else if let Some(v) = line.strip_prefix("Installed-Size: ") {
                installed = v.trim().parse::<u64>().unwrap_or(0) * 1024;
            }
        }
        if let Some(n) = name {
            m.insert(n, (size, installed));
        }
    }
    m
}

/// Sizes of `packages` (one apt-cache call); empty when apt-cache cannot be run.
pub fn fetch_sizes(packages: &[String]) -> HashMap<String, (u64, u64)> {
    if packages.is_empty() {
        return HashMap::new();
    }
    let mut cmd = std::process::Command::new("apt-cache");
    cmd.args(["show", "--no-all-versions"]).args(packages).env("LC_ALL", "C");
    match cmd.output() {
        Ok(o) if o.status.success() => parse_package_sizes(&String::from_utf8_lossy(&o.stdout)),
        _ => HashMap::new(),
    }
}

/// The change bullets of a Debian changelog for the releases NEWER than `installed` (newest first, at most `max`): "What's new" for an
/// update. All bullets of the newest release when `installed` is empty or not found.
pub fn changelog_since(text: &str, installed: &str, max: usize) -> Vec<String> {
    let entries = changelog::parse_debian_changelog(text);
    let mut out = Vec::new();
    for e in &entries {
        if !installed.is_empty() && e.version == installed {
            break;
        }
        out.extend(e.changes.iter().cloned());
        if out.len() >= max || installed.is_empty() {
            break;
        }
    }
    out.truncate(max);
    out
}

/// The changelog of `package`'s candidate version from the archive (`apt-get changelog`; needs the network). None on any failure.
pub fn fetch_changelog(package: &str) -> Option<String> {
    let o = std::process::Command::new("apt-get").args(["changelog", "-q", package]).env("LC_ALL", "C").output().ok()?;
    let t = String::from_utf8_lossy(&o.stdout).to_string();
    (o.status.success() && !t.trim().is_empty()).then_some(t)
}

/// Packages that asked for a restart (`/var/run/reboot-required.pkgs`), or `Some(vec![])` when only the flag file exists; None when
/// no restart is needed.
pub fn reboot_required_in(dir: &std::path::Path) -> Option<Vec<String>> {
    if !dir.join("reboot-required").exists() {
        return None;
    }
    let pkgs = std::fs::read_to_string(dir.join("reboot-required.pkgs")).unwrap_or_default();
    let mut v: Vec<String> = pkgs.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    v.sort();
    v.dedup();
    Some(v)
}

pub fn reboot_required() -> Option<Vec<String>> {
    reboot_required_in(std::path::Path::new("/var/run"))
}

/// BL4514: `epoch` seconds (UTC) as "YYYY-MM-DD HH:MM" in the user's local time zone.
/// Formats an epoch timestamp as "YYYY-MM-DD HH:MM" in UTC.
/// Uses gmtime_r for timezone-independent output so all views show the same
/// civil time regardless of the host's local timezone setting (BL2833).
pub fn format_timestamp(epoch: u64) -> String {
    // Convert epoch to UTC civil time using libc gmtime_r.
    let t = epoch as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::gmtime_r(&t, &mut tm) };
    if !ok.is_null() {
        let y = tm.tm_year + 1900;
        let m = tm.tm_mon + 1;
        let d = tm.tm_mday;
        let h = tm.tm_hour;
        let min = tm.tm_min;
        return format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}");
    }
    // Fallback: pure-UTC civil conversion (Howard Hinnant) when localtime_r fails.
    let days = (epoch / 86_400) as i64;
    let secs = epoch % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", secs / 3600, (secs % 3600) / 60)
}

/// BL5114 (loop24/store-update-time-zone, glass review 2026-12-09-1901): `epoch` seconds
/// (UTC) as "YYYY-MM-DD HH:MM" in the user's local time zone. `localtime_r` after `tzset`
/// honours the TZ the session configured, unlike [`format_timestamp`]'s fixed-UTC output
/// (BL2833 keeps that one for timezone-independent logs). Falls back to the UTC form when
/// localtime fails.
pub fn format_timestamp_local(epoch: u64) -> String {
    let t = epoch as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::localtime_r(&t, &mut tm) };
    if !ok.is_null() {
        let y = tm.tm_year + 1900;
        let m = tm.tm_mon + 1;
        let d = tm.tm_mday;
        let h = tm.tm_hour;
        let min = tm.tm_min;
        return format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}");
    }
    format_timestamp(epoch)
}

/// The local civil date of `epoch` as (y, m, d), via [`format_timestamp_local`] (None when
/// the conversion falls back to UTC-only paths — callers then show the absolute date).
fn local_ymd(epoch: u64) -> Option<(i32, u32, u32)> {
    let s = format_timestamp_local(epoch);
    let mut it = s.split(' ').next()?.split('-');
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?))
}

/// Days between two local civil dates (a - b), ignoring zones (each already local).
fn civil_day_number(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy
}

/// BL5114: relative wording for a Store "Updated …" stamp in the user's local zone:
/// "today at 3:37 PM" when the local date matches `now_epoch`'s, "yesterday at …" for the
/// previous day, else the absolute local date. The clock is 12-hour as the review shows.
pub fn describe_updated_local(epoch: u64, now_epoch: u64) -> String {
    let (Some((ey, em, ed)), Some((ny, nm, nd))) = (local_ymd(epoch), local_ymd(now_epoch)) else {
        return format_timestamp(epoch);
    };
    let stamp = format_timestamp_local(epoch);
    let hm = stamp.split(' ').nth(1).unwrap_or("").to_string();
    let (h12, am) = match hm.split(':').next().and_then(|h| h.parse::<u32>().ok()) {
        Some(h) if h == 0 => (12, "AM"),
        Some(h) if h < 12 => (h, "AM"),
        Some(h) if h == 12 => (12, "PM"),
        Some(h) => (h - 12, "PM"),
        None => (0, "AM"),
    };
    let mm = hm.split(':').nth(1).unwrap_or("00").to_string();
    let clock = format!("{h12}:{mm} {am}");
    let days = civil_day_number(ey, em, ed) - civil_day_number(ny, nm, nd);
    match days {
        0 => format!("today at {clock}"),
        -1 => format!("yesterday at {clock}"),
        // older: the absolute local date, as the review's "a date" wording
        _ => stamp.split(' ').next().unwrap_or(&stamp).to_string(),
    }
}

/// "12.3 MB" for a byte count (decimal megabytes, as the app page shows).
pub fn format_size(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else if bytes >= 1_000 {
        format!("{} kB", bytes / 1_000)
    } else {
        format!("{bytes} B")
    }
}

/// "12.4 MB" style total download size of `bytes`, "" when unknown.
pub fn format_total(bytes: u64) -> String {
    if bytes == 0 { String::new() } else { format_size(bytes) }
}

/// The counts the bar badge and the notification use: (all updates, of them security).
pub fn counts(items: &[(UpdateGroup, u64)]) -> (usize, usize) {
    (items.len(), items.iter().filter(|(g, _)| *g == UpdateGroup::Security).count())
}

// ---------------------------------------------------------------------------
// The status the background checker, the Store and the bar share
// ---------------------------------------------------------------------------

/// One available update with everything the tab and the status file need.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateItem {
    pub package: String,
    pub old_version: String,
    pub new_version: String,
    pub group: UpdateGroup,
    pub download_bytes: u64,
    pub installed_bytes: u64,
}

/// `apt list --upgradable` with sizes and groups: None when apt cannot be run.
pub fn read_upgradable() -> Option<Vec<UpdateItem>> {
    let o = std::process::Command::new("apt").args(["list", "--upgradable"]).env("LC_ALL", "C").output().ok()?;
    if !o.status.success() {
        return None;
    }
    let raw = parse_upgradable(&String::from_utf8_lossy(&o.stdout));
    let pkgs: Vec<String> = raw.iter().map(|r| r.package.clone()).collect();
    let sizes = fetch_sizes(&pkgs);
    Some(
        raw.into_iter()
            .map(|r| {
                let (download_bytes, installed_bytes) = sizes.get(&r.package).copied().unwrap_or((0, 0));
                UpdateItem { group: classify(&r.package, &r.suites), package: r.package, old_version: r.old_version, new_version: r.new_version, download_bytes, installed_bytes }
            })
            .collect(),
    )
}

/// The counts the bar's badge and the notification are made from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub total: usize,
    pub security: usize,
    pub sankasi: usize,
    pub apps: usize,
    pub download_bytes: u64,
    pub reboot_required: bool,
}

impl Summary {
    pub fn of(items: &[UpdateItem], reboot_required: bool) -> Summary {
        let n = |g: UpdateGroup| items.iter().filter(|i| i.group == g).count();
        Summary {
            total: items.len(),
            security: n(UpdateGroup::Security),
            sankasi: n(UpdateGroup::SankasiOs),
            apps: n(UpdateGroup::Apps),
            download_bytes: items.iter().map(|i| i.download_bytes).sum(),
            reboot_required,
        }
    }
}

/// The notification's title and body for `s`: security updates first, then the count and size. None when there is nothing to say.
pub fn notification_text(s: &Summary) -> Option<(String, String)> {
    notification_text_with_packages(s, &[])
}

/// BL2329: like `notification_text` but appends the most important package
/// names (security first, then Sankasi, then apps — up to 5) to the body
/// so the user sees what is waiting without opening the Store.
pub fn notification_text_with_packages(s: &Summary, items: &[UpdateItem]) -> Option<(String, String)> {
    if s.total == 0 && !s.reboot_required {
        return None;
    }
    if s.total == 0 {
        return Some(("Restart required".into(), "Updates were installed that need a restart to take effect.".into()));
    }
    let title = if s.security > 0 {
        format!("{} security update{} available", s.security, if s.security == 1 { "" } else { "s" })
    } else {
        format!("{} update{} available", s.total, if s.total == 1 { "" } else { "s" })
    };
    let mut parts = vec![format!("{} update{} in total", s.total, if s.total == 1 { "" } else { "s" })];
    if s.sankasi > 0 {
        parts.push(format!("{} for Sankasi OS", s.sankasi));
    }
    let size = format_total(s.download_bytes);
    if !size.is_empty() {
        parts.push(size);
    }
    // BL2329: name the most important packages (up to 5) so the user
    // sees what is waiting. Security first, then Sankasi, then apps.
    if !items.is_empty() {
        let mut sorted: Vec<&UpdateItem> = items.iter().collect();
        sorted.sort_by_key(|i| match i.group {
            UpdateGroup::Security => 0,
            UpdateGroup::SankasiOs => 1,
            UpdateGroup::Apps => 2,
        });
        let names: Vec<&str> = sorted.iter().take(5).map(|i| i.package.as_str()).collect();
        if !names.is_empty() {
            parts.push(names.join(", "));
        }
    }
    Some((title, parts.join(" \u{00B7} ")))
}

fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// The status file's JSON: the counts, when it was made, how many the last notification said, and every package.
pub fn status_json(s: &Summary, items: &[UpdateItem], checked_at: u64, notified_total: usize) -> String {
    status_json_with_rollout(s, items, checked_at, notified_total, 100)
}

/// BL2831: like `status_json` but includes the `rollout_percentage` field
/// (0–100) so the client can gate update availability on machine-id eligibility.
/// A percentage of 100 means everyone is eligible; 0 means nobody.
pub fn status_json_with_rollout(s: &Summary, items: &[UpdateItem], checked_at: u64, notified_total: usize, rollout_percentage: u8) -> String {
    let pk: Vec<String> = items
        .iter()
        .map(|i| format!("{{\"name\":{},\"old\":{},\"new\":{},\"group\":{},\"download\":{}}}", json_str(&i.package), json_str(&i.old_version), json_str(&i.new_version), json_str(i.group.label()), i.download_bytes))
        .collect();
    format!(
        "{{\"checked_at\":{},\"total\":{},\"security\":{},\"sankasi\":{},\"apps\":{},\"download_bytes\":{},\"reboot_required\":{},\"notified_total\":{},\"rollout_percentage\":{},\"packages\":[{}]}}\n",
        checked_at, s.total, s.security, s.sankasi, s.apps, s.download_bytes, s.reboot_required, notified_total, rollout_percentage.min(100), pk.join(",")
    )
}

/// BL2831: read `rollout_percentage` from a status JSON string.
/// Returns 100 (everyone eligible) when the field is absent or unreadable,
/// preserving backward compatibility with older status files.
pub fn rollout_percentage_in(json: &str) -> u8 {
    json.split("\"rollout_percentage\":")
        .nth(1)
        .and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|n| n.parse::<u8>().ok())
        .unwrap_or(100)
        .min(100)
}

/// `$XDG_STATE_HOME/sankasi/updates.json` (default `~/.local/state/sankasi/updates.json`).
pub fn status_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME").filter(|base| !base.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(|| {
        std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/tmp".into())).join(".local/state")
    });
    base.join("sankasi/updates.json")
}

/// Write the status file (atomically: a temp file then rename, so the bar never reads half of it).
pub fn write_status(path: &std::path::Path, json: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    use std::io::Write;
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or_else(|| std::path::Path::new(".")))?;
    tmp.write_all(json.as_bytes())?;
    tmp.persist(path).map_err(|error| error.error)?;
    Ok(())
}

/// BL3466: how many updates the file says are waiting (None when it says nothing readable).
pub fn total_in(json: &str) -> Option<usize> {
    json.split("\"total\":").nth(1).and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next()).and_then(|n| n.parse().ok())
}

/// The number the file says was in the last notification (0 when none or unreadable).
pub fn notified_total_in(json: &str) -> usize {
    json.split("\"notified_total\":").nth(1).and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next()).and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// BL2329: the package names the file says were in the last notification,
/// sorted alphabetically for stable set comparison. Empty when none or
/// unreadable. Used to detect whether the update *set* changed (a new
/// package appeared or one disappeared) rather than just the count.
pub fn notified_packages_in(json: &str) -> Vec<String> {
    // Extract the "packages":[...] array content and pull out each "name":"..." value.
    let Some(pk_start) = json.find("\"packages\":[") else { return Vec::new() };
    let rest = &json[pk_start + 12..];
    let Some(pk_end) = rest.find(']') else { return Vec::new() };
    let pk_section = &rest[..pk_end];
    let mut names: Vec<String> = Vec::new();
    for entry in pk_section.split('{') {
        if let Some(name_start) = entry.find("\"name\":\"") {
            let after = &entry[name_start + 8..];
            if let Some(name_end) = after.find('"') {
                names.push(after[..name_end].to_string());
            }
        }
    }
    names.sort();
    names
}

/// How often the background check runs (the Store's Check for updates setting, `~/.config/sankasi/auto-updates.json`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[derive(Default)]
pub enum Schedule {
    /// BL3466: every 4 hours
    Hours4,
    /// BL3466: every 6 hours, the default
    #[default]
    Hours6,
    /// BL3466: every 12 hours
    Hours12,
    Daily,
    /// older configs still say weekly: it is honoured but no longer offered
    Weekly,
    Manual,
}


impl Schedule {
    /// From the config file's text (`{"schedule":"weekly"}`); daily when absent.
    pub fn from_config(text: &str) -> Schedule {
        serde_json::from_str::<serde_json::Value>(text).ok()
            .and_then(|v| v.get("schedule").and_then(|s| s.as_str()).map(Self::parse_schedule))
            .unwrap_or_default()
    }

    pub fn parse_schedule(value: &str) -> Self {
        match value {
            "4h" => Self::Hours4,
            "6h" => Self::Hours6,
            "12h" => Self::Hours12,
            "daily" => Self::Daily,
            "weekly" => Self::Weekly,
            "manual" => Self::Manual,
            _ => Self::default(),
        }
    }

    /// Backward-compatible alias for [`Self::parse_schedule`]; kept because external
    /// callers (e.g. `sankasi-store` tests) still reference this name.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(value: &str) -> Self {
        Self::parse_schedule(value)
    }

    /// The choices Settings offers (BL3466).
    pub const OFFERED: [Schedule; 5] = [Schedule::Hours4, Schedule::Hours6, Schedule::Hours12, Schedule::Daily, Schedule::Manual];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Hours4 => "Every 4 hours",
            Self::Hours6 => "Every 6 hours",
            Self::Hours12 => "Every 12 hours",
            Self::Daily => "Daily",
            Self::Weekly => "Weekly",
            Self::Manual => "Manual",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Hours4 => "4h",
            Self::Hours6 => "6h",
            Self::Hours12 => "12h",
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Manual => "manual",
        }
    }

    /// The least time between two background checks; None for manual (the background check never runs by itself).
    pub fn interval_secs(self) -> Option<u64> {
        match self {
            Schedule::Hours4 => Some(4 * 3600),
            Schedule::Hours6 => Some(6 * 3600),
            Schedule::Hours12 => Some(12 * 3600),
            Schedule::Daily => Some(24 * 3600),
            Schedule::Weekly => Some(7 * 24 * 3600),
            Schedule::Manual => None,
        }
    }
}

/// Whether a background check is due at `now` (epoch s) when the last one was at `last`: the schedule's interval has passed (a little
/// less than a day counts, so a timer that fires every 24 h is never skipped for being a few seconds early).
pub fn check_due(schedule: Schedule, last: Option<u64>, now: u64) -> bool {
    let Some(interval) = schedule.interval_secs() else { return false };
    match last {
        None => true,
        Some(l) => now.saturating_sub(l) + 600 >= interval,
    }
}

/// Whether a background check should run right now, considering schedule,
/// metered-connection policy and the --force flag. Returns false when the
/// connection is metered and the user has not opted in, unless forced.
pub fn check_allowed(schedule: Schedule, last: Option<u64>, now: u64, metered: bool, metered_allowed: bool, force: bool) -> bool {
    check_allowed_on(schedule, last, now, metered, metered_allowed, true, force)
}

/// BL3466: [`check_allowed`] that also holds the check back on battery. The next timer tick after the plug goes back in runs it, because the
/// interval has long passed by then (nothing is recorded for a deferred check).
pub fn check_allowed_on(schedule: Schedule, last: Option<u64>, now: u64, metered: bool, metered_allowed: bool, on_ac: bool, force: bool) -> bool {
    if force { return true; }
    if !on_ac { return false; }
    if metered && !metered_allowed { return false; }
    check_due(schedule, last, now)
}

#[cfg(test)]
mod bl3428_tests;

#[cfg(test)]
mod bl3466_tests;

#[cfg(test)]
mod bl3468_tests;

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "Listing...
libssl3t64/trixie-security,now 3.5.1-1+deb13u1 amd64 [upgradable from: 3.5.0-1]
firefox-esr/stable-updates 140.4.0esr-1 amd64 [upgradable from: 140.3.0esr-1]
sankasi-files/sankasi 1.4.3 amd64 [upgradable from: 1.4.2]
sankasi-agent/stable 0.9.1 all [upgradable from: 0.9.0]
";

    #[test]
    fn apt_list_is_parsed_with_suites_and_versions() {
        let v = parse_upgradable(LIST);
        assert_eq!(v.len(), 4);
        assert_eq!(v[0].package, "libssl3t64");
        assert_eq!(v[0].suites, vec!["trixie-security".to_string(), "now".to_string()]);
        assert_eq!((v[1].new_version.as_str(), v[1].old_version.as_str()), ("140.4.0esr-1", "140.3.0esr-1"));
    }

    #[test]
    fn updates_are_grouped_security_first_then_sankasi_then_apps() {
        let v = parse_upgradable(LIST);
        let g: Vec<UpdateGroup> = v.iter().map(|u| classify(&u.package, &u.suites)).collect();
        assert_eq!(g, vec![UpdateGroup::Security, UpdateGroup::Apps, UpdateGroup::SankasiOs, UpdateGroup::SankasiOs]);
        // a Sankasi package that is also in a security suite is a security update
        assert_eq!(classify("sankasi-files", &["sankasi-security".to_string()]), UpdateGroup::Security);
        assert_eq!(UpdateGroup::ALL.map(|g| g.label()), ["Sankasi OS updates", "Apps", "Security"]);
    }

    #[test]
    fn sizes_come_from_apt_cache_show() {
        let out = "Package: firefox-esr\nVersion: 140.4.0esr-1\nInstalled-Size: 258000\nSize: 70000000\nDescription: x\n\nPackage: kalk\nInstalled-Size: 862\nSize: 163000\n";
        let m = parse_package_sizes(out);
        assert_eq!(m["firefox-esr"], (70_000_000, 258_000 * 1024));
        assert_eq!(m["kalk"], (163_000, 862 * 1024));
    }

    #[test]
    fn whats_new_is_the_changes_since_the_installed_version() {
        let cl = "pkg (1.3) stable; urgency=medium\n\n  * Fix the crash on start\n  * Faster search\n\n -- A <a@x>  Mon, 01 Jan 2026 00:00:00 +0000\n\npkg (1.2) stable; urgency=low\n\n  * Older change\n\n -- A <a@x>  Mon, 01 Dec 2025 00:00:00 +0000\n\npkg (1.1) stable; urgency=low\n\n  * Oldest change\n\n -- A <a@x>  Mon, 01 Nov 2025 00:00:00 +0000\n";
        assert_eq!(changelog_since(cl, "1.2", 10), vec!["Fix the crash on start".to_string(), "Faster search".to_string()]);
        assert_eq!(changelog_since(cl, "1.1", 10).len(), 3, "two releases newer than 1.1");
        assert_eq!(changelog_since(cl, "", 10), vec!["Fix the crash on start".to_string(), "Faster search".to_string()], "newest release only");
        assert_eq!(changelog_since(cl, "1.1", 2).len(), 2, "capped");
        assert!(changelog_since("not a changelog", "1.0", 5).is_empty());
    }

    #[test]
    fn reboot_required_reads_the_flag_and_the_package_list() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(reboot_required_in(d.path()), None);
        std::fs::write(d.path().join("reboot-required"), "*** System restart required ***\n").unwrap();
        assert_eq!(reboot_required_in(d.path()), Some(vec![]));
        std::fs::write(d.path().join("reboot-required.pkgs"), "linux-image-6.12\nlibc6\nlibc6\n").unwrap();
        assert_eq!(reboot_required_in(d.path()), Some(vec!["libc6".to_string(), "linux-image-6.12".to_string()]));
    }

    #[test]
    fn counts_split_out_the_security_updates() {
        assert_eq!(counts(&[(UpdateGroup::Apps, 1), (UpdateGroup::Security, 2), (UpdateGroup::Security, 3)]), (3, 2));
        assert_eq!(format_total(0), "");
        assert!(format_total(2_500_000).contains("MB"));
    }

    #[test]
    fn timestamps_are_exact_dates() {
        assert_eq!(format_timestamp(0), "1970-01-01 00:00");
        assert_eq!(format_timestamp(1_795_000_000), "2026-11-18 11:06");
        assert_eq!(format_timestamp(1_709_251_199), "2024-02-29 23:59", "leap day");
    }

    #[test]
    fn summary_and_notification_text_lead_with_security() {
        let item = |g, dl| UpdateItem { package: "p".into(), old_version: "1".into(), new_version: "2".into(), group: g, download_bytes: dl, installed_bytes: 0 };
        let items = vec![item(UpdateGroup::Security, 1_000_000), item(UpdateGroup::SankasiOs, 2_000_000), item(UpdateGroup::Apps, 3_000_000), item(UpdateGroup::Apps, 0)];
        let s = Summary::of(&items, false);
        assert_eq!((s.total, s.security, s.sankasi, s.apps, s.download_bytes), (4, 1, 1, 2, 6_000_000));
        let (t, b) = notification_text(&s).unwrap();
        assert_eq!(t, "1 security update available");
        assert!(b.contains("4 updates in total") && b.contains("1 for Sankasi OS") && b.contains("6.0 MB"), "{b}");
        let (t2, _) = notification_text(&Summary { total: 3, ..Default::default() }).unwrap();
        assert_eq!(t2, "3 updates available");
        assert_eq!(notification_text(&Summary::default()), None, "nothing to say");
        assert_eq!(notification_text(&Summary { reboot_required: true, ..Default::default() }).unwrap().0, "Restart required");
    }

    #[test]
    fn the_status_file_round_trips_its_counts_and_escapes_text() {
        let items = vec![UpdateItem { package: "lib\"x".into(), old_version: "1:2~3".into(), new_version: "1:2~4".into(), group: UpdateGroup::Security, download_bytes: 5, installed_bytes: 9 }];
        let s = Summary::of(&items, true);
        let j = status_json(&s, &items, 1_795_000_000, 7);
        assert!(j.contains("\"total\":1") && j.contains("\"security\":1") && j.contains("\"reboot_required\":true") && j.contains("\"checked_at\":1795000000"), "{j}");
        assert!(j.contains("lib\\\"x"), "quote escaped: {j}");
        assert_eq!(notified_total_in(&j), 7);
        assert_eq!(notified_total_in("{}"), 0);
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a/b/updates.json");
        write_status(&p, &j).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), j);
        assert!(!p.with_extension("json.tmp").exists(), "no temp file left");
    }

    #[test]
    fn the_schedule_decides_when_a_background_check_is_due() {
        assert_eq!(Schedule::from_config("{\"schedule\":\"weekly\"}\n"), Schedule::Weekly);
        assert_eq!(Schedule::from_config("{\"schedule\": \"manual\"}"), Schedule::Manual);
        assert_eq!(Schedule::from_config(""), Schedule::Hours6, "BL3466: every 6 hours is the default");
        let day = 24 * 3600;
        assert!(check_due(Schedule::Daily, None, 1000), "never checked: due");
        assert!(!check_due(Schedule::Daily, Some(1000), 1000 + 3 * 3600), "3 h later: not due");
        assert!(check_due(Schedule::Daily, Some(1000), 1000 + day), "a day later");
        assert!(check_due(Schedule::Daily, Some(1000), 1000 + day - 300), "a timer a few minutes early still runs");
        assert!(!check_due(Schedule::Weekly, Some(1000), 1000 + 3 * day), "weekly: 3 days is too soon");
        assert!(check_due(Schedule::Weekly, Some(1000), 1000 + 7 * day));
        assert!(!check_due(Schedule::Manual, None, 1000), "manual never runs by itself");
    }
}

#[cfg(test)]
mod bl2561_tests;
#[cfg(test)]
mod bl3171_tests;

#[cfg(test)]
mod bl3340_tests;

#[cfg(test)]
mod bl5114_tests {
    use super::*;

    /// BL5114 (loop24/store-update-time-zone, glass review 2026-12-09-1901): the Store's
    /// update stamps render in the configured local zone with relative wording — a UTC
    /// epoch inside today's local date reads "today at h:MM AM/PM", the previous local
    /// day reads "yesterday at …", an older one renders the absolute local date; and
    /// format_timestamp_local honours localtime_r (differs from fixed UTC when the zone
    /// offset is non-zero).
    #[test]
    fn bl5114_updated_stamps_use_the_local_zone_with_relative_wording() {
        let now: u64 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let today = describe_updated_local(now - 3_600, now);
        assert!(today.starts_with("today at "), "an hour ago is today: {today}");
        let clock = today.trim_start_matches("today at ");
        assert!(clock.ends_with(" AM") || clock.ends_with(" PM"), "12-hour clock with AM/PM: {clock}");
        assert!(clock.contains(':'), "minutes shown: {clock}");
        let yesterday = describe_updated_local(now - 86_400 - 3_600, now);
        assert!(yesterday.starts_with("yesterday at "), "25 hours ago is yesterday: {yesterday}");
        let older = describe_updated_local(now - 40 * 86_400, now);
        assert!(!older.contains("today") && !older.contains("yesterday"), "40 days ago is a date: {older}");
        assert_eq!(older.len(), 10, "older stamps are the local YYYY-MM-DD date: {older}");
        // the local formatter agrees with localtime_r, not the fixed-UTC one, whenever the
        // host zone has an offset; with a zero offset both must agree
        let utc = format_timestamp(now);
        let local = format_timestamp_local(now);
        let offset_nonzero = {
            let t = now as libc::time_t;
            let mut tm: libc::tm = unsafe { std::mem::zeroed() };
            let ok = unsafe { libc::localtime_r(&t, &mut tm) };
            ok.is_null() || tm.tm_gmtoff != 0
        };
        if offset_nonzero {
            assert_ne!(local, utc, "a zoned host must render local civil time, not UTC: {local} vs {utc}");
        } else {
            assert_eq!(local, utc, "UTC hosts render the same civil time either way");
        }
    }
}
