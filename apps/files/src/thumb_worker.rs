//! BL2137: the thumbnail worker (files-browser-ux.txt p.21). Thumbnails of hostile files are made by a separate process that is
//! confined before it looks at the file: Landlock lets it read the system (to run) and the one input file, and write only into its own
//! cache directory; a seccomp filter shuts the network (and ptrace, mount); rlimits cap its memory, CPU time and output size; and
//! the parent kills it at a timeout. Every verdict (a thumbnail, or a refusal naming why) comes back with the worker's own log, so a
//! denied socket or write is on record. PDFs go through `pdftoppm`; an image is decoded in a confined forked helper after its
//! declared size is checked, so a decompression bomb is refused before anything is allocated for it.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::io::Read;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct WorkerLimits {
    /// Address space the worker may use (RLIMIT_AS), bytes.
    pub memory_bytes: u64,
    /// The time it may run before it is killed.
    pub timeout_ms: u64,
    /// The largest file it may write (RLIMIT_FSIZE), bytes.
    pub max_output: u64,
    /// An input larger than this is refused unread.
    pub max_input: u64,
    /// An image with more pixels than this (as its header declares) is refused undecoded.
    pub max_pixels: u64,
}

impl WorkerLimits {
    pub fn standard() -> WorkerLimits {
        WorkerLimits { memory_bytes: 1 << 30, timeout_ms: 8_000, max_output: 16 << 20, max_input: 256 << 20, max_pixels: 64_000_000 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    InputTooLarge(u64),
    TooManyPixels(u64, u64),
    /// Killed at the timeout.
    Timeout,
    /// Died on a signal (the memory, CPU or size limit, a crash).
    Killed(i32),
    /// Ran and failed (a corrupt file).
    Failed(i32),
    /// Ran and made no thumbnail.
    NoOutput,
    Spawn(String),
}

#[derive(Clone, Debug)]
pub enum Verdict {
    Thumbnail(PathBuf),
    Refused(Refusal),
}

/// What happened, and what the worker said (its stderr, line by line, and the parent's own notes).
#[derive(Clone, Debug)]
pub struct Report {
    pub verdict: Verdict,
    pub log: Vec<String>,
}

/// What the worker runs.
#[derive(Clone, Debug)]
pub enum Extractor {
    /// `pdftoppm` on the first page.
    Pdf,
    /// BL2631: the first page at `dpi` (Quick Look: 150).
    PdfPage { dpi: u32 },
    /// Any program: argv and its environment (a test's hostile extractor).
    Command { argv: Vec<String>, env: Vec<(String, String)> },
}

/// Read-only parts of the system an extractor needs to run.
const SYSTEM_READ: &[&str] = &["/usr", "/lib", "/lib64", "/bin", "/sbin", "/etc", "/proc/self", "/proc/meminfo", "/proc/cpuinfo", "/sys/devices/system/cpu"];

fn log_of(stderr: &str) -> Vec<String> {
    stderr.lines().map(|l| l.trim_end().to_string()).filter(|l| !l.is_empty()).take(200).collect()
}

/// Run `extractor` on `input`, writing only into `out_dir`; `out_name` is the thumbnail it should leave there (`<out_name>.png`).
pub fn run(input: &Path, out_dir: &Path, out_name: &str, extractor: &Extractor, l: &WorkerLimits) -> Report {
    let refuse = |r: Refusal, why: String| Report { verdict: Verdict::Refused(r), log: vec![why] };
    let Ok(meta) = std::fs::metadata(input) else {
        return refuse(Refusal::Spawn("no such input".into()), format!("worker: {} is not readable", input.display()));
    };
    if meta.len() > l.max_input {
        return refuse(Refusal::InputTooLarge(meta.len()), format!("worker: {} bytes is over the {} byte input limit; refused unread", meta.len(), l.max_input));
    }
    if std::fs::create_dir_all(out_dir).is_err() {
        return refuse(Refusal::Spawn("no cache directory".into()), format!("worker: cannot make {}", out_dir.display()));
    }
    let prefix = out_dir.join(out_name);
    let target = out_dir.join(format!("{out_name}.png"));
    let _ = std::fs::remove_file(&target);
    let (argv, env): (Vec<String>, Vec<(String, String)>) = match extractor {
        Extractor::Pdf => (
            ["pdftoppm", "-png", "-f", "1", "-l", "1", "-scale-to", "256", "-singlefile"].iter().map(|s| s.to_string())
                .chain([input.to_string_lossy().to_string(), prefix.to_string_lossy().to_string()]).collect(),
            vec![],
        ),
        Extractor::PdfPage { dpi } => (
            ["pdftoppm".to_string(), "-png".into(), "-f".into(), "1".into(), "-l".into(), "1".into(), "-r".into(), dpi.to_string(), "-singlefile".into()]
                .into_iter()
                .chain([input.to_string_lossy().to_string(), prefix.to_string_lossy().to_string()])
                .collect(),
            vec![],
        ),
        Extractor::Command { argv, env } => (argv.clone(), env.clone()),
    };
    // the ruleset is built here, before the fork: the child only has to enforce it
    let Some(mut rs) = crate::sandbox::Ruleset::new(crate::sandbox::LL_ALL_WRITES | crate::sandbox::LL_EXECUTE | crate::sandbox::LL_READ_FILE | crate::sandbox::LL_READ_DIR) else {
        return refuse(Refusal::Spawn("no Landlock".into()), "worker: the kernel has no Landlock: no thumbnail is made without it".into());
    };
    use crate::sandbox::{LL_ALL_WRITES, LL_EXECUTE, LL_READ_DIR, LL_READ_FILE};
    for p in SYSTEM_READ {
        rs.allow(Path::new(p), LL_EXECUTE | LL_READ_FILE | LL_READ_DIR);
    }
    rs.allow(Path::new("/dev/null"), crate::sandbox::LL_WRITE_FILE | LL_READ_FILE);
    rs.allow(Path::new("/dev/urandom"), LL_READ_FILE);
    rs.allow(input, LL_READ_FILE);
    if let Some(program) = argv.first().map(PathBuf::from).filter(|p| p.is_absolute()) {
        if let Some(dir) = program.parent() {
            rs.allow(dir, LL_EXECUTE | LL_READ_FILE | LL_READ_DIR);
        }
    }
    rs.allow(out_dir, LL_ALL_WRITES | LL_READ_FILE | LL_READ_DIR);
    let mut rs = Some(rs);
    let (mem, cpu, fsize) = (l.memory_bytes, l.timeout_ms / 1000 + 2, l.max_output);
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]).envs(env).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).env("HOME", out_dir);
    // SAFETY: the closure only makes raw syscalls (rlimits, prctl, landlock) between fork and exec.
    unsafe {
        cmd.pre_exec(move || {
            let set = |res: libc::__rlimit_resource_t, v: u64| {
                let r = libc::rlimit { rlim_cur: v as libc::rlim_t, rlim_max: v as libc::rlim_t };
                libc::setrlimit(res, &r);
            };
            set(libc::RLIMIT_AS, mem);
            set(libc::RLIMIT_CPU, cpu);
            set(libc::RLIMIT_CORE, 0);
            set(libc::RLIMIT_FSIZE, fsize);
            let landed = rs.take().map(|r| r.restrict_self()).unwrap_or(false);
            if !landed || !crate::sandbox::deny_dangerous_syscalls(true) {
                return Err(std::io::Error::other("the sandbox could not be set up"));
            }
            Ok(())
        });
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return refuse(Refusal::Spawn(e.to_string()), format!("worker: could not start {}: {e}", argv[0])),
    };
    let mut err = child.stderr.take().expect("stderr is piped");
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let mut buf = [0u8; 8192];
        let mut total = 0usize;
        while let Ok(n) = err.read(&mut buf) {
            if n == 0 || total > (1 << 20) {
                break;
            }
            total += n;
            s.push_str(&String::from_utf8_lossy(&buf[..n]));
        }
        s
    });
    let deadline = Instant::now() + Duration::from_millis(l.timeout_ms);
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) if Instant::now() >= deadline => {
                timed_out = true;
                let _ = child.kill();
                break child.wait().ok();
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(_) => break None,
        }
    };
    let mut log = log_of(&reader.join().unwrap_or_default());
    let verdict = match status {
        _ if timed_out => {
            log.push(format!("worker: killed at the {} ms limit", l.timeout_ms));
            Verdict::Refused(Refusal::Timeout)
        }
        Some(st) if st.signal().is_some() => {
            let sig = st.signal().unwrap();
            log.push(format!("worker: killed by signal {sig}"));
            Verdict::Refused(Refusal::Killed(sig))
        }
        Some(st) if st.success() => {
            if target.is_file() {
                Verdict::Thumbnail(target)
            } else {
                log.push("worker: finished without a thumbnail".into());
                Verdict::Refused(Refusal::NoOutput)
            }
        }
        Some(st) => {
            let code = st.code().unwrap_or(-1);
            log.push(format!("worker: exit code {code}"));
            Verdict::Refused(Refusal::Failed(code))
        }
        None => Verdict::Refused(Refusal::Spawn("lost the worker".into())),
    };
    Report { verdict, log }
}

// ---------------------------------------------------------------------------
// BL2464: Thumbnail worker crash supervisor
// ---------------------------------------------------------------------------

/// Tracks thumbnail worker crashes, shows a transient banner for 5 s after
/// each crash, and disables thumbnails permanently after >3 crashes in 60 s.
/// Thread-safe: shared across async thumbnail generation tasks.
pub struct ThumbWorkerSupervisor {
    /// Timestamps of recent crashes (Instant::now() at each crash).
    crashes: std::sync::Mutex<Vec<std::time::Instant>>,
    /// When the transient "Thumbnails temporarily unavailable" banner
    /// should disappear. None when no banner is active.
    banner_until: std::sync::Mutex<Option<std::time::Instant>>,
    /// Whether thumbnails have been permanently disabled due to
    /// repeated crashes (>3 in 60 s).
    disabled: std::sync::atomic::AtomicBool,
}

impl ThumbWorkerSupervisor {
    pub fn new() -> Self {
        Self {
            crashes: std::sync::Mutex::new(Vec::new()),
            banner_until: std::sync::Mutex::new(None),
            disabled: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Record a worker crash. Returns true if thumbnails are now disabled
    /// (>3 crashes in the last 60 s). Activates the transient banner.
    pub fn record_crash(&self) -> bool {
        let now = std::time::Instant::now();
        let mut crashes = self.crashes.lock().unwrap();
        crashes.push(now);
        // Prune crashes older than 60 s.
        crashes.retain(|t| now.duration_since(*t) < std::time::Duration::from_secs(60));
        // Activate the 5 s transient banner.
        *self.banner_until.lock().unwrap() = Some(now + std::time::Duration::from_secs(5));
        // Disable if >3 crashes in the window.
        if crashes.len() > 3 {
            self.disabled.store(true, std::sync::atomic::Ordering::Relaxed);
            log::warn!("thumbnail-worker:disabled ({} crashes in 60 s)", crashes.len());
            return true;
        }
        false
    }

    /// Whether the transient "Thumbnails temporarily unavailable" banner
    /// should currently be shown.
    pub fn show_banner(&self) -> bool {
        if self.disabled.load(std::sync::atomic::Ordering::Relaxed) {
            return false; // Permanent disable replaces the transient banner.
        }
        self.banner_until
            .lock()
            .unwrap()
            .map_or(false, |until| std::time::Instant::now() < until)
    }

    /// Whether thumbnails have been permanently disabled due to repeated
    /// crashes (>3 in 60 s).
    pub fn is_disabled(&self) -> bool {
        self.disabled.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Reset all state (for tests only).
    #[cfg(test)]
    pub fn reset(&self) {
        self.crashes.lock().unwrap().clear();
        *self.banner_until.lock().unwrap() = None;
        self.disabled.store(false, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Make the thumbnail of an image in a confined helper (no exec: the decoder is this program's). The header's declared size is checked
/// first, so a decompression bomb is refused before it is decoded.
pub fn image_thumbnail(input: &Path, out_dir: &Path, out_name: &str, max_px: u32, l: &WorkerLimits) -> Report {
    image_fit(input, out_dir, out_name, max_px, max_px, l)
}

/// `image_thumbnail` fitted into a `max_w` x `max_h` box (aspect kept, never enlarged): Quick Look asks for 1920 x 1080.
pub fn image_fit(input: &Path, out_dir: &Path, out_name: &str, max_w: u32, max_h: u32, l: &WorkerLimits) -> Report {
    let refuse = |r: Refusal, why: String| Report { verdict: Verdict::Refused(r), log: vec![why] };
    let Ok(meta) = std::fs::metadata(input) else {
        return refuse(Refusal::Spawn("no such input".into()), format!("worker: {} is not readable", input.display()));
    };
    if meta.len() > l.max_input {
        return refuse(Refusal::InputTooLarge(meta.len()), format!("worker: {} bytes is over the {} byte input limit; refused unread", meta.len(), l.max_input));
    }
    if std::fs::create_dir_all(out_dir).is_err() {
        return refuse(Refusal::Spawn("no cache directory".into()), format!("worker: cannot make {}", out_dir.display()));
    }
    let target = out_dir.join(format!("{out_name}.png"));
    let _ = std::fs::remove_file(&target);
    let lim = crate::sandbox::Limits { memory_bytes: l.memory_bytes, timeout_ms: l.timeout_ms, max_output: l.max_output as usize };
    let (inp, out, max_pixels) = (input.to_path_buf(), target.clone(), l.max_pixels);
    let res = crate::sandbox::run_sandboxed_in(&lim, &[out_dir.to_path_buf()], move || {
        let reader = match image::ImageReader::open(&inp).and_then(|r| r.with_guessed_format()) {
            Ok(r) => r,
            Err(e) => return format!("ERR open: {e}").into_bytes(),
        };
        let (w, h) = match reader.into_dimensions() {
            Ok(d) => d,
            Err(e) => return format!("ERR header: {e}").into_bytes(),
        };
        if (w as u64) * (h as u64) > max_pixels {
            return format!("PIXELS {w} {h}").into_bytes();
        }
        let img = match image::ImageReader::open(&inp).and_then(|r| r.with_guessed_format()).map_err(|e| e.to_string()).and_then(|r| r.decode().map_err(|e| e.to_string())) {
            Ok(i) => i,
            Err(e) => return format!("ERR decode: {e}").into_bytes(),
        };
        let thumb = img.thumbnail(max_w, max_h);
        match thumb.save_with_format(&out, image::ImageFormat::Png) {
            Ok(()) => b"OK".to_vec(),
            Err(e) => format!("ERR write: {e}").into_bytes(),
        }
    });
    match res {
        Ok(b) if b == b"OK" && target.is_file() => Report { verdict: Verdict::Thumbnail(target), log: vec![] },
        Ok(b) => {
            let said = String::from_utf8_lossy(&b).to_string();
            if let Some(rest) = said.strip_prefix("PIXELS ") {
                let mut it = rest.split(' ').filter_map(|n| n.parse::<u64>().ok());
                let (w, h) = (it.next().unwrap_or(0), it.next().unwrap_or(0));
                return refuse(Refusal::TooManyPixels(w, h), format!("worker: the header declares {w} x {h} pixels, over the {} pixel limit; refused undecoded", l.max_pixels));
            }
            refuse(Refusal::Failed(1), format!("worker: {said}"))
        }
        Err(crate::sandbox::Failure::Timeout) => refuse(Refusal::Timeout, format!("worker: killed at the {} ms limit", l.timeout_ms)),
        Err(crate::sandbox::Failure::TooLarge) => refuse(Refusal::Killed(libc::SIGXFSZ), "worker: output over its limit".into()),
        Err(crate::sandbox::Failure::Crashed(why)) => refuse(Refusal::Killed(0), format!("worker: {why}")),
        Err(crate::sandbox::Failure::Spawn(why)) => refuse(Refusal::Spawn(why.clone()), format!("worker: {why}")),
    }
}

#[cfg(test)]
mod bl2464_tests {
    use super::*;

    /// BL2464: a single crash activates the transient banner for 5 s.
    #[test]
    fn bl2464_single_crash_activates_transient_banner() {
        let sup = ThumbWorkerSupervisor::new();
        assert!(!sup.show_banner(), "no banner before any crash");
        assert!(!sup.is_disabled(), "not disabled before any crash");

        sup.record_crash();
        assert!(sup.show_banner(), "BL2464: banner must appear after first crash");
        assert!(!sup.is_disabled(), "BL2464: not disabled after only 1 crash");
    }

    /// BL2464: three crashes in 60 s keep the banner active but do NOT
    /// disable thumbnails (the threshold is >3, i.e. the 4th crash).
    #[test]
    fn bl2464_three_crashes_do_not_disable() {
        let sup = ThumbWorkerSupervisor::new();
        for _ in 0..3 {
            let disabled = sup.record_crash();
            assert!(!disabled, "BL2464: 3 crashes must not disable thumbnails");
        }
        assert!(sup.show_banner(), "BL2464: banner must still be active after 3 crashes");
        assert!(!sup.is_disabled(), "BL2464: not disabled after exactly 3 crashes");
    }

    /// BL2464: the fourth crash within 60 s disables thumbnails permanently.
    #[test]
    fn bl2464_fourth_crash_disables_thumbnails() {
        let sup = ThumbWorkerSupervisor::new();
        for _ in 0..3 {
            sup.record_crash();
        }
        let disabled = sup.record_crash();
        assert!(disabled, "BL2464: 4th crash must disable thumbnails");
        assert!(sup.is_disabled(), "BL2464: is_disabled must be true after 4 crashes");
        // The transient banner is replaced by permanent disable.
        assert!(!sup.show_banner(), "BL2464: transient banner must not show when disabled");
    }

    /// BL2464: crashes older than 60 s are pruned, so a 4th crash after
    /// the window expires does NOT disable thumbnails.
    #[test]
    fn bl2464_old_crashes_are_pruned_from_60s_window() {
        let sup = ThumbWorkerSupervisor::new();
        // Manually insert crashes that are 61 s old.
        {
            let mut crashes = sup.crashes.lock().unwrap();
            let old = std::time::Instant::now() - std::time::Duration::from_secs(61);
            for _ in 0..4 {
                crashes.push(old);
            }
        }
        // A new crash should prune the old ones and NOT disable.
        let disabled = sup.record_crash();
        assert!(!disabled, "BL2464: old crashes must be pruned; 1 recent crash must not disable");
        assert!(!sup.is_disabled(), "BL2464: not disabled when old crashes are pruned");
    }

    /// BL2464: reset clears all state for test isolation.
    #[test]
    fn bl2464_reset_clears_all_state() {
        let sup = ThumbWorkerSupervisor::new();
        for _ in 0..5 {
            sup.record_crash();
        }
        assert!(sup.is_disabled());
        sup.reset();
        assert!(!sup.is_disabled(), "BL2464: reset must clear disabled flag");
        assert!(!sup.show_banner(), "BL2464: reset must clear banner");
    }
}
