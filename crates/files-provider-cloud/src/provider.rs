//! The cloud provider: listing with etag tracking, a per-account cache with on-demand placeholders, offline pins, resumable
//! downloads, conflict handling, quota and the pause / metered rules.
//!
//! The cache of an account is `<root>/`: `tree/` mirrors the remote folders (an online-only file is a sparse placeholder of
//! the right size and modification time: no bytes on disk; a hydrated file holds its bytes), `partial/` holds downloads in
//! progress (never visible in `tree/`), and `meta.json`, `settings.json` and `history.json` hold what the provider knows.

use crate::dav::{Client, DavError, Listing, Quota, Resource};
use crate::util::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub id: String,
    pub url: String,
    pub user: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    OnlineOnly,
    Syncing,
    AvailableOffline,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct EntryMeta {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime: u64,
    pub etag: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct DirMeta {
    etag: String,
    entries: Vec<EntryMeta>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct FileMeta {
    /// The remote etag the cached bytes (or the placeholder) match.
    etag: String,
    size: u64,
    mtime: u64,
    hydrated: bool,
    pinned: bool,
    /// Length and modification time of the cached file when it was written: a different one means a local edit.
    sig: (u64, i64),
}

#[derive(Serialize, Deserialize, Default)]
struct Meta {
    dirs: BTreeMap<String, DirMeta>,
    files: BTreeMap<String, FileMeta>,
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct Settings {
    paused: bool,
    allow_metered: bool,
    queue: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub time: u64,
    /// "download", "upload", "conflict", "free-up".
    pub kind: String,
    pub rel: String,
    pub detail: String,
}

#[derive(Debug)]
pub enum DownloadError {
    /// The person cancelled: the partial download was removed.
    Cancelled,
    /// Sync is paused: the partial download is kept for later.
    Paused,
    Dav(DavError),
    Io(String),
}

#[derive(Debug)]
pub enum OpenError {
    /// A metered connection: ask first, then call again with `confirmed`.
    NeedsMeteredConfirmation,
    Download(DownloadError),
}

#[derive(Debug, PartialEq, Eq)]
pub enum SyncOutcome {
    Unchanged,
    /// The remote file changed and there was no local edit: the new version was fetched.
    Downloaded,
    /// A local edit and no remote change: uploaded.
    Uploaded,
    /// Both changed: nothing was overwritten; Keep both decides.
    Conflict,
}

/// Whether the current connection is metered.
pub trait Network {
    fn metered(&self) -> bool;
}

/// NetworkManager's `Metered` property (1 yes, 3 guessed yes).
pub struct NetworkManager;

impl Network for NetworkManager {
    fn metered(&self) -> bool {
        let out = std::process::Command::new("busctl").args(["--system", "get-property", "org.freedesktop.NetworkManager", "/org/freedesktop/NetworkManager", "org.freedesktop.NetworkManager", "Metered"]).output();
        match out {
            Ok(o) if o.status.success() => matches!(String::from_utf8_lossy(&o.stdout).split_whitespace().nth(1), Some("1") | Some("3")),
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub read: bool,
    pub write: bool,
    pub rename: bool,
    pub trash: bool,
    pub offline: bool,
}

pub struct RefreshInfo {
    /// True when the server answered 304 and the cached listing was reused.
    pub from_cache: bool,
}

struct Inner {
    meta: Meta,
    settings: Settings,
    history: Vec<HistoryEntry>,
    progress: BTreeMap<String, (u64, u64)>,
}

pub struct CloudProvider {
    pub account: Account,
    client: Client,
    root: PathBuf,
    inner: Mutex<Inner>,
    paused_flag: AtomicBool,
}

fn read_json<T: for<'a> Deserialize<'a> + Default>(p: &Path) -> T {
    std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn set_mtime(path: &Path, secs: u64) {
    use std::os::unix::ffi::OsStrExt;
    if let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) {
        let t = libc::timespec { tv_sec: secs as libc::time_t, tv_nsec: 0 };
        let times = [t, t];
        unsafe { libc::utimensat(libc::AT_FDCWD, c.as_ptr(), times.as_ptr(), 0) };
    }
}

fn sig_of(p: &Path) -> Option<(u64, i64)> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(p).ok().map(|m| (m.len(), m.mtime()))
}

fn parent_rel(rel: &str) -> String {
    rel.rsplit_once('/').map(|(p, _)| p.to_string()).unwrap_or_default()
}

fn join_rel(dir: &str, name: &str) -> String {
    if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") }
}

impl CloudProvider {
    /// Create an account's provider over its cache directory `root` (created when missing).
    pub fn new(account: Account, password: &str, root: PathBuf) -> CloudProvider {
        let _ = std::fs::create_dir_all(root.join("tree"));
        let _ = std::fs::create_dir_all(root.join("partial"));
        let meta: Meta = read_json(&root.join("meta.json"));
        let settings: Settings = read_json(&root.join("settings.json"));
        let history: Vec<HistoryEntry> = read_json(&root.join("history.json"));
        let paused = settings.paused;
        let client = Client::new(&account.url, &account.user, password);
        CloudProvider { account, client, root, inner: Mutex::new(Inner { meta, settings, history, progress: BTreeMap::new() }), paused_flag: AtomicBool::new(paused) }
    }

    /// What this provider can do (the Files app turns it into its CapabilitySet): everything a WebDAV share does, offline
    /// copies included, and no Trash.
    pub fn capabilities() -> Capabilities {
        Capabilities { read: true, write: true, rename: true, trash: false, offline: true }
    }

    pub fn root(&self) -> &Path { &self.root }
    pub fn tree_dir(&self) -> PathBuf { self.root.join("tree") }
    pub fn tree_path(&self, rel: &str) -> PathBuf { self.root.join("tree").join(rel.trim_matches('/')) }

    /// The account-relative path of a path inside this account's tree.
    pub fn rel_of(&self, path: &Path) -> Option<String> {
        path.strip_prefix(self.tree_dir()).ok().map(|p| p.to_string_lossy().trim_matches('/').to_string())
    }

    fn save(&self, g: &Inner) {
        let w = |name: &str, v: String| { let _ = std::fs::write(self.root.join(name), v); };
        w("meta.json", serde_json::to_string(&g.meta).unwrap_or_default());
        w("settings.json", serde_json::to_string(&g.settings).unwrap_or_default());
        w("history.json", serde_json::to_string(&g.history).unwrap_or_default());
    }

    fn note(&self, g: &mut Inner, kind: &str, rel: &str, detail: &str) {
        g.history.push(HistoryEntry { time: now(), kind: kind.into(), rel: rel.into(), detail: detail.into() });
    }

    // ---- listing ----------------------------------------------------------------------------------------------------

    /// List `dir` from the server (a conditional request: an unchanged folder answers 304 and the cached listing is reused)
    /// and bring the tree up to date: online-only files appear as placeholders of the right size and modification time.
    pub fn refresh(&self, dir: &str) -> Result<RefreshInfo, DavError> {
        let dir = dir.trim_matches('/').to_string();
        let known = self.inner.lock().unwrap().meta.dirs.get(&dir).map(|d| d.etag.clone()).filter(|e| !e.is_empty());
        match self.client.propfind(&dir, 1, known.as_deref())? {
            Listing::NotModified => Ok(RefreshInfo { from_cache: true }),
            Listing::Fresh { etag, resources } => {
                let entries: Vec<EntryMeta> = resources.into_iter().filter(|r| r.rel.trim_matches('/') != dir).map(|r: Resource| EntryMeta { name: r.name, is_dir: r.is_dir, size: r.size, mtime: r.mtime, etag: r.etag }).collect();
                let mut g = self.inner.lock().unwrap();
                self.reconcile(&mut g, &dir, &entries);
                g.meta.dirs.insert(dir, DirMeta { etag, entries });
                self.save(&g);
                Ok(RefreshInfo { from_cache: false })
            }
        }
    }

    fn reconcile(&self, g: &mut Inner, dir: &str, entries: &[EntryMeta]) {
        let tree = self.tree_path(dir);
        let _ = std::fs::create_dir_all(&tree);
        for e in entries {
            let rel = join_rel(dir, &e.name);
            let path = self.tree_path(&rel);
            if e.is_dir {
                let _ = std::fs::create_dir_all(&path);
                continue;
            }
            let fm = g.meta.files.entry(rel.clone()).or_default();
            let local_edit = fm.hydrated && sig_of(&path).map(|s| s != fm.sig).unwrap_or(false);
            if fm.hydrated && !local_edit && fm.etag != e.etag && !fm.pinned {
                // the remote file changed and nothing local depends on the old bytes: back to a placeholder
                fm.hydrated = false;
            }
            if !fm.hydrated {
                *fm = FileMeta { etag: e.etag.clone(), size: e.size, mtime: e.mtime, hydrated: false, pinned: fm.pinned, sig: (0, 0) };
                self.write_placeholder(&path, e.size, e.mtime);
            }
        }
        // placeholders of files that are gone from the server disappear; cached bytes and local edits stay
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        let gone: Vec<String> = g.meta.files.iter().filter(|(k, f)| parent_rel(k) == dir && !f.hydrated && !names.contains(&k.rsplit('/').next().unwrap_or(""))).map(|(k, _)| k.clone()).collect();
        for k in gone {
            let _ = std::fs::remove_file(self.tree_path(&k));
            g.meta.files.remove(&k);
        }
    }

    fn write_placeholder(&self, path: &Path, size: u64, mtime: u64) {
        if let Some(p) = path.parent() { let _ = std::fs::create_dir_all(p); }
        if let Ok(f) = std::fs::File::create(path) {
            let _ = f.set_len(size);
        }
        set_mtime(path, mtime);
    }

    /// The cached listing of `dir` (no network).
    pub fn entries(&self, dir: &str) -> Vec<EntryMeta> {
        self.inner.lock().unwrap().meta.dirs.get(dir.trim_matches('/')).map(|d| d.entries.clone()).unwrap_or_default()
    }

    // ---- state ------------------------------------------------------------------------------------------------------

    pub fn state(&self, rel: &str) -> Availability {
        let g = self.inner.lock().unwrap();
        let rel = rel.trim_matches('/');
        if g.progress.contains_key(rel) || g.settings.queue.iter().any(|q| q == rel) {
            return Availability::Syncing;
        }
        match g.meta.files.get(rel) {
            Some(f) if f.hydrated && self.tree_path(rel).exists() => Availability::AvailableOffline,
            _ => Availability::OnlineOnly,
        }
    }

    pub fn is_pinned(&self, rel: &str) -> bool {
        self.inner.lock().unwrap().meta.files.get(rel.trim_matches('/')).map(|f| f.pinned).unwrap_or(false)
    }

    /// Bytes of `rel` held in the cache (0 for a placeholder).
    pub fn cached_bytes(&self, rel: &str) -> u64 {
        let g = self.inner.lock().unwrap();
        match g.meta.files.get(rel.trim_matches('/')) {
            Some(f) if f.hydrated => std::fs::metadata(self.tree_path(rel)).map(|m| m.len()).unwrap_or(0),
            _ => 0,
        }
    }

    /// The progress of the download in flight for `rel`: (bytes done, total).
    pub fn progress(&self, rel: &str) -> Option<(u64, u64)> {
        self.inner.lock().unwrap().progress.get(rel.trim_matches('/')).copied()
    }

    pub fn history(&self) -> Vec<HistoryEntry> { self.inner.lock().unwrap().history.clone() }

    // ---- downloads --------------------------------------------------------------------------------------------------

    fn part_path(&self, rel: &str) -> PathBuf {
        self.root.join("partial").join(format!("{}.part", pct_encode_path(rel).replace('/', "%2F")))
    }

    fn remote_meta(&self, rel: &str) -> Result<(String, u64, u64), DavError> {
        if let Some(f) = self.inner.lock().unwrap().meta.files.get(rel) {
            if !f.etag.is_empty() { return Ok((f.etag.clone(), f.size, f.mtime)); }
        }
        match self.client.propfind(rel, 0, None)? {
            Listing::Fresh { resources, .. } => resources.into_iter().next().map(|r| (r.etag, r.size, r.mtime)).ok_or(DavError::NotFound),
            Listing::NotModified => Err(DavError::NotFound),
        }
    }

    /// Download `rel` into the cache. Progress is reported as (done, total). `cancel` removes the partial download; a failure
    /// or a pause keeps it, out of sight in `partial/`, so the next attempt resumes with a Range request.
    pub fn download(&self, rel: &str, cancel: &AtomicBool, progress: &mut dyn FnMut(u64, u64)) -> Result<PathBuf, DownloadError> {
        let rel = rel.trim_matches('/').to_string();
        let (etag, size, mtime) = self.remote_meta(&rel).map_err(DownloadError::Dav)?;
        let part = self.part_path(&rel);
        let side = part.with_extension("json");
        let mut offset = 0u64;
        if let (Ok(m), Ok(s)) = (std::fs::metadata(&part), std::fs::read_to_string(&side)) {
            if s.trim() == etag && m.len() <= size { offset = m.len(); }
        }
        if offset == 0 { let _ = std::fs::remove_file(&part); }
        let _ = std::fs::write(&side, &etag);
        self.inner.lock().unwrap().progress.insert(rel.clone(), (offset, size));
        let result = self.fetch(&rel, &part, &etag, offset, size, cancel, progress);
        let mut g = self.inner.lock().unwrap();
        g.progress.remove(&rel);
        match result {
            Ok(got_etag) => {
                let dest = self.tree_path(&rel);
                if let Some(p) = dest.parent() { let _ = std::fs::create_dir_all(p); }
                std::fs::rename(&part, &dest).map_err(|e| DownloadError::Io(e.to_string()))?;
                let _ = std::fs::remove_file(&side);
                set_mtime(&dest, mtime);
                let pinned = g.meta.files.get(&rel).map(|f| f.pinned).unwrap_or(false);
                let sig = sig_of(&dest).unwrap_or((size, mtime as i64));
                g.meta.files.insert(rel.clone(), FileMeta { etag: if got_etag.is_empty() { etag } else { got_etag }, size, mtime, hydrated: true, pinned, sig });
                g.settings.queue.retain(|q| q != &rel);
                self.note(&mut g, "download", &rel, &format!("{size} bytes"));
                self.save(&g);
                Ok(dest)
            }
            Err(DownloadError::Cancelled) => {
                let _ = std::fs::remove_file(&part);
                let _ = std::fs::remove_file(&side);
                Err(DownloadError::Cancelled)
            }
            Err(e) => Err(e),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fetch(&self, rel: &str, part: &Path, etag: &str, mut offset: u64, size: u64, cancel: &AtomicBool, progress: &mut dyn FnMut(u64, u64)) -> Result<String, DownloadError> {
        let mut got_etag = etag.to_string();
        if !(offset == size && size > 0) {
            let resp = self.client.get(rel, offset).map_err(DownloadError::Dav)?;
            got_etag = resp.etag.clone();
            if offset > 0 && resp.status != 206 { offset = 0; }
            let mut file = if offset > 0 {
                std::fs::OpenOptions::new().append(true).open(part).map_err(|e| DownloadError::Io(e.to_string()))?
            } else {
                std::fs::File::create(part).map_err(|e| DownloadError::Io(e.to_string()))?
            };
            let total = if resp.total > 0 { resp.total } else { size };
            let mut reader = resp.reader;
            let mut buf = vec![0u8; 32 * 1024];
            let mut done = offset;
            loop {
                if cancel.load(Ordering::SeqCst) { return Err(DownloadError::Cancelled); }
                if self.paused_flag.load(Ordering::SeqCst) { return Err(DownloadError::Paused); }
                let n = reader.read(&mut buf).map_err(|e| DownloadError::Dav(DavError::Network(e.to_string())))?;
                if n == 0 { break; }
                file.write_all(&buf[..n]).map_err(|e| DownloadError::Io(e.to_string()))?;
                done += n as u64;
                self.inner.lock().unwrap().progress.insert(rel.to_string(), (done, total));
                progress(done, total);
            }
            file.flush().ok();
            if done < total {
                return Err(DownloadError::Dav(DavError::Network("the connection closed before the whole file arrived".into())));
            }
        }
        Ok(got_etag)
    }

    /// Open a file on demand: a metered connection asks first (`confirmed`), anything else downloads at once. Explicit opens
    /// are not held back by Pause sync.
    pub fn open(&self, rel: &str, net: &dyn Network, confirmed: bool, cancel: &AtomicBool, progress: &mut dyn FnMut(u64, u64)) -> Result<PathBuf, OpenError> {
        if self.state(rel) == Availability::AvailableOffline {
            return Ok(self.tree_path(rel));
        }
        if net.metered() && !confirmed {
            return Err(OpenError::NeedsMeteredConfirmation);
        }
        self.download(rel, cancel, progress).map_err(OpenError::Download)
    }

    // ---- offline pins and the queue ---------------------------------------------------------------------------------

    /// Make available offline: pin the file and queue it. It shows Syncing at once.
    pub fn pin(&self, rel: &str) {
        let rel = rel.trim_matches('/').to_string();
        let mut g = self.inner.lock().unwrap();
        g.meta.files.entry(rel.clone()).or_default().pinned = true;
        if !g.settings.queue.contains(&rel) { g.settings.queue.push(rel); }
        self.save(&g);
    }

    /// Run the queue: downloads the queued pins unless sync is paused or the link is metered and not allowed.
    pub fn run_queue(&self, net: &dyn Network) -> usize {
        let mut done = 0;
        loop {
            let next = {
                let g = self.inner.lock().unwrap();
                if g.settings.paused || (net.metered() && !g.settings.allow_metered) { return done; }
                g.settings.queue.first().cloned()
            };
            let Some(rel) = next else { return done };
            match self.download(&rel, &AtomicBool::new(false), &mut |_, _| {}) {
                Ok(_) => done += 1,
                Err(DownloadError::Paused) => return done,
                Err(_) => {
                    // leave it for a later pass, but do not spin on it now
                    return done;
                }
            }
        }
    }

    /// The pinned files that are cached here (the ones a sync pass looks at).
    pub fn pinned_files(&self) -> Vec<String> {
        self.inner.lock().unwrap().meta.files.iter().filter(|(_, f)| f.pinned && f.hydrated).map(|(k, _)| k.clone()).collect()
    }

    pub fn queued(&self) -> Vec<String> { self.inner.lock().unwrap().settings.queue.clone() }

    /// Free up space: delete only the cached bytes; the remote file stays and the file is online only again.
    pub fn free_up(&self, rel: &str) {
        let rel = rel.trim_matches('/').to_string();
        let mut g = self.inner.lock().unwrap();
        let (size, mtime) = g.meta.files.get(&rel).map(|f| (f.size, f.mtime)).unwrap_or((0, 0));
        if let Some(f) = g.meta.files.get_mut(&rel) {
            f.hydrated = false;
            f.pinned = false;
        }
        g.settings.queue.retain(|q| q != &rel);
        let _ = std::fs::remove_file(self.part_path(&rel));
        let _ = std::fs::remove_file(self.part_path(&rel).with_extension("json"));
        self.write_placeholder(&self.tree_path(&rel), size, mtime);
        self.note(&mut g, "free-up", &rel, "cached bytes removed");
        self.save(&g);
    }

    // ---- pause and metered -----------------------------------------------------------------------------------------

    pub fn paused(&self) -> bool { self.inner.lock().unwrap().settings.paused }

    pub fn set_paused(&self, on: bool) {
        let mut g = self.inner.lock().unwrap();
        g.settings.paused = on;
        self.paused_flag.store(on, Ordering::SeqCst);
        self.save(&g);
    }

    pub fn allow_metered(&self) -> bool { self.inner.lock().unwrap().settings.allow_metered }

    pub fn set_allow_metered(&self, on: bool) {
        let mut g = self.inner.lock().unwrap();
        g.settings.allow_metered = on;
        self.save(&g);
    }

    // ---- sync and conflicts -----------------------------------------------------------------------------------------

    /// Bring a cached file and the server together. A local edit is uploaded only when the server's version is the one it was
    /// based on; when both changed nothing is overwritten and the answer is `Conflict`.
    pub fn sync(&self, rel: &str) -> Result<SyncOutcome, DavError> {
        let rel = rel.trim_matches('/').to_string();
        let (fm, path) = {
            let g = self.inner.lock().unwrap();
            (g.meta.files.get(&rel).cloned(), self.tree_path(&rel))
        };
        let Some(fm) = fm.filter(|f| f.hydrated) else { return Ok(SyncOutcome::Unchanged) };
        let local_changed = sig_of(&path).map(|s| s != fm.sig).unwrap_or(false);
        let remote = match self.client.propfind(&rel, 0, None)? {
            Listing::Fresh { resources, .. } => resources.into_iter().next().ok_or(DavError::NotFound)?,
            Listing::NotModified => return Ok(SyncOutcome::Unchanged),
        };
        let remote_changed = remote.etag != fm.etag;
        match (local_changed, remote_changed) {
            (false, false) => Ok(SyncOutcome::Unchanged),
            (false, true) => {
                {
                    let mut g = self.inner.lock().unwrap();
                    if let Some(f) = g.meta.files.get_mut(&rel) { f.hydrated = false; f.etag = remote.etag.clone(); f.size = remote.size; f.mtime = remote.mtime; }
                }
                self.download(&rel, &AtomicBool::new(false), &mut |_, _| {}).map_err(|e| match e { DownloadError::Dav(d) => d, other => DavError::Network(format!("{other:?}")) })?;
                Ok(SyncOutcome::Downloaded)
            }
            (true, false) => {
                let data = std::fs::read(&path).map_err(|e| DavError::Network(e.to_string()))?;
                match self.client.put(&rel, &data, Some(&fm.etag)) {
                    Ok(new_etag) => {
                        let mut g = self.inner.lock().unwrap();
                        let sig = sig_of(&path).unwrap_or(fm.sig);
                        if let Some(f) = g.meta.files.get_mut(&rel) { f.etag = new_etag; f.size = data.len() as u64; f.sig = sig; }
                        self.note(&mut g, "upload", &rel, &format!("{} bytes", data.len()));
                        self.save(&g);
                        Ok(SyncOutcome::Uploaded)
                    }
                    Err(DavError::PreconditionFailed) => Ok(SyncOutcome::Conflict),
                    Err(e) => Err(e),
                }
            }
            (true, true) => Ok(SyncOutcome::Conflict),
        }
    }

    /// The stable name of the conflicted copy: "report (conflicted copy).txt", numbered when that name is taken.
    pub fn conflicted_name(&self, rel: &str) -> String {
        let (dir, name) = rel.rsplit_once('/').map(|(d, n)| (d.to_string(), n)).unwrap_or((String::new(), rel));
        let (stem, ext) = name.rsplit_once('.').filter(|(s, _)| !s.is_empty()).map(|(s, e)| (s.to_string(), format!(".{e}"))).unwrap_or((name.to_string(), String::new()));
        let taken = |n: &str| { let r = join_rel(&dir, n); self.tree_path(&r).exists() };
        let first = format!("{stem} (conflicted copy){ext}");
        if !taken(&first) { return join_rel(&dir, &first); }
        (2..).map(|i| format!("{stem} (conflicted copy {i}){ext}")).find(|n| !taken(n)).map(|n| join_rel(&dir, &n)).unwrap()
    }

    /// Keep both: the local version is kept (and uploaded) under the conflicted-copy name; the original name gets the server's
    /// version. Nothing is lost on either side. Returns the conflicted copy's path relative to the account.
    pub fn keep_both(&self, rel: &str) -> Result<String, DavError> {
        let rel = rel.trim_matches('/').to_string();
        let copy = self.conflicted_name(&rel);
        let path = self.tree_path(&rel);
        let data = std::fs::read(&path).map_err(|e| DavError::Network(e.to_string()))?;
        let copy_path = self.tree_path(&copy);
        std::fs::rename(&path, &copy_path).map_err(|e| DavError::Network(e.to_string()))?;
        let new_etag = match self.client.put(&copy, &data, None) {
            Ok(e) => e,
            Err(e) => {
                let _ = std::fs::rename(&copy_path, &path); // nothing is lost: the local copy goes back
                return Err(e);
            }
        };
        {
            let mut g = self.inner.lock().unwrap();
            let sig = sig_of(&copy_path).unwrap_or((data.len() as u64, 0));
            g.meta.files.insert(copy.clone(), FileMeta { etag: new_etag, size: data.len() as u64, mtime: now(), hydrated: true, pinned: true, sig });
            if let Some(f) = g.meta.files.get_mut(&rel) { f.hydrated = false; f.etag.clear(); }
        }
        // the server's version under the original name
        let (etag, size, mtime) = match self.client.propfind(&rel, 0, None)? {
            Listing::Fresh { resources, .. } => resources.into_iter().next().map(|r| (r.etag, r.size, r.mtime)).ok_or(DavError::NotFound)?,
            Listing::NotModified => return Err(DavError::NotFound),
        };
        {
            let mut g = self.inner.lock().unwrap();
            if let Some(f) = g.meta.files.get_mut(&rel) { f.etag = etag; f.size = size; f.mtime = mtime; }
        }
        self.download(&rel, &AtomicBool::new(false), &mut |_, _| {}).map_err(|e| match e { DownloadError::Dav(d) => d, other => DavError::Network(format!("{other:?}")) })?;
        let mut g = self.inner.lock().unwrap();
        self.note(&mut g, "conflict", &rel, &format!("kept both; the local version is {copy}"));
        self.save(&g);
        Ok(copy)
    }

    pub fn quota(&self) -> Result<Quota, DavError> { self.client.quota() }

    // ---- plain operations (the conformance adapter and the app use these) ------------------------------------------

    pub fn upload(&self, rel: &str, data: &[u8]) -> Result<(), DavError> {
        self.client.put(rel.trim_matches('/'), data, None).map(|_| ())
    }

    pub fn rename_remote(&self, from: &str, to: &str) -> Result<(), DavError> {
        self.client.move_to(from.trim_matches('/'), to.trim_matches('/'))
    }

    pub fn delete_remote(&self, rel: &str) -> Result<(), DavError> {
        self.client.delete(rel.trim_matches('/'))
    }
}

/// Share a provider between a worker thread and the window.
pub type Shared = Arc<CloudProvider>;
