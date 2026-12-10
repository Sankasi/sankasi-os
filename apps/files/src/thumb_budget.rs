#![allow(deprecated)] // filetime::set_file_mtime: std::fs::set_times is still unstable (rust #147455)
//! BL1911: the thumbnail work budget (files-browser-ux.txt p.22). What is on screen is made first (the newest paint, in
//! paint order, before anything that scrolled away), thumbnails of remote providers are limited to a configured rate so a
//! share is not flooded, only a few run at a time, and the cache on disk is capped at 256 MB, least recently used first.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

pub const CACHE_CAP: u64 = 256 * 1024 * 1024;
/// Remote thumbnails per second unless configured otherwise.
pub const REMOTE_PER_SEC: usize = 4;
const WORKERS: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub path: PathBuf,
    pub remote: bool,
}

/// The scheduling rules, with time passed in so a test can drive it with a fake clock.
pub struct Budget {
    remote_per_sec: usize,
    /// (newest paint first, then paint order) -> item
    queue: BTreeMap<(Reverse<u64>, u64), Item>,
    queued: HashMap<PathBuf, (Reverse<u64>, u64)>,
    remote_grants: Vec<Instant>,
}

impl Budget {
    pub fn new(remote_per_sec: usize) -> Self {
        Self { remote_per_sec: remote_per_sec.max(1), queue: BTreeMap::new(), queued: HashMap::new(), remote_grants: Vec::new() }
    }

    /// Ask for a thumbnail made during paint number `frame`, `seq`-th in that paint. Asking again changes nothing.
    pub fn request(&mut self, item: Item, frame: u64, seq: u64) {
        // asked for again in a newer paint: it moves up to that paint's place; the same paint changes nothing
        match self.queued.get(&item.path) {
            Some((Reverse(f), _)) if *f >= frame => return,
            Some(old) => {
                self.queue.remove(old);
            }
            None => {}
        }
        let mut key = (Reverse(frame), seq);
        while self.queue.contains_key(&key) {
            key.1 += 1_000_000_000; // two items never share a place
        }
        self.queued.insert(item.path.clone(), key);
        self.queue.insert(key, item);
    }

    /// A whole list at once: the rows in `visible` first (top to bottom), then the rest by distance from the viewport.
    pub fn request_list(&mut self, items: &[Item], visible: std::ops::Range<usize>, frame: u64) {
        for (i, it) in items.iter().enumerate() {
            let seq = if visible.contains(&i) {
                (i - visible.start) as u64
            } else {
                let d = if i < visible.start { visible.start - i } else { i + 1 - visible.end };
                1_000_000 + d as u64 * 2 + u64::from(i >= visible.end)
            };
            self.request(it.clone(), frame, seq);
        }
    }

    /// The next item to make at `now`: the best local one, or the best remote one when the rate allows. A remote item that
    /// has to wait never blocks the local ones behind it.
    pub fn next(&mut self, now: Instant) -> Option<Item> {
        self.remote_grants.retain(|t| now.saturating_duration_since(*t) < Duration::from_secs(1));
        let remote_ok = self.remote_grants.len() < self.remote_per_sec;
        let key = self.queue.iter().find(|(_, it)| !it.remote || remote_ok).map(|(k, _)| *k)?;
        let item = self.queue.remove(&key)?;
        self.queued.remove(&item.path);
        if item.remote {
            self.remote_grants.push(now);
        }
        Some(item)
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// When a waiting remote item may go.
    pub fn next_remote_at(&self, now: Instant) -> Option<Instant> {
        if self.remote_grants.len() < self.remote_per_sec {
            return Some(now);
        }
        self.remote_grants.first().map(|t| *t + Duration::from_secs(1))
    }
}

/// The thumbnail files of one cache folder, with their sizes and when each was last used.
pub struct DiskCache {
    dir: PathBuf,
    cap: u64,
    total: u64,
    files: HashMap<PathBuf, (u64, SystemTime)>,
}

impl DiskCache {
    pub fn open(dir: &Path, cap: u64) -> Self {
        let mut c = Self { dir: dir.to_path_buf(), cap, total: 0, files: HashMap::new() };
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                if let Ok(m) = e.metadata() {
                    if m.is_file() {
                        let used = m.accessed().or_else(|_| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
                        c.total += m.len();
                        c.files.insert(e.path(), (m.len(), used));
                    }
                }
            }
        }
        c.evict();
        c
    }

    pub fn total(&self) -> u64 {
        self.total
    }

    /// A thumbnail was written or used at `now`: it becomes the most recently used, and the oldest go while the folder is
    /// over its cap.
    pub fn touch(&mut self, path: &Path, now: SystemTime) {
        let len = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let _ = filetime::set_file_atime(path, filetime::FileTime::from_system_time(now));
        if let Some((old, _)) = self.files.insert(path.to_path_buf(), (len, now)) {
            self.total -= old;
        }
        self.total += len;
        self.evict();
    }

    fn evict(&mut self) {
        while self.total > self.cap {
            let Some(oldest) = self.files.iter().min_by(|a, b| a.1 .1.cmp(&b.1 .1).then_with(|| a.0.cmp(b.0))).map(|(p, _)| p.clone()) else { break };
            let (len, _) = self.files.remove(&oldest).unwrap_or((0, SystemTime::UNIX_EPOCH));
            let _ = std::fs::remove_file(&oldest);
            self.total = self.total.saturating_sub(len);
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

type Job = Box<dyn FnOnce() -> Option<PathBuf> + Send>;

struct State {
    budget: Budget,
    jobs: HashMap<PathBuf, Job>,
    caches: HashMap<PathBuf, DiskCache>,
}

/// The running service: a few worker threads draw from the budget, so a grid of hundreds of images never starts hundreds
/// of threads, and what is visible now is made before what scrolled away.
pub struct Service {
    state: Mutex<State>,
    wake: Condvar,
}

static SERVICE: OnceLock<Arc<Service>> = OnceLock::new();

pub fn service() -> Arc<Service> {
    SERVICE
        .get_or_init(|| {
            let s = Arc::new(Service { state: Mutex::new(State { budget: Budget::new(REMOTE_PER_SEC), jobs: HashMap::new(), caches: HashMap::new() }), wake: Condvar::new() });
            for _ in 0..WORKERS {
                let s2 = s.clone();
                std::thread::spawn(move || s2.work());
            }
            s
        })
        .clone()
}

impl Service {
    pub fn request(&self, path: &Path, remote: bool, frame: u64, seq: u64, job: Job) {
        let mut st = self.state.lock().unwrap();
        st.jobs.insert(path.to_path_buf(), job);
        st.budget.request(Item { path: path.to_path_buf(), remote }, frame, seq);
        self.wake.notify_one();
    }

    fn work(&self) {
        loop {
            let (item, job) = {
                let mut st = self.state.lock().unwrap();
                loop {
                    if let Some(item) = st.budget.next(Instant::now()) {
                        let job = st.jobs.remove(&item.path);
                        break (item, job);
                    }
                    // nothing yet (empty, or only remote items waiting for the rate): look again soon
                    st = self.wake.wait_timeout(st, Duration::from_millis(100)).unwrap().0;
                }
            };
            let Some(job) = job else { continue };
            let _ = item;
            if let Some(thumb) = job() {
                if let Some(dir) = thumb.parent().map(Path::to_path_buf) {
                    let mut st = self.state.lock().unwrap();
                    st.caches.entry(dir.clone()).or_insert_with(|| DiskCache::open(&dir, CACHE_CAP)).touch(&thumb, SystemTime::now());
                }
            }
        }
    }
}
