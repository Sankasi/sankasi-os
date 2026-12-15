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

/// BL9865: a scan that can stop after any file and go on later. It stores what it has in small transactions, so a scan that the closing app
/// cuts short is not lost (one transaction for a whole home directory was thrown away and begun again at each launch), and it leaves alone
/// what has not changed since the last one.
pub struct Scan {
    root: String,
    dev: u64,
    gen: i64,
    stack: Vec<PathBuf>,
    open: Option<(PathBuf, std::fs::ReadDir)>,
    /// A volume scan ends by removing the entries it did not meet: filled when the walk is over.
    purge: Option<Vec<i64>>,
    whole: bool,
    pub report: ScanReport,
}

/// Entries written in one transaction at most.
const BATCH: usize = 200;

impl Scan {
    /// Scan (or rescan) one volume; None when the volume may not be indexed. A rescan reconciles: entries no longer on disk are removed.
    pub fn volume(store: &Store, vol: &Volume) -> Result<Option<Scan>> {
        if !vol.allowed() {
            return Ok(None);
        }
        let dev = std::fs::symlink_metadata(&vol.root)?.dev();
        store.begin_seen();
        Ok(Some(Scan {
            root: vol.root.to_string_lossy().into_owned(),
            dev,
            gen: store.next_gen()?,
            stack: vec![vol.root.clone()],
            open: None,
            purge: None,
            whole: true,
            report: ScanReport::default(),
        }))
    }

    /// Index `start` and everything below it without removing anything.
    pub fn subtree(store: &Store, root: &str, start: &Path, cfg: &ScanConfig) -> Result<Scan> {
        let meta = std::fs::symlink_metadata(start)?;
        let mut scan = Scan {
            root: root.to_string(),
            dev: meta.dev(),
            gen: store.next_gen()?,
            stack: vec![],
            open: None,
            purge: None,
            whole: false,
            report: ScanReport::default(),
        };
        if meta.is_dir() {
            store.upsert(&record_for(start, &meta, root, cfg), scan.gen)?;
            scan.report.indexed += 1;
            scan.stack.push(start.to_path_buf());
        }
        Ok(scan)
    }

    /// Go on while `more` says so; true when the scan is finished. `on_dir` hears of every directory before it is read.
    pub fn step(&mut self, store: &Store, cfg: &ScanConfig, more: &mut dyn FnMut() -> bool, on_dir: &mut dyn FnMut(&Path)) -> Result<bool> {
        loop {
            store.begin()?;
            let res = self.batch(store, cfg, more, on_dir);
            // what was done before an error stays
            store.commit()?;
            match res? {
                Batch::Full => {}
                Batch::Paused => return Ok(false),
                Batch::Finished => return Ok(true),
            }
        }
    }

    fn batch(&mut self, store: &Store, cfg: &ScanConfig, more: &mut dyn FnMut() -> bool, on_dir: &mut dyn FnMut(&Path)) -> Result<Batch> {
        let mut written = 0;
        while written < BATCH {
            if !more() {
                return Ok(Batch::Paused);
            }
            if let Some(gone) = self.purge.as_mut() {
                let Some(id) = gone.pop() else { return Ok(Batch::Finished) };
                store.remove_id(id)?;
                self.report.removed += 1;
                written += 1;
                continue;
            }
            let Some((dir, entries)) = self.open.as_mut() else {
                let Some(dir) = self.stack.pop() else {
                    self.purge = Some(if self.whole { store.take_unseen(&self.root)? } else { vec![] });
                    continue;
                };
                if is_excluded(&dir, cfg) {
                    continue; // excluded since it was found
                }
                // watched before it is read: what changes in between is told by one or the other
                on_dir(&dir);
                match std::fs::read_dir(&dir) {
                    Ok(rd) => {
                        self.report.dirs.push(dir.clone());
                        self.open = Some((dir, rd));
                    }
                    Err(_) => self.report.skipped_unreadable += 1,
                }
                continue;
            };
            let Some(ent) = entries.next() else {
                self.open = None;
                continue;
            };
            let Ok(ent) = ent else { continue };
            let name = ent.file_name();
            let path = dir.join(&name);
            if is_ignored(&name.to_string_lossy(), cfg) || is_excluded(&path, cfg) {
                self.report.skipped_ignored += 1;
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
            if meta.file_type().is_symlink() || !(meta.is_dir() || meta.is_file()) {
                continue;
            }
            if !can_read(&path, &meta) {
                self.report.skipped_unreadable += 1;
                continue;
            }
            if meta.is_dir() && meta.dev() != self.dev {
                continue; // another mount: not part of this volume
            }
            if !store.unchanged(&path, &meta, &self.root)? {
                store.upsert(&record_for(&path, &meta, &self.root, cfg), self.gen)?;
                written += 1;
            }
            self.report.indexed += 1;
            if meta.is_dir() {
                self.stack.push(path);
            }
        }
        Ok(Batch::Full)
    }
}

enum Batch {
    Full,
    Paused,
    Finished,
}

/// Scan (or rescan) one volume to its end.
pub fn scan_volume(store: &Store, vol: &Volume, cfg: &ScanConfig) -> Result<ScanReport> {
    let Some(mut scan) = Scan::volume(store, vol)? else {
        return Ok(ScanReport { volume_skipped: true, ..ScanReport::default() });
    };
    scan.step(store, cfg, &mut || true, &mut |_| ())?;
    Ok(scan.report)
}

/// Index `start` and everything below it (same rules as a full scan) without purging anything.
/// Used by the watcher for directories that appear after the initial scan.
pub fn index_subtree(store: &Store, root: &str, start: &Path, cfg: &ScanConfig) -> Result<ScanReport> {
    let mut scan = Scan::subtree(store, root, start, cfg)?;
    scan.step(store, cfg, &mut || true, &mut |_| ())?;
    Ok(scan.report)
}
