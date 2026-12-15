//! The Files content index as a service: one background thread owns the writable store and the inotify
//! watcher for the home directory (BL1599/BL1600) and the search field queries it read-only (BL1601).
//! BL1603: the user can pause it, exclude folders, and battery/thermal policy pauses it automatically.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::index_status::{parse_remote_mounts, IndexStatus, Run, VolumeCoverage};
use sankasi_files_index::budget::{children_cpu, CpuBudget};
use sankasi_files_index::extract::{run_pending, ExtractorPool, PoolConfig};
use sankasi_files_index::policy;
use sankasi_files_index::query::{search, Page, SearchQuery};
use sankasi_files_index::scan::{ScanConfig, Volume};
use sankasi_files_index::store::Store;
use sankasi_files_index::watch::Watcher;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

enum Cmd {
    Exclude(PathBuf),
    /// BL1765: a provider asked for a scoped reindex of this folder.
    Rescan(PathBuf),
}

pub struct IndexService {
    db: PathBuf,
    roots: Vec<PathBuf>,
    ready: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    user_paused: Arc<AtomicBool>,
    policy_pause: Arc<Mutex<Option<String>>>,
    writes: Arc<AtomicU64>,
    tx: Mutex<Sender<Cmd>>,
    exclusions: Arc<Mutex<Vec<PathBuf>>>,
    cache: Mutex<Option<(Instant, IndexStatus)>>,
    /// Test hook: pretend these are the mounted remote locations instead of reading /proc/mounts.
    remote_override: Mutex<Option<String>>,
    /// BL1765: scoped rescans the worker has finished.
    rescans_done: Arc<AtomicU64>,
}

/// BL9865: processor time the index may use at the launch, then as a share of one core, and how much of that it can save up. Files with
/// nobody using it stays under 2 % ten seconds after its launch, whatever the home holds (PC5: 163 000 files, 97 % for minutes).
const LAUNCH_CPU: Duration = Duration::from_secs(4);
const CPU_SHARE: f64 = 0.01;
const CPU_SAVED: Duration = Duration::from_millis(20);

static SERVICE: RwLock<Option<Arc<IndexService>>> = RwLock::new(None);

/// The scan settings for the user's files: the defaults plus caches and toolchains that are never "files".
pub fn scan_config() -> ScanConfig {
    let mut cfg = ScanConfig::default();
    cfg.ignore.extend([".cache".into(), ".cargo".into(), ".rustup".into(), ".npm".into()]);
    cfg
}

fn scan_config_with(exclusions: &Arc<Mutex<Vec<PathBuf>>>) -> ScanConfig {
    let mut cfg = scan_config();
    cfg.exclude_paths = exclusions.lock().map(|g| g.clone()).unwrap_or_default();
    cfg
}

fn exclusions_file(db: &Path) -> PathBuf {
    db.with_extension("exclusions")
}

fn load_exclusions(db: &Path) -> Vec<PathBuf> {
    std::fs::read_to_string(exclusions_file(db)).unwrap_or_default().lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect()
}

fn save_exclusions(db: &Path, ex: &[PathBuf]) {
    let text: String = ex.iter().map(|p| format!("{}\n", p.display())).collect();
    let _ = std::fs::write(exclusions_file(db), text);
}

impl IndexService {
    /// Start indexing `roots` into the database at `db`; searches fall back to the folder walk until the
    /// first scan has finished (`ready`). `sys_class` is where the battery/thermal state is read from.
    pub fn start_with(db: PathBuf, roots: Vec<PathBuf>, sys_class: PathBuf) -> Arc<IndexService> {
        Self::start_full(db, roots, sys_class, None)
    }

    /// As `start_with`; files that appear under `downloads` get their provenance recorded (BL1609).
    pub fn start_full(db: PathBuf, roots: Vec<PathBuf>, sys_class: PathBuf, downloads: Option<PathBuf>) -> Arc<IndexService> {
        if let Some(parent) = db.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let (tx, rx) = channel();
        let svc = Arc::new(IndexService {
            db: db.clone(),
            roots: roots.clone(),
            ready: Arc::new(AtomicBool::new(false)),
            stop: Arc::new(AtomicBool::new(false)),
            user_paused: Arc::new(AtomicBool::new(false)),
            policy_pause: Arc::new(Mutex::new(None)),
            writes: Arc::new(AtomicU64::new(0)),
            tx: Mutex::new(tx),
            exclusions: Arc::new(Mutex::new(load_exclusions(&db))),
            cache: Mutex::new(None),
            remote_override: Mutex::new(None),
            rescans_done: Arc::new(AtomicU64::new(0)),
        });
        let s = svc.clone();
        // the worker writes audit lines for the downloads it adopts: it uses the path resolved here, on the starting thread
        let audit = crate::provenance::audit_path();
        let spawned = std::thread::Builder::new().name("files-index".into()).spawn(move || {
            crate::provenance::set_thread_audit_path(audit);
            s.run(roots, rx, sys_class, downloads)
        });
        if let Err(e) = spawned {
            log::warn!("files index thread: {e}");
        }
        svc
    }

    pub fn start(db: PathBuf, roots: Vec<PathBuf>) -> Arc<IndexService> {
        Self::start_full(db, roots, PathBuf::from("/sys/class"), dirs::download_dir())
    }

    fn paused(&self) -> bool {
        self.user_paused.load(Ordering::Relaxed) || self.policy_pause.lock().map(|g| g.is_some()).unwrap_or(false)
    }

    fn run(&self, roots: Vec<PathBuf>, rx: Receiver<Cmd>, sys_class: PathBuf, downloads: Option<PathBuf>) {
        // SAFETY: this thread's own niceness; the index gives way to everything else
        unsafe { libc::setpriority(libc::PRIO_PROCESS, libc::syscall(libc::SYS_gettid) as libc::id_t, 19) };
        let mut budget = CpuBudget::new(LAUNCH_CPU, CPU_SHARE, CPU_SAVED);
        let mut last_policy = Instant::now() - Duration::from_secs(60);
        let mut poll_policy = |this: &Self, force: bool| {
            if force || last_policy.elapsed() >= Duration::from_secs(5) {
                last_policy = Instant::now();
                let why = policy::pause_reason(&policy::read_from(&sys_class)).map(String::from);
                if let Ok(mut g) = this.policy_pause.lock() {
                    *g = why;
                }
            }
        };
        let mut store = match Store::open(&self.db) {
            Ok(s) => s,
            Err(e) => {
                log::error!("files index: cannot open store at {}: {e}", self.db.display());
                return;
            }
        };
        store.share_write_counter(self.writes.clone());
        let mut cfg = scan_config();
        cfg.exclude_paths = self.exclusions.lock().map(|g| g.clone()).unwrap_or_default();
        // A paused (or hot, or low-battery) machine does not start the big first scan.
        poll_policy(self, true);
        while self.paused() && !self.stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
            poll_policy(self, false);
        }
        let vols: Vec<Volume> = roots.into_iter().map(Volume::local).collect();
        let mut watcher = match Watcher::start(vols, cfg, 4096) {
            Ok(w) => w,
            Err(e) => {
                log::error!("files index: watcher failed to start over {}: {e}", self.db.display());
                return;
            }
        };
        // BL1609 adopts new Downloads files; BL1674 learns which folders received files (folder-event rules)
        watcher.set_new_file_hook(new_file_hook(downloads));
        // an index stored by an earlier launch answers searches while it is brought up to date
        self.ready.store(store.scanned().unwrap_or(false), Ordering::Release);
        let pool = ExtractorPool::new(PoolConfig::default());
        let mut last_extract = Instant::now() - Duration::from_secs(60);
        // the write counter when nothing waited for the extractor
        let mut all_extracted = None;
        while !self.stop.load(Ordering::Relaxed) {
            while let Ok(cmd) = rx.try_recv() {
                match cmd {
                    Cmd::Exclude(p) => {
                        if let Err(e) = watcher.exclude(&store, &p) {
                            log::warn!("files index exclude: {e}");
                        }
                    }
                    Cmd::Rescan(p) => {
                        // BL1765: only the folder the provider named is walked again
                        let root = self.roots.iter().find(|r| p.starts_with(r)).cloned().unwrap_or_else(|| p.clone());
                        if let Err(e) = sankasi_files_index::scan::index_subtree(&store, &root.to_string_lossy(), &p, &scan_config_with(&self.exclusions)) {
                            log::warn!("files index rescan: {e}");
                        }
                        self.rescans_done.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
            poll_policy(self, false);
            if !self.paused() {
                let mut more = || budget.left() && !self.stop.load(Ordering::Relaxed) && !self.user_paused.load(Ordering::Relaxed);
                if let Err(e) = watcher.pump_while(&store, &mut more) {
                    log::warn!("files index watcher: {e}");
                }
                if !self.ready() && store.scanned().unwrap_or(false) {
                    self.ready.store(true, Ordering::Release);
                }
                // BL1662: a few files per round go through the sandboxed extractor pool.
                let work = !watcher.scanning() && all_extracted != Some(self.writes());
                if work && last_extract.elapsed() >= Duration::from_millis(500) && budget.left() {
                    last_extract = Instant::now();
                    let children = children_cpu();
                    match run_pending(&store, &pool, 8) {
                        Ok(r) if r == Default::default() => all_extracted = Some(self.writes()),
                        Ok(_) => {}
                        Err(e) => log::warn!("files index extractor: {e}"),
                    }
                    budget.charge(children_cpu().saturating_sub(children));
                }
            }
            for _ in 0..3 {
                // Short ticks keep the pause control responsive (well under a second).
                std::thread::sleep(Duration::from_millis(100));
                if self.stop.load(Ordering::Relaxed) || self.paused() {
                    break;
                }
            }
        }
    }

    pub fn ready(&self) -> bool {
        self.ready.load(Ordering::Acquire)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Number of index writes so far (upserts, removals, purges).
    pub fn writes(&self) -> u64 {
        self.writes.load(Ordering::Relaxed)
    }

    pub fn set_paused(&self, paused: bool) {
        self.user_paused.store(paused, Ordering::Relaxed);
        if let Ok(mut c) = self.cache.lock() {
            *c = None;
        }
    }

    pub fn user_paused(&self) -> bool {
        self.user_paused.load(Ordering::Relaxed)
    }

    /// BL1765: reindex `scope` (a provider said its contents changed under us). Returns at once; the worker does it.
    pub fn request_rescan(&self, scope: &Path) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(Cmd::Rescan(scope.to_path_buf()));
        }
    }

    /// BL1765: how many scoped rescans have completed.
    pub fn rescans_done(&self) -> u64 {
        self.rescans_done.load(Ordering::Relaxed)
    }

    /// Folders the person excluded from the index.
    pub fn excluded_paths(&self) -> Vec<PathBuf> {
        self.exclusions.lock().map(|g| g.clone()).unwrap_or_default()
    }

    /// Exclude `path` (and everything below it) from the index; its rows are removed by the index thread.
    pub fn exclude(&self, path: &Path) {
        if let Ok(mut ex) = self.exclusions.lock() {
            if !ex.iter().any(|p| p == path) {
                ex.push(path.to_path_buf());
                save_exclusions(&self.db, &ex);
            }
        }
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(Cmd::Exclude(path.to_path_buf()));
        }
        if let Ok(mut c) = self.cache.lock() {
            *c = None;
        }
    }

    pub fn set_remote_mounts_text(&self, text: Option<String>) {
        if let Ok(mut o) = self.remote_override.lock() {
            *o = text;
        }
        if let Ok(mut c) = self.cache.lock() {
            *c = None;
        }
    }

    /// Coverage and state, cached for two seconds (the strip asks on every frame).
    pub fn status(&self) -> IndexStatus {
        if let Ok(c) = self.cache.lock() {
            if let Some((t, st)) = c.as_ref() {
                if t.elapsed() < Duration::from_secs(2) {
                    return st.clone();
                }
            }
        }
        let run = if !self.ready() {
            Run::Scanning
        } else if self.user_paused() {
            Run::PausedByUser
        } else if let Some(why) = self.policy_pause.lock().ok().and_then(|g| g.clone()) {
            Run::PausedByPolicy(why)
        } else {
            Run::Active
        };
        let ro = Store::open_readonly(&self.db).ok();
        let mut volumes: Vec<VolumeCoverage> = self
            .roots
            .iter()
            .map(|r| VolumeCoverage {
                label: if dirs::home_dir().as_deref() == Some(r.as_path()) { "Home".into() } else { r.to_string_lossy().into_owned() },
                root: r.clone(),
                indexed: true,
                items: ro.as_ref().and_then(|s| s.count_root(&r.to_string_lossy()).ok()).unwrap_or(0),
            })
            .collect();
        let mounts = self.remote_override.lock().ok().and_then(|o| o.clone()).unwrap_or_else(|| std::fs::read_to_string("/proc/mounts").unwrap_or_default());
        for m in parse_remote_mounts(&mounts) {
            volumes.push(VolumeCoverage { label: format!("{} {}", m.label, m.mount_point.display()), root: m.mount_point, indexed: false, items: 0 });
        }
        let db_bytes = ["", "-wal"].iter().map(|suf| std::fs::metadata(format!("{}{suf}", self.db.display())).map(|m| m.len()).unwrap_or(0)).sum();
        let st = IndexStatus { run, volumes, db_bytes, exclusions: self.exclusions.lock().map(|g| g.clone()).unwrap_or_default() };
        if let Ok(mut c) = self.cache.lock() {
            *c = Some((Instant::now(), st.clone()));
        }
        st
    }

    /// What the extractor pool made of `path`: "ok", "not extracted: why", or empty when not tried yet.
    pub fn extraction_state(&self, path: &Path) -> Option<String> {
        Store::open_readonly(&self.db).ok()?.extraction_state(path).ok().flatten()
    }

    /// Run `q` against the index (read-only connection; WAL lets it run beside the watcher).
    pub fn search(&self, q: &SearchQuery) -> Option<Page> {
        let store = Store::open_readonly(&self.db).ok()?;
        search(&store, q).ok()
    }
}

// BL1854: the trait and global backend live in the crate so the launcher can query without depending on this app.
pub use sankasi_files_index::query::{backend, set_backend_override, SearchBackend};

impl SearchBackend for IndexService {
    fn ready(&self) -> bool {
        IndexService::ready(self)
    }
    fn search(&self, q: &SearchQuery, cancel: &AtomicBool) -> Option<Page> {
        let store = Store::open_readonly(&self.db).ok()?;
        sankasi_files_index::query::search_cancellable(&store, q, cancel)
    }
}

/// Install the service the search field uses (replacing any previous one).
pub fn install_backend(s: Arc<IndexService>) {
    set_backend_override(Some(s as Arc<dyn SearchBackend>));
}

/// Install the service the search field uses (replacing any previous one).
#[cfg(not(test))]
static NEW_FILE_FOLDERS: Mutex<std::collections::BTreeSet<PathBuf>> = Mutex::new(std::collections::BTreeSet::new());
// tests run in parallel threads: each one gets its own list (the watcher hook runs on the pumping thread)
#[cfg(test)]
thread_local! {
    static NEW_FILE_FOLDERS: std::cell::RefCell<std::collections::BTreeSet<PathBuf>> = const { std::cell::RefCell::new(std::collections::BTreeSet::new()) };
}

/// Remember that a file appeared in `p`'s folder (BL1674: the scheduler runs folder-event rules for it).
pub fn note_new_file(p: &Path) {
    let Some(parent) = p.parent() else { return };
    #[cfg(not(test))]
    if let Ok(mut set) = NEW_FILE_FOLDERS.lock() {
        set.insert(parent.to_path_buf());
    }
    #[cfg(test)]
    NEW_FILE_FOLDERS.with(|s| s.borrow_mut().insert(parent.to_path_buf()));
}

/// The folders that received new files since the last call, drained.
pub fn take_new_file_folders() -> Vec<PathBuf> {
    #[cfg(not(test))]
    return NEW_FILE_FOLDERS.lock().map(|mut s| std::mem::take(&mut *s).into_iter().collect()).unwrap_or_default();
    #[cfg(test)]
    NEW_FILE_FOLDERS.with(|s| std::mem::take(&mut *s.borrow_mut()).into_iter().collect())
}

/// The hook the inotify watcher runs for every file that appears after the first scan.
pub fn new_file_hook(downloads: Option<PathBuf>) -> Box<dyn FnMut(&Path) + Send> {
    Box::new(move |p| {
        if downloads.as_ref().is_some_and(|dl| p.starts_with(dl)) {
            crate::provenance::adopt_download(p);
        }
        note_new_file(p);
    })
}

pub fn install(svc: Arc<IndexService>) {
    // BL2450: the search field and the launcher query the installed service through the shared backend
    sankasi_files_index::query::set_installed_backend(Some(svc.clone() as Arc<dyn SearchBackend>));
    if let Ok(mut g) = SERVICE.write() {
        *g = Some(svc);
    }
}

pub fn global() -> Option<Arc<IndexService>> {
    SERVICE.read().ok().and_then(|g| g.clone())
}

/// Start the index for the home directory with the Files app.
pub fn start_for_home() {
    let (Some(home), Some(data)) = (dirs::home_dir(), dirs::data_dir()) else { return };
    install(IndexService::start(data.join("sankasi").join("files-index.sqlite3"), vec![home]));
}

/// Remove the installed service (stops its thread).
pub fn uninstall() {
    // BL1603: the search backend installed with the service goes with it (a stopped service must not answer a later search)
    sankasi_files_index::query::set_installed_backend(None);
    if let Ok(mut g) = SERVICE.write() {
        if let Some(s) = g.take() {
            s.stop();
        }
    }
}

/// The search strip's coverage text and pause state, when a service is installed.
pub fn strip_info() -> Option<(String, bool)> {
    let s = global()?;
    Some((crate::index_status::coverage_line(&s.status()), s.user_paused()))
}

pub fn toggle_pause() {
    if let Some(s) = global() {
        s.set_paused(!s.user_paused());
    }
}

/// The folders the person excluded from the index (none without a service).
pub fn excluded_now() -> Vec<PathBuf> {
    global().map(|s| s.excluded_paths()).unwrap_or_default()
}

pub fn exclude_folder(path: &Path) {
    if let Some(s) = global() {
        s.exclude(path);
    }
}
