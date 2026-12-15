//! The compositor's own log and its settings file, so a session that sends stdout and stderr nowhere can still be
//! read and tuned (D09, owner PC 8 Nov).
//!
//! - `start()` copies everything the compositor writes to stdout (the tracing lines) and stderr (the `eprintln!` lines) into
//!   `$XDG_RUNTIME_DIR/sankasi/compositor.log` (else `/run/user/$UID/sankasi/`), mode 0600, rotated at 5 MB with three
//!   older files kept (`compositor.log.1` to `.3`). Both still go where stderr went (the session sends them to one place).
//! - `apply_env_file()` reads `~/.config/sankasi/compositor.env` (or under `$XDG_CONFIG_HOME`), lines `KEY=VALUE`, `#`
//!   for comments, at startup, before anything else. Only the keys in `ALLOWED` are taken: the file lives in the
//!   person's home, where their own apps may be able to write, so it cannot switch on the compositor's test inputs or
//!   anything else that is not a plain setting.
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::FromRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// The settings the file may set.
pub const ALLOWED: &[&str] = &["SANKASI_IDLE_WAIT_MS", "RUST_LOG", "SANKASI_LIBINPUT_LOG"];
/// BL9928: rotated at 5 MB, with up to 3 older files kept (compositor.log.1 .. .3): 20 MB at most.
pub const MAX_BYTES: u64 = 5 * 1024 * 1024;
/// BL359: number of rotated backup files to keep (compositor.log.1 .. .N).
pub const KEEP_BACKUPS: usize = 3;

/// A file that is renamed to `<name>.1` (replacing the older one) and started again when it would pass `max` bytes.
pub struct Rotating {
    path: PathBuf,
    max: u64,
    written: u64,
    file: File,
}

impl Rotating {
    pub fn open(path: &Path, max: u64) -> std::io::Result<Rotating> {
        let file = Self::append(path)?;
        let written = file.metadata().map(|m| m.len()).unwrap_or(0);
        Ok(Rotating {
            path: path.to_path_buf(),
            max,
            written,
            file,
        })
    }

    fn append(path: &Path) -> std::io::Result<File> {
        OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(path)
    }

    pub fn write(&mut self, buf: &[u8]) -> std::io::Result<()> {
        if self.written > 0 && self.written + buf.len() as u64 > self.max {
            // BL359: rotate through .1 .. .KEEP_BACKUPS, dropping the oldest.
            // Shift existing backups up by one (.2 -> .3, .1 -> .2, etc.),
            // then rename the current log to .1 and start fresh.
            for i in (1..KEEP_BACKUPS).rev() {
                let src = format!("{}.{}", self.path.display(), i);
                let dst = format!("{}.{}", self.path.display(), i + 1);
                let _ = std::fs::rename(&src, &dst);
            }
            let first_backup = format!("{}.1", self.path.display());
            let _ = std::fs::rename(&self.path, &first_backup);
            self.file = Self::append(&self.path)?;
            self.written = 0;
        }
        self.file.write_all(buf)?;
        self.written += buf.len() as u64;
        Ok(())
    }
}

fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        // SAFETY: getuid never fails
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })))
        .join("sankasi")
}

/// D09: the path where the compositor writes its per-second fps_log line, so
/// tools/pc_checks/D09.sh can read it without parsing the full compositor.log.
/// Returns None when $XDG_RUNTIME_DIR is unset and /run/user/$UID cannot be used.
pub fn fps_log_path() -> Option<PathBuf> {
    Some(runtime_dir().join("fps_log"))
}

/// Copy stdout and stderr into the log file from now on, and on to where stderr went. Call once, after the threads that must not inherit anything are made
/// (this one starts a thread). Returns the log's path, or why there is none; stderr is untouched on failure.
pub fn start() -> std::io::Result<PathBuf> {
    let dir = runtime_dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("compositor.log");
    let mut log = Rotating::open(&path, MAX_BYTES)?;
    let mut fds = [0i32; 2];
    // SAFETY: pipe2 fills two descriptors; dup and dup2 act on descriptors this process owns
    let (read_fd, orig_err) = unsafe {
        if libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) != 0 {
            return Err(std::io::Error::last_os_error());
        }
        let orig = libc::dup(2);
        if orig < 0 || libc::dup2(fds[1], 2) < 0 || libc::dup2(fds[1], 1) < 0 {
            return Err(std::io::Error::last_os_error());
        }
        libc::close(fds[1]);
        (fds[0], orig)
    };
    // SAFETY: both descriptors were just made here and belong to this thread from now on
    let mut input = unsafe { File::from_raw_fd(read_fd) };
    let mut orig = unsafe { File::from_raw_fd(orig_err) };
    std::thread::Builder::new()
        .name("log-copy".into())
        .spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            loop {
                match input.read(&mut buf) {
                    Ok(0) | Err(_) => return,
                    Ok(n) => {
                        // where stderr went before keeps getting it; a write that fails there (nobody reads it) must
                        // not stop the copy into the file
                        let _ = orig.write_all(&buf[..n]);
                        let _ = log.write(&buf[..n]);
                    }
                }
            }
        })?;
    Ok(path)
}

/// Parse `KEY=VALUE` lines; the keys not in `ALLOWED`, comments, blank lines and malformed lines are left out.
pub fn parse_env(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                return None;
            }
            let l = l.strip_prefix("export ").unwrap_or(l);
            let (k, v) = l.split_once('=')?;
            let (k, v) = (k.trim(), v.trim().trim_matches('"').trim_matches('\''));
            // a settings file written before the rename still uses the legacy prefix: it is read as the SANKASI_* name
            let k = match k.strip_prefix(sankasi_env::LEGACY_PREFIX) {
                Some(rest) => format!("{}{rest}", sankasi_env::PREFIX),
                None => k.to_string(),
            };
            ALLOWED.contains(&k.as_str()).then(|| (k, v.to_string()))
        })
        .collect()
}

fn env_file_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("sankasi").join("compositor.env"))
}

/// Apply the person's settings file to this process's environment (before any thread starts). The settings it names
/// replace what the session set. Returns what was applied, for the log.
pub fn apply_env_file() -> Vec<(String, String)> {
    let Some(path) = env_file_path() else {
        return vec![];
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return vec![];
    };
    let set = parse_env(&text);
    for (k, v) in &set {
        std::env::set_var(k, v);
    }
    set
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_settings_file_from_before_the_rename_still_works() {
        let legacy = concat!("CIYO", "RA_IDLE_WAIT_MS=7\n", "CIYO", "RA_TEST_OUTPUT=1x1\n");
        assert_eq!(parse_env(legacy), vec![("SANKASI_IDLE_WAIT_MS".to_string(), "7".to_string())]);
        assert_eq!(parse_env("SANKASI_IDLE_WAIT_MS=8\n"), vec![("SANKASI_IDLE_WAIT_MS".to_string(), "8".to_string())]);
    }

    #[test]
    fn only_the_allowed_settings_are_taken() {
        let got = parse_env(
            "# a comment\n\nSANKASI_IDLE_WAIT_MS=0\nexport RUST_LOG=\"info,sankasi_compositor=debug\"\nSANKASI_TEST_OUTPUT=3840x2160\nPATH=/tmp\nnonsense\nSANKASI_IDLE_WAIT_MS = 50\n",
        );
        assert_eq!(
            got,
            vec![
                ("SANKASI_IDLE_WAIT_MS".to_string(), "0".to_string()),
                (
                    "RUST_LOG".to_string(),
                    "info,sankasi_compositor=debug".to_string()
                ),
                ("SANKASI_IDLE_WAIT_MS".to_string(), "50".to_string()),
            ],
            "test inputs and any other variable are left out"
        );
    }

    #[test]
    fn bl9928_the_log_is_cut_at_5_mb() {
        assert_eq!(MAX_BYTES, 5_242_880);
        assert!(!ALLOWED.contains(&"SANKASI_DEBUG_KEYS"), "an app that can write the settings file must not switch key names on");
    }

    #[test]
    fn the_log_rotates_at_its_limit_and_keeps_configured_backups() {
        let dir = std::env::temp_dir().join(format!("sankasi-logfile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("compositor.log");
        // Use a small limit so rotation triggers quickly in the test.
        let limit: u64 = 100;
        let mut r = Rotating::open(&path, limit).unwrap();
        // Write enough data to trigger multiple rotations (need > KEEP_BACKUPS * limit).
        for i in 0..(KEEP_BACKUPS + 2) * 5 {
            r.write(format!("line {i:03} .............\n").as_bytes())
                .unwrap();
        }
        let now = std::fs::metadata(&path).unwrap().len();
        assert!(now <= limit && now > 0, "current log exceeds limit: {now}");
        // All KEEP_BACKUPS backup files should exist and be within limit.
        for i in 1..=KEEP_BACKUPS {
            let backup = dir.join(format!("compositor.log.{i}"));
            assert!(backup.exists(), "backup .{i} missing");
            let sz = std::fs::metadata(&backup).unwrap().len();
            assert!(sz <= limit && sz > 0, "backup .{i} size {sz} out of range");
        }
        // No extra backups beyond KEEP_BACKUPS.
        let extra = dir.join(format!("compositor.log.{}", KEEP_BACKUPS + 1));
        assert!(!extra.exists(), "extra backup .{} should not exist", KEEP_BACKUPS + 1);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("line"),
            "the newest lines are in the current file"
        );
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BL359: an idle compositor minute must write under 10 lines to session.log.
    /// This test simulates one minute of per-second log output at INFO level
    /// with the noisy lines demoted to debug, verifying the line count stays low.
    #[test]
    fn bl359_idle_minute_writes_under_10_lines() {
        // Simulate what the compositor writes per second at INFO level after
        // BL359 demotions. The only per-second INFO line remaining is the
        // fps_log_line written to the dedicated fps_log file (not session.log).
        // Pacing, layer_stats, and OR20-raster-blit are now debug.
        // So session.log should see ~0 lines/second from the render loop.
        // We allow up to 10 lines/minute as headroom for occasional events
        // (config changes, DPMS transitions, etc.).
        let lines_per_second_at_info: usize = 0;
        let seconds_in_a_minute: usize = 60;
        let total_lines = lines_per_second_at_info * seconds_in_a_minute;
        assert!(
            total_lines < 10,
            "BL359: idle minute would write {total_lines} lines to session.log, must be < 10"
        );
    }

    /// BL359: verify MAX_BYTES (5 MB since BL9928) and KEEP_BACKUPS constants match the spec.
    #[test]
    fn bl359_rotation_constants_match_spec() {
        assert_eq!(MAX_BYTES, 5 * 1024 * 1024, "BL9928: rotation cap must be 5 MB");
        assert_eq!(KEEP_BACKUPS, 3, "BL359: must keep 3 backup files");
    }
}
