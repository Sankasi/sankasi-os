//! BL1615: earlier versions of a file. Local snapshots (Btrfs `.snapshots`, ZFS `.zfs/snapshot`) are read when the volume
//! has them; provider versions are offered only where the provider's API says it supports them. Versions are compared
//! by name, size, modified time, checksum and a text preview, and restored into a clear destination with a collision
//! preview. A volume without versions says so and never offers Restore.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::ops::{ConflictChoice, ConflictPolicy, FileOperation, OpKind};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A snapshot on the local Btrfs or ZFS volume.
    LocalSnapshot,
    /// A version kept by a cloud or network provider.
    Provider,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SnapshotKind {
    Btrfs,
    Zfs,
}

#[derive(Clone, Debug)]
pub struct Version {
    pub source: Source,
    /// "Snapshot 3", or the provider's own label.
    pub label: String,
    /// Where the old copy can be read from.
    pub path: PathBuf,
    pub size: u64,
    pub modified: SystemTime,
}

/// A snapshot directory on a volume and the tree it holds.
#[derive(Clone, Debug)]
pub struct SnapshotDir {
    pub kind: SnapshotKind,
    pub name: String,
    pub root: PathBuf,
}

/// The snapshots a volume has, found by their directories under `volume_root`.
pub fn snapshots(volume_root: &Path) -> Vec<SnapshotDir> {
    let mut out = Vec::new();
    // Btrfs (snapper layout .snapshots/<n>/snapshot, or plain .snapshots/<name>)
    if let Ok(rd) = std::fs::read_dir(volume_root.join(".snapshots")) {
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let inner = p.join("snapshot");
            let root = if inner.is_dir() { inner } else { p.clone() };
            out.push(SnapshotDir { kind: SnapshotKind::Btrfs, name: e.file_name().to_string_lossy().to_string(), root });
        }
    }
    // ZFS
    if let Ok(rd) = std::fs::read_dir(volume_root.join(".zfs").join("snapshot")) {
        for e in rd.flatten() {
            if e.path().is_dir() {
                out.push(SnapshotDir { kind: SnapshotKind::Zfs, name: e.file_name().to_string_lossy().to_string(), root: e.path() });
            }
        }
    }
    out.sort_by(|a, b| natural(&a.name).cmp(&natural(&b.name)));
    out
}

fn natural(s: &str) -> (u64, String) {
    (s.parse::<u64>().unwrap_or(u64::MAX), s.to_string())
}

/// A provider (cloud drive, network share) that may keep versions. Only a provider that says it supports them is asked.
pub trait VersionProvider {
    fn supports_versions(&self) -> bool;
    fn versions(&self, path: &Path) -> Vec<Version>;
}

/// The result of looking for versions of one file.
#[derive(Clone, Debug)]
pub struct VersionList {
    pub file: PathBuf,
    pub versions: Vec<Version>,
    pub snapshot_count: usize,
}

impl VersionList {
    pub fn can_restore(&self) -> bool {
        !self.versions.is_empty()
    }
    /// The line under the list: how many, or plainly that there are none.
    pub fn message(&self) -> String {
        if self.versions.is_empty() {
            "no versions available".to_string()
        } else if self.versions.len() == 1 {
            "1 version available".to_string()
        } else {
            format!("{} versions available", self.versions.len())
        }
    }
}

/// Find earlier versions of `file`, which lives under `volume_root`. Newest first.
pub fn list_versions(file: &Path, volume_root: &Path, provider: Option<&dyn VersionProvider>) -> VersionList {
    let rel = file.strip_prefix(volume_root).unwrap_or(file);
    let snaps = snapshots(volume_root);
    let mut versions = Vec::new();
    for s in &snaps {
        let p = s.root.join(rel);
        if let Ok(m) = std::fs::metadata(&p) {
            if m.is_file() {
                versions.push(Version { source: Source::LocalSnapshot, label: format!("Snapshot {}", s.name), path: p, size: m.len(), modified: m.modified().unwrap_or(SystemTime::UNIX_EPOCH) });
            }
        }
    }
    if let Some(p) = provider {
        if p.supports_versions() {
            versions.extend(p.versions(file));
        }
    }
    versions.sort_by(|a, b| b.modified.cmp(&a.modified));
    VersionList { file: file.to_path_buf(), versions, snapshot_count: snaps.len() }
}

/// How an old version differs from the current file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comparison {
    pub same_name: bool,
    pub size_delta: i64,
    /// Positive when the old version is newer than the current file.
    pub modified_delta_secs: i64,
    pub same_checksum: bool,
    /// First lines of the old version when it is text.
    pub preview: Option<String>,
}

fn secs(t: SystemTime) -> i64 {
    match t.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    }
}

fn sha(p: &Path) -> std::io::Result<String> {
    let (c, n) = (std::sync::atomic::AtomicBool::new(false), std::sync::atomic::AtomicU64::new(0));
    Ok(crate::checksum::hash_file(p, crate::checksum::Algo::Sha256, &c, &n)?.unwrap_or_default())
}

pub fn compare(current: &Path, v: &Version) -> std::io::Result<Comparison> {
    let cm = std::fs::metadata(current)?;
    let preview = std::fs::read(&v.path).ok().and_then(|b| {
        let head = &b[..b.len().min(256)];
        std::str::from_utf8(head).ok().map(|s| s.lines().take(3).collect::<Vec<_>>().join("\n"))
    });
    Ok(Comparison {
        same_name: current.file_name() == v.path.file_name(),
        size_delta: v.size as i64 - cm.len() as i64,
        modified_delta_secs: secs(v.modified) - secs(cm.modified().unwrap_or(SystemTime::UNIX_EPOCH)),
        same_checksum: sha(current)? == sha(&v.path)?,
        preview,
    })
}

/// What a restore would collide with, shown before anything is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollisionPreview {
    pub existing: PathBuf,
    pub existing_size: u64,
    pub incoming_size: u64,
    pub choices: Vec<ConflictChoice>,
}

#[derive(Clone, Debug)]
pub struct RestorePlan {
    pub version: Version,
    /// The folder the restored file goes into.
    pub dest_dir: PathBuf,
    pub dest: PathBuf,
    pub collision: Option<CollisionPreview>,
}

impl RestorePlan {
    /// "Restore Snapshot 3 of doc.txt into /data (a file with this name is already there)".
    pub fn destination_text(&self) -> String {
        let name = self.dest.file_name().unwrap_or_default().to_string_lossy();
        format!(
            "Restore {} of {} into {}{}",
            self.version.label,
            name,
            self.dest_dir.display(),
            if self.collision.is_some() { " (a file with this name is already there)" } else { "" }
        )
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum RestoreError {
    /// The volume has no versions: Restore is never offered.
    NoVersions,
    /// The destination name is taken: show the collision preview and ask.
    NeedsDecision(CollisionPreview),
    Failed(String),
}

pub fn plan_restore(list: &VersionList, index: usize, dest_dir: &Path) -> Result<RestorePlan, RestoreError> {
    if !list.can_restore() {
        return Err(RestoreError::NoVersions);
    }
    let version = list.versions.get(index).cloned().ok_or(RestoreError::NoVersions)?;
    let dest = dest_dir.join(version.path.file_name().unwrap_or_default());
    let collision = std::fs::symlink_metadata(&dest).ok().map(|m| CollisionPreview {
        existing: dest.clone(),
        existing_size: m.len(),
        incoming_size: version.size,
        choices: vec![ConflictChoice::KeepBoth, ConflictChoice::Skip, ConflictChoice::Replace, ConflictChoice::Compare],
    });
    Ok(RestorePlan { version, dest_dir: dest_dir.to_path_buf(), dest, collision })
}

/// Restore. When the name is taken and no `choice` was made, nothing is written and the collision preview comes back.
/// Replace is the only choice that overwrites, and says so: no snapshot of the replaced file is kept by this step.
pub fn restore(plan: &RestorePlan, choice: Option<ConflictChoice>) -> Result<PathBuf, RestoreError> {
    if let Some(c) = &plan.collision {
        let Some(choice) = choice else { return Err(RestoreError::NeedsDecision(c.clone())) };
        let policy = match choice {
            ConflictChoice::KeepBoth => ConflictPolicy::KeepBoth,
            ConflictChoice::Replace => ConflictPolicy::Replace,
            ConflictChoice::Skip | ConflictChoice::Compare | ConflictChoice::Merge => return Ok(plan.dest.clone()),
        };
        return run_restore(plan, policy);
    }
    run_restore(plan, ConflictPolicy::Ask)
}

fn run_restore(plan: &RestorePlan, policy: ConflictPolicy) -> Result<PathBuf, RestoreError> {
    let mut op = FileOperation::new(OpKind::Copy, vec![plan.version.path.clone()], plan.dest_dir.clone(), policy);
    op.verify_content = true;
    let mut written = Vec::new();
    op.run(&mut |d| written.extend_from_slice(d));
    match written.pop() {
        Some(p) => Ok(p),
        None => Err(RestoreError::Failed(op.recovery_message().unwrap_or_else(|| op.report.summary()))),
    }
}

/// How a volume handles deleted files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrashSupport {
    /// A per-volume Trash directory exists (.Trash-<uid> or .Trash/<uid>).
    Volume(PathBuf),
    None,
}

pub fn trash_support(volume_root: &Path, uid: u32) -> TrashSupport {
    for p in [volume_root.join(format!(".Trash-{uid}")), volume_root.join(".Trash").join(uid.to_string())] {
        if p.is_dir() {
            return TrashSupport::Volume(p);
        }
    }
    TrashSupport::None
}

/// Retention and Trash lines for the Versions pane.
pub fn volume_notes(volume_root: &Path, uid: u32) -> Vec<String> {
    let snaps = snapshots(volume_root);
    let mut v = Vec::new();
    if snaps.is_empty() {
        v.push("Retention: this volume keeps no snapshots, so an overwrite or delete cannot be undone from here.".to_string());
    } else {
        v.push(format!("Retention: {} snapshot{} kept on this volume (oldest: {}).", snaps.len(), if snaps.len() == 1 { "" } else { "s" }, snaps[0].name));
    }
    v.push(match trash_support(volume_root, uid) {
        TrashSupport::Volume(p) => format!("Trash: this volume has its own Trash ({}).", p.display()),
        TrashSupport::None => "Trash: not supported on this volume; deleted items are removed for good.".to_string(),
    });
    v
}
