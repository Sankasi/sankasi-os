//! BL3289: apps hear when the system runs short of memory. The compositor watches system RAM use; at 70 percent it tells every registered app
//! "warn", at 90 percent "critical". A compliant app releases its caches inside its handler and answers with the bytes it freed (logged by the
//! compositor); an app that does not answer is logged as non-compliant and left alone: nothing here ever kills a process.
//!
//! Wire: each app binds a Unix datagram socket `<dir>/<pid>.sock` (`register`); the compositor sends it `warn` or `critical`, then the path of
//! its own reply socket on the next line; the app answers `freed <bytes>`. `<dir>` is `$XDG_RUNTIME_DIR/sankasi/memory-pressure`.
//! Needs a real session: the 70 and 90 percent are read from `/proc/meminfo`, which a test cannot move without allocating the machine's RAM;
//! the tests feed `meminfo` text, and a real allocation run belongs on a VM or a cgroup with a memory limit.
use std::collections::HashMap;
use std::io;
use std::io::{Read, Write};
use std::os::unix::net::{UnixDatagram, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Percent of system RAM in use at which `Level::Warn` is sent.
pub const WARN_PCT: f64 = 70.0;
/// ... and `Level::Critical`.
pub const CRITICAL_PCT: f64 = 90.0;
/// A level re-arms once use falls this many points below its threshold, so a reading that hovers at 70 does not signal over and over.
pub const HYSTERESIS_PCT: f64 = 5.0;
/// How long the compositor waits for an app's answer.
pub const REPLY_WAIT: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Normal,
    Warn,
    Critical,
}

impl Level {
    pub fn word(self) -> &'static str {
        match self {
            Level::Normal => "normal",
            Level::Warn => "warn",
            Level::Critical => "critical",
        }
    }
    pub fn from_word(w: &str) -> Option<Level> {
        match w {
            "normal" => Some(Level::Normal),
            "warn" => Some(Level::Warn),
            "critical" => Some(Level::Critical),
            _ => None,
        }
    }
}

/// The directory apps register in.
pub fn default_dir() -> Option<PathBuf> {
    let rt = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(PathBuf::from(rt).join("sankasi").join("memory-pressure"))
}

/// Percent of RAM in use from `/proc/meminfo` text: (MemTotal - MemAvailable) / MemTotal.
pub fn usage_pct(meminfo: &str) -> Option<f64> {
    let field = |name: &str| -> Option<f64> {
        meminfo.lines().find_map(|l| l.strip_prefix(name)?.trim().split_whitespace().next()?.parse::<f64>().ok())
    };
    let total = field("MemTotal:")?;
    let avail = field("MemAvailable:")?;
    (total > 0.0).then(|| ((total - avail) / total * 100.0).clamp(0.0, 100.0))
}

/// `usage_pct` of this machine now.
pub fn system_usage_pct() -> Option<f64> {
    usage_pct(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

/// Watches the readings and says when a level is newly reached.
#[derive(Debug)]
pub struct Monitor {
    level: Level,
}

impl Default for Monitor {
    fn default() -> Self {
        Monitor { level: Level::Normal }
    }
}

impl Monitor {
    pub fn level(&self) -> Level {
        self.level
    }

    /// A new reading: `Some(level)` when it reached a higher level than the one in force (a signal is due), None otherwise. A fall below a
    /// threshold minus the hysteresis lowers the level silently, so the next climb signals again.
    pub fn update(&mut self, pct: f64) -> Option<Level> {
        let reached = if pct >= CRITICAL_PCT {
            Level::Critical
        } else if pct >= WARN_PCT {
            Level::Warn
        } else {
            Level::Normal
        };
        if reached > self.level {
            self.level = reached;
            return Some(reached);
        }
        // falling: a level is given up only once use is below its threshold minus the band
        let down = match self.level {
            Level::Critical if pct >= CRITICAL_PCT - HYSTERESIS_PCT => Level::Critical,
            Level::Critical | Level::Warn if pct >= WARN_PCT - HYSTERESIS_PCT => Level::Warn,
            _ => Level::Normal,
        };
        self.level = down;
        None
    }
}

/// BL3400: below this much available memory the system is short in absolute terms (300 MB), whatever its size: effects go off and caches go.
pub const LOW_AVAILABLE_KB: u64 = 300 * 1024;
/// ... and it is over once 400 MB are available again (a 100 MB band so a reading that hovers at 300 does not flap).
pub const RESUME_AVAILABLE_KB: u64 = 400 * 1024;

/// `MemAvailable` in kB from `/proc/meminfo` text.
pub fn available_kb(meminfo: &str) -> Option<u64> {
    meminfo.lines().find_map(|l| l.strip_prefix("MemAvailable:")?.trim().split_whitespace().next()?.parse::<u64>().ok())
}

/// `available_kb` of this machine now.
pub fn system_available_kb() -> Option<u64> {
    available_kb(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

/// BL3400: the absolute low-memory watch. `update` says when the system just became short (`Some(true)`) or recovered (`Some(false)`).
#[derive(Debug, Default)]
pub struct LowMonitor {
    low: bool,
}

impl LowMonitor {
    pub fn is_low(&self) -> bool {
        self.low
    }

    pub fn update(&mut self, available_kb: u64) -> Option<bool> {
        if !self.low && available_kb < LOW_AVAILABLE_KB {
            self.low = true;
            return Some(true);
        }
        if self.low && available_kb >= RESUME_AVAILABLE_KB {
            self.low = false;
            return Some(false);
        }
        None
    }
}

/// BL3400: an app's side of "release your caches": the handler (run on the registration's thread) only notes the request and wakes the app's
/// loop through a pipe it already waits on; the loop calls [`CacheRelease::take`] and drops its caches on its own thread, and says how much it
/// holds (`set_cached_bytes`) so the answer to the compositor is the bytes about to be freed.
pub struct CacheRelease {
    requested: Arc<AtomicBool>,
    cached_bytes: Arc<std::sync::atomic::AtomicU64>,
    wake_rx: UnixStream,
    wake_tx: Arc<UnixStream>,
}

impl CacheRelease {
    pub fn new() -> io::Result<CacheRelease> {
        let (rx, tx) = UnixStream::pair()?;
        rx.set_nonblocking(true)?;
        tx.set_nonblocking(true)?;
        Ok(CacheRelease { requested: Arc::new(AtomicBool::new(false)), cached_bytes: Arc::new(std::sync::atomic::AtomicU64::new(0)), wake_rx: rx, wake_tx: Arc::new(tx) })
    }

    /// The handler to `register`: any level above normal asks for the release.
    pub fn handler(&self) -> impl Fn(Level) -> u64 + Send + 'static {
        let (req, bytes, tx) = (self.requested.clone(), self.cached_bytes.clone(), self.wake_tx.clone());
        move |level| {
            if level == Level::Normal {
                return 0;
            }
            req.store(true, Ordering::SeqCst);
            let _ = (&*tx).write(&[1]);
            bytes.load(Ordering::SeqCst)
        }
    }

    /// The descriptor the loop waits on beside its window's.
    pub fn wake_fd(&self) -> std::os::fd::RawFd {
        use std::os::fd::AsRawFd;
        self.wake_rx.as_raw_fd()
    }

    /// Whether a release was asked for since the last call (and the wake-up is drained).
    pub fn take(&self) -> bool {
        let mut buf = [0u8; 16];
        while matches!((&self.wake_rx).read(&mut buf), Ok(n) if n > 0) {}
        self.requested.swap(false, Ordering::SeqCst)
    }

    pub fn set_cached_bytes(&self, n: u64) {
        self.cached_bytes.store(n, Ordering::SeqCst);
    }
}

/// What one app did with a signal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub pid: u32,
    /// the bytes it says it released; None when it did not answer in time
    pub freed: Option<u64>,
}

impl Report {
    pub fn compliant(&self) -> bool {
        self.freed.is_some()
    }
}

/// Send `level` to every app registered in `dir` and collect the answers (waiting up to `REPLY_WAIT` in all). A registration whose process has
/// gone is cleaned away. Nothing is ever killed: an app that does not answer is only reported as such.
pub fn broadcast(dir: &Path, level: Level) -> io::Result<Vec<Report>> {
    let reply_path = dir.join(format!("compositor-{}.reply", std::process::id()));
    let _ = std::fs::remove_file(&reply_path);
    let me = UnixDatagram::bind(&reply_path)?;
    let mut sent: HashMap<u32, ()> = HashMap::new();
    for e in std::fs::read_dir(dir)? {
        let p = e?.path();
        let Some(pid) = p.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".sock")).and_then(|n| n.parse::<u32>().ok()) else { continue };
        if !Path::new(&format!("/proc/{pid}")).exists() {
            let _ = std::fs::remove_file(&p);
            continue;
        }
        let msg = format!("{}\n{}", level.word(), reply_path.display());
        if me.send_to(msg.as_bytes(), &p).is_ok() {
            sent.insert(pid, ());
        }
    }
    let mut reports: Vec<Report> = Vec::new();
    let deadline = Instant::now() + REPLY_WAIT;
    let mut buf = [0u8; 256];
    while reports.len() < sent.len() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        me.set_read_timeout(Some(left))?;
        match me.recv(&mut buf) {
            Ok(n) => {
                let text = String::from_utf8_lossy(&buf[..n]);
                let mut it = text.split_whitespace();
                if let (Some("freed"), Some(pid), Some(bytes)) = (it.next(), it.next().and_then(|p| p.parse::<u32>().ok()), it.next().and_then(|b| b.parse::<u64>().ok())) {
                    reports.push(Report { pid, freed: Some(bytes) });
                }
            }
            Err(_) => break,
        }
    }
    for pid in sent.keys() {
        if !reports.iter().any(|r| r.pid == *pid) {
            reports.push(Report { pid: *pid, freed: None });
        }
    }
    let _ = std::fs::remove_file(&reply_path);
    reports.sort_by_key(|r| r.pid);
    Ok(reports)
}

/// The app's side: a registration that lives as long as this value. The handler gets the level and returns the bytes it released.
pub struct Registration {
    path: PathBuf,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// Register `handler` in the default directory (`$XDG_RUNTIME_DIR/sankasi/memory-pressure`).
pub fn register(handler: impl Fn(Level) -> u64 + Send + 'static) -> io::Result<Registration> {
    register_in(&default_dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no XDG_RUNTIME_DIR"))?, handler)
}

pub fn register_in(dir: &Path, handler: impl Fn(Level) -> u64 + Send + 'static) -> io::Result<Registration> {
    std::fs::create_dir_all(dir)?;
    let pid = std::process::id();
    let path = dir.join(format!("{pid}.sock"));
    let _ = std::fs::remove_file(&path);
    let sock = UnixDatagram::bind(&path)?;
    sock.set_read_timeout(Some(Duration::from_millis(100)))?;
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let thread = std::thread::spawn(move || {
        let mut buf = [0u8; 512];
        while !flag.load(Ordering::Relaxed) {
            let Ok(n) = sock.recv(&mut buf) else { continue };
            let text = String::from_utf8_lossy(&buf[..n]).to_string();
            let mut lines = text.lines();
            let (Some(level), Some(reply)) = (lines.next().and_then(Level::from_word), lines.next()) else { continue };
            let freed = handler(level);
            let _ = sock.send_to(format!("freed {pid} {freed}").as_bytes(), reply);
        }
    });
    Ok(Registration { path, stop, thread: Some(thread) })
}

impl Drop for Registration {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    fn meminfo(total_kb: u64, avail_kb: u64) -> String {
        format!("MemTotal:       {total_kb} kB\nMemFree:        1 kB\nMemAvailable:   {avail_kb} kB\n")
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bl3289-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn usage_is_total_minus_available_over_total() {
        assert_eq!(usage_pct(&meminfo(1000, 300)), Some(70.0));
        assert_eq!(usage_pct(&meminfo(1000, 100)), Some(90.0));
        assert_eq!(usage_pct("nonsense"), None);
        assert!(system_usage_pct().is_some_and(|p| (0.0..=100.0).contains(&p)), "this machine's own /proc/meminfo reads");
    }

    #[test]
    fn the_signals_come_at_70_and_90_percent_each_once() {
        let mut m = Monitor::default();
        assert_eq!(m.update(50.0), None);
        assert_eq!(m.update(69.9), None);
        assert_eq!(m.update(70.0), Some(Level::Warn));
        assert_eq!(m.update(75.0), None, "already told");
        assert_eq!(m.update(90.0), Some(Level::Critical));
        assert_eq!(m.update(95.0), None);
        // back down past the hysteresis: the next climb signals again
        assert_eq!(m.update(60.0), None);
        assert_eq!(m.level(), Level::Normal);
        assert_eq!(m.update(71.0), Some(Level::Warn));
        // hovering just under a threshold does not re-arm it
        let mut m = Monitor::default();
        assert_eq!(m.update(70.5), Some(Level::Warn));
        assert_eq!(m.update(69.0), None);
        assert_eq!(m.update(70.5), None, "69 is inside the 5 point band: no new signal");
    }

    #[test]
    fn a_jump_straight_to_90_signals_critical_only() {
        let mut m = Monitor::default();
        assert_eq!(m.update(92.0), Some(Level::Critical));
        assert_eq!(m.update(87.0), None);
        assert_eq!(m.level(), Level::Critical, "87 is inside the band below 90");
        assert_eq!(m.update(80.0), None);
        assert_eq!(m.level(), Level::Warn, "below 85 critical is given up, 70 still holds");
        assert_eq!(m.update(60.0), None);
        assert_eq!(m.level(), Level::Normal);
    }

    #[test]
    fn a_registered_app_releases_its_cache_at_warn_and_again_at_critical_and_is_never_killed() {
        let dir = tmp("e2e");
        let cache = Arc::new(AtomicU64::new(40 * 1024 * 1024));
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (c, s) = (cache.clone(), seen.clone());
        let _reg = register_in(&dir, move |level| {
            s.lock().unwrap().push(level);
            // warn: drop half the cache; critical: drop the rest
            let have = c.load(Ordering::SeqCst);
            let give = if level == Level::Warn { have / 2 } else { have };
            c.fetch_sub(give, Ordering::SeqCst);
            give
        })
        .unwrap();
        let warn = broadcast(&dir, Level::Warn).unwrap();
        assert_eq!(warn.len(), 1);
        assert!(warn[0].compliant() && warn[0].freed.unwrap() >= 10 * 1024 * 1024, "at least 10 MB released: {warn:?}");
        let crit = broadcast(&dir, Level::Critical).unwrap();
        assert!(crit[0].compliant(), "the second signal is delivered");
        assert_eq!(*seen.lock().unwrap(), vec![Level::Warn, Level::Critical]);
        assert_eq!(cache.load(Ordering::SeqCst), 0);
        assert!(Path::new(&format!("/proc/{}", std::process::id())).exists(), "nobody was killed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_app_that_does_not_answer_is_reported_non_compliant_and_left_alone() {
        let dir = tmp("noncompliant");
        // a registration with nobody reading it: a socket bound by a process that exists (this one) but never answers
        let silent = dir.join(format!("{}.sock", std::process::id()));
        let _sock = UnixDatagram::bind(&silent).unwrap();
        let t = Instant::now();
        let r = broadcast(&dir, Level::Warn).unwrap();
        assert_eq!(r, vec![Report { pid: std::process::id(), freed: None }]);
        assert!(!r[0].compliant());
        assert!(t.elapsed() < Duration::from_secs(2), "the wait is bounded: {:?}", t.elapsed());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_registration_of_a_dead_process_is_cleaned_away() {
        let dir = tmp("dead");
        let ghost = dir.join("4194000.sock");
        let _s = UnixDatagram::bind(&ghost).unwrap();
        let r = broadcast(&dir, Level::Warn).unwrap();
        assert!(r.is_empty());
        assert!(!ghost.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bl3400_the_system_is_short_below_300_mb_available_and_recovers_at_400() {
        assert_eq!(available_kb(&meminfo(8_000_000, 123_456)), Some(123_456));
        let mut m = LowMonitor::default();
        assert_eq!(m.update(2_000_000), None);
        assert_eq!(m.update(300 * 1024), None, "300 MB exactly is not below it");
        assert_eq!(m.update(300 * 1024 - 1), Some(true));
        assert_eq!(m.update(100_000), None, "told once");
        assert_eq!(m.update(350 * 1024), None, "inside the band: still short");
        assert!(m.is_low());
        assert_eq!(m.update(400 * 1024), Some(false));
        assert_eq!(m.update(200 * 1024), Some(true), "short again: signals again");
        assert!(system_available_kb().is_some());
    }

    #[test]
    fn bl3400_an_app_wakes_releases_on_its_own_thread_and_answers_with_what_it_held() {
        let dir = tmp("release");
        let rel = CacheRelease::new().unwrap();
        rel.set_cached_bytes(5_000_000);
        let _reg = register_in(&dir, rel.handler()).unwrap();
        assert!(!rel.take(), "nothing asked yet");
        let r = broadcast(&dir, Level::Critical).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].freed, Some(5_000_000), "it answers with the bytes it holds");
        // the request is waiting for the loop, once
        assert!(rel.take(), "woken: the release was asked for");
        assert!(!rel.take(), "taken once");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
