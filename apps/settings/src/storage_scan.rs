//! BL3338: the Storage pane's breakdown by category (Apps, Documents, Media, Cache, Other), the cache cleanup and the large files.
//!
//! The scan walks the person's home on a worker thread (the drawing path never waits for it) and the pane reads the answer with
//! `snapshot`. Cleaning the cache and deleting a large file are two steps, as the row asks: `request_clean` / `request_delete` ask,
//! `confirm` does it (and scans again), `cancel` drops the question. Nothing follows a symbolic link, and a file outside the home is
//! never deleted. The cache is `$XDG_CACHE_HOME`, else `~/.cache`.
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// Large files are those of at least this size (100 MB), and the list shows at most this many.
pub const LARGE_MIN: u64 = 100 * 1024 * 1024;
pub const LARGE_LIMIT: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Apps,
    Documents,
    Media,
    Cache,
    Other,
}

impl Category {
    pub const ALL: [Category; 5] = [Category::Apps, Category::Documents, Category::Media, Category::Cache, Category::Other];
    pub fn label(self) -> &'static str {
        match self {
            Category::Apps => "Apps",
            Category::Documents => "Documents",
            Category::Media => "Media",
            Category::Cache => "Cache",
            Category::Other => "Other",
        }
    }
}

/// The bytes of each category, in `Category::ALL` order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Breakdown {
    pub sizes: [u64; 5],
}

impl Breakdown {
    pub fn size(&self, c: Category) -> u64 {
        self.sizes[Category::ALL.iter().position(|x| *x == c).unwrap_or(4)]
    }
    pub fn total(&self) -> u64 {
        self.sizes.iter().sum()
    }
}

/// Where each category lives.
#[derive(Clone, Debug)]
pub struct Layout {
    pub home: PathBuf,
    pub cache: PathBuf,
    pub apps: Vec<PathBuf>,
    pub documents: Vec<PathBuf>,
    pub media: Vec<PathBuf>,
    /// Tests: the installed apps (desktop filename, installed KB) instead of the real list.
    pub installed: Option<Vec<(String, u64)>>,
}

impl Layout {
    pub fn for_home(home: &Path, cache: Option<PathBuf>) -> Layout {
        let h = |p: &str| home.join(p);
        Layout {
            home: home.to_path_buf(),
            cache: cache.unwrap_or_else(|| h(".cache")),
            apps: vec![h(".local/share/flatpak"), h(".var/app"), h(".local/share/applications")],
            documents: vec![h("Documents"), h("Desktop"), h("Downloads")],
            media: vec![h("Pictures"), h("Music"), h("Videos")],
            installed: None,
        }
    }
    pub fn from_env() -> Option<Layout> {
        let home = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from)?;
        let cache = std::env::var_os("XDG_CACHE_HOME").filter(|c| !c.is_empty()).map(PathBuf::from);
        Some(Layout::for_home(&home, cache))
    }
}

/// The bytes under `path` (a file's own length; nothing behind a symbolic link is counted).
pub fn dir_size(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return 0 };
    if meta.file_type().is_symlink() {
        return 0;
    }
    if !meta.is_dir() {
        return meta.len();
    }
    std::fs::read_dir(path).map(|rd| rd.flatten().map(|e| dir_size(&e.path())).sum()).unwrap_or(0)
}

fn sum(paths: &[PathBuf]) -> u64 {
    paths.iter().map(|p| dir_size(p)).sum()
}

/// The five categories: Other is what the home holds beyond the rest.
pub fn breakdown(l: &Layout) -> Breakdown {
    let (apps, documents, media, cache) = (sum(&l.apps), sum(&l.documents), sum(&l.media), dir_size(&l.cache));
    let inside = |p: &PathBuf| p.starts_with(&l.home);
    let counted: u64 = [(&l.apps, apps), (&l.documents, documents), (&l.media, media)].iter().filter(|(v, _)| v.iter().all(inside)).map(|(_, n)| *n).sum::<u64>()
        + if inside(&l.cache) { cache } else { 0 };
    let other = dir_size(&l.home).saturating_sub(counted);
    Breakdown { sizes: [apps, documents, media, cache, other] }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LargeFile {
    pub path: PathBuf,
    pub size: u64,
    /// Seconds since the file was last modified (None when the file system does not say).
    pub modified_secs_ago: Option<u64>,
}

fn walk(dir: &Path, min: u64, out: &mut Vec<LargeFile>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let Ok(meta) = std::fs::symlink_metadata(e.path()) else { continue };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            walk(&e.path(), min, out);
        } else if meta.len() >= min {
            let modified_secs_ago = meta.modified().ok().and_then(|m| std::time::SystemTime::now().duration_since(m).ok()).map(|d| d.as_secs());
            out.push(LargeFile { path: e.path(), size: meta.len(), modified_secs_ago });
        }
    }
}

/// The biggest files of at least `min` bytes under `root`, largest first, at most `limit`.
pub fn large_files(root: &Path, min: u64, limit: usize) -> Vec<LargeFile> {
    let mut v = Vec::new();
    walk(root, min, &mut v);
    v.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    v.truncate(limit);
    v
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanResult {
    pub freed: u64,
    pub removed: usize,
    pub failed: usize,
}

/// Remove what the cache holds (not the directory itself, not through a symbolic link). The home itself and the root are refused.
pub fn clean_cache(l: &Layout) -> Result<CleanResult, String> {
    let cache = &l.cache;
    if !cache.is_absolute() || cache == &l.home || cache.components().count() < 3 {
        return Err(format!("{} is not a cache directory", cache.display()));
    }
    let meta = std::fs::symlink_metadata(cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(format!("{} is not a cache directory", cache.display()));
    }
    let mut r = CleanResult::default();
    for e in std::fs::read_dir(cache).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        let size = dir_size(&p);
        let meta = std::fs::symlink_metadata(&p);
        let done = match meta {
            Ok(m) if m.is_dir() && !m.file_type().is_symlink() => std::fs::remove_dir_all(&p),
            Ok(_) => std::fs::remove_file(&p),
            Err(e) => Err(e),
        };
        match done {
            Ok(()) => {
                r.freed += size;
                r.removed += 1;
            }
            Err(_) => r.failed += 1,
        }
    }
    Ok(r)
}

/// Delete one file of the large list: a regular file inside the home, never a link.
pub fn delete_large(l: &Layout, path: &Path) -> Result<u64, String> {
    if !path.starts_with(&l.home) || path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err(format!("{} is outside your home folder", path.display()));
    }
    let meta = std::fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a file", path.display()));
    }
    std::fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(meta.len())
}

// ---- the cleanup suggestions (docs/design/system-errors.md 4.3) ----------------------------------------------------------------

/// Applications not launched in this many days, and Downloads items older than this many.
pub const UNUSED_DAYS: u64 = 90;
pub const OLD_DOWNLOAD_DAYS: u64 = 30;
/// Files smaller than this are not looked at for duplicates.
pub const DUPLICATE_MIN: u64 = 1024 * 1024;
const DUPLICATE_FILE_CAP: usize = 4000;

/// How many things, and how many bytes they hold.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub items: usize,
    pub bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Suggestions {
    /// What the cache (thumbnails included) holds.
    pub temp: u64,
    pub large: Count,
    pub unused: Count,
    pub duplicates: Count,
    pub old_downloads: Count,
    /// The folder of the first duplicate found (what "Duplicate files" opens).
    pub first_duplicate_dir: Option<PathBuf>,
}

/// The top-level items of `downloads` last changed more than `days` days before `now`.
pub fn old_downloads(downloads: &Path, now: std::time::SystemTime, days: u64) -> Count {
    let mut c = Count::default();
    let Ok(rd) = std::fs::read_dir(downloads) else { return c };
    for e in rd.flatten() {
        let Ok(meta) = std::fs::symlink_metadata(e.path()) else { continue };
        let age = meta.modified().ok().and_then(|m| now.duration_since(m).ok()).map(|d| d.as_secs() / 86_400);
        if age.is_some_and(|d| d >= days) {
            c.items += 1;
            c.bytes += dir_size(&e.path());
        }
    }
    c
}

fn collect_files(dir: &Path, skip: &[PathBuf], out: &mut Vec<(PathBuf, u64)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if skip.iter().any(|s| p.starts_with(s)) {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_files(&p, skip, out);
        } else {
            out.push((p, meta.len()));
        }
    }
}

fn digest(path: &Path) -> Option<[u8; 32]> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(h.finalize().into())
}

/// Content-identical files of at least `min` bytes under `roots`: how many extra copies there are and the bytes they waste, and the
/// folder of one of them. Same size first, then the content's SHA-256.
pub fn duplicates(roots: &[PathBuf], min: u64) -> (Count, Option<PathBuf>) {
    let mut files = Vec::new();
    for r in roots {
        collect_files(r, &[], &mut files);
    }
    files.retain(|(_, n)| *n >= min);
    files.truncate(DUPLICATE_FILE_CAP);
    let mut by_size: std::collections::HashMap<u64, Vec<PathBuf>> = std::collections::HashMap::new();
    for (p, n) in files {
        by_size.entry(n).or_default().push(p);
    }
    let mut count = Count::default();
    let mut first = None;
    for (size, paths) in by_size.into_iter().filter(|(_, v)| v.len() > 1) {
        let mut by_hash: std::collections::HashMap<[u8; 32], Vec<PathBuf>> = std::collections::HashMap::new();
        for p in paths {
            if let Some(d) = digest(&p) {
                by_hash.entry(d).or_default().push(p);
            }
        }
        for (_, same) in by_hash.into_iter().filter(|(_, v)| v.len() > 1) {
            count.items += same.len() - 1;
            count.bytes += size * (same.len() as u64 - 1);
            if first.is_none() {
                first = same[0].parent().map(Path::to_path_buf);
            }
        }
    }
    (count, first)
}

/// The installed apps whose last launch (the launcher's `launcher-recent.json`: app id to epoch seconds) is more than `days` days old.
/// An app the launcher never recorded is not counted: nothing says it is unused.
pub fn unused_apps(apps: &[(String, u64)], uses: &std::collections::HashMap<String, u64>, now_secs: u64, days: u64) -> Count {
    let mut c = Count::default();
    for (filename, kb) in apps {
        let stem = filename.strip_suffix(".desktop").unwrap_or(filename);
        let last = uses.get(filename).or_else(|| uses.get(stem));
        if last.is_some_and(|t| now_secs.saturating_sub(*t) >= days * 86_400) {
            c.items += 1;
            c.bytes += kb * 1024;
        }
    }
    c
}

/// The biggest files of a category (any size), largest first.
pub fn category_files(l: &Layout, cat: Category, limit: usize) -> Vec<LargeFile> {
    let mut files = Vec::new();
    match cat {
        Category::Apps => l.apps.iter().for_each(|d| collect_files(d, &[], &mut files)),
        Category::Documents => l.documents.iter().for_each(|d| collect_files(d, &[], &mut files)),
        Category::Media => l.media.iter().for_each(|d| collect_files(d, &[], &mut files)),
        Category::Cache => collect_files(&l.cache, &[], &mut files),
        Category::Other => {
            let mut skip: Vec<PathBuf> = l.apps.iter().chain(&l.documents).chain(&l.media).cloned().collect();
            skip.push(l.cache.clone());
            collect_files(&l.home, &skip, &mut files);
        }
    }
    files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    files.truncate(limit);
    files
        .into_iter()
        .map(|(path, size)| {
            let modified_secs_ago = std::fs::symlink_metadata(&path).ok().and_then(|m| m.modified().ok()).and_then(|m| std::time::SystemTime::now().duration_since(m).ok()).map(|d| d.as_secs());
            LargeFile { path, size, modified_secs_ago }
        })
        .collect()
}

fn suggestions_for(l: &Layout, large: &[LargeFile], breakdown: &Breakdown) -> Suggestions {
    let now = std::time::SystemTime::now();
    let now_secs = now.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let installed = match &l.installed {
        Some(v) => v.clone(),
        None if cfg!(test) => Vec::new(),
        None => crate::installed_apps::list_installed_apps().into_iter().map(|a| (a.filename, a.size_kb.unwrap_or(0))).collect(),
    };
    let uses: std::collections::HashMap<String, u64> = std::fs::read_to_string(l.home.join(".local/share/sankasi/launcher-recent.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let roots: Vec<PathBuf> = l.documents.iter().chain(&l.media).cloned().collect();
    let (duplicates, first_duplicate_dir) = duplicates(&roots, DUPLICATE_MIN);
    Suggestions {
        temp: breakdown.size(Category::Cache),
        large: Count { items: large.len(), bytes: large.iter().map(|f| f.size).sum() },
        unused: unused_apps(&installed, &uses, now_secs, UNUSED_DAYS),
        duplicates,
        old_downloads: old_downloads(&l.home.join("Downloads"), now, OLD_DOWNLOAD_DAYS),
        first_duplicate_dir,
    }
}

// ---- the pane's state ------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    pub breakdown: Breakdown,
    pub large: Vec<LargeFile>,
    /// The ten biggest files of each category (what a click on a segment of the bar shows), in `Category::ALL` order.
    pub by_category: Vec<Vec<LargeFile>>,
    pub suggestions: Suggestions,
}

/// What the pane is asking the person to confirm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Confirm {
    None,
    /// "Clean Cache": how many bytes the cache holds now.
    Clean(u64),
    /// Delete the n-th large file.
    Delete(usize),
}

struct State {
    scan: Option<Scan>,
    rx: Option<Receiver<Scan>>,
    confirm: Confirm,
    last: Option<String>,
    /// A segment of the bar was clicked: the list shows that category's biggest files.
    category: Option<Category>,
    /// The Large files list is highlighted until this moment (a click on the "Large files" suggestion).
    highlight_until: Option<std::time::Instant>,
    /// Tests: the layout to scan instead of the real home.
    layout: Option<Layout>,
}

thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State { scan: None, rx: None, confirm: Confirm::None, last: None, category: None, highlight_until: None, layout: None }) };
}

fn layout() -> Option<Layout> {
    STATE.with(|s| s.borrow().layout.clone()).or_else(|| if cfg!(test) { None } else { Layout::from_env() })
}

fn spawn_scan(l: Layout) -> Receiver<Scan> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("storage-scan".into()).spawn(move || {
        let bd = breakdown(&l);
        let large = large_files(&l.home, LARGE_MIN, LARGE_LIMIT);
        let by_category = Category::ALL.iter().map(|c| category_files(&l, *c, LARGE_LIMIT)).collect();
        let suggestions = suggestions_for(&l, &large, &bd);
        let scan = Scan { breakdown: bd, large, by_category, suggestions };
        let _ = tx.send(scan);
    });
    rx
}

/// Called by the Storage pane every time it draws: starts the scan the first time and takes its answer when it is ready.
/// Returns whether the answer just arrived (the pane draws again).
pub fn ensure_started() -> bool {
    let start = STATE.with(|s| {
        let s = s.borrow();
        s.scan.is_none() && s.rx.is_none()
    });
    if start {
        if let Some(l) = layout() {
            let rx = spawn_scan(l);
            STATE.with(|s| s.borrow_mut().rx = Some(rx));
        }
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let got = match s.rx.as_ref().map(|r| r.try_recv()) {
            Some(Ok(scan)) => Some(scan),
            Some(Err(TryRecvError::Disconnected)) => Some(Scan::default()),
            _ => None,
        };
        match got {
            Some(scan) => {
                s.scan = Some(scan);
                s.rx = None;
                true
            }
            None => false,
        }
    })
}

/// BL9904: whether the pane is still collecting the filesystems and the home (the capture's initial "Calculating…"
/// state): true from the first draw until the scan's answer is in.
pub fn calculating() -> bool {
    STATE.with(|s| s.borrow().scan.is_none())
}

/// The Downloads folder (what "Old downloads" opens).
pub fn home_downloads() -> Option<PathBuf> {
    layout().map(|l| l.home.join("Downloads"))
}

/// The category whose files the list shows (None: the large files).
pub fn selected_category() -> Option<Category> {
    STATE.with(|s| s.borrow().category)
}

/// A click on a segment of the bar: show that category's biggest files; a second click on it goes back to the large files.
pub fn select_category(i: usize) -> Result<String, String> {
    let c = *Category::ALL.get(i).ok_or("No such category")?;
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.category = if s.category == Some(c) { None } else { Some(c) };
        s.confirm = Confirm::None;
    });
    Ok(format!("storage: {}", c.label()))
}

/// The files the list shows now: the selected category's, else the large files.
pub fn displayed() -> Vec<LargeFile> {
    STATE.with(|s| {
        let s = s.borrow();
        let Some(scan) = s.scan.as_ref() else { return Vec::new() };
        match s.category.and_then(|c| Category::ALL.iter().position(|x| *x == c)) {
            Some(i) => scan.by_category.get(i).cloned().unwrap_or_default(),
            None => scan.large.clone(),
        }
    })
}

/// "Large files" in the suggestions: back to the large files, and highlight them for four seconds.
pub fn highlight_large() -> String {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.category = None;
        s.highlight_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(4));
    });
    "large files".into()
}

pub fn highlighting() -> bool {
    STATE.with(|s| s.borrow().highlight_until.is_some_and(|t| std::time::Instant::now() < t))
}

/// The scan so far (None while it runs for the first time).
pub fn snapshot() -> Option<Scan> {
    STATE.with(|s| s.borrow().scan.clone())
}

pub fn confirm_state() -> Confirm {
    STATE.with(|s| s.borrow().confirm.clone())
}

/// The n-th large file's folder, for "Reveal".
pub fn reveal_dir(i: usize) -> Option<PathBuf> {
    displayed().get(i).and_then(|f| f.path.parent().map(Path::to_path_buf))
}

/// The outcome line of the last cleanup or deletion.
pub fn last_message() -> Option<String> {
    STATE.with(|s| s.borrow().last.clone())
}

fn rescan() {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.rx = None;
        s.scan = None;
    });
    ensure_started();
}

/// "Clean Cache" was pressed: ask first.
pub fn request_clean() -> Result<String, String> {
    let l = layout().ok_or("No home folder")?;
    let size = dir_size(&l.cache);
    STATE.with(|s| s.borrow_mut().confirm = Confirm::Clean(size));
    Ok(format!("clean cache: confirm removing {} bytes", size))
}

/// Delete was pressed on the n-th large file: ask first.
pub fn request_delete(i: usize) -> Result<String, String> {
    let known = displayed().len();
    if i >= known {
        return Err("That file is no longer in the list".into());
    }
    STATE.with(|s| s.borrow_mut().confirm = Confirm::Delete(i));
    Ok("delete: confirm".into())
}

pub fn cancel() -> String {
    STATE.with(|s| s.borrow_mut().confirm = Confirm::None);
    "cancelled".into()
}

/// The confirmation was accepted: do what was asked, then scan again so the sizes and the list are the new ones.
pub fn confirm() -> Result<String, String> {
    let what = STATE.with(|s| std::mem::replace(&mut s.borrow_mut().confirm, Confirm::None));
    let l = layout().ok_or("No home folder")?;
    let message = match what {
        Confirm::None => return Err("Nothing to confirm".into()),
        Confirm::Clean(_) => {
            let r = clean_cache(&l)?;
            format!("Cache cleaned: {} bytes freed{}", r.freed, if r.failed > 0 { format!(" ({} items could not be removed)", r.failed) } else { String::new() })
        }
        Confirm::Delete(i) => {
            let file = displayed().get(i).cloned().ok_or("That file is no longer in the list")?;
            let freed = delete_large(&l, &file.path)?;
            format!("Deleted {}: {} bytes freed", file.path.display(), freed)
        }
    };
    STATE.with(|s| s.borrow_mut().last = Some(message.clone()));
    rescan();
    Ok(message)
}

/// Tests: scan this layout instead of the real home, from a clean state.
#[cfg(test)]
pub fn use_layout(l: Option<Layout>) {
    STATE.with(|s| *s.borrow_mut() = State { scan: None, rx: None, confirm: Confirm::None, last: None, category: None, highlight_until: None, layout: l });
}

#[cfg(test)]
#[path = "bl3338_tests.rs"]
mod bl3338_tests;
