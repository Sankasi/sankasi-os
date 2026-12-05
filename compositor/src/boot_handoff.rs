//! The hand-off from the Plymouth boot splash to the first compositor frame.
//!
//! The greetd drop-in runs `plymouth deactivate` before the compositor starts: Plymouth stops drawing and gives up the display
//! (so the compositor can become DRM master) but the splash stays on the screen and plymouthd stays alive. The compositor
//! presents its first frame, and only then asks Plymouth to go with `plymouth quit --retain-splash`, which keeps the last
//! frame lit until it is replaced. Nothing is blanked on the way: the screen shows the splash, then the greeter. A plain
//! `plymouth quit` before the first frame is the black flash this replaces.
//!
//! No-op when no Plymouth is running (a user session started after the greeter, a machine booted without a splash).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// plymouthd's pid file.
pub const PID_FILE: &str = "/run/plymouth/pid";

/// The wrapper that runs plymouth and logs a timestamped line before and after (tools/pc3/check-boot-handoff.sh reads them).
pub const WRAPPER: &str = "/usr/libexec/sankasi/sankasi-plymouth-handoff";

/// `SANKASI_PLYMOUTH_BIN`: another binary instead of the logging wrapper (tests give a script that logs its arguments); the plain
/// `plymouth` when the wrapper is not installed.
pub fn plymouth_bin() -> PathBuf {
    std::env::var_os("SANKASI_PLYMOUTH_BIN")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| if Path::new(WRAPPER).is_file() { PathBuf::from(WRAPPER) } else { PathBuf::from("plymouth") })
}

/// `SANKASI_PLYMOUTH_PID`: another pid file (tests).
pub fn pid_file() -> PathBuf {
    std::env::var_os("SANKASI_PLYMOUTH_PID").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(PID_FILE))
}

/// The arguments of the quit that keeps the last frame on the screen.
pub const QUIT_ARGS: [&str; 2] = ["quit", "--retain-splash"];

/// Whether a plymouthd is running: its pid file names a live process.
pub fn splash_running(pid_file: &Path) -> bool {
    std::fs::read_to_string(pid_file)
        .ok()
        .and_then(|t| t.trim().parse::<u32>().ok())
        .is_some_and(|pid| Path::new(&format!("/proc/{pid}")).exists())
}

/// How long the compositor holds its own first frame while a splash is up, waiting for the greeter's first frame (see
/// [`hold_first_frame`]); after this it presents whatever it has, so a greeter that never draws cannot leave the screen frozen.
pub const FIRST_FRAME_HOLD_MS: u64 = 1500;

/// Whether the compositor should not present its own first frame yet: a Plymouth splash is lit on the screen (its pid file names a
/// live plymouthd), so the first thing presented must be a client's frame (the greeter draws the splash again and fades in), not the
/// compositor's own background, which would be a flash between the two.
pub fn hold_first_frame() -> bool {
    splash_running(&pid_file())
}

/// Whether the hold is over: a client has drawn (`client_drawn`) or `held_ms` has reached the limit.
pub fn hold_over(held_ms: u64, client_drawn: bool) -> bool {
    client_drawn || held_ms >= FIRST_FRAME_HOLD_MS
}

/// docs/design/splash-v2.md "Fallback": a splash that has run longer than this is given up: the greeter launches at once.
pub const SPLASH_CAP_MS: u64 = 8000;
/// Between the two the screen is black, so the last splash frame is never left frozen (stuck-pixel perception).
pub const BLACK_MS: u64 = 100;
/// The arguments of the plain quit that blanks the screen (no `--retain-splash`).
pub const QUIT_PLAIN_ARGS: [&str; 1] = ["quit"];

/// How long plymouthd has been up: the age of its pid file. None without a pid file.
pub fn splash_age_ms(pid_file: &Path) -> Option<u64> {
    std::fs::metadata(pid_file).ok()?.modified().ok()?.elapsed().ok().map(|d| d.as_millis() as u64)
}

/// What the hand-off does next while a splash is lit (BL1751).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// the splash is fine: keep holding the first frame for the greeter's (the usual hand-off)
    Hold,
    /// the splash failed or exceeded 8 s: quit Plymouth now (plain: the screen goes black)
    QuitNow,
    /// the 100 ms of black between the splash and the greeter
    Black,
    /// the greeter's first frame goes up now
    Present,
}

/// The splash watchdog: a Plymouth that is gone (failed) hands over at once; one that has run past [`SPLASH_CAP_MS`] is quit plainly,
/// the screen stays black for [`BLACK_MS`], then the greeter. Pure: the caller supplies the clock, the splash's age and liveness.
#[derive(Debug, Default)]
pub struct Watchdog {
    quit_at: Option<std::time::Instant>,
}

impl Watchdog {
    pub fn step(&mut self, now: std::time::Instant, splash_age_ms: Option<u64>, splash_alive: bool, client_drawn: bool) -> Phase {
        if let Some(t) = self.quit_at {
            return if now.saturating_duration_since(t).as_millis() as u64 >= BLACK_MS { Phase::Present } else { Phase::Black };
        }
        if client_drawn || !splash_alive {
            return Phase::Present;
        }
        if splash_age_ms.is_some_and(|a| a >= SPLASH_CAP_MS) {
            self.quit_at = Some(now);
            return Phase::QuitNow;
        }
        Phase::Hold
    }
}

/// Quit Plymouth plainly (the screen goes black): the 8 s cap. From a thread, never blocks a frame.
pub fn quit_plain() -> bool {
    quit_plain_with(&plymouth_bin())
}

pub fn quit_plain_with(bin: &Path) -> bool {
    match std::process::Command::new(bin)
        .args(QUIT_PLAIN_ARGS)
        .env("SANKASI_HANDOFF_WHO", "compositor-cap")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            tracing::warn!("boot hand-off: the splash exceeded {SPLASH_CAP_MS} ms or failed, quitting Plymouth (black {BLACK_MS} ms, then the greeter)");
            true
        }
        Err(e) => {
            tracing::warn!("boot hand-off: could not run {}: {e}", bin.display());
            false
        }
    }
}

static RELEASED: AtomicBool = AtomicBool::new(false);

/// Ask Plymouth to quit keeping the splash, once per process, from a thread (never blocks a frame). True when a quit was started.
pub fn release_splash() -> bool {
    release_splash_with(&pid_file(), &plymouth_bin(), &RELEASED)
}

/// [`release_splash`] with its inputs explicit.
pub fn release_splash_with(pid_file: &Path, bin: &Path, latch: &AtomicBool) -> bool {
    if !splash_running(pid_file) || latch.swap(true, Ordering::SeqCst) {
        return false;
    }
    let bin = bin.to_path_buf();
    match std::process::Command::new(&bin)
        .args(QUIT_ARGS)
        .env("SANKASI_HANDOFF_WHO", "compositor")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            tracing::info!("boot hand-off: first frame presented, asked Plymouth to quit and keep its last frame");
            true
        }
        Err(e) => {
            tracing::warn!("boot hand-off: could not run {}: {e}", bin.display());
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    fn fake(dir: &Path) -> (PathBuf, PathBuf) {
        let bin = dir.join("plymouth.sh");
        let log = dir.join("calls.log");
        std::fs::write(&bin, format!("#!/bin/sh\necho \"$@\" >> '{}'\n", log.display())).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        (bin, log)
    }

    fn calls(log: &Path, n: usize) -> Vec<String> {
        let t = Instant::now();
        loop {
            let v: Vec<String> = std::fs::read_to_string(log).unwrap_or_default().lines().map(String::from).collect();
            if v.len() >= n || t.elapsed() > Duration::from_secs(3) {
                return v;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn the_first_frame_asks_plymouth_to_quit_keeping_the_splash_exactly_once() {
        let d = tempfile::tempdir().unwrap();
        let (bin, log) = fake(d.path());
        let pid = d.path().join("pid");
        std::fs::write(&pid, std::process::id().to_string()).unwrap(); // a live process
        let latch = AtomicBool::new(false);
        assert!(release_splash_with(&pid, &bin, &latch));
        assert_eq!(calls(&log, 1), ["quit --retain-splash"]);
        assert!(!release_splash_with(&pid, &bin, &latch), "once");
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(calls(&log, 1).len(), 1);
    }

    #[test]
    fn nothing_runs_when_no_splash_is_running() {
        let d = tempfile::tempdir().unwrap();
        let (bin, log) = fake(d.path());
        let latch = AtomicBool::new(false);
        // no pid file (a user session, a boot without a splash)
        assert!(!release_splash_with(&d.path().join("none"), &bin, &latch));
        // a stale pid file naming a process that is gone
        let stale = d.path().join("stale");
        std::fs::write(&stale, "4194303").unwrap();
        assert!(!release_splash_with(&stale, &bin, &latch));
        std::thread::sleep(Duration::from_millis(200));
        assert!(!log.exists(), "plymouth was not called");
        assert!(!latch.load(Ordering::SeqCst), "and the latch is still open for a real splash");
    }

    #[test]
    fn the_first_frame_is_held_only_while_a_splash_is_up_and_never_past_the_limit() {
        assert!(!hold_over(0, false), "just started, no client yet: keep holding");
        assert!(hold_over(10, true), "a client drew: present");
        assert!(!hold_over(FIRST_FRAME_HOLD_MS - 1, false));
        assert!(hold_over(FIRST_FRAME_HOLD_MS, false), "the limit: present whatever there is");
        let d = tempfile::tempdir().unwrap();
        assert!(!splash_running(&d.path().join("no-plymouth")), "no splash: no hold (a user session, a boot without one)");
    }

    /// BL1751: a hung Plymouth. At 8 s the watchdog quits it plainly (the log shows `quit`, not `quit --retain-splash`), the screen is
    /// black for 100 ms and only then does the greeter go up; a Plymouth that failed hands over at once.
    #[test]
    fn a_hung_plymouth_is_quit_at_8s_then_100ms_of_black_then_the_greeter() {
        let d = tempfile::tempdir().unwrap();
        let (bin, log) = fake(d.path());
        let pid = d.path().join("pid");
        std::fs::write(&pid, std::process::id().to_string()).unwrap(); // a live process: plymouthd "running"
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut w = Watchdog::default();
        // the splash has run 7.9 s: fine, keep holding
        assert_eq!(w.step(at(0), Some(7_900), true, false), Phase::Hold);
        // 8 s: given up. The quit is plain, and the greeter has not started
        assert_eq!(w.step(at(100), Some(SPLASH_CAP_MS), true, false), Phase::QuitNow);
        assert!(quit_plain_with(&bin));
        assert_eq!(calls(&log, 1), ["quit"], "a plain quit: the last frame is not retained, so the screen goes black");
        // the 100 ms of black: nothing is presented until it is over
        assert_eq!(w.step(at(100 + 1), Some(8_001), true, false), Phase::Black);
        assert_eq!(w.step(at(100 + BLACK_MS - 1), Some(8_099), true, false), Phase::Black);
        assert_eq!(w.step(at(100 + BLACK_MS), Some(8_100), true, false), Phase::Present, "then the greeter, 8.1 s after the splash started");
        assert_eq!(w.step(at(100 + BLACK_MS + 500), Some(8_600), true, false), Phase::Present);
        // a Plymouth that failed (gone) or a greeter that already drew: no wait
        assert_eq!(Watchdog::default().step(at(0), None, false, false), Phase::Present, "failed: the greeter launches immediately");
        assert_eq!(Watchdog::default().step(at(0), Some(100), true, true), Phase::Present);
    }

    #[test]
    fn the_splash_age_is_its_pid_files_age() {
        let d = tempfile::tempdir().unwrap();
        let pid = d.path().join("pid");
        std::fs::write(&pid, "1").unwrap();
        let f = std::fs::File::options().write(true).open(&pid).unwrap();
        f.set_modified(std::time::SystemTime::now() - Duration::from_millis(9_000)).unwrap();
        let age = splash_age_ms(&pid).unwrap();
        assert!((8_900..10_500).contains(&age), "{age}");
        assert!(splash_age_ms(&d.path().join("none")).is_none());
        assert_eq!(QUIT_PLAIN_ARGS, ["quit"]);
    }

    #[test]
    fn the_quit_keeps_the_last_frame_not_a_plain_quit() {
        assert_eq!(QUIT_ARGS, ["quit", "--retain-splash"]);
    }

    #[test]
    fn a_missing_binary_is_survived() {
        let d = tempfile::tempdir().unwrap();
        let pid = d.path().join("pid");
        std::fs::write(&pid, std::process::id().to_string()).unwrap();
        assert!(!release_splash_with(&pid, &d.path().join("no-such-plymouth"), &AtomicBool::new(false)));
    }
}
