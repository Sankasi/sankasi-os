//! BL1846: Trash retention. The setting (Settings, Privacy & Security) is "Automatically delete items older than":
//! Never, 7, 30 (default) or 90 days, stored in ~/.config/sankasi/trash.json. It is enforced at login and then daily by the
//! user timer that runs `sankasi-files --purge-trash`, and by this module's `enforce`. An item's age is its
//! `DeletionDate` in the .trashinfo file; anything deleted less than 24 hours ago is never purged, whatever the rule says,
//! and an item whose date cannot be read is kept.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DAY: Duration = Duration::from_secs(24 * 3600);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retention {
    Never,
    Days(u32),
    /// BL2632: the Trash is emptied when the session ends (`sankasi-files --purge-trash --logout`), whatever the age.
    OnLogout,
}

impl Retention {
    /// BL2632 (spec section 2.3): Never. An OS never deletes the person's files by itself unless they chose it.
    pub const DEFAULT: Retention = Retention::Never;
    pub const STEPS: [Retention; 4] = [Retention::Never, Retention::Days(7), Retention::Days(30), Retention::Days(90)];
    /// BL2632: the choices of the auto-empty selector in the Files preferences: never, 7 days, 30 days, on logout.
    pub const FILES_STEPS: [Retention; 4] = [Retention::Never, Retention::Days(7), Retention::Days(30), Retention::OnLogout];

    pub fn from_days(days: u32) -> Retention {
        if days == 0 { Retention::Never } else { Retention::Days(days) }
    }

    pub fn days(self) -> u32 {
        match self {
            Retention::Never | Retention::OnLogout => 0,
            Retention::Days(d) => d,
        }
    }

    /// The oldest an item may be before it is purged; never less than 24 hours.
    pub fn threshold(self) -> Option<Duration> {
        match self {
            Retention::Never | Retention::OnLogout => None,
            Retention::Days(d) => Some((DAY * d).max(DAY)),
        }
    }

    /// What the Trash banner says about the active rule.
    pub fn note(self) -> String {
        match self {
            Retention::Never => "Items stay here until you empty the Trash".to_string(),
            Retention::OnLogout => "The Trash is emptied when you log out".to_string(),
            Retention::Days(d) => format!("Items are deleted automatically after {d} days"),
        }
    }
}

fn config_path() -> Option<PathBuf> {
    let home = crate::tenv::var("HOME").ok()?;
    Some(PathBuf::from(home).join(".config/sankasi/trash.json"))
}

/// The rule in effect: the saved one, else Never.
pub fn load() -> Retention {
    let v = config_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    if v.as_ref().and_then(|v| v["on_logout"].as_bool()) == Some(true) {
        return Retention::OnLogout;
    }
    let days = v.and_then(|v| v["retention_days"].as_u64());
    days.map(|d| Retention::from_days(d as u32)).unwrap_or(Retention::DEFAULT)
}

pub fn save(r: Retention) -> std::io::Result<()> {
    let Some(p) = config_path() else { return Ok(()) };
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Settings reads retention_days only; on_logout is Files'
    let mut v = serde_json::json!({ "retention_days": r.days() });
    if r == Retention::OnLogout {
        v["on_logout"] = serde_json::json!(true);
    }
    std::fs::write(p, v.to_string())
}

/// Seconds since the epoch of a `YYYY-MM-DDThh:mm:ss` local time (the .trashinfo DeletionDate).
pub fn parse_deletion_date(s: &str) -> Option<SystemTime> {
    let s = s.trim();
    let (date, time) = s.split_once('T')?;
    let d: Vec<i32> = date.split('-').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let t: Vec<i32> = time.split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    if d.len() != 3 || t.len() != 3 {
        return None;
    }
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = d[0] - 1900;
    tm.tm_mon = d[1] - 1;
    tm.tm_mday = d[2];
    tm.tm_hour = t[0];
    tm.tm_min = t[1];
    tm.tm_sec = t[2];
    tm.tm_isdst = -1;
    let secs = unsafe { libc::mktime(&mut tm) };
    (secs >= 0).then(|| UNIX_EPOCH + Duration::from_secs(secs as u64))
}

/// The local `YYYY-MM-DDThh:mm:ss` of a moment (what the Trash writes).
pub fn format_deletion_date(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map(|d| d.as_secs() as libc::time_t).unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&secs, &mut tm) };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct PurgeReport {
    /// Names (as in files/) that were deleted.
    pub purged: Vec<String>,
    /// Items kept because they are too young, undated, or inside the rule.
    pub kept: usize,
}

/// Delete what is older than `rule` in the Trash at `base` (the folder holding files/ and info/), judged at `now`.
pub fn purge(base: &Path, rule: Retention, now: SystemTime) -> PurgeReport {
    let mut report = PurgeReport::default();
    let Some(limit) = rule.threshold() else {
        report.kept = std::fs::read_dir(base.join("files")).map(|d| d.flatten().count()).unwrap_or(0);
        return report;
    };
    let Ok(rd) = std::fs::read_dir(base.join("files")) else { return report };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let info = base.join("info").join(format!("{name}.trashinfo"));
        let age = std::fs::read_to_string(&info)
            .ok()
            .and_then(|t| t.lines().find_map(|l| l.strip_prefix("DeletionDate=").map(str::to_string)))
            .and_then(|d| parse_deletion_date(&d))
            .and_then(|deleted| now.duration_since(deleted).ok());
        match age {
            Some(a) if a > limit && a >= DAY => {
                if crate::safefs::remove_path(&e.path()).is_ok() {
                    let _ = std::fs::remove_file(&info);
                    report.purged.push(name);
                } else {
                    report.kept += 1;
                }
            }
            _ => report.kept += 1,
        }
    }
    report
}

/// BL2632: empty the Trash at `base` completely (the on-logout rule).
pub fn purge_all(base: &Path) -> PurgeReport {
    let mut report = PurgeReport::default();
    let Ok(rd) = std::fs::read_dir(base.join("files")) else { return report };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let info = base.join("info").join(format!("{name}.trashinfo"));
        if crate::safefs::remove_path(&e.path()).is_ok() {
            let _ = std::fs::remove_file(&info);
            report.purged.push(name);
        } else {
            report.kept += 1;
        }
    }
    report
}

/// BL2632: what the Trash view shows of one trashed item: where it came from (the tooltip), when it was deleted, how big it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashRow {
    pub name: String,
    pub trash_path: PathBuf,
    pub original: PathBuf,
    pub deleted: Option<SystemTime>,
    pub bytes: u64,
    pub is_dir: bool,
}

impl TrashRow {
    /// The hover tooltip of the row: the original path.
    pub fn tooltip(&self) -> String {
        self.original.display().to_string()
    }

    /// The deletion time as ISO 8601 ("2026-11-29T10:15:00"), as the .trashinfo records it.
    pub fn deleted_label(&self) -> String {
        self.deleted.map(format_deletion_date).unwrap_or_default()
    }
}

fn tree_size(p: &Path) -> u64 {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| tree_size(&e.path())).sum()).unwrap_or(0),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

/// The items of the Trash at `base`, newest deletion first.
pub fn rows(base: &Path) -> Vec<TrashRow> {
    let Ok(rd) = std::fs::read_dir(base.join("files")) else { return Vec::new() };
    let mut out: Vec<TrashRow> = rd
        .flatten()
        .map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let info = base.join("info").join(format!("{name}.trashinfo"));
            let deleted = std::fs::read_to_string(&info).ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("DeletionDate=").map(str::to_string))).and_then(|d| parse_deletion_date(&d));
            let original = crate::model::parse_trashinfo_original_path_testable(&info).unwrap_or_else(|| PathBuf::from(&name));
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            TrashRow { name, trash_path: e.path(), original, deleted, bytes: tree_size(&e.path()), is_dir }
        })
        .collect();
    out.sort_by(|a, b| b.deleted.cmp(&a.deleted).then(a.name.cmp(&b.name)));
    out
}

/// BL2632: `sankasi-files --purge-trash --logout`: at the end of the session, empty the Trash when that is the rule.
pub fn run_cli_logout() -> i32 {
    if load() == Retention::OnLogout {
        let r = purge_all(&crate::model::trash_base());
        println!("trash: emptied at logout, {} item(s)", r.purged.len());
    }
    0
}

/// The login and daily job: purge the real Trash by the saved rule.
pub fn enforce(now: SystemTime) -> PurgeReport {
    purge(&crate::model::trash_base(), load(), now)
}

/// `sankasi-files --purge-trash`: run the job once and exit.
pub fn run_cli() -> i32 {
    let r = enforce(SystemTime::now());
    println!("trash: purged {} item(s), kept {}", r.purged.len(), r.kept);
    0
}
