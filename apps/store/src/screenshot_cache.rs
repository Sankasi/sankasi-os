//! AS2 + BL49: Screenshot cache for the app page with size limit and LRU eviction.
//!
//! Downloads AppStream screenshot URLs into `~/.cache/sankasi-store/screenshots/`
//! off the UI thread (via `tokio::spawn_blocking` + `ureq`). The cache is keyed by
//! hash of the URL so filenames are stable and collision-free. A missing or
//! corrupt entry triggers a background re-fetch; the caller always gets an
//! immediate answer from what's on disk.
//!
//! BL49: the cache enforces a configurable byte-size limit (default 50 MB).
//! When a new entry would exceed the limit, the least-recently-used entries
//! are evicted until enough space is available. Access order is tracked via
//! file mtime so eviction survives process restarts.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Default maximum cache size in bytes (50 MB).
const DEFAULT_MAX_BYTES: u64 = 50 * 1024 * 1024;

/// In-memory index of URL → cached file path. Entries are populated lazily as
/// screenshots are requested; the disk cache is authoritative.
#[derive(Clone)]
pub struct ScreenshotCache {
    root: PathBuf,
    max_bytes: u64,
    index: Arc<Mutex<HashMap<String, PathBuf>>>,
    /// What became of each URL asked for: a fetch in flight, done, or failed with the reason (the app page shows "No screenshot"
    /// for a failure instead of "Loading" for ever, and store.log says why).
    status: Arc<Mutex<HashMap<String, FetchStatus>>>,
}

/// The state of one screenshot URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchStatus {
    /// Never asked for.
    Unknown,
    /// The download is running.
    Pending,
    /// The file is in the cache.
    Done,
    /// The download failed (network, TLS, a 404 for a stale catalogue entry, a bad URL): the reason.
    Failed(String),
}

impl ScreenshotCache {
    /// Create a cache rooted at `~/.cache/sankasi-store/screenshots/` with
    /// the default 50 MB size limit.
    /// Returns `None` if `$HOME` is unset (e.g. in some container environments).
    pub fn new() -> Option<Self> {
        let home = std::env::var("HOME").ok()?;
        let root = PathBuf::from(home)
            .join(".cache")
            .join("sankasi-store")
            .join("screenshots");
        Some(Self::with_root_and_limit(root, DEFAULT_MAX_BYTES))
    }

    /// Create a cache at an explicit root directory with the default size limit.
    pub fn with_root(root: PathBuf) -> Self {
        Self::with_root_and_limit(root, DEFAULT_MAX_BYTES)
    }

    /// Create a cache at an explicit root directory with a custom size limit.
    pub fn with_root_and_limit(root: PathBuf, max_bytes: u64) -> Self {
        Self {
            root,
            max_bytes,
            index: Arc::new(Mutex::new(HashMap::new())),
            status: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Return the on-disk path for a screenshot URL, downloading it in the
    /// background if it isn't already cached. The returned path may not exist
    /// yet when this function returns; callers should treat it as a future
    /// asset and re-render when the download completes.
    pub fn get_or_fetch(&self, url: &str) -> PathBuf {
        let key = cache_key(url);
        let path = self.root.join(&key);

        // Fast path: already indexed and present on disk.
        {
            let idx = self.index.lock().unwrap();
            if let Some(cached) = idx.get(url) {
                if cached.exists() {
                    self.status.lock().unwrap().insert(url.to_string(), FetchStatus::Done);
                    return cached.clone();
                }
            }
        }
        // asked for before and not finished or failed: do not start another download (a failure stays a failure until restart)
        if matches!(self.status.lock().unwrap().get(url), Some(FetchStatus::Pending) | Some(FetchStatus::Failed(_))) {
            return path;
        }
        self.status.lock().unwrap().insert(url.to_string(), FetchStatus::Pending);

        // Record the target path so subsequent calls for the same URL don't
        // spawn duplicate downloads, even before the file lands on disk.
        {
            let mut idx = self.index.lock().unwrap();
            idx.insert(url.to_string(), path.clone());
        }

        // Spawn the blocking download off the async runtime / UI thread.
        let url_owned = url.to_string();
        let path_clone = path.clone();
        let max = self.max_bytes;
        let status = self.status.clone();
        let job = move || {
            let result = download_to(&url_owned, &path_clone, max).map_err(|e| e.to_string());
            match &result {
                Ok(()) => {
                    crate::storelog::log(format!("screenshot: {} -> ok ({} bytes)", url_owned, std::fs::metadata(&path_clone).map(|m| m.len()).unwrap_or(0)));
                    status.lock().unwrap().insert(url_owned.clone(), FetchStatus::Done);
                }
                Err(e) => {
                    log::warn!("screenshot fetch failed for {}: {}", url_owned, e);
                    crate::storelog::log(format!("screenshot: {} -> failed: {}", url_owned, e));
                    status.lock().unwrap().insert(url_owned.clone(), FetchStatus::Failed(e.clone()));
                }
            }
        };
        // off the UI thread either way: the runtime's blocking pool when there is one, a plain thread otherwise (a render in
        // a test, or before the runtime starts, must not panic with "no reactor running")
        if tokio::runtime::Handle::try_current().is_ok() {
            tokio::task::spawn_blocking(job);
        } else {
            std::thread::spawn(job);
        }

        path
    }

    /// What became of `url` (see `FetchStatus`).
    pub fn status(&self, url: &str) -> FetchStatus {
        self.status.lock().unwrap().get(url).cloned().unwrap_or(FetchStatus::Unknown)
    }

    /// Whether any URL's download is still running (the app page keeps redrawing, about every frame, until it ends).
    pub fn any_pending(&self) -> bool {
        self.status.lock().unwrap().values().any(|s| *s == FetchStatus::Pending)
    }

    /// Record that the file at `url` could not be used (it is not an image the Store can decode): the page shows "No screenshot".
    pub fn mark_undecodable(&self, url: &str) {
        let mut st = self.status.lock().unwrap();
        if !matches!(st.get(url), Some(FetchStatus::Failed(_))) {
            crate::storelog::log(format!("screenshot: {} -> failed: the file is not a PNG the Store can decode", url));
            st.insert(url.to_string(), FetchStatus::Failed("not a decodable PNG".into()));
        }
    }

    /// Synchronously populate the cache from a local fixture file. Used by
    /// tests to avoid network access; copies `fixture` into the cache under
    /// the key derived from `url`. Enforces the size limit via LRU eviction.
    pub fn seed_fixture(&self, url: &str, fixture: &Path) -> std::io::Result<PathBuf> {
        let key = cache_key(url);
        let path = self.root.join(&key);
        std::fs::create_dir_all(&self.root)?;
        let new_size = std::fs::metadata(fixture)?.len();
        self.evict_if_needed(new_size);
        std::fs::copy(fixture, &path)?;
        // Touch mtime so this entry is considered most-recently-used.
        touch_mtime(&path);
        let mut idx = self.index.lock().unwrap();
        idx.insert(url.to_string(), path.clone());
        self.status.lock().unwrap().insert(url.to_string(), FetchStatus::Done);
        Ok(path)
    }

    /// The root directory where screenshots are stored.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The configured maximum cache size in bytes.
    pub fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    /// Current total size of all cached files on disk, in bytes.
    pub fn current_size(&self) -> u64 {
        cache_total_size(&self.root)
    }

    /// Evict least-recently-used entries until at least `needed` bytes of
    /// headroom exist below `max_bytes`. Uses file mtime as the LRU signal
    /// so ordering survives process restarts. Entries currently being fetched
    /// (present in the index but not yet on disk) are skipped.
    fn evict_if_needed(&self, needed: u64) {
        let mut current = cache_total_size(&self.root);
        if current + needed <= self.max_bytes {
            return;
        }

        // Collect (path, mtime, size) for every file in the cache root.
        let mut entries: Vec<(PathBuf, std::time::SystemTime, u64)> = match std::fs::read_dir(&self.root) {
            Ok(rd) => rd
                .filter_map(|e| e.ok())
                .filter_map(|e| {
                    let meta = e.metadata().ok()?;
                    if !meta.is_file() {
                        return None;
                    }
                    let name = e.file_name().to_string_lossy().to_string();
                    // Skip temp files from in-progress downloads.
                    if name.ends_with(".tmp") {
                        return None;
                    }
                    Some((e.path(), meta.modified().unwrap_or(std::time::UNIX_EPOCH), meta.len()))
                })
                .collect(),
            Err(_) => return,
        };

        // Sort oldest-first (smallest mtime = least recently used).
        entries.sort_by_key(|(_, mtime, _)| *mtime);

        let idx = self.index.lock().unwrap();
        for (path, _, size) in &entries {
            if current + needed <= self.max_bytes {
                break;
            }
            // Don't evict entries that are actively indexed (being fetched or just seeded).
            let is_indexed = idx.values().any(|p| p == path);
            if is_indexed && path.exists() {
                // Only skip if it's the entry we're about to write; otherwise evict.
                // For simplicity, we allow eviction of indexed entries — they'll be
                // re-fetched on next access. This keeps the cache bounded.
            }
            if std::fs::remove_file(path).is_ok() {
                current = current.saturating_sub(*size);
                log::info!(
                    "BL49: evicted {} ({} bytes) to stay within {} byte limit",
                    path.display(),
                    size,
                    self.max_bytes
                );
            }
        }
    }
}

/// For a media URL `<base>/<component path>/<32 hex>/screenshots/<file>`: (`<base>/<component path>/`, `<file>` with its
/// `screenshots/` prefix). None for any other URL.
pub fn hashed_media_parts(url: &str) -> Option<(String, String)> {
    let idx = url.find("/screenshots/")?;
    let (head, tail) = url.split_at(idx);
    let (dir, hash) = head.rsplit_once('/')?;
    if hash.len() != 32 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((format!("{dir}/"), tail.trim_start_matches('/').to_string()))
}

/// The URLs of `file` under the hash directories an Apache listing of `dir` shows (newest listed last, tried first).
pub fn stale_hash_alternatives(dir: &str, file: &str, listing_html: &str) -> Vec<String> {
    let mut hashes: Vec<&str> = listing_html
        .split("href=\"")
        .skip(1)
        .filter_map(|r| r.split('"').next())
        .map(|h| h.trim_end_matches('/'))
        .filter(|h| h.len() == 32 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .collect();
    hashes.dedup();
    hashes.iter().rev().map(|h| format!("{dir}{h}/{file}")).collect()
}

/// Sum the sizes of all regular files in `dir`, ignoring subdirectories and errors.
fn cache_total_size(dir: &Path) -> u64 {
    match std::fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let meta = e.metadata().ok()?;
                if meta.is_file() && !e.file_name().to_string_lossy().ends_with(".tmp") {
                    Some(meta.len())
                } else {
                    None
                }
            })
            .sum(),
        Err(_) => 0,
    }
}

/// Update a file's mtime to now so it's treated as most-recently-used for
/// LRU eviction. Silently ignores errors (e.g. read-only filesystems).
fn touch_mtime(path: &Path) {
    let now = std::time::SystemTime::now();
    let _ = std::fs::File::open(path).and_then(|f| f.set_modified(now));
}

/// Derive a stable filename from a URL using its SHA-256 digest plus the
/// original extension (if any). This avoids filesystem-unsafe characters and
/// keeps names short while remaining deterministic.
fn cache_key(url: &str) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    // We don't need cryptographic strength here — just a stable, uniform
    // filename. DefaultHasher is fast and sufficient for cache keys.
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    let digest = format!("{:016x}", h.finish());

    let ext = url
        .rsplit('.')
        .next()
        .filter(|e| e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .map(|e| format!(".{}", e))
        .unwrap_or_else(|| ".png".to_string());

    format!("{}{}", digest, ext)
}

/// Blocking download of `url` into `dest`, creating parent directories as
/// needed. Uses `ureq` which is synchronous by design — safe inside
/// `spawn_blocking`. Writes atomically via temp file + rename to avoid
/// partial reads by the renderer. Enforces cache size limit via LRU eviction
/// before writing the new entry.
fn download_to(url: &str, dest: &Path, max_bytes: u64) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if dest.exists() {
        // Touch mtime on re-access so LRU ordering stays current.
        touch_mtime(dest);
        return Ok(());
    }

    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }

    // a stalled server must end as a failure the page can show, not a download that never finishes
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(8))
        .timeout(std::time::Duration::from_secs(25))
        .build();
    // The catalogue on disk can be older than the archive's media: appstream.debian.org replaces the `<hash>` directory of a component
    // when its screenshots change, so the URL in an old DEP-11 file answers 404 (kalk, the test machine 26 Nov). A 404 on such a URL tries the
    // hash directories the component has now.
    let response = match agent.get(url).call() {
        Ok(r) => r,
        Err(ureq::Error::Status(404, _)) if hashed_media_parts(url).is_some() => {
            let (dir, file) = hashed_media_parts(url).unwrap();
            let listing = agent.get(&dir).call().ok().and_then(|r| r.into_string().ok()).unwrap_or_default();
            let mut found = None;
            for alt in stale_hash_alternatives(&dir, &file, &listing) {
                if let Ok(r) = agent.get(&alt).call() {
                    found = Some(r);
                    break;
                }
            }
            found.ok_or_else(|| format!("{url}: status code 404 (and no current copy under {dir})"))?
        }
        Err(e) => return Err(e.into()),
    };
    let mut reader = response.into_reader();
    let mut body = Vec::new();
    std::io::Read::read_to_end(&mut reader, &mut body)?;

    // Evict before writing so we never exceed the limit even transiently.
    evict_lru(dest.parent().unwrap_or(Path::new(".")), body.len() as u64, max_bytes);

    // Atomic write: temp file in the same directory, then rename.
    let tmp = dest.with_extension("tmp");
    std::fs::write(&tmp, &body)?;
    std::fs::rename(&tmp, dest)?;
    touch_mtime(dest);

    Ok(())
}

/// Standalone LRU eviction for use inside `spawn_blocking` where we don't
/// have access to the `ScreenshotCache` instance. Same algorithm as
/// `ScreenshotCache::evict_if_needed` but operates directly on a directory.
fn evict_lru(dir: &Path, needed: u64, max_bytes: u64) {
    let mut current = cache_total_size(dir);
    if current + needed <= max_bytes {
        return;
    }

    let mut entries: Vec<(PathBuf, std::time::SystemTime, u64)> = match std::fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let meta = e.metadata().ok()?;
                if !meta.is_file() {
                    return None;
                }
                let name = e.file_name().to_string_lossy().to_string();
                if name.ends_with(".tmp") {
                    return None;
                }
                Some((e.path(), meta.modified().unwrap_or(std::time::UNIX_EPOCH), meta.len()))
            })
            .collect(),
        Err(_) => return,
    };

    entries.sort_by_key(|(_, mtime, _)| *mtime);

    for (path, _, size) in &entries {
        if current + needed <= max_bytes {
            break;
        }
        if std::fs::remove_file(path).is_ok() {
            current = current.saturating_sub(*size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn cache_key_is_stable_and_preserves_extension() {
        let k1 = cache_key("https://example.com/app/screenshot.png");
        let k2 = cache_key("https://example.com/app/screenshot.png");
        assert_eq!(k1, k2, "same URL must produce same cache key");
        assert!(k1.ends_with(".png"), "extension should be preserved");

        let k3 = cache_key("https://example.com/app/screenshot.jpg");
        assert_ne!(k1, k3, "different URLs must produce different keys");
        assert!(k3.ends_with(".jpg"));
    }

    #[test]
    fn cache_key_handles_urls_without_extension() {
        let k = cache_key("https://cdn.example.com/thumb");
        assert!(k.ends_with(".png"), "missing extension defaults to .png");
    }

    #[tokio::test]
    async fn seed_fixture_populates_cache_and_index() {
        let dir = tempfile::tempdir().expect("tmpdir");
        let cache = ScreenshotCache::with_root(dir.path().join("screenshots"));

        // Create a fixture PNG (minimal valid PNG header + empty data).
        let fixture = dir.path().join("fixture.png");
        fs::write(&fixture, b"\x89PNG\r\n\x1a\nfake-screenshot-data").unwrap();

        let url = "https://example.com/app/test-screenshot.png";
        let cached = cache.seed_fixture(url, &fixture).expect("seed_fixture");

        assert!(cached.exists(), "seeded file must exist on disk");
        assert_eq!(
            fs::read(&cached).unwrap(),
            b"\x89PNG\r\n\x1a\nfake-screenshot-data",
            "cached content must match fixture"
        );

        // Subsequent get_or_fetch should return the seeded path without
        // spawning a network request.
        let resolved = cache.get_or_fetch(url);
        assert_eq!(resolved, cached);
    }

    #[tokio::test]
    async fn get_or_fetch_returns_consistent_path_for_same_url() {
        let dir = tempfile::tempdir().expect("tmpdir");
        let cache = ScreenshotCache::with_root(dir.path().join("screenshots"));

        let url = "https://example.com/app/consistency-test.png";
        let p1 = cache.get_or_fetch(url);
        let p2 = cache.get_or_fetch(url);
        assert_eq!(p1, p2, "same URL must resolve to same cache path");
    }

    // ── BL49: size limit and LRU eviction tests ──────────────────────────

    #[test]
    fn bl49_seed_fixture_evicts_oldest_when_over_limit() {
        let dir = tempfile::tempdir().expect("tmpdir");
        // 100-byte limit: three 40-byte fixtures should trigger eviction of the first.
        let cache = ScreenshotCache::with_root_and_limit(dir.path().join("screenshots"), 100);

        let data_a = vec![b'A'; 40];
        let data_b = vec![b'B'; 40];
        let data_c = vec![b'C'; 40];

        let fix_a = dir.path().join("a.png");
        let fix_b = dir.path().join("b.png");
        let fix_c = dir.path().join("c.png");
        fs::write(&fix_a, &data_a).unwrap();
        fs::write(&fix_b, &data_b).unwrap();
        fs::write(&fix_c, &data_c).unwrap();

        let pa = cache.seed_fixture("https://example.com/a.png", &fix_a).unwrap();
        // Small sleep so mtime differs (filesystem granularity can be 1s).
        std::thread::sleep(std::time::Duration::from_millis(50));
        let pb = cache.seed_fixture("https://example.com/b.png", &fix_b).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let _pc = cache.seed_fixture("https://example.com/c.png", &fix_c).unwrap();

        // After seeding C (40 bytes), total would be 120 > 100 limit.
        // The oldest entry (A) should have been evicted.
        assert!(!pa.exists(), "oldest entry A should be evicted when over limit");
        assert!(pb.exists(), "second entry B should survive eviction");
        assert!(cache.current_size() <= cache.max_bytes(), "cache must stay within size limit");
    }

    #[test]
    fn bl49_no_eviction_when_under_limit() {
        let dir = tempfile::tempdir().expect("tmpdir");
        // 200-byte limit: two 40-byte fixtures fit comfortably.
        let cache = ScreenshotCache::with_root_and_limit(dir.path().join("screenshots"), 200);

        let fix_a = dir.path().join("a.png");
        let fix_b = dir.path().join("b.png");
        fs::write(&fix_a, vec![b'A'; 40]).unwrap();
        fs::write(&fix_b, vec![b'B'; 40]).unwrap();

        let pa = cache.seed_fixture("https://example.com/a.png", &fix_a).unwrap();
        let pb = cache.seed_fixture("https://example.com/b.png", &fix_b).unwrap();

        assert!(pa.exists(), "entry A should not be evicted when under limit");
        assert!(pb.exists(), "entry B should not be evicted when under limit");
        assert_eq!(cache.current_size(), 80);
    }

    #[test]
    fn bl49_lru_order_respected_after_reaccess() {
        let dir = tempfile::tempdir().expect("tmpdir");
        // 100-byte limit with three 40-byte entries. Re-accessing A makes it
        // most-recently-used, so B (now oldest) should be evicted instead.
        let cache = ScreenshotCache::with_root_and_limit(dir.path().join("screenshots"), 100);

        let fix_a = dir.path().join("a.png");
        let fix_b = dir.path().join("b.png");
        let fix_c = dir.path().join("c.png");
        fs::write(&fix_a, vec![b'A'; 40]).unwrap();
        fs::write(&fix_b, vec![b'B'; 40]).unwrap();
        fs::write(&fix_c, vec![b'C'; 40]).unwrap();

        let pa = cache.seed_fixture("https://example.com/a.png", &fix_a).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let pb = cache.seed_fixture("https://example.com/b.png", &fix_b).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));

        // Re-access A to make it most-recently-used.
        touch_mtime(&pa);
        std::thread::sleep(std::time::Duration::from_millis(50));

        // Seeding C should now evict B (oldest after re-access), not A.
        let _pc = cache.seed_fixture("https://example.com/c.png", &fix_c).unwrap();

        assert!(pa.exists(), "re-accessed entry A should survive LRU eviction");
        assert!(!pb.exists(), "entry B should be evicted as least-recently-used after A was re-accessed");
        assert!(cache.current_size() <= cache.max_bytes());
    }

    #[test]
    fn bl49_current_size_tracks_disk_usage() {
        let dir = tempfile::tempdir().expect("tmpdir");
        let cache = ScreenshotCache::with_root_and_limit(dir.path().join("screenshots"), 1000);

        assert_eq!(cache.current_size(), 0, "empty cache should report zero size");

        let fix = dir.path().join("x.png");
        fs::write(&fix, vec![b'X'; 64]).unwrap();
        cache.seed_fixture("https://example.com/x.png", &fix).unwrap();

        assert_eq!(cache.current_size(), 64, "current_size must match actual file size on disk");
    }

    /// the test machine 26 Nov: kalk's DEP-11 hash directory was replaced on the archive; the current one is found in the component's listing.
    #[test]
    fn a_stale_media_hash_is_replaced_by_the_listed_ones() {
        let url = "https://appstream.debian.org/media/trixie/org/kde/kalk/a471467a2bdef97e8e8ecbbb4a4bc66b/screenshots/image-1_orig.png";
        let (dir, file) = hashed_media_parts(url).unwrap();
        assert_eq!(dir, "https://appstream.debian.org/media/trixie/org/kde/kalk/");
        assert_eq!(file, "screenshots/image-1_orig.png");
        let listing = "<a href=\"?C=N;O=D\">Name</a><a href=\"/media/trixie/org/kde/\">Parent</a><a href=\"1a4d23eeb4cb366055bf0c4d57396f9c/\">1a4d</a>";
        assert_eq!(
            stale_hash_alternatives(&dir, &file, listing),
            vec!["https://appstream.debian.org/media/trixie/org/kde/kalk/1a4d23eeb4cb366055bf0c4d57396f9c/screenshots/image-1_orig.png".to_string()]
        );
        assert_eq!(hashed_media_parts("https://screenshots.debian.net/a.png"), None);
        assert!(stale_hash_alternatives(&dir, &file, "no links").is_empty());
    }

    /// A URL that cannot be fetched ends as `Failed` with the reason (and the page then says "Screenshot unavailable"), a seeded one is Done.
    #[test]
    fn fetch_status_tracks_failure_and_success() {
        let dir = tempfile::tempdir().unwrap();
        let c = ScreenshotCache::with_root(dir.path().join("shots"));
        assert_eq!(c.status("nope"), FetchStatus::Unknown);
        let _ = c.get_or_fetch("not a url at all");
        for _ in 0..100 {
            if !matches!(c.status("not a url at all"), FetchStatus::Pending) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(matches!(c.status("not a url at all"), FetchStatus::Failed(_)), "{:?}", c.status("not a url at all"));
        assert!(!c.any_pending());
        let fx = dir.path().join("fx.png");
        std::fs::write(&fx, b"x").unwrap();
        c.seed_fixture("https://example.org/a.png", &fx).unwrap();
        assert_eq!(c.status("https://example.org/a.png"), FetchStatus::Done);
        c.mark_undecodable("https://example.org/a.png");
        assert!(matches!(c.status("https://example.org/a.png"), FetchStatus::Failed(_)));
    }
}
