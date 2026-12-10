//! What Photos reads and does outside itself, each behind a trait with a fixture beside it: where the photos come from, how a picture is
//! handed to the Image Viewer, and how a thumbnail is made. The library model itself (date sections, selection, prefetch window) is the one
//! BL2878 put in the image-viewer crate's lib; this app is the first thing that runs it.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sankasi_appui::Rect;
use sankasi_image_viewer::{PhotoEntry, PhotoLibrary};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Motion and gesture values. 140 / 220 are look-and-feel section 9 (fast, base); the long press is an input threshold, not a motion.
pub const FAST_MS: f64 = 140.0;
pub const BASE_MS: f64 = 220.0;
pub const LONG_PRESS_MS: f64 = 500.0;
pub const DOUBLE_CLICK_MS: f64 = 400.0;
pub const STANDARD: (f64, f64, f64, f64) = (0.2, 0.8, 0.2, 1.0);

/// cubic-bezier(x1, y1, x2, y2) at time t (0..1): solved for x by bisection.
pub fn bezier(t: f64, (x1, y1, x2, y2): (f64, f64, f64, f64)) -> f64 {
    let t = t.clamp(0.0, 1.0);
    let at = |u: f64, a: f64, b: f64| 3.0 * (1.0 - u) * (1.0 - u) * u * a + 3.0 * (1.0 - u) * u * u * b + u * u * u;
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..30 {
        let mid = (lo + hi) / 2.0;
        if at(mid, x1, x2) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    at((lo + hi) / 2.0, y1, y2)
}

/// Where the library's pictures come from.
pub trait PhotoSource: Send {
    fn photos(&mut self) -> Vec<PhotoEntry>;
    /// The pictures imported through Photos (the Imports place), dated by import.
    fn imports(&mut self) -> Vec<PhotoEntry> {
        vec![]
    }
}

/// `~/Pictures` and the month folders of `~/Pictures/Photos/` (the import destination, BL3013), each read by the library's own loader.
pub struct DirSource {
    pub dirs: Vec<PathBuf>,
    /// the month folders of the import destination, `~/Pictures/Photos/<YYYY-MM>/`
    pub imports: Vec<PathBuf>,
}

impl DirSource {
    pub fn default_dirs() -> DirSource {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let mut dirs = vec![home.join("Pictures")];
        let mut imports = vec![];
        if let Ok(rd) = std::fs::read_dir(home.join("Pictures/Photos")) {
            let mut months: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect();
            months.sort();
            imports = months.clone();
            dirs.extend(months);
        }
        DirSource { dirs, imports }
    }
}

impl PhotoSource for DirSource {
    fn photos(&mut self) -> Vec<PhotoEntry> {
        self.dirs.iter().flat_map(|d| PhotoLibrary::load_from_dir(d).photos).collect()
    }

    fn imports(&mut self) -> Vec<PhotoEntry> {
        import_entries(&self.imports)
    }
}

/// The photos a test gives it; `loads` counts how often the window asked.
#[derive(Clone, Default)]
pub struct FixtureSource {
    pub entries: Vec<PhotoEntry>,
    pub imports: Vec<PhotoEntry>,
}

impl PhotoSource for FixtureSource {
    fn photos(&mut self) -> Vec<PhotoEntry> {
        self.entries.clone()
    }

    fn imports(&mut self) -> Vec<PhotoEntry> {
        self.imports.clone()
    }
}

/// No trash: nothing is listed and deleting fails (the default until the real one is set).
pub struct NoTrash;

impl TrashBackend for NoTrash {
    fn trash(&mut self, _: &Path, _: i64) -> Result<(), String> {
        Err("There is no trash".into())
    }

    fn list(&mut self, _: i64) -> Vec<TrashEntry> {
        vec![]
    }

    fn restore(&mut self, _: &TrashEntry) -> Result<PathBuf, String> {
        Err("There is no trash".into())
    }

    fn purge(&mut self, _: &TrashEntry) -> Result<(), String> {
        Err("There is no trash".into())
    }
}

/// Opens a picture in the Image Viewer. `origin` is the thumbnail's rectangle in this window.
pub trait ViewerLauncher: Send {
    fn open(&mut self, path: &Path, origin: Rect) -> Result<(), String>;
}

/// `sankasi-image-viewer FILE --origin X,Y,W,H` (its existing command line).
pub struct Viewer;

impl ViewerLauncher for Viewer {
    fn open(&mut self, path: &Path, origin: Rect) -> Result<(), String> {
        std::process::Command::new("sankasi-image-viewer")
            .arg(path)
            .arg("--origin")
            .arg(format!("{},{},{},{}", origin.0, origin.1, origin.2, origin.3))
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("The Image Viewer could not be started ({e})"))
    }
}

#[derive(Clone, Default)]
pub struct FixtureViewer {
    pub opened: Arc<Mutex<Vec<(PathBuf, Rect)>>>,
    pub fail: bool,
}

impl ViewerLauncher for FixtureViewer {
    fn open(&mut self, path: &Path, origin: Rect) -> Result<(), String> {
        if self.fail {
            return Err("The Image Viewer could not be started".into());
        }
        self.opened.lock().unwrap().push((path.to_path_buf(), origin));
        Ok(())
    }
}

/// A decoded thumbnail: `size` x `size` pixels (cover-cropped square), ARGB.
pub struct Thumb {
    pub size: u32,
    pub px: Vec<u32>,
}

/// Decode `path` into a square thumbnail of `size` px, cropped to fill. None when the file is not a readable picture.
pub fn make_thumb(path: &Path, size: u32) -> Option<Thumb> {
    let img = image::open(path).ok()?;
    let t = img.resize_to_fill(size, size, image::imageops::FilterType::Triangle).to_rgba8();
    let px = t.pixels().map(|p| 0xFF00_0000 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32).collect();
    Some(Thumb { size, px })
}

// ---------------------------------------------------------------------------
// BL3319: Thumbnail stash with LRU eviction, disk persistence, background regen
// ---------------------------------------------------------------------------

/// BL3319: Maximum number of thumbnails held in memory.
pub const THUMB_STASH_CAPACITY: usize = 500;

/// BL3319: Disk cache size limit in bytes (50 MB).
pub const DISK_CACHE_LIMIT: u64 = 50 * 1024 * 1024;

/// BL3319: Default thumbnail size for the stash (256×256 px).
pub const THUMB_SIZE: u32 = 256;

/// BL3319: An LRU-ordered thumbnail cache with disk persistence.
pub struct ThumbStash {
    /// In-memory entries keyed by `(canonical_path, size)`. LRU order: MRU at back.
    pub(crate) entries: Vec<(ThumbKey, Option<Thumb>)>,
    /// Disk cache directory.
    pub(crate) cache_dir: PathBuf,
}

type ThumbKey = (PathBuf, u32);

impl ThumbStash {
    /// Create a new stash with default capacity and disk cache location.
    pub fn new() -> Self {
        let cache_dir = Self::default_cache_dir();
        let _ = std::fs::create_dir_all(&cache_dir);
        Self {
            entries: Vec::with_capacity(THUMB_STASH_CAPACITY),
            cache_dir,
        }
    }

    fn default_cache_dir() -> PathBuf {
        let base = std::env::var_os("XDG_CACHE_HOME")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
            });
        base.join("sankasi/photos/thumbs")
    }

    /// Number of thumbnails currently held in memory.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Look up a thumbnail. Returns `Some(Some(thumb))` on hit, `Some(None)`
    /// if the entry exists but decoding failed, or `None` if not cached.
    /// A hit promotes the entry to most-recently-used.
    pub fn get(&mut self, path: &Path, size: u32) -> Option<&Option<Thumb>> {
        let key = (path.to_path_buf(), size);
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &key) {
            let entry = self.entries.remove(pos);
            self.entries.push(entry);
            self.entries.last().map(|(_, v)| v)
        } else {
            None
        }
    }

    /// Insert a decoded thumbnail, evicting LRU entries if over capacity.
    pub fn insert(&mut self, path: PathBuf, size: u32, thumb: Option<Thumb>) {
        let key = (path.clone(), size);
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &key) {
            self.entries.remove(pos);
        }
        while self.entries.len() >= THUMB_STASH_CAPACITY {
            if let Some(evicted_key) = self.entries.first().map(|(k, _)| k.clone()) {
                self.entries.remove(0);
                let _ = std::fs::remove_file(self.disk_path(&evicted_key));
            }
        }
        self.entries.push((key.clone(), thumb));
        if let Some(ref t) = self.entries.last().and_then(|(_, v)| v.as_ref()) {
            let disk_path = self.disk_path(&key);
            let px = t.px.clone();
            let sz = t.size;
            let _ = std::thread::spawn(move || {
                Self::write_disk_cache(&disk_path, &px, sz);
            });
        }
    }

    /// Try to load a thumbnail from the disk cache.
    pub fn load_from_disk(&self, path: &Path, size: u32) -> Option<Option<Thumb>> {
        let key = (path.to_path_buf(), size);
        let disk_path = self.disk_path(&key);
        if !disk_path.exists() {
            return None;
        }
        let data = std::fs::read(&disk_path).ok()?;
        if data.len() < 4 {
            return Some(None);
        }
        let stored_size = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        if stored_size != size {
            return Some(None);
        }
        let px_data = &data[4..];
        let expected_len = (size * size) as usize * 4;
        if px_data.len() != expected_len {
            return Some(None);
        }
        let px: Vec<u32> = px_data
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        Some(Some(Thumb { size, px }))
    }

    pub(crate) fn disk_path(&self, key: &ThumbKey) -> PathBuf {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut h = DefaultHasher::new();
        key.hash(&mut h);
        let hash = h.finish();
        self.cache_dir.join(format!("{:016x}_{}.argb", hash, key.1))
    }

    pub(crate) fn write_disk_cache(path: &Path, px: &[u32], size: u32) {
        let mut data = Vec::with_capacity(4 + px.len() * 4);
        data.extend_from_slice(&size.to_le_bytes());
        for &p in px {
            data.extend_from_slice(&p.to_le_bytes());
        }
        let tmp = path.with_extension("argb.tmp");
        if std::fs::write(&tmp, &data).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
        Self::enforce_disk_limit(path.parent().unwrap_or(Path::new(".")), DISK_CACHE_LIMIT);
    }

    fn enforce_disk_limit(dir: &Path, limit: u64) {
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.path()
                    .extension()
                    .map(|ext| ext == "argb")
                    .unwrap_or(false)
            })
            .collect();
        let total: u64 = files
            .iter()
            .filter_map(|f| f.metadata().ok().map(|m| m.len()))
            .sum();
        if total <= limit {
            return;
        }
        files.sort_by_key(|f| {
            f.metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
        });
        let mut freed = 0u64;
        for f in &files {
            if total - freed <= limit {
                break;
            }
            if let Ok(meta) = f.metadata() {
                let len = meta.len();
                if std::fs::remove_file(f.path()).is_ok() {
                    freed += len;
                }
            }
        }
    }

    /// Total disk cache size in bytes.
    pub fn disk_cache_size(&self) -> u64 {
        std::fs::read_dir(&self.cache_dir)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.path()
                    .extension()
                    .map(|ext| ext == "argb")
                    .unwrap_or(false)
            })
            .filter_map(|f| f.metadata().ok().map(|m| m.len()))
            .sum()
    }
}

impl Default for ThumbStash {
    fn default() -> Self {
        Self::new()
    }
}

/// A user-made album: a name, the pictures in it and when it last changed (the sidebar sorts on that, newest first).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Album {
    pub id: u64,
    pub name: String,
    pub modified_secs: u64,
    pub photos: Vec<PathBuf>,
}

/// Where albums are kept.
pub trait AlbumStore: Send {
    fn load(&mut self) -> Vec<Album>;
    fn save(&mut self, albums: &[Album]);
}

/// `$XDG_DATA_HOME/sankasi/photos/albums.json` (default `~/.local/share/...`).
pub struct JsonStore(pub PathBuf);

impl JsonStore {
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("XDG_DATA_HOME").filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
        base.join("sankasi/photos/albums.json")
    }
}

impl AlbumStore for JsonStore {
    fn load(&mut self) -> Vec<Album> {
        std::fs::read_to_string(&self.0).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    fn save(&mut self, albums: &[Album]) {
        if let Some(d) = self.0.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        // written beside and renamed over, so a crash never leaves half a file
        let tmp = self.0.with_extension("json.tmp");
        if serde_json::to_vec_pretty(albums).ok().and_then(|b| std::fs::write(&tmp, b).ok()).is_some() {
            let _ = std::fs::rename(&tmp, &self.0);
        }
    }
}

#[derive(Clone, Default)]
pub struct FixtureStore {
    pub albums: Arc<Mutex<Vec<Album>>>,
    pub saves: Arc<std::sync::atomic::AtomicUsize>,
}

impl AlbumStore for FixtureStore {
    fn load(&mut self) -> Vec<Album> {
        self.albums.lock().unwrap().clone()
    }

    fn save(&mut self, albums: &[Album]) {
        *self.albums.lock().unwrap() = albums.to_vec();
        self.saves.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

// ---- sharing ----

#[derive(Clone, Debug, PartialEq)]
pub enum TargetKind {
    /// copy the pictures into a folder
    Files,
    /// start the application (its Exec line) with the pictures
    Launch(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShareTarget {
    pub id: String,
    pub name: String,
    /// a Fluent icon name
    pub icon: String,
    pub kind: TargetKind,
}

/// What the share sheet leans on: the installed targets, starting one, and asking where Files should copy to.
pub trait ShareBackend: Send {
    fn targets(&mut self) -> Vec<ShareTarget>;
    fn launch(&mut self, exec: &str, paths: &[PathBuf]) -> Result<(), String>;
    /// the folder the person chose for Files; None when they backed out
    fn choose_dir(&mut self) -> Option<PathBuf>;
}

/// Files, and every installed application whose desktop entry says `X-Sankasi-Share=true` (Mail, Bluetooth, social apps).
pub struct DesktopShare;

fn icon_for_app(name: &str) -> &'static str {
    let n = name.to_lowercase();
    if n.contains("mail") {
        "mail"
    } else if n.contains("bluetooth") {
        "bluetooth"
    } else if n.contains("chat") || n.contains("message") {
        "chat"
    } else {
        "share"
    }
}

/// `Name=` and `Exec=` of a desktop entry that opts in to sharing.
pub fn parse_share_entry(text: &str) -> Option<(String, String)> {
    let (mut name, mut exec, mut share) = (None, None, false);
    for l in text.lines() {
        if let Some(v) = l.strip_prefix("Name=") {
            name.get_or_insert(v.trim().to_string());
        } else if let Some(v) = l.strip_prefix("Exec=") {
            exec.get_or_insert(v.trim().to_string());
        } else if l.trim() == "X-Sankasi-Share=true" {
            share = true;
        }
    }
    share.then(|| name.zip(exec)).flatten()
}

/// The Exec line with the file codes replaced by the pictures and the other field codes dropped.
pub fn exec_args(exec: &str, paths: &[PathBuf]) -> Vec<String> {
    let mut out = vec![];
    for tok in exec.split_whitespace() {
        match tok {
            "%f" | "%u" => out.extend(paths.first().map(|p| p.to_string_lossy().to_string())),
            "%F" | "%U" => out.extend(paths.iter().map(|p| p.to_string_lossy().to_string())),
            t if t.starts_with('%') && t.len() == 2 => {}
            t => out.push(t.to_string()),
        }
    }
    if !exec.contains('%') {
        out.extend(paths.iter().map(|p| p.to_string_lossy().to_string()));
    }
    out
}

impl ShareBackend for DesktopShare {
    fn targets(&mut self) -> Vec<ShareTarget> {
        let mut out = vec![ShareTarget { id: "files".into(), name: "Files".into(), icon: "folder".into(), kind: TargetKind::Files }];
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        for dir in [PathBuf::from("/usr/share/applications"), home.join(".local/share/applications")] {
            let Ok(rd) = std::fs::read_dir(dir) else { continue };
            let mut found: Vec<ShareTarget> = rd
                .filter_map(|e| e.ok())
                .filter_map(|e| {
                    let text = std::fs::read_to_string(e.path()).ok()?;
                    let (name, exec) = parse_share_entry(&text)?;
                    Some(ShareTarget { id: e.file_name().to_string_lossy().to_string(), icon: icon_for_app(&name).into(), name, kind: TargetKind::Launch(exec) })
                })
                .collect();
            found.sort_by(|a, b| a.name.cmp(&b.name));
            out.extend(found);
        }
        out
    }

    fn launch(&mut self, exec: &str, paths: &[PathBuf]) -> Result<(), String> {
        let args = exec_args(exec, paths);
        let (prog, rest) = args.split_first().ok_or("The share target has no command")?;
        std::process::Command::new(prog).args(rest).spawn().map(|_| ()).map_err(|e| format!("Could not start {prog} ({e})"))
    }

    /// No folder chooser is wired yet (the file portal's), so Files copies into one fixed folder.
    fn choose_dir(&mut self) -> Option<PathBuf> {
        let dir = PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Documents/Shared photos");
        std::fs::create_dir_all(&dir).ok().map(|_| dir)
    }
}

#[derive(Clone, Default)]
pub struct FixtureShare {
    pub targets: Vec<ShareTarget>,
    pub dir: Option<PathBuf>,
    pub launched: Arc<Mutex<Vec<(String, Vec<PathBuf>)>>>,
}

impl ShareBackend for FixtureShare {
    fn targets(&mut self) -> Vec<ShareTarget> {
        self.targets.clone()
    }

    fn launch(&mut self, exec: &str, paths: &[PathBuf]) -> Result<(), String> {
        self.launched.lock().unwrap().push((exec.to_string(), paths.to_vec()));
        Ok(())
    }

    fn choose_dir(&mut self) -> Option<PathBuf> {
        self.dir.clone()
    }
}

/// Copying pictures into a folder a chunk at a time: each file is written as `.name.part` and renamed when whole, so the folder never holds half
/// a picture; `cancel` removes the part file and every picture this job already finished.
pub struct CopyJob {
    files: Vec<PathBuf>,
    dest: PathBuf,
    next: usize,
    cur: Option<(std::fs::File, std::fs::File, PathBuf, PathBuf)>,
    created: Vec<PathBuf>,
    total: u64,
    done: u64,
}

pub const COPY_CHUNK: usize = 256 * 1024;

impl CopyJob {
    pub fn new(files: Vec<PathBuf>, dest: PathBuf) -> CopyJob {
        let total = files.iter().filter_map(|f| std::fs::metadata(f).ok()).map(|m| m.len()).sum();
        CopyJob { files, dest, next: 0, cur: None, created: vec![], total, done: 0 }
    }

    pub fn progress(&self) -> f32 {
        if self.total == 0 {
            return if self.next >= self.files.len() { 1.0 } else { 0.0 };
        }
        (self.done as f32 / self.total as f32).min(1.0)
    }

    pub fn finished(&self) -> bool {
        self.next >= self.files.len() && self.cur.is_none()
    }

    pub fn created(&self) -> &[PathBuf] {
        &self.created
    }

    fn unique(&self, name: &std::ffi::OsStr) -> PathBuf {
        let p = self.dest.join(name);
        if !p.exists() && !self.created.contains(&p) {
            return p;
        }
        let path = Path::new(name);
        let (stem, ext) = (path.file_stem().unwrap_or(name).to_string_lossy().to_string(), path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default());
        (2..).map(|n| self.dest.join(format!("{stem} ({n}){ext}"))).find(|c| !c.exists() && !self.created.contains(c)).unwrap()
    }

    /// Copy one chunk. Ok(true) when everything is copied.
    pub fn step(&mut self) -> Result<bool, String> {
        use std::io::{Read, Write};
        if self.cur.is_none() {
            let Some(src) = self.files.get(self.next).cloned() else { return Ok(true) };
            let name = src.file_name().ok_or("A picture has no name")?.to_os_string();
            let fin = self.unique(&name);
            let tmp = self.dest.join(format!(".{}.part", fin.file_name().unwrap().to_string_lossy()));
            let r = std::fs::File::open(&src).map_err(|e| format!("Could not read {} ({e})", src.display()))?;
            let w = std::fs::File::create(&tmp).map_err(|e| format!("Could not write to {} ({e})", self.dest.display()))?;
            self.cur = Some((r, w, tmp, fin));
        }
        let (r, w, tmp, fin) = self.cur.as_mut().unwrap();
        let mut buf = vec![0u8; COPY_CHUNK];
        let n = r.read(&mut buf).map_err(|e| e.to_string())?;
        if n > 0 {
            w.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            self.done += n as u64;
            return Ok(false);
        }
        let (tmp, fin) = (tmp.clone(), fin.clone());
        self.cur = None;
        std::fs::rename(&tmp, &fin).map_err(|e| e.to_string())?;
        self.created.push(fin);
        self.next += 1;
        Ok(self.next >= self.files.len())
    }

    /// Undo: no part file and none of this job's copies stay.
    pub fn cancel(&mut self) {
        if let Some((_, _, tmp, _)) = self.cur.take() {
            let _ = std::fs::remove_file(tmp);
        }
        for f in self.created.drain(..) {
            let _ = std::fs::remove_file(f);
        }
    }
}

// ---- favourites, the trash and imports (docs/design/photos-edit-slideshow.md section 3) ----

/// Which pictures are favourites.
pub trait FavouritesStore: Send {
    fn load(&mut self) -> std::collections::HashSet<PathBuf>;
    fn save(&mut self, favs: &std::collections::HashSet<PathBuf>);
}

/// `$XDG_DATA_HOME/sankasi/photos/favourites.json`, a list of paths.
/// The slideshow's end behaviour, kept across sessions (docs/design/photos-slideshow-repeat.md section 6): loop unless the person chose stop.
pub struct SlideshowPrefs(pub PathBuf);

impl SlideshowPrefs {
    pub fn default_path() -> PathBuf {
        JsonStore::default_path().with_file_name("slideshow.json")
    }

    pub fn load(&self) -> sankasi_photos::PlaylistEndBehavior {
        let v: Option<serde_json::Value> = std::fs::read_to_string(&self.0).ok().and_then(|s| serde_json::from_str(&s).ok());
        match v.as_ref().and_then(|v| v["end"].as_str()) {
            Some("stop") => sankasi_photos::PlaylistEndBehavior::Stop,
            _ => sankasi_photos::PlaylistEndBehavior::Loop,
        }
    }

    pub fn save(&self, e: sankasi_photos::PlaylistEndBehavior) {
        if let Some(d) = self.0.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let word = if e == sankasi_photos::PlaylistEndBehavior::Stop { "stop" } else { "loop" };
        let tmp = self.0.with_extension("json.tmp");
        if std::fs::write(&tmp, format!("{{\"end\": \"{word}\"}}\n")).is_ok() {
            let _ = std::fs::rename(&tmp, &self.0);
        }
    }
}

pub struct JsonFavourites(pub PathBuf);

impl JsonFavourites {
    pub fn default_path() -> PathBuf {
        JsonStore::default_path().with_file_name("favourites.json")
    }
}

impl FavouritesStore for JsonFavourites {
    fn load(&mut self) -> std::collections::HashSet<PathBuf> {
        std::fs::read_to_string(&self.0).ok().and_then(|s| serde_json::from_str::<Vec<PathBuf>>(&s).ok()).unwrap_or_default().into_iter().collect()
    }

    fn save(&mut self, favs: &std::collections::HashSet<PathBuf>) {
        if let Some(d) = self.0.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let mut v: Vec<&PathBuf> = favs.iter().collect();
        v.sort();
        let tmp = self.0.with_extension("json.tmp");
        if serde_json::to_vec_pretty(&v).ok().and_then(|b| std::fs::write(&tmp, b).ok()).is_some() {
            let _ = std::fs::rename(&tmp, &self.0);
        }
    }
}

#[derive(Clone, Default)]
pub struct FixtureFavourites {
    pub set: Arc<Mutex<std::collections::HashSet<PathBuf>>>,
}

impl FavouritesStore for FixtureFavourites {
    fn load(&mut self) -> std::collections::HashSet<PathBuf> {
        self.set.lock().unwrap().clone()
    }

    fn save(&mut self, favs: &std::collections::HashSet<PathBuf>) {
        *self.set.lock().unwrap() = favs.clone();
    }
}

/// A picture in the trash: where it is now, where it came from and when it was deleted.
#[derive(Clone, Debug, PartialEq)]
pub struct TrashEntry {
    pub path: PathBuf,
    pub original: PathBuf,
    pub deleted_secs: i64,
}

/// Deleted pictures stay 30 days.
pub const TRASH_RETENTION_SECS: i64 = 30 * 86400;

/// The picture trash. The freedesktop one (`$XDG_DATA_HOME/Trash/files` with `info/<name>.trashinfo`) in the real app; tests give it a folder.
pub trait TrashBackend: Send {
    fn trash(&mut self, path: &Path, now_secs: i64) -> Result<(), String>;
    /// The pictures in the trash, newest deletion first; those past the retention are purged first.
    fn list(&mut self, now_secs: i64) -> Vec<TrashEntry>;
    fn restore(&mut self, e: &TrashEntry) -> Result<PathBuf, String>;
    fn purge(&mut self, e: &TrashEntry) -> Result<(), String>;
}

pub struct FreedesktopTrash {
    pub base: PathBuf,
}

impl FreedesktopTrash {
    pub fn user() -> FreedesktopTrash {
        let data = std::env::var_os("XDG_DATA_HOME").filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
        FreedesktopTrash { base: data.join("Trash") }
    }

    fn files(&self) -> PathBuf {
        self.base.join("files")
    }

    fn info(&self) -> PathBuf {
        self.base.join("info")
    }
}

/// "2026-11-28T09:30:00" from Unix seconds (UTC), and back.
pub fn iso_from_secs(t: i64) -> String {
    let (days, rem) = (t.div_euclid(86400), t.rem_euclid(86400));
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

pub fn secs_from_iso(s: &str) -> Option<i64> {
    let (date, time) = s.split_once('T')?;
    let d: Vec<i64> = date.split('-').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let t: Vec<i64> = time.split(':').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    (d.len() == 3 && t.len() == 3).then(|| days_from_civil(d[0], d[1], d[2]) * 86400 + t[0] * 3600 + t[1] * 60 + t[2])
}

pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// "Expires November 28" style date for a deletion time: 30 days on.
pub fn expiry_label(deleted_secs: i64) -> String {
    let (_, m, d) = civil_from_days((deleted_secs + TRASH_RETENTION_SECS).div_euclid(86400));
    let months = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    format!("Expires {} {d}", months[(m - 1) as usize])
}

fn is_picture(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tif" | "tiff"))
}

fn encode_path(p: &Path) -> String {
    let mut out = String::new();
    for b in p.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn decode_path(s: &str) -> PathBuf {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    PathBuf::from(String::from_utf8_lossy(&out).into_owned())
}

impl TrashBackend for FreedesktopTrash {
    fn trash(&mut self, path: &Path, now_secs: i64) -> Result<(), String> {
        std::fs::create_dir_all(self.files()).and_then(|_| std::fs::create_dir_all(self.info())).map_err(|e| e.to_string())?;
        let name = path.file_name().ok_or("no file name")?.to_string_lossy().to_string();
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) => (s.to_string(), format!(".{e}")),
            None => (name.clone(), String::new()),
        };
        let target = (1..).map(|n| if n == 1 { name.clone() } else { format!("{stem} {n}{ext}") }).find(|c| !self.files().join(c).exists() && !self.info().join(format!("{c}.trashinfo")).exists()).unwrap();
        let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let info = format!("[Trash Info]\nPath={}\nDeletionDate={}\n", encode_path(&abs), iso_from_secs(now_secs));
        std::fs::write(self.info().join(format!("{target}.trashinfo")), info).map_err(|e| e.to_string())?;
        if std::fs::rename(path, self.files().join(&target)).is_err() {
            // another filesystem: copy, then remove
            std::fs::copy(path, self.files().join(&target)).map_err(|e| e.to_string())?;
            std::fs::remove_file(path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn list(&mut self, now_secs: i64) -> Vec<TrashEntry> {
        let mut out: Vec<TrashEntry> = vec![];
        let Ok(rd) = std::fs::read_dir(self.info()) else { return out };
        for e in rd.filter_map(|e| e.ok()) {
            let n = e.file_name().to_string_lossy().to_string();
            let Some(name) = n.strip_suffix(".trashinfo") else { continue };
            let file = self.files().join(name);
            if !file.is_file() || !is_picture(&file) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(e.path()) else { continue };
            let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(&format!("{k}=")));
            let (Some(p), Some(d)) = (get("Path"), get("DeletionDate").and_then(secs_from_iso)) else { continue };
            let entry = TrashEntry { path: file, original: decode_path(p), deleted_secs: d };
            if now_secs - d >= TRASH_RETENTION_SECS {
                let _ = self.purge(&entry);
            } else {
                out.push(entry);
            }
        }
        out.sort_by(|a, b| b.deleted_secs.cmp(&a.deleted_secs).then(a.path.cmp(&b.path)));
        out
    }

    fn restore(&mut self, e: &TrashEntry) -> Result<PathBuf, String> {
        if let Some(d) = e.original.parent() {
            std::fs::create_dir_all(d).map_err(|x| x.to_string())?;
        }
        let name = e.original.file_name().ok_or("no file name")?.to_string_lossy().to_string();
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, x)) => (s.to_string(), format!(".{x}")),
            None => (name.clone(), String::new()),
        };
        let dir = e.original.parent().map(Path::to_path_buf).unwrap_or_default();
        // never over a file that is there now
        let target = (1..).map(|n| if n == 1 { dir.join(&name) } else { dir.join(format!("{stem} ({n}){ext}")) }).find(|c| !c.exists()).unwrap();
        if std::fs::rename(&e.path, &target).is_err() {
            std::fs::copy(&e.path, &target).map_err(|x| x.to_string())?;
            std::fs::remove_file(&e.path).map_err(|x| x.to_string())?;
        }
        let _ = std::fs::remove_file(self.info().join(format!("{}.trashinfo", e.path.file_name().unwrap().to_string_lossy())));
        Ok(target)
    }

    fn purge(&mut self, e: &TrashEntry) -> Result<(), String> {
        std::fs::remove_file(&e.path).map_err(|x| x.to_string())?;
        let _ = std::fs::remove_file(self.info().join(format!("{}.trashinfo", e.path.file_name().unwrap().to_string_lossy())));
        Ok(())
    }
}

/// "<file>.edit.json": the non-destructive edit's sidecar, beside the picture.
pub fn sidecar_path(p: &Path) -> PathBuf {
    let mut n = p.file_name().map(|s| s.to_os_string()).unwrap_or_default();
    n.push(".edit.json");
    p.with_file_name(n)
}

/// BL4447: import `files` into the import destination `root` (`~/Pictures/Photos`): each picture is copied into the month folder `month`
/// ("YYYY-MM"), a name already there gets " (2)", " (3)"... ; what is not a picture is skipped. Returns how many were imported.
pub fn import_into(files: &[PathBuf], root: &Path, month: &str) -> Result<usize, String> {
    let dest = root.join(month);
    let mut n = 0;
    for f in files.iter().filter(|f| f.is_file() && is_picture(f)) {
        std::fs::create_dir_all(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        let name = f.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
            _ => (name.clone(), String::new()),
        };
        let mut target = dest.join(&name);
        let mut k = 2;
        while target.exists() {
            target = dest.join(format!("{stem} ({k}){ext}"));
            k += 1;
        }
        std::fs::copy(f, &target).map_err(|e| format!("{}: {e}", f.display()))?;
        n += 1;
    }
    Ok(n)
}

/// BL4447: the month folder ("YYYY-MM") an import made at `secs` (Unix time) goes into.
pub fn import_month(secs: i64) -> String {
    let (y, m, _) = civil_from_days(secs.div_euclid(86400));
    format!("{y:04}-{m:02}")
}

/// The pictures imported through Photos: the month folders of `~/Pictures/Photos/`, each dated by when its file was written (the import).
pub fn import_entries(dirs: &[PathBuf]) -> Vec<PhotoEntry> {
    let mut out = vec![];
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(d) else { continue };
        for e in rd.filter_map(|e| e.ok()) {
            let p = e.path();
            if !p.is_file() || !is_picture(&p) {
                continue;
            }
            let secs = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
            let (y, m, day) = civil_from_days(secs.div_euclid(86400));
            out.push(PhotoEntry::new(p, format!("{y:04}-{m:02}-{day:02}")));
        }
    }
    out
}
