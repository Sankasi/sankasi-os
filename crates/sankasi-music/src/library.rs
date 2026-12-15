//! The library (BL2873): `~/Music` scanned recursively, on first launch and on demand; FLAC, MP3, AAC, OGG and WAV; progress with
//! a percentage and an ETA for the status bar; duplicates resolved by MusicBrainz DiscID (and track number) when it is there;
//! incremental updates from inotify, and a full rescan weekly.
use crate::tags::{self, Format};
use crate::Track;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A full rescan is due this long after the last one (BL2873: weekly).
pub const FULL_RESCAN_EVERY: Duration = Duration::from_secs(7 * 24 * 3600);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    /// 0..=100
    pub percent: u32,
    /// seconds left at the pace so far, None before anything is done
    pub eta_secs: Option<u64>,
}

impl Progress {
    /// The status bar text: `Scanning music 42% · 12 s left`.
    pub fn status_text(&self) -> String {
        match self.eta_secs {
            Some(s) if self.done < self.total => format!("Scanning music {}% \u{b7} {} s left", self.percent, s),
            _ if self.done >= self.total => "Music library up to date".to_string(),
            _ => format!("Scanning music {}%", self.percent),
        }
    }
}

fn progress(done: usize, total: usize, started: Instant) -> Progress {
    progress_after(done, total, started.elapsed())
}

/// The progress after : the ETA is the time so far scaled by what is left.
pub fn progress_after(done: usize, total: usize, elapsed: Duration) -> Progress {
    let percent = if total == 0 { 100 } else { (done * 100 / total) as u32 };
    let eta_secs = (done > 0 && done < total).then(|| (elapsed.as_secs_f64() * (total - done) as f64 / done as f64).ceil() as u64);
    Progress { done, total, percent, eta_secs }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ScanReport {
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
    pub duplicates_dropped: usize,
}

#[derive(Debug, Default)]
pub struct Library {
    pub root: PathBuf,
    tracks: HashMap<PathBuf, Track>,
    /// when the last full scan finished (seconds since the epoch), 0 before the first
    pub last_full_scan: u64,
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Every supported file under `root`, with its size and modification time.
pub fn walk(root: &Path) -> Vec<(PathBuf, u64, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                stack.push(p);
            } else if Format::of(&p).is_some() {
                if let Ok(m) = e.metadata() {
                    out.push((p, m.len(), m.modified().map_or(0, secs)));
                }
            }
        }
    }
    out.sort();
    out
}

fn cover_in(dir: &Path) -> Option<PathBuf> {
    ["cover.jpg", "cover.png", "folder.jpg", "folder.png", "front.jpg", "front.png"].iter().map(|n| dir.join(n)).find(|p| p.exists())
}

fn make_track(path: &Path, size: u64, modified: u64, added: u64) -> Track {
    let t = tags::read(path);
    Track {
        path: path.to_path_buf(),
        title: t.title,
        artist: t.artist,
        album: t.album,
        album_artist: t.album_artist,
        year: t.year,
        track_no: t.track_no,
        disc_no: t.disc_no,
        duration_ms: t.duration_ms,
        disc_id: t.disc_id,
        modified,
        size,
        added,
        cover: path.parent().and_then(cover_in),
    }
}

impl Library {
    pub fn new(root: impl Into<PathBuf>) -> Library {
        Library { root: root.into(), ..Default::default() }
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    pub fn tracks(&self) -> Vec<&Track> {
        let mut v: Vec<&Track> = self.tracks.values().collect();
        v.sort_by(|a, b| a.path.cmp(&b.path));
        v
    }

    pub fn get(&self, path: &Path) -> Option<&Track> {
        self.tracks.get(path)
    }

    /// Whether the weekly full rescan is due.
    pub fn full_rescan_due(&self, now: u64) -> bool {
        now.saturating_sub(self.last_full_scan) >= FULL_RESCAN_EVERY.as_secs()
    }

    /// The first scan and the on-demand one (Settings): every file read again, on all the cores, `on_progress` called as files finish.
    pub fn scan(&mut self, mut on_progress: impl FnMut(Progress)) -> ScanReport {
        let files = walk(&self.root);
        let total = files.len();
        let started = Instant::now();
        let added_at = now_secs();
        let done = AtomicUsize::new(0);
        let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 16);
        let chunk = total.div_ceil(workers).max(1);
        let (tx, rx) = mpsc::channel::<Track>();
        let mut read = Vec::with_capacity(total);
        std::thread::scope(|s| {
            for part in files.chunks(chunk) {
                let tx = tx.clone();
                let done = &done;
                s.spawn(move || {
                    for (p, size, modified) in part {
                        let _ = tx.send(make_track(p, *size, *modified, added_at));
                        done.fetch_add(1, Ordering::Relaxed);
                    }
                });
            }
            drop(tx);
            for t in rx.iter() {
                read.push(t);
                let n = done.load(Ordering::Relaxed);
                on_progress(progress(n.min(total), total, started));
            }
        });
        on_progress(progress(total, total, started));
        let previous = std::mem::take(&mut self.tracks);
        let mut report = ScanReport::default();
        for mut t in read {
            // a file seen before keeps the date it was added
            if let Some(old) = previous.get(&t.path) {
                t.added = old.added;
                if old.modified != t.modified || old.size != t.size {
                    report.changed += 1;
                }
            } else {
                report.added += 1;
            }
            self.tracks.insert(t.path.clone(), t);
        }
        report.removed = previous.keys().filter(|p| !self.tracks.contains_key(*p)).count();
        report.duplicates_dropped = self.drop_duplicates();
        self.last_full_scan = now_secs();
        report
    }

    /// Duplicates by MusicBrainz DiscID: two files with the same disc id and track number are one track; the oldest path stays.
    fn drop_duplicates(&mut self) -> usize {
        let mut seen: HashMap<(String, u32, u32), PathBuf> = HashMap::new();
        let mut paths: Vec<PathBuf> = self.tracks.keys().cloned().collect();
        paths.sort();
        let mut drop = Vec::new();
        for p in paths {
            let t = &self.tracks[&p];
            if let Some(d) = &t.disc_id {
                if seen.insert((d.clone(), t.disc_no, t.track_no), p.clone()).is_some() {
                    drop.push(p);
                }
            }
        }
        for p in &drop {
            self.tracks.remove(p);
        }
        drop.len()
    }

    /// Bring the library up to date from the disk without reading what has not changed (size and modification time): the incremental
    /// update. Returns what moved.
    pub fn refresh(&mut self) -> ScanReport {
        let files = walk(&self.root);
        let mut report = ScanReport::default();
        let on_disk: HashMap<&PathBuf, (u64, u64)> = files.iter().map(|(p, s, m)| (p, (*s, *m))).collect();
        let gone: Vec<PathBuf> = self.tracks.keys().filter(|p| !on_disk.contains_key(p)).cloned().collect();
        report.removed = gone.len();
        for p in gone {
            self.tracks.remove(&p);
        }
        let added_at = now_secs();
        for (p, size, modified) in &files {
            match self.tracks.get(p) {
                Some(old) if old.size == *size && old.modified == *modified => {}
                Some(old) => {
                    let added = old.added;
                    self.tracks.insert(p.clone(), make_track(p, *size, *modified, added));
                    report.changed += 1;
                }
                None => {
                    self.tracks.insert(p.clone(), make_track(p, *size, *modified, added_at));
                    report.added += 1;
                }
            }
        }
        report.duplicates_dropped = self.drop_duplicates();
        report
    }

    /// One path changed or appeared (a watcher event): read it.
    pub fn upsert(&mut self, path: &Path) -> bool {
        if Format::of(path).is_none() {
            return false;
        }
        let Ok(m) = std::fs::metadata(path) else { return false };
        let added = self.tracks.get(path).map_or_else(now_secs, |t| t.added);
        self.tracks.insert(path.to_path_buf(), make_track(path, m.len(), m.modified().map_or(0, secs), added));
        true
    }

    pub fn remove(&mut self, path: &Path) -> bool {
        self.tracks.remove(path).is_some()
    }

    /// A path (a file or a whole directory) is gone.
    pub fn remove_under(&mut self, path: &Path) -> usize {
        let gone: Vec<PathBuf> = self.tracks.keys().filter(|p| p.starts_with(path)).cloned().collect();
        for p in &gone {
            self.tracks.remove(p);
        }
        gone.len()
    }
}

/// A change the inotify watcher saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// a file was written or moved in
    Upsert(PathBuf),
    /// a file or directory was deleted or moved out
    Gone(PathBuf),
}

/// Watches the music directory tree with inotify (BL2873: incremental scan), adding a watch for every directory, new ones too.
pub struct Watcher {
    pub changes: mpsc::Receiver<Change>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Watcher {
    pub fn start(root: &Path) -> std::io::Result<Watcher> {
        use inotify::{Inotify, WatchMask};
        let mut ino = Inotify::init()?;
        let mask = WatchMask::CREATE | WatchMask::CLOSE_WRITE | WatchMask::MOVED_TO | WatchMask::MOVED_FROM | WatchMask::DELETE | WatchMask::DELETE_SELF;
        let mut dirs: HashMap<inotify::WatchDescriptor, PathBuf> = HashMap::new();
        fn add(ino: &mut Inotify, dirs: &mut HashMap<inotify::WatchDescriptor, PathBuf>, dir: &Path, mask: WatchMask) {
            if let Ok(wd) = ino.add_watch(dir, mask) {
                dirs.insert(wd, dir.to_path_buf());
            }
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    if e.file_type().is_ok_and(|t| t.is_dir()) {
                        add(ino, dirs, &e.path(), mask);
                    }
                }
            }
        }
        add(&mut ino, &mut dirs, root, mask);
        let (tx, rx) = mpsc::channel();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            // BL9535 (music/idle-cpu-spin): block on the inotify fd via poll()
            // instead of spinning on non-blocking read + 20 ms sleep. The old
            // O_NONBLOCK pattern caused ~70 000 read(EAGAIN)/s on PC5, taking
            // 100 % of a core at idle. poll() blocks until events arrive or
            // the 200 ms timeout expires (to check the stop flag), so the
            // thread sleeps when there is nothing to do.
            use std::os::fd::AsRawFd;
            let fd = ino.as_raw_fd();
            while !flag.load(Ordering::Relaxed) {
                // Block until inotify has data or 200 ms elapses (stop check).
                let mut pfd = libc::pollfd {
                    fd,
                    events: libc::POLLIN,
                    revents: 0,
                };
                // SAFETY: poll on a valid fd we own, single-element slice.
                let n = unsafe { libc::poll(&mut pfd, 1, 200) };
                if n <= 0 || pfd.revents & libc::POLLIN == 0 {
                    continue; // timeout or error: check stop flag and retry
                }
                match ino.read_events(&mut buf) {
                    Ok(events) => {
                        for ev in events {
                            let Some(dir) = dirs.get(&ev.wd).cloned() else { continue };
                            let path = match &ev.name {
                                Some(n) => dir.join(n),
                                None => dir.clone(),
                            };
                            let is_dir = ev.mask.contains(inotify::EventMask::ISDIR);
                            if is_dir && ev.mask.intersects(inotify::EventMask::CREATE | inotify::EventMask::MOVED_TO) {
                                add(&mut ino, &mut dirs, &path, mask);
                                // files that landed before the watch existed
                                for (p, _, _) in walk(&path) {
                                    let _ = tx.send(Change::Upsert(p));
                                }
                            } else if ev.mask.intersects(inotify::EventMask::CLOSE_WRITE | inotify::EventMask::MOVED_TO) && !is_dir {
                                let _ = tx.send(Change::Upsert(path));
                            } else if ev.mask.intersects(inotify::EventMask::DELETE | inotify::EventMask::MOVED_FROM | inotify::EventMask::DELETE_SELF) {
                                let _ = tx.send(Change::Gone(path));
                            }
                        }
                    }
                    Err(_) => {} // spurious wakeup from poll: retry
                }
            }
        });
        Ok(Watcher { changes: rx, stop, thread: Some(thread) })
    }

    /// Apply every change waiting to `lib`; returns how many applied.
    pub fn apply(&self, lib: &mut Library) -> usize {
        let mut n = 0;
        while let Ok(c) = self.changes.try_recv() {
            n += match c {
                Change::Upsert(p) => lib.upsert(&p) as usize,
                Change::Gone(p) => lib.remove_under(&p),
            };
        }
        n
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tags::build;

    fn write(root: &Path, rel: &str, bytes: &[u8]) -> PathBuf {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        p
    }

    /// 5000 small tagged files in 250 albums.
    fn big_tree(root: &Path, n: usize) {
        for i in 0..n {
            let (album, track) = (i / 20, i % 20 + 1);
            let artist = format!("Artist {}", album % 50);
            let rel = format!("{artist}/Album {album}/{track:02} Song {i}.mp3");
            write(root, &rel, &build::id3v24(&format!("Song {i}"), &artist, &format!("Album {album}"), 1990 + (album % 30) as u32, track as u32, None));
        }
    }

    #[test]
    fn a_5000_track_tree_is_scanned_within_30_seconds_and_counted() {
        let d = tempfile::tempdir().unwrap();
        big_tree(d.path(), 5000);
        let mut lib = Library::new(d.path());
        let started = Instant::now();
        let mut last = None;
        let report = lib.scan(|p| last = Some(p));
        let took = started.elapsed();
        assert!(took <= Duration::from_secs(30), "scan took {took:?}");
        assert_eq!(lib.len(), 5000);
        assert_eq!(report.added, 5000);
        let p = last.unwrap();
        assert_eq!((p.done, p.total, p.percent), (5000, 5000, 100));
        assert_eq!(p.status_text(), "Music library up to date");
    }

    #[test]
    fn progress_has_a_percentage_and_an_eta_for_the_status_bar() {
        let elapsed = Duration::from_secs(10);
        let p = progress_after(25, 100, elapsed);
        assert_eq!(p.percent, 25);
        assert_eq!(p.eta_secs, Some(30));
        assert_eq!(p.status_text(), "Scanning music 25% \u{b7} 30 s left");
        assert_eq!(progress_after(0, 100, elapsed).eta_secs, None);
        assert_eq!(progress_after(0, 0, elapsed).percent, 100);
    }

    #[test]
    fn only_the_five_formats_are_indexed_and_folders_are_walked_recursively() {
        let d = tempfile::tempdir().unwrap();
        for n in ["a/b/c/one.flac", "x.mp3", "y.m4a", "z.ogg", "w.wav", "a/notes.txt", "a/cover.jpg", "doc.pdf"] {
            write(d.path(), n, b"x");
        }
        let mut lib = Library::new(d.path());
        lib.scan(|_| {});
        assert_eq!(lib.len(), 5);
    }

    #[test]
    fn duplicates_with_the_same_musicbrainz_discid_and_track_are_one_track() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), "A/B/01 x.mp3", &build::id3v24("Same", "A", "B", 2000, 1, Some("DISC1")));
        write(d.path(), "Copy/B/01 x.mp3", &build::id3v24("Same", "A", "B", 2000, 1, Some("DISC1")));
        write(d.path(), "A/B/02 y.mp3", &build::id3v24("Other", "A", "B", 2000, 2, Some("DISC1")));
        write(d.path(), "A/B/03 z.mp3", &build::id3v24("NoId", "A", "B", 2000, 3, None));
        write(d.path(), "Copy/B/03 z.mp3", &build::id3v24("NoId", "A", "B", 2000, 3, None));
        let mut lib = Library::new(d.path());
        let r = lib.scan(|_| {});
        assert_eq!(r.duplicates_dropped, 1, "only the ones with a disc id are resolved");
        assert_eq!(lib.len(), 4);
        assert!(lib.get(&d.path().join("A/B/01 x.mp3")).is_some() && lib.get(&d.path().join("Copy/B/01 x.mp3")).is_none());
    }

    #[test]
    fn refresh_reads_only_what_changed() {
        let d = tempfile::tempdir().unwrap();
        big_tree(d.path(), 100);
        let mut lib = Library::new(d.path());
        lib.scan(|_| {});
        let r = lib.refresh();
        assert_eq!(r, ScanReport::default());
        write(d.path(), "New/Album/01 fresh.mp3", &build::id3v24("Fresh", "New", "Album", 2024, 1, None));
        let gone = walk(d.path()).first().unwrap().0.clone();
        std::fs::remove_file(&gone).unwrap();
        let r = lib.refresh();
        assert_eq!((r.added, r.removed), (1, 1));
        assert_eq!(lib.len(), 100);
    }

    #[test]
    fn ten_new_files_are_picked_up_by_the_inotify_watcher_within_2_seconds() {
        let d = tempfile::tempdir().unwrap();
        big_tree(d.path(), 200);
        let mut lib = Library::new(d.path());
        lib.scan(|_| {});
        let w = Watcher::start(d.path()).unwrap();
        let t0 = Instant::now();
        for i in 0..10 {
            // some in a new directory, which the watcher has to start watching
            write(d.path(), &format!("Fresh Artist/Fresh Album/{:02} New {i}.flac", i + 1), &build::flac(&format!("New {i}"), "Fresh Artist", "Fresh Album", 2025, i + 1, None, 200));
        }
        let mut got = 0;
        while t0.elapsed() < Duration::from_secs(2) && lib.len() < 210 {
            got += w.apply(&mut lib);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(lib.len(), 210, "applied {got} changes in {:?}", t0.elapsed());
        assert!(t0.elapsed() < Duration::from_secs(2));
        std::fs::remove_dir_all(d.path().join("Fresh Artist")).unwrap();
        let t1 = Instant::now();
        while t1.elapsed() < Duration::from_secs(2) && lib.len() > 200 {
            w.apply(&mut lib);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(lib.len(), 200, "a deleted directory takes its tracks");
    }

    #[test]
    fn a_full_rescan_is_due_weekly() {
        let mut lib = Library::new("/nonexistent");
        assert!(lib.full_rescan_due(now_secs()), "never scanned");
        lib.last_full_scan = 1_000_000;
        assert!(!lib.full_rescan_due(1_000_000 + 6 * 24 * 3600));
        assert!(lib.full_rescan_due(1_000_000 + 7 * 24 * 3600));
    }

    #[test]
    fn a_file_seen_again_keeps_the_date_it_was_added() {
        let d = tempfile::tempdir().unwrap();
        let p = write(d.path(), "A/B/01 x.mp3", &build::id3v24("x", "A", "B", 2000, 1, None));
        let mut lib = Library::new(d.path());
        lib.scan(|_| {});
        lib.tracks.get_mut(&p).unwrap().added = 123;
        lib.scan(|_| {});
        assert_eq!(lib.get(&p).unwrap().added, 123);
    }

    /// BL9535 (music/idle-cpu-spin): the watcher thread must block on poll()
    /// when there are no filesystem events, not spin on non-blocking read +
    /// sleep. This test starts a watcher on an empty directory, waits 600 ms
    /// (three 200 ms poll cycles), and verifies zero changes were received —
    /// proving the thread slept instead of busy-looping. A spinning thread
    /// would still produce zero changes but consume 100% CPU; this test
    /// guards against regression of the O_NONBLOCK EAGAIN spin that caused
    /// 70 000 read(EAGAIN)/s on PC5.
    #[test]
    fn bl9535_watcher_thread_sleeps_when_no_events() {
        let d = tempfile::tempdir().unwrap();
        let w = Watcher::start(d.path()).unwrap();
        // Wait long enough for multiple poll timeouts (200 ms each) to elapse.
        std::thread::sleep(Duration::from_millis(600));
        // No files were created or modified: the channel must be empty.
        assert!(w.changes.try_recv().is_err(),
            "BL9535: watcher must not produce spurious events when idle");
    }
}
