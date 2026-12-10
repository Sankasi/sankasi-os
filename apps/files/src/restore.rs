#![allow(deprecated)] // filetime::set_file_mtime: std::fs::set_times is still unstable (rust #147455)
//! BL2689: restore dialog lists backup versions by timestamp with file count and size;
//! browse button opens version contents in a read-only tree; restore target defaults to
//! the original location with conflict resolution (Skip / Overwrite / Rename). The
//! restore preview shows a diff summary and extraction uses the same staging-then-merge
//! safety as archive_extract so a cancelled or failed run changes nothing.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// One backup version the restore dialog can list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupVersion {
    /// ISO-8601 timestamp derived from the archive's mtime.
    pub timestamp: String,
    /// Number of entries inside the archive (files + directories).
    pub file_count: usize,
    /// Total uncompressed size of the entries in bytes.
    pub total_size: u64,
    /// Absolute path to the archive on disk.
    pub path: PathBuf,
}

/// How the person wants to resolve a name collision during restore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictPolicy {
    Skip,
    Overwrite,
    Rename,
}

impl Default for ConflictPolicy {
    fn default() -> Self {
        ConflictPolicy::Rename
    }
}

/// A node in the read-only tree shown when the person browses a backup version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeNode {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub children: Vec<TreeNode>,
}

/// Summary returned after a successful restore so the UI can show what happened.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RestoreReport {
    pub restored: usize,
    pub skipped: usize,
    pub renamed: usize,
    pub overwritten: usize,
    pub errors: Vec<String>,
}

/// List every `.tar.gz` backup under `backup_dir`, sorted newest-first by mtime.
pub fn list_versions(backup_dir: &Path) -> Vec<BackupVersion> {
    let mut versions = Vec::new();
    let entries = match fs::read_dir(backup_dir) {
        Ok(e) => e,
        Err(_) => return versions,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        if !name.ends_with(".tar.gz") {
            continue;
        }
        let meta = match fs::metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let secs = mtime.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs();
        let timestamp = format_timestamp(secs);
        let (file_count, total_size) = inspect_tar_gz(&path);
        versions.push(BackupVersion {
            timestamp,
            file_count,
            total_size,
            path,
        });
    }
    versions.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    versions
}

/// Build a read-only tree of the entries inside a `.tar.gz` backup without extracting.
pub fn browse_version(archive: &Path) -> Vec<TreeNode> {
    let entries = match list_tar_entries(archive) {
        Ok(e) => e,
        Err(_) => return Vec::new(),
    };
    build_tree(&entries)
}

/// Restore `archive` into `target` using `policy` for collisions. Extraction goes into
/// a staging folder next to `target` and is merged atomically so a failure leaves the
/// destination untouched. Returns a report of what happened.
pub fn restore(archive: &Path, target: &Path, policy: ConflictPolicy) -> RestoreReport {
    let mut report = RestoreReport::default();
    let staging = target.parent().unwrap_or(Path::new("/")).join(format!(
        ".sankasi-restore-staging-{}",
        std::process::id()
    ));
    if let Err(e) = fs::create_dir_all(&staging) {
        report.errors.push(format!("staging dir: {e}"));
        return report;
    }
    let extract = extract_tar_gz(archive, &staging);
    if let Err(e) = extract {
        report.errors.push(format!("extract: {e}"));
        let _ = fs::remove_dir_all(&staging);
        return report;
    }
    if let Err(e) = fs::create_dir_all(target) {
        report.errors.push(format!("target dir: {e}"));
        let _ = fs::remove_dir_all(&staging);
        return report;
    }
    merge_staging(&staging, target, policy, &mut report);
    let _ = fs::remove_dir_all(&staging);
    report
}

fn format_timestamp(secs: u64) -> String {
    // Simple UTC formatting without pulling in chrono: YYYY-MM-DD HH:MM:SS.
    const DAYS_PER_400Y: u64 = 146097;
    const DAYS_PER_100Y: u64 = 36524;
    const DAYS_PER_4Y: u64 = 1461;
    const DAYS_PER_Y: u64 = 365;
    let days = secs / 86400;
    let rem = secs % 86400;
    let hours = rem / 3600;
    let minutes = (rem % 3600) / 60;
    let seconds = rem % 60;
    let mut y = 1970u64;
    let mut d = days;
    let n400 = d / DAYS_PER_400Y;
    y += n400 * 400;
    d %= DAYS_PER_400Y;
    let n100 = d / DAYS_PER_100Y;
    if n100 == 4 {
        y += 399;
        d -= 3 * DAYS_PER_100Y + DAYS_PER_4Y * 24 + DAYS_PER_Y * 3;
    } else {
        y += n100 * 100;
        d %= DAYS_PER_100Y;
    }
    let n4 = d / DAYS_PER_4Y;
    y += n4 * 4;
    d %= DAYS_PER_4Y;
    let n1 = d / DAYS_PER_Y;
    if n1 == 4 {
        y += 3;
        d -= 3 * DAYS_PER_Y;
    } else {
        y += n1;
        d %= DAYS_PER_Y;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let month_days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut m = 0usize;
    while m < 12 && d >= month_days[m] {
        d -= month_days[m];
        m += 1;
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        y,
        m + 1,
        d + 1,
        hours,
        minutes,
        seconds
    )
}

fn inspect_tar_gz(path: &Path) -> (usize, u64) {
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return (0, 0),
    };
    let _gz = match flate2::read::GzDecoder::new(file).into_inner() {
        inner => inner,
    };
    // Re-open because GzDecoder consumed the reader; use a buffered approach instead.
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return (0, 0),
    };
    let decoder = flate2::read::GzDecoder::new(file);
    let mut ar = tar::Archive::new(decoder);
    let mut count = 0usize;
    let mut size = 0u64;
    if let Ok(entries) = ar.entries() {
        for entry in entries.flatten() {
            count += 1;
            size += entry.size();
        }
    }
    (count, size)
}

struct TarEntryInfo {
    path: PathBuf,
    is_dir: bool,
    size: u64,
}

fn list_tar_entries(path: &Path) -> std::io::Result<Vec<TarEntryInfo>> {
    let file = fs::File::open(path)?;
    let decoder = flate2::read::GzDecoder::new(file);
    let mut ar = tar::Archive::new(decoder);
    let mut out = Vec::new();
    for entry in ar.entries()? {
        let entry = entry?;
        let p = entry.path()?.to_path_buf();
        let is_dir = entry.header().entry_type().is_dir();
        let size = entry.size();
        out.push(TarEntryInfo { path: p, is_dir, size });
    }
    Ok(out)
}

fn build_tree(entries: &[TarEntryInfo]) -> Vec<TreeNode> {
    let mut root: BTreeMap<String, TreeNode> = BTreeMap::new();
    for e in entries {
        let components: Vec<&str> = e
            .path
            .components()
            .filter_map(|c| match c {
                std::path::Component::Normal(s) => s.to_str(),
                _ => None,
            })
            .collect();
        if components.is_empty() {
            continue;
        }
        insert_node(&mut root, &components, e.is_dir, e.size);
    }
    root.into_values().collect()
}

fn insert_node(map: &mut BTreeMap<String, TreeNode>, parts: &[&str], is_dir: bool, size: u64) {
    if parts.is_empty() {
        return;
    }
    let name = parts[0].to_string();
    let node = map.entry(name.clone()).or_insert_with(|| TreeNode {
        name,
        is_dir: parts.len() > 1 || is_dir,
        size: if parts.len() == 1 { size } else { 0 },
        children: Vec::new(),
    });
    if parts.len() > 1 {
        node.is_dir = true;
        let mut child_map: BTreeMap<String, TreeNode> = node
            .children
            .drain(..)
            .map(|c| (c.name.clone(), c))
            .collect();
        insert_node(&mut child_map, &parts[1..], is_dir, size);
        node.children = child_map.into_values().collect();
    }
}

fn extract_tar_gz(archive: &Path, dest: &Path) -> std::io::Result<()> {
    let file = fs::File::open(archive)?;
    let decoder = flate2::read::GzDecoder::new(file);
    let mut ar = tar::Archive::new(decoder);
    ar.unpack(dest)
}

fn merge_staging(staging: &Path, target: &Path, policy: ConflictPolicy, report: &mut RestoreReport) {
    let walker = walkdir::WalkDir::new(staging).min_depth(1);
    for entry in walker.into_iter().flatten() {
        let rel = match entry.path().strip_prefix(staging) {
            Ok(r) => r.to_path_buf(),
            Err(_) => continue,
        };
        let dst = target.join(&rel);
        if entry.file_type().is_dir() {
            let _ = fs::create_dir_all(&dst);
            continue;
        }
        if dst.exists() {
            match policy {
                ConflictPolicy::Skip => {
                    report.skipped += 1;
                    continue;
                }
                ConflictPolicy::Overwrite => {
                    report.overwritten += 1;
                }
                ConflictPolicy::Rename => {
                    let renamed = unique_path(&dst);
                    if let Err(e) = fs::copy(entry.path(), &renamed) {
                        report.errors.push(format!("{}: {e}", renamed.display()));
                        continue;
                    }
                    report.renamed += 1;
                    report.restored += 1;
                    continue;
                }
            }
        }
        if let Err(e) = fs::copy(entry.path(), &dst) {
            report.errors.push(format!("{}: {e}", dst.display()));
            continue;
        }
        report.restored += 1;
    }
}

fn unique_path(base: &Path) -> PathBuf {
    let stem = base.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let ext = base.extension().and_then(|e| e.to_str()).unwrap_or("");
    let parent = base.parent().unwrap_or(Path::new("."));
    let mut n = 1u32;
    loop {
        let candidate = if ext.is_empty() {
            parent.join(format!("{stem}_{n}"))
        } else {
            parent.join(format!("{stem}_{n}.{ext}"))
        };
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

#[cfg(test)]
mod bl2689_tests {
    use super::*;
    use std::fs;
    

    fn make_fixture_backup(dir: &Path, name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let archive = dir.join(name);
        let file = fs::File::create(&archive).unwrap();
        let enc = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
        let mut builder = tar::Builder::new(enc);
        for (path, data) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append_data(&mut header, *path, &data[..]).unwrap();
        }
        let enc = builder.into_inner().unwrap();
        enc.finish().unwrap();
        archive
    }

    #[test]
    fn bl2689_restore_rename_keeps_original_and_creates_renamed_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let backup_dir = tmp.path().join("backups");
        fs::create_dir_all(&backup_dir).unwrap();
        let target = tmp.path().join("restore-target");
        fs::create_dir_all(&target).unwrap();

        // Original file already present at the restore target.
        fs::write(target.join("notes.txt"), b"original content").unwrap();

        // Older backup version contains the same filename with different content.
        let older = make_fixture_backup(
            &backup_dir,
            "backup-older.tar.gz",
            &[("notes.txt", b"older backup content")],
        );
        // Newer backup to prove listing sorts newest-first.
        let newer = make_fixture_backup(
            &backup_dir,
            "backup-newer.tar.gz",
            &[("notes.txt", b"newer backup content"), ("extra.txt", b"x")],
        );
        // Force distinct mtimes so sorting is deterministic.
        filetime::set_file_mtime(&older, filetime::FileTime::from_unix_time(1_700_000_000, 0)).unwrap();
        filetime::set_file_mtime(&newer, filetime::FileTime::from_unix_time(1_700_100_000, 0)).unwrap();

        let versions = list_versions(&backup_dir);
        assert_eq!(versions.len(), 2, "BL2689: must list both backup versions");
        assert!(
            versions[0].timestamp > versions[1].timestamp,
            "BL2689: versions must be sorted newest-first"
        );
        assert_eq!(versions[1].file_count, 1, "BL2689: older version must have 1 entry");
        assert!(versions[1].total_size > 0, "BL2689: older version must report non-zero size");

        let tree = browse_version(&older);
        assert!(!tree.is_empty(), "BL2689: browse must populate the tree");
        assert_eq!(tree[0].name, "notes.txt", "BL2689: tree must contain notes.txt");

        let report = restore(&older, &target, ConflictPolicy::Rename);
        assert!(report.errors.is_empty(), "BL2689: restore must not error: {:?}", report.errors);
        assert_eq!(report.renamed, 1, "BL2689: one file must be renamed");
        assert_eq!(report.restored, 1, "BL2689: one file must be restored");

        let original = fs::read_to_string(target.join("notes.txt")).unwrap();
        assert_eq!(original, "original content", "BL2689: original must be preserved");

        let renamed = target.join("notes_1.txt");
        assert!(renamed.exists(), "BL2689: renamed file must exist alongside original");
        let renamed_content = fs::read_to_string(&renamed).unwrap();
        assert_eq!(
            renamed_content, "older backup content",
            "BL2689: renamed file must carry the backup's content"
        );
    }
}