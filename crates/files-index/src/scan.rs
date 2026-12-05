//! Scanner: walks allowed volumes into the store, honouring ignore rules, mount
//! boundaries, user read permission and the opt-in rule for private/remote volumes.
use crate::store::{FileRecord, Store};
use crate::Result;
use std::ffi::CString;
use std::fs::Metadata;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VolumeKind {
    Local,
    Private,
    Remote,
}

#[derive(Clone, Debug)]
pub struct Volume {
    pub root: PathBuf,
    pub kind: VolumeKind,
    /// Private and remote volumes are indexed only when the user opted in.
    pub opt_in: bool,
}

impl Volume {
    pub fn local(root: impl Into<PathBuf>) -> Self {
        Volume { root: root.into(), kind: VolumeKind::Local, opt_in: true }
    }
    pub fn allowed(&self) -> bool {
        self.kind == VolumeKind::Local || self.opt_in
    }
}

#[derive(Clone, Debug)]
pub struct ScanConfig {
    /// Exact names, or "*suffix" patterns, never indexed (and never descended into).
    pub ignore: Vec<String>,
    pub index_content: bool,
    pub max_content_bytes: u64,
    /// Folders the user excluded from indexing (the folder and everything below it).
    pub exclude_paths: Vec<PathBuf>,
}

impl Default for ScanConfig {
    fn default() -> Self {
        ScanConfig {
            // BL2615: excludes .git, node_modules, __pycache__, *.pyc, .Trash per spec.
            ignore: vec![
                ".git".into(),
                "node_modules".into(),
                "__pycache__".into(),
                "*.pyc".into(),
                ".Trash".into(),
                "target".into(),
                "*~".into(),
            ],
            index_content: true,
            // BL2615: 10 MB for content indexing; files up to 256 MB are indexed by name only.
            max_content_bytes: 10 * 1024 * 1024,
            exclude_paths: vec![],
        }
    }
}

/// BL2615: maximum file size for name-only indexing (files larger than this are skipped entirely).
pub const MAX_NAME_ONLY_BYTES: u64 = 256 * 1024 * 1024;

/// BL2615: default volumes for global search — ~/Documents, ~/Desktop, ~/Downloads and all
/// XDG user dirs (XDG_MUSIC_DIR, XDG_PICTURES_DIR, etc.). Each is a local volume that is
/// always allowed (opt_in = true). Missing directories are silently skipped.
pub fn default_user_volumes() -> Vec<Volume> {
    let home = match std::env::var("HOME").map(std::path::PathBuf::from) {
        Ok(h) => h,
        Err(_) => return vec![],
    };
    let mut vols = Vec::new();
    for name in &["Documents", "Desktop", "Downloads"] {
        let p = home.join(name);
        if p.is_dir() {
            vols.push(Volume::local(p));
        }
    }
    // XDG user dirs from ~/.config/user-dirs.dirs or environment variables.
    let xdg_names = [
        ("XDG_MUSIC_DIR", "Music"),
        ("XDG_PICTURES_DIR", "Pictures"),
        ("XDG_VIDEOS_DIR", "Videos"),
        ("XDG_PUBLICSHARE_DIR", "Public"),
        ("XDG_TEMPLATES_DIR", "Templates"),
    ];
    for (env_var, fallback) in &xdg_names {
        let p = std::env::var(env_var)
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| home.join(fallback));
        if p.is_dir() && !vols.iter().any(|v| v.root == p) {
            vols.push(Volume::local(p));
        }
    }
    vols
}

#[derive(Debug, Default)]
pub struct ScanReport {
    pub indexed: usize,
    pub skipped_unreadable: usize,
    pub skipped_ignored: usize,
    pub removed: usize,
    pub volume_skipped: bool,
    /// Every directory visited (the watcher adds a watch to each).
    pub dirs: Vec<PathBuf>,
}

pub fn is_excluded(path: &Path, cfg: &ScanConfig) -> bool {
    cfg.exclude_paths.iter().any(|e| path.starts_with(e))
}

pub fn is_ignored(name: &str, cfg: &ScanConfig) -> bool {
    cfg.ignore.iter().any(|p| match p.strip_prefix('*') {
        Some(suf) => name.ends_with(suf),
        None => p == name,
    })
}

/// True when the current user may read (and for directories, enter) `path`. Root's override of mode bits is
/// not honoured: an entry nobody can read is treated as no-permission.
pub fn can_read(path: &Path, meta: &Metadata) -> bool {
    let Ok(c) = CString::new(path.as_os_str().as_bytes()) else { return false };
    let mode = if meta.is_dir() { libc::R_OK | libc::X_OK } else { libc::R_OK };
    // SAFETY: c is a valid NUL-terminated path.
    let ok = unsafe { libc::access(c.as_ptr(), mode) } == 0;
    ok && (unsafe { libc::geteuid() } != 0 || meta.mode() & 0o444 != 0)
}

pub fn record_for(path: &Path, meta: &Metadata, root: &str, cfg: &ScanConfig) -> FileRecord {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut body = String::new();
    if cfg.index_content && meta.is_file() && meta.len() <= cfg.max_content_bytes {
        if let Ok(bytes) = std::fs::read(path) {
            if !bytes.contains(&0) {
                if let Ok(s) = String::from_utf8(bytes) {
                    body = s;
                }
            }
        }
    }
    FileRecord {
        path: path.to_path_buf(),
        name,
        size: meta.len(),
        mtime: meta.mtime(),
        is_dir: meta.is_dir(),
        ext,
        uid: meta.uid(),
        root: root.to_string(),
        body,
    }
}

/// Scan (or rescan) one volume. A rescan reconciles: entries no longer on disk are purged.
pub fn scan_volume(store: &Store, vol: &Volume, cfg: &ScanConfig) -> Result<ScanReport> {
    let mut rep = ScanReport::default();
    if !vol.allowed() {
        rep.volume_skipped = true;
        return Ok(rep);
    }
    let root_s = vol.root.to_string_lossy().into_owned();
    let root_meta = std::fs::symlink_metadata(&vol.root)?;
    let dev = root_meta.dev();
    let gen = store.next_gen()?;
    store.begin()?;
    let res = (|| -> Result<()> {
        walk(store, &root_s, &vol.root, dev, gen, cfg, &mut rep)?;
        rep.removed = store.purge_stale(&root_s, gen)?;
        Ok(())
    })();
    match res {
        Ok(()) => store.commit()?,
        Err(e) => {
            let _ = store.conn.execute_batch("ROLLBACK");
            return Err(e);
        }
    }
    Ok(rep)
}

/// Index `start` and everything below it (same rules as a full scan) without purging anything.
/// Used by the watcher for directories that appear after the initial scan.
pub fn index_subtree(store: &Store, root: &str, start: &Path, cfg: &ScanConfig) -> Result<ScanReport> {
    let mut rep = ScanReport::default();
    let meta = std::fs::symlink_metadata(start)?;
    let gen = store.next_gen()?;
    store.begin()?;
    let res = (|| -> Result<()> {
        if meta.is_dir() {
            store.upsert(&record_for(start, &meta, root, cfg), gen)?;
            rep.indexed += 1;
            walk(store, root, start, meta.dev(), gen, cfg, &mut rep)?;
        }
        Ok(())
    })();
    match res {
        Ok(()) => store.commit()?,
        Err(e) => {
            let _ = store.conn.execute_batch("ROLLBACK");
            return Err(e);
        }
    }
    Ok(rep)
}

fn walk(store: &Store, root_s: &str, start: &Path, dev: u64, gen: i64, cfg: &ScanConfig, rep: &mut ScanReport) -> Result<()> {
    let mut stack = vec![start.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            rep.skipped_unreadable += 1;
            continue;
        };
        rep.dirs.push(dir.clone());
        for ent in rd.flatten() {
            let path = ent.path();
            let name = ent.file_name().to_string_lossy().into_owned();
            if is_ignored(&name, cfg) || is_excluded(&path, cfg) {
                rep.skipped_ignored += 1;
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
            if meta.file_type().is_symlink() {
                continue;
            }
            if !can_read(&path, &meta) {
                rep.skipped_unreadable += 1;
                continue;
            }
            if meta.is_dir() {
                if meta.dev() != dev {
                    continue; // another mount: not part of this volume
                }
                store.upsert(&record_for(&path, &meta, root_s, cfg), gen)?;
                rep.indexed += 1;
                stack.push(path);
            } else if meta.is_file() {
                store.upsert(&record_for(&path, &meta, root_s, cfg), gen)?;
                rep.indexed += 1;
            }
        }
    }
    Ok(())
}
