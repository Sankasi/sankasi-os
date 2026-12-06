//! inotify watcher with overflow reconciliation (docs/design/files-browser-ux.txt p.17, "Critical
//! limitation"): inotify watches are not recursive, so every directory gets its own watch (new
//! subdirectories are scanned and watched as they appear), and when the event queue overflows, or the
//! mount table changes, the watcher falls back to a rescan that reconciles the store with the disk.
use crate::scan::{can_read, index_subtree, is_excluded, is_ignored, record_for, scan_volume, ScanConfig, Volume};
use crate::store::Store;
use crate::Result;
use inotify::{EventMask, Inotify, WatchDescriptor, WatchMask};
use std::collections::{HashMap, VecDeque};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

#[derive(Debug)]
enum Ev {
    Upsert(PathBuf),
    Remove(PathBuf),
    NewDir(PathBuf),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct PumpReport {
    pub applied: usize,
    pub rescans: usize,
    pub overflowed: bool,
}

pub struct Watcher {
    inotify: Inotify,
    wd_path: HashMap<WatchDescriptor, PathBuf>,
    volumes: Vec<Volume>,
    cfg: ScanConfig,
    queue: VecDeque<Ev>,
    queue_cap: usize,
    overflow: bool,
    mounts: u64,
    #[allow(clippy::type_complexity)]
    on_new: Option<Box<dyn FnMut(&Path) + Send>>,
}

fn mount_signature() -> u64 {
    let text = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    // FNV-1a over the mount ids and mount points (fields change when something is mounted or unmounted).
    let mut h: u64 = 0xcbf29ce484222325;
    for line in text.lines() {
        for f in line.split(' ').take(5) {
            for b in f.bytes() {
                h = (h ^ b as u64).wrapping_mul(0x100000001b3);
            }
        }
    }
    h
}

fn watch_mask() -> WatchMask {
    WatchMask::CREATE | WatchMask::DELETE | WatchMask::MOVED_FROM | WatchMask::MOVED_TO | WatchMask::CLOSE_WRITE | WatchMask::DELETE_SELF
}

impl Watcher {
    /// Scan every allowed volume, then watch all of its directories. `queue_cap` bounds the events
    /// held between `drain` and `process`; more than that is treated exactly like IN_Q_OVERFLOW.
    pub fn new(store: &Store, volumes: Vec<Volume>, cfg: ScanConfig, queue_cap: usize) -> Result<Watcher> {
        let mut w = Watcher {
            inotify: Inotify::init()?,
            wd_path: HashMap::new(),
            volumes,
            cfg,
            queue: VecDeque::new(),
            queue_cap: queue_cap.max(1),
            overflow: false,
            mounts: mount_signature(),
            on_new: None,
        };
        w.rescan(store)?;
        Ok(w)
    }

    /// Call `hook` for every file that appears after the initial scan (not for changes to known files).
    pub fn set_new_file_hook(&mut self, hook: Box<dyn FnMut(&Path) + Send>) {
        self.on_new = Some(hook);
    }

    pub fn watch_count(&self) -> usize {
        self.wd_path.len()
    }

    /// Force a reconciling rescan on the next `process` (e.g. on a mount-change notification).
    pub fn mark_mount_changed(&mut self) {
        self.overflow = true;
    }

    /// Stop indexing `path` and everything below it, and drop what is already stored for it.
    pub fn exclude(&mut self, store: &Store, path: &Path) -> Result<()> {
        if !self.cfg.exclude_paths.iter().any(|p| p == path) {
            self.cfg.exclude_paths.push(path.to_path_buf());
        }
        store.remove_path(path)?;
        self.wd_path.retain(|_, w| !w.starts_with(path));
        Ok(())
    }

    fn add_watch(&mut self, dir: &Path) {
        if let Ok(wd) = self.inotify.add_watch(dir, watch_mask()) {
            // The same inode keeps its descriptor across renames: refresh the path it maps to.
            self.wd_path.insert(wd, dir.to_path_buf());
        }
    }

    fn volume_root(&self, path: &Path) -> Option<String> {
        self.volumes.iter().filter(|v| v.allowed() && path.starts_with(&v.root)).map(|v| v.root.to_string_lossy().into_owned()).next()
    }

    fn rescan(&mut self, store: &Store) -> Result<()> {
        let vols = self.volumes.clone();
        for v in &vols {
            let rep = scan_volume(store, v, &self.cfg)?;
            for d in &rep.dirs {
                self.add_watch(d);
            }
        }
        self.queue.clear();
        self.overflow = false;
        self.mounts = mount_signature();
        Ok(())
    }

    /// Read every pending kernel event into the bounded queue (non-blocking).
    pub fn drain(&mut self) -> Result<()> {
        let mut buf = [0u8; 8192];
        loop {
            let events = match self.inotify.read_events(&mut buf) {
                Ok(e) => e,
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(()),
                Err(e) => return Err(e.into()),
            };
            let mut any = false;
            for ev in events {
                any = true;
                if ev.mask.contains(EventMask::Q_OVERFLOW) {
                    self.overflow = true;
                    continue;
                }
                if ev.mask.contains(EventMask::IGNORED) {
                    self.wd_path.remove(&ev.wd);
                    continue;
                }
                let Some(dir) = self.wd_path.get(&ev.wd).cloned() else { continue };
                let path = match ev.name {
                    Some(n) => dir.join(n),
                    None => dir, // DELETE_SELF: the parent's DELETE event removes the rows
                };
                let is_dir = ev.mask.contains(EventMask::ISDIR);
                let item = if ev.mask.intersects(EventMask::DELETE | EventMask::MOVED_FROM) {
                    Ev::Remove(path)
                } else if ev.mask.intersects(EventMask::CREATE | EventMask::MOVED_TO | EventMask::CLOSE_WRITE) {
                    if is_dir {
                        Ev::NewDir(path)
                    } else {
                        Ev::Upsert(path)
                    }
                } else {
                    continue;
                };
                if self.overflow || self.queue.len() >= self.queue_cap {
                    self.overflow = true; // dropped: only a rescan can recover it
                } else {
                    self.queue.push_back(item);
                }
            }
            if !any {
                return Ok(());
            }
        }
    }

    /// Apply queued events to the store, or reconcile with a rescan after an overflow / mount change.
    pub fn process(&mut self, store: &Store) -> Result<PumpReport> {
        let mut rep = PumpReport::default();
        if mount_signature() != self.mounts {
            self.overflow = true;
        }
        if self.overflow {
            rep.overflowed = true;
            self.rescan(store)?;
            rep.rescans = 1;
            return Ok(rep);
        }
        while let Some(ev) = self.queue.pop_front() {
            rep.applied += 1;
            match ev {
                Ev::Remove(p) => {
                    store.remove_path(&p)?;
                    self.wd_path.retain(|_, w| !w.starts_with(&p));
                }
                Ev::Upsert(p) => {
                    let (Some(root), Ok(meta)) = (self.volume_root(&p), std::fs::symlink_metadata(&p)) else { continue };
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    if is_ignored(&name, &self.cfg) || is_excluded(&p, &self.cfg) || !meta.is_file() || !can_read(&p, &meta) {
                        continue;
                    }
                    let existed = store.contains(&p)?;
                    let gen = store.next_gen()?;
                    store.upsert(&record_for(&p, &meta, &root, &self.cfg), gen)?;
                    if !existed {
                        if let Some(hook) = self.on_new.as_mut() {
                            hook(&p);
                        }
                    }
                }
                Ev::NewDir(p) => {
                    let Some(root) = self.volume_root(&p) else { continue };
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    if is_ignored(&name, &self.cfg) || is_excluded(&p, &self.cfg) {
                        continue;
                    }
                    // Files may have landed before the watch existed: index the whole subtree, then watch it.
                    let Ok(sub) = index_subtree(store, &root, &p, &self.cfg) else { continue };
                    for d in &sub.dirs {
                        self.add_watch(d);
                    }
                }
            }
        }
        Ok(rep)
    }

    pub fn pump(&mut self, store: &Store) -> Result<PumpReport> {
        self.drain()?;
        self.process(store)
    }

    /// BL3216: pump with a read timeout so inotify events are applied within
    /// `INDEX_UPDATE_MS` (80 ms). The watcher blocks for at most this duration
    /// waiting for events, then processes whatever arrived. This guarantees
    /// index updates land within the instant token budget of look-and-feel.md §9.
    pub fn pump_timed(&mut self, store: &Store) -> Result<PumpReport> {
        self.drain_timed(std::time::Duration::from_millis(INDEX_UPDATE_MS as u64))?;
        self.process(store)
    }

    /// BL3216: drain with a bounded read timeout instead of non-blocking.
    fn drain_timed(&mut self, timeout: std::time::Duration) -> Result<()> {
        let deadline = std::time::Instant::now() + timeout;
        let mut buf = [0u8; 4096];
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return Ok(());
            }
            // Set the inotify fd to blocking with a short timeout via poll(2).
            use std::os::unix::io::AsRawFd;
            let fd = self.inotify.as_raw_fd();
            let mut pfd = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            let ms = remaining.as_millis().min(i32::MAX as u128) as i32;
            let ready = unsafe { libc::poll(&mut pfd, 1, ms) };
            if ready <= 0 {
                return Ok(());
            }
            let events = match self.inotify.read_events(&mut buf) {
                Ok(e) => e,
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(()),
                Err(e) => return Err(e.into()),
            };
            let mut any = false;
            for ev in events {
                any = true;
                if ev.mask.contains(EventMask::Q_OVERFLOW) {
                    self.overflow = true;
                    continue;
                }
                if ev.mask.contains(EventMask::IGNORED) {
                    self.wd_path.remove(&ev.wd);
                    continue;
                }
                let Some(dir) = self.wd_path.get(&ev.wd).cloned() else { continue };
                let path = match ev.name {
                    Some(n) => dir.join(n),
                    None => dir,
                };
                let is_dir = ev.mask.contains(EventMask::ISDIR);
                let item = if ev.mask.intersects(EventMask::DELETE | EventMask::MOVED_FROM) {
                    Ev::Remove(path)
                } else if ev.mask.intersects(EventMask::CREATE | EventMask::MOVED_TO | EventMask::CLOSE_WRITE) {
                    if is_dir { Ev::NewDir(path) } else { Ev::Upsert(path) }
                } else {
                    continue;
                };
                if self.overflow || self.queue.len() >= self.queue_cap {
                    self.overflow = true;
                } else {
                    self.queue.push_back(item);
                }
            }
            if !any {
                return Ok(());
            }
        }
    }
}

/// BL3216: maximum time from an inotify event to its index application (ms).
/// Uses the `instant` token (80 ms) per look-and-feel.md §9.
pub const INDEX_UPDATE_MS: u32 = 80;
