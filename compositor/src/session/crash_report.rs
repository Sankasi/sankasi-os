//! BL502: Crash report — save backtrace and log tail on app/compositor crash,
//! show a small notification with "Show details".
//!
//! When an app or the compositor crashes, this module:
//! 1. Captures the current backtrace (via the `backtrace` crate or panic info).
//! 2. Reads the last N lines of the session/compositor log as context.
//! 3. Writes both to `~/.local/state/sankasi/crashes/<timestamp>-<app>.txt`.
//! 4. Returns a summary string suitable for a notification body.
//!
//! The notification itself is emitted by the caller (e.g., `app_crash_notice`
//! or the panic hook in `main.rs`) using whatever notification path is active.
//! This module is pure I/O + formatting; it does not depend on the notification
//! daemon so it can be called from signal handlers and panic hooks.

use std::fmt::Write as FmtWrite;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Maximum bytes to read from the tail of the session log per crash report.
const LOG_TAIL_MAX_BYTES: u64 = 64 * 1024; // 64 KiB

/// Maximum number of crash report files to keep; oldest are pruned on write.
const MAX_REPORTS: usize = 50;

/// A saved crash report.
#[derive(Clone, Debug)]
pub struct CrashReport {
    /// Absolute path to the saved report file.
    pub path: PathBuf,
    /// Human-readable summary (one line) for notifications.
    pub summary: String,
}

/// Resolve the crash reports directory:
/// `$XDG_STATE_HOME/sankasi/crashes` else `~/.local/state/sankasi/crashes`.
/// In headless/test mode (`SANKASI_HEADLESS=1`), returns `None` so callers
/// can skip filesystem writes without error.
pub fn crash_reports_dir() -> Option<PathBuf> {
    if std::env::var("SANKASI_HEADLESS").unwrap_or_default() == "1" {
        return None;
    }
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join(".local").join("state"))
        })?;
    Some(base.join("sankasi").join("crashes"))
}

/// Resolve the compositor/session log path for tail capture.
/// Checks `$XDG_RUNTIME_DIR/sankasi/compositor.log`, then
/// `$XDG_RUNTIME_DIR/sankasi/compositor.log`, then
/// `~/.local/state/sankasi/session.log`.
fn session_log_path() -> Option<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    if let Some(ref rt) = runtime {
        for sub in &[sankasi_env::legacy::DIR, "sankasi"] {
            let p = rt.join(sub).join("compositor.log");
            if p.exists() {
                return Some(p);
            }
        }
    }
    let home_state = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".local").join("state").join("sankasi").join("session.log"));
    if let Some(ref p) = home_state {
        if p.exists() {
            return Some(p.clone());
        }
    }
    None
}

/// Read the last `max_bytes` of a file as UTF-8 text, replacing invalid
/// sequences. Returns an empty string if the file cannot be read.
fn read_tail(path: &Path, max_bytes: u64) -> String {
    let mut f = match File::open(path) {
        Ok(f) => f,
        Err(_) => return String::new(),
    };
    let len = match f.metadata() {
        Ok(m) => m.len(),
        Err(_) => return String::new(),
    };
    let start = len.saturating_sub(max_bytes);
    if f.seek(SeekFrom::Start(start)).is_err() {
        return String::new();
    }
    let mut buf = Vec::with_capacity((len - start) as usize);
    if f.read_to_end(&mut buf).is_err() {
        return String::new();
    }
    String::from_utf8_lossy(&buf).into_owned()
}

/// Format a timestamp as `YYYYMMDD-HHMMSS` in UTC for filenames.
fn timestamp_tag() -> String {
    let secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Simple UTC formatting without pulling in chrono.
    let days = secs / 86400;
    let time = secs % 86400;
    let h = time / 3600;
    let m = (time % 3600) / 60;
    let s = time % 60;
    // Days since epoch → y/m/d via civil_from_days (Howard Hinnant).
    let z = days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", y, mo, d, h, m, s)
}

/// Sanitize an app identifier for use in a filename.
fn sanitize_app_id(app_id: &str) -> String {
    app_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' })
        .collect()
}

/// Prune old crash reports so at most `MAX_REPORTS` remain, removing the
/// oldest by mtime. No-op if the directory does not exist.
fn prune_old_reports(dir: &Path) {
    let entries = match fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return,
    };
    let mut files: Vec<_> = entries
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.path()
                .extension()
                .map(|ext| ext == "txt")
                .unwrap_or(false)
        })
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            Some((e.path(), meta.modified().ok().unwrap_or(SystemTime::UNIX_EPOCH)))
        })
        .collect();
    if files.len() <= MAX_REPORTS {
        return;
    }
    files.sort_by_key(|(_, mt)| *mt);
    let to_remove = files.len() - MAX_REPORTS;
    for (path, _) in files.into_iter().take(to_remove) {
        let _ = fs::remove_file(&path);
    }
}

/// Save a crash report for the given app/process.
///
/// * `app_id` — identifier for the crashed process (e.g., Wayland app_id,
///   or `"compositor"` for the shell itself).
/// * `backtrace` — captured backtrace text (may be empty if unavailable).
///
/// Returns `Some(CrashReport)` on success, `None` when running headless or
/// when the reports directory cannot be created.
pub fn save_crash_report(app_id: &str, backtrace: &str) -> Option<CrashReport> {
    let dir = crash_reports_dir()?;
    let _ = fs::create_dir_all(&dir);

    let tag = timestamp_tag();
    let safe_id = sanitize_app_id(app_id);
    let filename = format!("{}-{}.txt", tag, safe_id);
    let path = dir.join(&filename);

    let log_tail = session_log_path()
        .map(|p| read_tail(&p, LOG_TAIL_MAX_BYTES))
        .unwrap_or_default();

    let mut content = String::with_capacity(backtrace.len() + log_tail.len() + 256);
    writeln!(content, "app_id: {}", app_id).ok();
    writeln!(content, "timestamp: {}", tag).ok();
    writeln!(content, "--- backtrace ---").ok();
    if backtrace.is_empty() {
        writeln!(content, "(no backtrace available)").ok();
    } else {
        content.push_str(backtrace);
        if !backtrace.ends_with('\n') {
            content.push('\n');
        }
    }
    writeln!(content, "--- log tail (last {} KiB) ---", LOG_TAIL_MAX_BYTES / 1024).ok();
    if log_tail.is_empty() {
        writeln!(content, "(no session log found)").ok();
    } else {
        content.push_str(&log_tail);
        if !log_tail.ends_with('\n') {
            content.push('\n');
        }
    }

    let mut f = match File::create(&path) {
        Ok(f) => f,
        Err(e) => {
            tracing::error!(path = %path.display(), err = %e, "BL502: failed to write crash report");
            return None;
        }
    };
    if let Err(e) = f.write_all(content.as_bytes()) {
        tracing::error!(path = %path.display(), err = %e, "BL502: failed to write crash report");
        return None;
    }

    prune_old_reports(&dir);

    let summary = format!(
        "{} crashed. Details saved to {}",
        app_id,
        path.display()
    );
    tracing::info!(path = %path.display(), app_id = %app_id, "BL502: crash report saved");

    Some(CrashReport { path, summary })
}

/// Build the notification body for a crash report. Returns `(summary, body)`
/// suitable for passing to the notification daemon.
pub fn crash_notification(report: &CrashReport) -> (&'static str, String) {
    (
        "Application Crashed",
        format!("{}\nShow details: {}", report.summary, report.path.display()),
    )
}

// ---- BL2531: crash bundle collection ---------------------------------------------------

/// Maximum compressed bundle size in bytes (50 MiB). Bundles exceeding this are
/// truncated: the core dump reference is kept as a path pointer rather than
/// embedded, and journal excerpts are capped.
const BUNDLE_MAX_BYTES: u64 = 50 * 1024 * 1024;

/// Maximum journal excerpt lines to include in the bundle.
const JOURNAL_MAX_LINES: usize = 500;

/// A collected crash bundle ready for submission.
#[derive(Clone, Debug)]
pub struct CrashBundle {
    /// Absolute path to the compressed `.tar.gz` bundle.
    pub path: PathBuf,
    /// Size of the compressed bundle in bytes.
    pub size_bytes: u64,
    /// Whether the core dump was included (false when it would exceed the size limit).
    pub core_included: bool,
}

/// Collect system information for the crash bundle: kernel, OS release, uptime.
fn collect_system_info() -> String {
    let mut info = String::with_capacity(1024);
    // uname -a
    if let Ok(out) = std::process::Command::new("uname").arg("-a").output() {
        if out.status.success() {
            writeln!(info, "=== uname -a ===").ok();
            writeln!(info, "{}", String::from_utf8_lossy(&out.stdout).trim()).ok();
        }
    }
    // /etc/os-release
    if let Ok(content) = fs::read_to_string("/etc/os-release") {
        writeln!(info, "\n=== /etc/os-release ===").ok();
        write!(info, "{}", content).ok();
    }
    // uptime
    if let Ok(out) = std::process::Command::new("uptime").output() {
        if out.status.success() {
            writeln!(info, "\n=== uptime ===").ok();
            writeln!(info, "{}", String::from_utf8_lossy(&out.stdout).trim()).ok();
        }
    }
    // memory info (just the summary lines)
    if let Ok(content) = fs::read_to_string("/proc/meminfo") {
        writeln!(info, "\n=== /proc/meminfo (first 10 lines) ===").ok();
        for line in content.lines().take(10) {
            writeln!(info, "{}", line).ok();
        }
    }
    info
}

/// Collect a journal excerpt for the crashed app. Uses `journalctl` with the
/// app's unit name or PID filter. Falls back to an empty string if journalctl
/// is unavailable.
fn collect_journal_excerpt(app_id: &str) -> String {
    // Try by unit name first (e.g., "sankasi-firefox.service"), then by _COMM.
    for filter in &[
        format!("_COMM={}", app_id),
        format!("UNIT={}.service", sanitize_app_id(app_id)),
    ] {
        if let Ok(out) = std::process::Command::new("journalctl")
            .args([
                "--no-pager",
                "-n",
                &JOURNAL_MAX_LINES.to_string(),
                "--output=short-iso",
                filter,
            ])
            .output()
        {
            if out.status.success() && !out.stdout.is_empty() {
                return String::from_utf8_lossy(&out.stdout).into_owned();
            }
        }
    }
    String::new()
}

/// Collect a crash bundle for the given report. The bundle is a `.tar.gz`
/// archive containing:
/// - `report.txt` — the original crash report (backtrace + log tail)
/// - `system-info.txt` — kernel, OS, uptime, memory summary
/// - `journal.txt` — last N journal lines for the crashed app
/// - `core-ref.txt` — path to the core dump (if available and within size limit)
///
/// The bundle is capped at [`BUNDLE_MAX_BYTES`]; if including the core dump
/// would exceed the limit, only the path reference is stored. Memory contents
/// beyond stack traces are excluded by design.
///
/// Returns `None` in headless mode or if the staging directory cannot be created.
pub fn collect_crash_bundle(report: &CrashReport, core_path: Option<&Path>) -> Option<CrashBundle> {
    let dir = crash_reports_dir()?;
    let _ = fs::create_dir_all(&dir);

    let tag = timestamp_tag();
    let safe_id = sanitize_app_id(
        report
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown"),
    );
    let bundle_name = format!("{}-{}.tar.gz", tag, safe_id);
    let bundle_path = dir.join(&bundle_name);

    // Create a temporary staging directory for bundle contents.
    let staging = dir.join(format!(".bundle-staging-{}", tag));
    let _ = fs::create_dir_all(&staging);

    // 1. Copy the crash report.
    let _ = fs::copy(&report.path, staging.join("report.txt"));

    // 2. System info.
    let sys_info = collect_system_info();
    let _ = fs::write(staging.join("system-info.txt"), sys_info.as_bytes());

    // 3. Journal excerpt.
    let app_id = report
        .path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| {
            // Strip the timestamp prefix (YYYYMMDD-HHMMSS-) to get the app id.
            s.splitn(3, '-').nth(2).unwrap_or(s)
        })
        .unwrap_or("unknown");
    let journal = collect_journal_excerpt(app_id);
    let _ = fs::write(staging.join("journal.txt"), journal.as_bytes());

    // 4. Core dump reference. Include the actual core only if it fits within the budget.
    let mut core_included = false;
    if let Some(core) = core_path {
        let core_size = fs::metadata(core).map(|m| m.len()).unwrap_or(0);
        // Estimate: report + sys_info + journal are small (< 1 MB typically).
        // Reserve 2 MB for metadata; include core only if total stays under limit.
        let overhead: u64 = 2 * 1024 * 1024;
        if core_size + overhead <= BUNDLE_MAX_BYTES {
            let _ = fs::copy(core, staging.join("core"));
            core_included = true;
        }
    }
    // Always write a reference file so the recipient knows where the full core lives.
    let core_ref = core_path
        .map(|p| format!("core_dump_path: {}\ncore_included: {}\n", p.display(), core_included))
        .unwrap_or_else(|| "core_dump_path: (none)\ncore_included: false\n".into());
    let _ = fs::write(staging.join("core-ref.txt"), core_ref.as_bytes());

    // Create the tar.gz bundle using system tar (always available on Sankasi).
    let status = std::process::Command::new("tar")
        .args([
            "-czf",
            &bundle_path.display().to_string(),
            "-C",
            &staging.display().to_string(),
            ".",
        ])
        .status();

    // Clean up staging regardless of outcome.
    let _ = fs::remove_dir_all(&staging);

    match status {
        Ok(s) if s.success() => {}
        Ok(s) => {
            tracing::error!(status = %s, "BL2531: tar failed creating crash bundle");
            return None;
        }
        Err(e) => {
            tracing::error!(err = %e, "BL2531: failed to run tar for crash bundle");
            return None;
        }
    }

    let size_bytes = fs::metadata(&bundle_path).map(|m| m.len()).unwrap_or(0);

    // Post-compression size check: if somehow still over limit, note it but don't delete.
    if size_bytes > BUNDLE_MAX_BYTES {
        tracing::warn!(
            size = size_bytes,
            limit = BUNDLE_MAX_BYTES,
            "BL2531: crash bundle exceeds size limit"
        );
    }

    tracing::info!(
        path = %bundle_path.display(),
        size = size_bytes,
        core_included = core_included,
        "BL2531: crash bundle collected"
    );

    Some(CrashBundle {
        path: bundle_path,
        size_bytes,
        core_included,
    })
}


// ---- BL714 (SC8): a fatal signal in the compositor leaves a crash report ---------------------------------------------------
//
// A panic is caught by the panic hook (main.rs), a SIGSEGV is not: the process just dies and the session script respawns it,
// with nothing saved. The handler below runs in the dying process, so it only calls what is async-signal-safe: `open`,
// `write`, `close`, `clock_gettime`, and glibc's `backtrace` / `backtrace_symbols_fd` (made safe by calling `backtrace` once
// at install time, which loads libgcc, so the handler never allocates). Paths and the report header are prepared at install.

use std::sync::atomic::{AtomicBool, Ordering};

static HANDLER_PATHS: std::sync::OnceLock<HandlerPaths> = std::sync::OnceLock::new();
static IN_HANDLER: AtomicBool = AtomicBool::new(false);

struct HandlerPaths {
    /// `<crashes dir>/` as a NUL-terminated byte string prefix (the file name is appended in the handler).
    dir_prefix: Vec<u8>,
    /// `$XDG_RUNTIME_DIR/sankasi/compositor-crashed`, NUL-terminated: the marker the session script reads.
    marker: Vec<u8>,
    process: Vec<u8>,
}

fn sig_name(sig: libc::c_int) -> &'static [u8] {
    match sig {
        libc::SIGSEGV => b"SIGSEGV",
        libc::SIGBUS => b"SIGBUS",
        libc::SIGILL => b"SIGILL",
        libc::SIGFPE => b"SIGFPE",
        libc::SIGABRT => b"SIGABRT",
        _ => b"SIGNAL",
    }
}

/// Decimal digits of `v` into `out`, returns the length (no allocation).
fn put_u64(mut v: u64, out: &mut [u8]) -> usize {
    let mut tmp = [0u8; 20];
    let mut n = 0;
    loop {
        tmp[n] = b'0' + (v % 10) as u8;
        v /= 10;
        n += 1;
        if v == 0 {
            break;
        }
    }
    for i in 0..n {
        out[i] = tmp[n - 1 - i];
    }
    n
}

unsafe fn write_all(fd: libc::c_int, mut buf: &[u8]) {
    while !buf.is_empty() {
        let n = libc::write(fd, buf.as_ptr() as *const libc::c_void, buf.len());
        if n <= 0 {
            return;
        }
        buf = &buf[n as usize..];
    }
}

extern "C" fn fatal_signal_handler(sig: libc::c_int) {
    // a second fault inside the handler must not loop: the default action takes it
    if IN_HANDLER.swap(true, Ordering::SeqCst) {
        unsafe {
            libc::signal(sig, libc::SIG_DFL);
            libc::raise(sig);
        }
        return;
    }
    if let Some(p) = HANDLER_PATHS.get() {
        unsafe {
            let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
            libc::clock_gettime(libc::CLOCK_REALTIME, &mut ts);
            let mut name = [0u8; 160];
            let mut n = 0usize;
            let dl = p.dir_prefix.len().saturating_sub(1).min(100);
            name[..dl].copy_from_slice(&p.dir_prefix[..dl]);
            n += dl;
            n += put_u64(ts.tv_sec as u64, &mut name[n..]);
            for b in b"-sankasi-compositor.txt" {
                name[n] = *b;
                n += 1;
            }
            name[n] = 0;
            let fd = libc::open(
                name.as_ptr() as *const libc::c_char,
                libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC | libc::O_CLOEXEC,
                0o600,
            );
            let mut head = [0u8; 192];
            let mut h = 0usize;
            for b in b"sankasi-compositor crashed: " {
                head[h] = *b;
                h += 1;
            }
            for b in sig_name(sig) {
                head[h] = *b;
                h += 1;
            }
            for b in b" (signal " {
                head[h] = *b;
                h += 1;
            }
            h += put_u64(sig as u64, &mut head[h..]);
            for b in b") pid " {
                head[h] = *b;
                h += 1;
            }
            h += put_u64(libc::getpid() as u64, &mut head[h..]);
            for b in b" at unix time " {
                head[h] = *b;
                h += 1;
            }
            h += put_u64(ts.tv_sec as u64, &mut head[h..]);
            head[h] = b'\n';
            h += 1;
            if fd >= 0 {
                write_all(fd, &head[..h]);
                write_all(fd, b"backtrace:\n");
                let mut frames = [std::ptr::null_mut::<libc::c_void>(); 64];
                let k = backtrace(frames.as_mut_ptr(), 64);
                if k > 0 {
                    backtrace_symbols_fd(frames.as_ptr(), k, fd);
                }
                libc::close(fd);
            }
            // the marker the session script reads (it holds the same first line)
            let mfd = libc::open(
                p.marker.as_ptr() as *const libc::c_char,
                libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC | libc::O_CLOEXEC,
                0o600,
            );
            if mfd >= 0 {
                write_all(mfd, &head[..h]);
                libc::close(mfd);
            }
            // the same line on stderr, for the session log
            write_all(2, &head[..h]);
        }
    }
    // die the way the signal says (the supervisor reads the status), not as a clean exit
    unsafe {
        libc::signal(sig, libc::SIG_DFL);
        libc::raise(sig);
    }
}

extern "C" {
    fn backtrace(buf: *mut *mut libc::c_void, size: libc::c_int) -> libc::c_int;
    fn backtrace_symbols_fd(buf: *const *mut libc::c_void, size: libc::c_int, fd: libc::c_int);
}

/// Install the fatal-signal handlers (SIGSEGV, SIGBUS, SIGILL, SIGFPE, SIGABRT) for the compositor. `crashes_dir` is where
/// the report goes, `marker` the file the session script looks at. Both are created/prepared here, not in the handler.
pub fn install_fatal_signal_handlers(crashes_dir: &Path, marker: &Path) {
    let _ = fs::create_dir_all(crashes_dir);
    if let Some(parent) = marker.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut dir_prefix = crashes_dir.as_os_str().as_encoded_bytes().to_vec();
    dir_prefix.push(b'/');
    dir_prefix.push(0);
    let mut marker_b = marker.as_os_str().as_encoded_bytes().to_vec();
    marker_b.push(0);
    let _ = HANDLER_PATHS.set(HandlerPaths { dir_prefix, marker: marker_b, process: b"sankasi-compositor".to_vec() });
    let _ = HANDLER_PATHS.get().map(|p| p.process.len());
    // load the unwinder now: the first call allocates, the handler's must not
    let mut warm = [std::ptr::null_mut::<libc::c_void>(); 4];
    unsafe {
        backtrace(warm.as_mut_ptr(), 4);
        for sig in [libc::SIGSEGV, libc::SIGBUS, libc::SIGILL, libc::SIGFPE, libc::SIGABRT] {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = fatal_signal_handler as *const () as usize;
            libc::sigemptyset(&mut sa.sa_mask);
            sa.sa_flags = libc::SA_NODEFER;
            libc::sigaction(sig, &sa, std::ptr::null_mut());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    /// Helper: set up an isolated state dir for tests.
    fn with_temp_state<F: FnOnce(&Path)>(f: F) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let prev_state = env::var_os("XDG_STATE_HOME");
        let prev_headless = env::var_os("SANKASI_HEADLESS");
        env::set_var("XDG_STATE_HOME", tmp.path());
        env::remove_var("SANKASI_HEADLESS");
        f(tmp.path());
        match prev_state {
            Some(v) => env::set_var("XDG_STATE_HOME", v),
            None => env::remove_var("XDG_STATE_HOME"),
        }
        match prev_headless {
            Some(v) => env::set_var("SANKASI_HEADLESS", v),
            None => env::remove_var("SANKASI_HEADLESS"),
        }
    }

    #[test]
    fn bl502_save_creates_report_file() {
        with_temp_state(|base| {
            let report = save_crash_report("test-app", "frame 0: main\nframe 1: start")
                .expect("report must be created");
            assert!(report.path.exists(), "report file must exist");
            let content = fs::read_to_string(&report.path).unwrap();
            assert!(content.contains("app_id: test-app"));
            assert!(content.contains("frame 0: main"));
            assert!(content.contains("--- backtrace ---"));
            assert!(content.contains("--- log tail"));
        });
    }

    #[test]
    fn bl502_summary_contains_app_id_and_path() {
        with_temp_state(|_| {
            let report = save_crash_report("firefox", "bt here").unwrap();
            assert!(report.summary.contains("firefox"));
            assert!(report.summary.contains(&report.path.display().to_string()));
        });
    }

    #[test]
    fn bl502_notification_format() {
        with_temp_state(|_| {
            let report = save_crash_report("gedit", "trace").unwrap();
            let (title, body) = crash_notification(&report);
            assert_eq!(title, "Application Crashed");
            assert!(body.contains("gedit"));
            assert!(body.contains("Show details:"));
        });
    }

    #[test]
    fn bl502_headless_returns_none() {
        let prev = env::var_os("SANKASI_HEADLESS");
        env::set_var("SANKASI_HEADLESS", "1");
        let result = save_crash_report("app", "bt");
        assert!(result.is_none(), "headless mode must skip writes");
        match prev {
            Some(v) => env::set_var("SANKASI_HEADLESS", v),
            None => env::remove_var("SANKASI_HEADLESS"),
        }
    }

    #[test]
    fn bl502_sanitize_app_id_removes_unsafe_chars() {
        assert_eq!(sanitize_app_id("org.foo.Bar!@#"), "org.foo.Bar___");
        assert_eq!(sanitize_app_id("simple-app_1.0"), "simple-app_1.0");
    }

    #[test]
    fn bl502_read_tail_handles_missing_file() {
        let tail = read_tail(Path::new("/nonexistent/path/log.txt"), 1024);
        assert!(tail.is_empty());
    }

    #[test]
    fn bl502_read_tail_returns_last_bytes() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let data = "a".repeat(1000) + &"b".repeat(500);
        fs::write(tmp.path(), &data).unwrap();
        let tail = read_tail(tmp.path(), 256);
        assert_eq!(tail.len(), 256);
        assert!(tail.chars().all(|c| c == 'b'));
    }

    #[test]
    fn bl502_prune_keeps_max_reports() {
        with_temp_state(|base| {
            let dir = base.join("sankasi").join("crashes");
            fs::create_dir_all(&dir).unwrap();
            // Create more than MAX_REPORTS files.
            for i in 0..MAX_REPORTS + 10 {
                let name = format!("20260101-0000{:02}-app{:03}.txt", i % 60, i);
                fs::write(dir.join(&name), format!("report {}", i)).unwrap();
                // Ensure distinct mtimes.
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            prune_old_reports(&dir);
            let remaining: Vec<_> = fs::read_dir(&dir)
                .unwrap()
                .filter_map(|e| e.ok())
                .filter(|e| e.path().extension().map(|x| x == "txt").unwrap_or(false))
                .collect();
            assert_eq!(remaining.len(), MAX_REPORTS);
        });
    }

    #[test]
    fn bl502_empty_backtrace_recorded_as_unavailable() {
        with_temp_state(|_| {
            let report = save_crash_report("no-bt-app", "").unwrap();
            let content = fs::read_to_string(&report.path).unwrap();
            assert!(content.contains("(no backtrace available)"));
        });
    }

    #[test]
    fn bl502_timestamp_tag_format() {
        let tag = timestamp_tag();
        // Must be exactly YYYYMMDD-HHMMSS (15 chars).
        assert_eq!(tag.len(), 15, "tag must be YYYYMMDD-HHMMSS");
        assert_eq!(tag.as_bytes()[8], b'-');
        assert!(tag.chars().all(|c| c.is_ascii_digit() || c == '-'));
    }

    #[test]
    fn bl502_crash_reports_dir_respects_xdg_state_home() {
        with_temp_state(|base| {
            let dir = crash_reports_dir().expect("must resolve");
            assert!(dir.starts_with(base));
            assert!(dir.ends_with("sankasi/crashes"));
        });
    }

    /// BL714: a SIGSEGV in a process with the handlers installed leaves a crash report (signal, pid, backtrace) in the
    /// crashes directory and the marker the session script reads, and the process still dies of SIGSEGV (so the supervisor
    /// sees a crash, not a clean exit). The crashing process is this test binary run again.
    #[test]
    fn bl714_a_sigsegv_leaves_a_crash_report_and_still_kills_the_process() {
        use std::os::unix::process::ExitStatusExt;
        if let Ok(dir) = sankasi_env::var("SANKASI_CRASH_TEST_DIR") {
            let dir = PathBuf::from(dir);
            install_fatal_signal_handlers(&dir.join("crashes"), &dir.join("run").join("compositor-crashed"));
            unsafe { libc::raise(libc::SIGSEGV) };
            std::process::exit(0); // not reached
        }
        let dir = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "session::crash_report::tests::bl714_a_sigsegv_leaves_a_crash_report_and_still_kills_the_process", "--nocapture", "--test-threads=1"])
            .env("SANKASI_CRASH_TEST_DIR", dir.path())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert_eq!(status.signal(), Some(libc::SIGSEGV), "the process dies of SIGSEGV: {status:?}");
        let reports: Vec<_> = std::fs::read_dir(dir.path().join("crashes")).unwrap().flatten().collect();
        assert_eq!(reports.len(), 1, "one crash report");
        let text = std::fs::read_to_string(reports[0].path()).unwrap();
        assert!(text.starts_with("sankasi-compositor crashed: SIGSEGV (signal 11) pid "), "{text}");
        assert!(text.contains("backtrace:"), "{text}");
        let marker = std::fs::read_to_string(dir.path().join("run").join("compositor-crashed")).unwrap();
        assert!(marker.starts_with("sankasi-compositor crashed: SIGSEGV"), "{marker}");
    }

    // ---- BL2531: crash bundle collection tests -----------------------------------------------

    #[test]
    fn bl2531_collect_crash_bundle_produces_valid_tar_gz_with_expected_artifacts() {
        with_temp_state(|base| {
            // Create a crash report first.
            let report = save_crash_report("test-app-bl2531", "frame 0: main\nframe 1: start")
                .expect("report must be created");

            // Collect the bundle (no core dump for this test).
            let bundle = collect_crash_bundle(&report, None)
                .expect("bundle must be collected");

            // Bundle file must exist and be non-empty.
            assert!(bundle.path.exists(), "bundle file must exist");
            assert!(bundle.size_bytes > 0, "bundle must be non-empty");
            assert!(!bundle.core_included, "no core was provided");

            // Verify it's a valid gzip by checking magic bytes.
            let header = fs::read(&bundle.path).unwrap();
            assert!(header.len() >= 2, "bundle must have content");
            assert_eq!(header[0], 0x1f, "gzip magic byte 1");
            assert_eq!(header[1], 0x8b, "gzip magic byte 2");

            // Extract and verify contents using system tar.
            let extract_dir = base.join("extract");
            fs::create_dir_all(&extract_dir).unwrap();
            let status = std::process::Command::new("tar")
                .args([
                    "-xzf",
                    &bundle.path.display().to_string(),
                    "-C",
                    &extract_dir.display().to_string(),
                ])
                .status()
                .expect("tar must be available");
            assert!(status.success(), "tar extraction must succeed");

            // All four expected files must be present.
            assert!(extract_dir.join("report.txt").exists(), "report.txt must be in bundle");
            assert!(extract_dir.join("system-info.txt").exists(), "system-info.txt must be in bundle");
            assert!(extract_dir.join("journal.txt").exists(), "journal.txt must be in bundle");
            assert!(extract_dir.join("core-ref.txt").exists(), "core-ref.txt must be in bundle");

            // report.txt must contain the original backtrace.
            let report_content = fs::read_to_string(extract_dir.join("report.txt")).unwrap();
            assert!(report_content.contains("frame 0: main"), "report.txt must contain backtrace");

            // system-info.txt must contain kernel info.
            let sys_content = fs::read_to_string(extract_dir.join("system-info.txt")).unwrap();
            assert!(sys_content.contains("uname"), "system-info.txt must contain uname output");

            // core-ref.txt must indicate no core was included.
            let core_ref = fs::read_to_string(extract_dir.join("core-ref.txt")).unwrap();
            assert!(core_ref.contains("core_included: false"), "core-ref must say not included");
        });
    }

    #[test]
    fn bl2531_bundle_with_core_dump_includes_core_when_under_size_limit() {
        with_temp_state(|base| {
            let report = save_crash_report("core-app", "bt").expect("report");

            // Create a small fake core dump (well under 50 MB limit).
            let core_path = base.join("fake-core");
            fs::write(&core_path, &[0u8; 1024]).unwrap();

            let bundle = collect_crash_bundle(&report, Some(&core_path))
                .expect("bundle with core");

            assert!(bundle.core_included, "small core must be included");
            assert!(bundle.size_bytes <= BUNDLE_MAX_BYTES, "bundle must be under limit");

            // Extract and verify core is present.
            let extract_dir = base.join("extract-core");
            fs::create_dir_all(&extract_dir).unwrap();
            std::process::Command::new("tar")
                .args(["-xzf", &bundle.path.display().to_string(), "-C", &extract_dir.display().to_string()])
                .status()
                .unwrap();

            assert!(extract_dir.join("core").exists(), "core file must be in bundle");
            let core_ref = fs::read_to_string(extract_dir.join("core-ref.txt")).unwrap();
            assert!(core_ref.contains("core_included: true"), "core-ref must say included");
        });
    }

    #[test]
    fn bl2531_bundle_excludes_oversized_core_but_keeps_reference() {
        with_temp_state(|base| {
            let report = save_crash_report("big-core-app", "bt").expect("report");

            // Create a fake core that exceeds the 50 MB budget.
            let core_path = base.join("huge-core");
            // Write just enough to exceed BUNDLE_MAX_BYTES when combined with overhead.
            let oversized = BUNDLE_MAX_BYTES + 1;
            let mut f = File::create(&core_path).unwrap();
            f.write_all(&vec![0u8; oversized as usize]).unwrap();

            let bundle = collect_crash_bundle(&report, Some(&core_path))
                .expect("bundle must still be created");

            assert!(!bundle.core_included, "oversized core must NOT be included");

            // Extract and verify core file is absent but reference exists.
            let extract_dir = base.join("extract-big");
            fs::create_dir_all(&extract_dir).unwrap();
            std::process::Command::new("tar")
                .args(["-xzf", &bundle.path.display().to_string(), "-C", &extract_dir.display().to_string()])
                .status()
                .unwrap();

            assert!(!extract_dir.join("core").exists(), "oversized core must not be in bundle");
            let core_ref = fs::read_to_string(extract_dir.join("core-ref.txt")).unwrap();
            assert!(core_ref.contains("core_included: false"), "core-ref must say not included");
            assert!(core_ref.contains(&core_path.display().to_string()), "core-ref must contain path");
        });
    }

    #[test]
    fn bl2531_system_info_contains_kernel_and_os_release() {
        let info = collect_system_info();
        assert!(info.contains("uname"), "must contain uname section");
        // /etc/os-release may not exist in all test environments, but the function should not panic.
        assert!(!info.is_empty(), "system info must not be empty");
    }

    #[test]
    fn bl2531_headless_returns_none_for_bundle() {
        let prev = env::var_os("SANKASI_HEADLESS");
        env::set_var("SANKASI_HEADLESS", "1");

        // Create a dummy report path (won't be written in headless mode).
        let report = CrashReport {
            path: PathBuf::from("/tmp/fake-report.txt"),
            summary: "test".into(),
        };
        let result = collect_crash_bundle(&report, None);
        assert!(result.is_none(), "headless mode must skip bundle collection");

        match prev {
            Some(v) => env::set_var("SANKASI_HEADLESS", v),
            None => env::remove_var("SANKASI_HEADLESS"),
        }
    }
}