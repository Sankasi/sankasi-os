//! BL3428: an interrupted update rolls back. Every dpkg run (apt, PackageKit and the Store all end in one) is bracketed by apt's
//! `DPkg::Pre-Invoke` and `DPkg::Post-Invoke` hooks, which call `sankasi-update-txn begin` and `finish`:
//!
//! * `begin` takes read-only btrfs snapshots of `@` and `@var` into `/.snapshots/<id>/` (when the root is btrfs and `/.snapshots` is its own
//!   subvolume), notes whether `dpkg --audit` was clean, and writes the journal `/var/lib/sankasi-updates/in-progress`.
//! * `finish` removes the journal when the run ended cleanly. If it left packages half-configured (`dpkg --audit` is not clean although it
//!   was before) the journal stays, marked `failed`.
//!
//! A process killed or a power cut in the middle of unpacking never reaches `finish`, so the journal is still there at the next boot. On btrfs the
//! initramfs (`image/libexec/sankasi-update-rollback`, run from a local-premount script before `@` is mounted) swaps the snapshots back in
//! place of `@` and `@var` and writes the rollback notice; `sankasi-update-txn recover` (a boot service) covers what the initramfs could not
//! (no snapshot, ext4): `dpkg --configure -a`, an audit, and the same notice. The update checker shows the notice once at login.
//!
//! The journal and the notice are `key=value` lines so that the initramfs shell script reads them as easily as this module does.

use std::path::{Path, PathBuf};

/// Where the journal and the notice live (`SANKASI_UPDATE_STATE_DIR` overrides it, for tests).
pub fn state_dir() -> PathBuf {
    std::env::var_os("SANKASI_UPDATE_STATE_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/var/lib/sankasi-updates"))
}

pub fn journal_path(dir: &Path) -> PathBuf {
    dir.join("in-progress")
}

pub fn notice_path(dir: &Path) -> PathBuf {
    dir.join("rollback-notice")
}

/// Snapshots kept after a clean update (the one just taken and the one before it).
pub const KEEP_SNAPSHOTS: usize = 2;

/// What an update in progress leaves on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Journal {
    pub id: String,
    pub started_at: u64,
    /// the snapshot directory name under `/.snapshots`; empty when none could be taken (ext4, no `/.snapshots`)
    pub snapshot: String,
    /// `dpkg --audit` was clean when the update began
    pub audit_clean_before: bool,
    /// the run ended but left packages half-configured
    pub failed: bool,
    /// why it failed, when that is known (BL3429: the disk was full)
    pub reason: Option<Reason>,
}

impl Journal {
    pub fn to_text(&self) -> String {
        format!(
            "id={}\nstarted_at={}\nsnapshot={}\naudit_clean_before={}\nfailed={}\nreason={}\n",
            self.id, self.started_at, self.snapshot, u8::from(self.audit_clean_before), u8::from(self.failed), self.reason.map_or("", Reason::as_str)
        )
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).map(str::trim);
        Some(Journal {
            id: get("id")?.to_string(),
            started_at: get("started_at")?.parse().ok()?,
            snapshot: get("snapshot").unwrap_or("").to_string(),
            audit_clean_before: get("audit_clean_before") == Some("1"),
            failed: get("failed") == Some("1"),
            reason: get("reason").filter(|r| !r.is_empty()).map(Reason::parse),
        })
    }
}

/// Why the system went back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// the update process died or the power went before it finished
    Interrupted,
    /// the update finished but left packages half-configured
    Failed,
    /// BL3429: the disk filled while packages were unpacked
    DiskFull,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Interrupted => "interrupted",
            Reason::Failed => "failed",
            Reason::DiskFull => "disk_full",
        }
    }
    pub fn parse(s: &str) -> Reason {
        match s {
            "failed" => Reason::Failed,
            "disk_full" => Reason::DiskFull,
            _ => Reason::Interrupted,
        }
    }
}

/// How the previous state came back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restored {
    /// `@` and `@var` were put back from the pre-update snapshot
    Snapshot,
    /// packages were finished or removed with `dpkg --configure -a`, and dpkg is clean
    Dpkg,
    /// nothing could be done automatically: dpkg still reports problems
    NeedsAttention,
}

impl Restored {
    pub fn as_str(self) -> &'static str {
        match self {
            Restored::Snapshot => "snapshot",
            Restored::Dpkg => "dpkg",
            Restored::NeedsAttention => "attention",
        }
    }
    pub fn parse(s: &str) -> Restored {
        match s {
            "snapshot" => Restored::Snapshot,
            "dpkg" => Restored::Dpkg,
            _ => Restored::NeedsAttention,
        }
    }
}

/// The note the next login shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub id: String,
    pub at: u64,
    pub reason: Reason,
    pub restored: Restored,
}

impl Notice {
    pub fn to_text(&self) -> String {
        format!("id={}\nat={}\nreason={}\nrestored={}\n", self.id, self.at, self.reason.as_str(), self.restored.as_str())
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).map(str::trim);
        Some(Notice {
            id: get("id")?.to_string(),
            at: get("at")?.parse().ok()?,
            reason: Reason::parse(get("reason").unwrap_or("")),
            restored: Restored::parse(get("restored").unwrap_or("")),
        })
    }

    /// The notification: what happened, why, and what to do. (summary, body)
    pub fn text(&self) -> (String, String) {
        let why = match self.reason {
            Reason::Interrupted => "An update was interrupted before it finished.",
            Reason::Failed => "An update did not finish cleanly.",
            Reason::DiskFull => "An update ran out of disk space.",
        };
        match self.restored {
            Restored::Snapshot => (
                "Update rolled back".to_string(),
                format!("{why} Sankasi OS went back to how it was before the update, and nothing was lost. Try the update again from the Store."),
            ),
            Restored::Dpkg => (
                "Update rolled back".to_string(),
                format!("{why} The unfinished package changes were cleaned up and the system is as it was. Try the update again from the Store."),
            ),
            Restored::NeedsAttention => (
                "Update needs attention".to_string(),
                format!("{why} Some packages could not be put right automatically. Restart and try the update again; if this shows again, open the Store's Updates tab."),
            ),
        }
    }
}

/// Everything the transaction does outside the state directory, so tests (and the real binary) use the same code.
pub trait Host {
    /// the root is btrfs and `/.snapshots` is a place to put snapshots
    fn can_snapshot(&self) -> bool;
    /// read-only snapshots of `@` and (when separate) `@var` as `/.snapshots/<id>/@` and `/.snapshots/<id>/@var`
    fn snapshot(&self, id: &str) -> Result<(), String>;
    /// delete all but the newest `keep` pre-update snapshots
    fn prune(&self, keep: usize);
    /// the output of `dpkg --audit`; empty when dpkg is clean
    fn dpkg_audit(&self) -> Result<String, String>;
    /// `dpkg --configure -a`
    fn dpkg_configure_all(&self) -> Result<(), String>;
    /// BL3429: `/` or `/var` is so full that an update cannot unpack (FULL_PERCENT used or more)
    fn disk_nearly_full(&self) -> bool;
}

/// BL3429: this much of a disk used (percent) stops an update.
pub const FULL_PERCENT: u8 = 99;

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)?;
    if let Some(dir) = path.parent() {
        if let Ok(d) = std::fs::File::open(dir) {
            let _ = d.sync_all();
        }
    }
    Ok(())
}

pub fn read_journal(dir: &Path) -> Option<Journal> {
    Journal::from_text(&std::fs::read_to_string(journal_path(dir)).ok()?)
}

pub fn read_notice(dir: &Path) -> Option<Notice> {
    Notice::from_text(&std::fs::read_to_string(notice_path(dir)).ok()?)
}

fn audit_is_clean(host: &dyn Host) -> bool {
    host.dpkg_audit().map(|o| o.trim().is_empty()).unwrap_or(false)
}

/// Start of a dpkg run. A journal that is already there (apt calls dpkg more than once) is kept as it is. When the snapshot cannot be
/// taken the update goes on without one: the journal then has no snapshot and recovery falls back to `dpkg --configure -a`.
pub fn begin(dir: &Path, host: &dyn Host, now: u64) -> std::io::Result<Journal> {
    if let Some(j) = read_journal(dir) {
        return Ok(j);
    }
    let id = format!("pre-update-{now}");
    let snapshot = if host.can_snapshot() && host.snapshot(&id).is_ok() { id.clone() } else { String::new() };
    let j = Journal { id, started_at: now, snapshot, audit_clean_before: audit_is_clean(host), failed: false, reason: None };
    write_atomic(&journal_path(dir), &j.to_text())?;
    Ok(j)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Finished {
    /// no update was in progress
    NoJournal,
    /// the run ended cleanly: journal removed, old snapshots pruned
    Completed,
    /// the run left packages half-configured: the journal stays (marked failed) so that the next boot rolls back
    Kept,
}

/// End of a dpkg run (it ran to its end, with or without errors).
pub fn finish(dir: &Path, host: &dyn Host) -> std::io::Result<Finished> {
    let Some(mut j) = read_journal(dir) else { return Ok(Finished::NoJournal) };
    if j.audit_clean_before && !audit_is_clean(host) {
        j.failed = true;
        // BL3429: a disk at FULL_PERCENT is why: the Store says so and offers to free space or roll back
        if host.disk_nearly_full() {
            j.reason = Some(Reason::DiskFull);
        }
        write_atomic(&journal_path(dir), &j.to_text())?;
        return Ok(Finished::Kept);
    }
    std::fs::remove_file(journal_path(dir))?;
    host.prune(KEEP_SNAPSHOTS);
    Ok(Finished::Completed)
}

/// Boot, after the initramfs: an update that was interrupted and could not be put back from a snapshot is put right with dpkg. Returns the
/// notice written (or the one the initramfs wrote, which is left for the login to show).
pub fn recover(dir: &Path, host: &dyn Host, now: u64) -> std::io::Result<Option<Notice>> {
    let Some(j) = read_journal(dir) else { return Ok(read_notice(dir)) };
    let configured = host.dpkg_configure_all().is_ok();
    let clean = configured && audit_is_clean(host);
    let notice = Notice {
        id: j.id.clone(),
        at: now,
        reason: j.reason.unwrap_or(if j.failed { Reason::Failed } else { Reason::Interrupted }),
        restored: if clean { Restored::Dpkg } else { Restored::NeedsAttention },
    };
    write_atomic(&notice_path(dir), &notice.to_text())?;
    std::fs::remove_file(journal_path(dir))?;
    Ok(Some(notice))
}

/// BL3429: Roll back: the update that stopped is marked failed so that the next boot puts the pre-update snapshots back. Err when no update is
/// in progress (it stopped before it changed anything, or it already finished). Ok(true) when a snapshot will be restored, Ok(false) when only
/// dpkg can be put right (no snapshot).
pub fn request_rollback(dir: &Path) -> Result<bool, String> {
    let mut j = read_journal(dir).ok_or_else(|| "There is no update to roll back.".to_string())?;
    j.failed = true;
    write_atomic(&journal_path(dir), &j.to_text()).map_err(|e| e.to_string())?;
    Ok(!j.snapshot.is_empty())
}

/// `df -P` for one path: (percent used, bytes available).
pub fn parse_df(out: &str) -> Option<(u8, u64)> {
    let line = out.lines().nth(1)?;
    let f: Vec<&str> = line.split_whitespace().collect();
    let used = f.get(4)?.trim_end_matches('%').parse().ok()?;
    let avail_kib: u64 = f.get(3)?.parse().ok()?;
    Some((used, avail_kib.saturating_mul(1024)))
}

fn df(path: &str) -> Option<(u8, u64)> {
    parse_df(&run("df", &["-P", path]).ok()?)
}

/// Percent of `path`'s file system in use.
pub fn used_percent(path: &str) -> Option<u8> {
    df(path).map(|d| d.0)
}

/// Bytes free on `path`'s file system.
pub fn available_bytes(path: &str) -> Option<u64> {
    df(path).map(|d| d.1)
}

/// The notice not yet shown to this person: the marker file keeps the id of the last one shown.
pub fn unseen_notice(dir: &Path, shown_marker: &Path) -> Option<Notice> {
    let n = read_notice(dir)?;
    let seen = std::fs::read_to_string(shown_marker).unwrap_or_default();
    (seen.trim() != format!("{}@{}", n.id, n.at)).then_some(n)
}

pub fn mark_seen(shown_marker: &Path, n: &Notice) -> std::io::Result<()> {
    write_atomic(shown_marker, &format!("{}@{}\n", n.id, n.at))
}

/// At login: post the rollback note once. `post` gets (summary, body); the note counts as shown only when it was posted, so a login without a
/// notification service shows it at the next one. True when it was shown.
pub fn show_unseen(dir: &Path, shown_marker: &Path, post: impl FnOnce(&str, &str) -> Result<(), String>) -> bool {
    let Some(n) = unseen_notice(dir, shown_marker) else { return false };
    let (summary, body) = n.text();
    if post(&summary, &body).is_err() {
        return false;
    }
    let _ = mark_seen(shown_marker, &n);
    true
}

/// `~/.local/share/sankasi/rollback-notice-shown`
pub fn shown_marker_path() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join(".local/share/sankasi/rollback-notice-shown")
}

/// The real thing: btrfs, dpkg.
pub struct SystemHost {
    pub snapshots: PathBuf,
}

impl Default for SystemHost {
    fn default() -> Self {
        SystemHost { snapshots: PathBuf::from("/.snapshots") }
    }
}

fn run(prog: &str, args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new(prog)
        .args(args)
        .env("DEBIAN_FRONTEND", "noninteractive")
        .output()
        .map_err(|e| format!("{prog}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!("{prog} {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// The mount table's file system type at `mnt`, if it is a mount point.
fn fstype_of(mounts: &str, mnt: &str) -> Option<String> {
    mounts.lines().filter_map(|l| {
        let mut f = l.split_whitespace();
        let (_dev, at, ty) = (f.next()?, f.next()?, f.next()?);
        (at == mnt).then(|| ty.to_string())
    }).next_back()
}

impl Host for SystemHost {
    fn can_snapshot(&self) -> bool {
        let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
        fstype_of(&mounts, "/").as_deref() == Some("btrfs") && fstype_of(&mounts, &self.snapshots.to_string_lossy()).as_deref() == Some("btrfs")
    }

    fn snapshot(&self, id: &str) -> Result<(), String> {
        let dir = self.snapshots.join(id);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
        let mut subs = vec![("/", "@")];
        if fstype_of(&mounts, "/var").as_deref() == Some("btrfs") {
            subs.push(("/var", "@var"));
        }
        for (src, name) in subs {
            let dst = dir.join(name);
            if let Err(e) = run("btrfs", &["subvolume", "snapshot", "-r", src, &dst.to_string_lossy()]) {
                self.remove(id);
                return Err(e);
            }
        }
        Ok(())
    }

    fn prune(&self, keep: usize) {
        let mut ids: Vec<String> = std::fs::read_dir(&self.snapshots)
            .map(|d| d.filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| n.starts_with("pre-update-")).collect())
            .unwrap_or_default();
        ids.sort_by_key(|n| n.trim_start_matches("pre-update-").parse::<u64>().unwrap_or(0));
        let drop = ids.len().saturating_sub(keep);
        for id in ids.into_iter().take(drop) {
            self.remove(&id);
        }
    }

    fn dpkg_audit(&self) -> Result<String, String> {
        run("dpkg", &["--audit"])
    }

    fn dpkg_configure_all(&self) -> Result<(), String> {
        run("dpkg", &["--configure", "-a"]).map(|_| ())
    }

    fn disk_nearly_full(&self) -> bool {
        ["/", "/var"].iter().filter_map(|p| used_percent(p)).any(|u| u >= FULL_PERCENT)
    }
}

impl SystemHost {
    fn remove(&self, id: &str) {
        let dir = self.snapshots.join(id);
        for name in ["@", "@var"] {
            let sub = dir.join(name);
            if sub.exists() {
                let _ = run("btrfs", &["subvolume", "delete", &sub.to_string_lossy()]);
            }
        }
        let _ = std::fs::remove_dir(&dir);
    }
}
