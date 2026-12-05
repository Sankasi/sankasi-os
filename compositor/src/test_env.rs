//! BL1791: every unit test of this crate starts in a private, empty session.
//!
//! The compositor reads `$HOME/.config/sankasi/desktop.json`, `$XDG_STATE_HOME` and friends from the real environment, so a
//! test run on a machine with a real desktop config (the build hosts have one: `theme_mode: dark`, a chosen wallpaper) saw that
//! config and failed in ways that depended on the machine and on which tests ran first (a theme surface of `#1e1e1e` where the
//! default desktop colour was expected, a wallpaper chosen by the host, ...). Before any test thread exists, point HOME and the
//! XDG base folders at a fresh folder of this process. Tests that set HOME themselves still restore to this folder, not to the
//! machine's.

use std::path::PathBuf;

fn base() -> PathBuf {
    std::env::temp_dir().join(format!("sankasi-compositor-tests-{}", std::process::id()))
}

extern "C" fn isolate() {
    let b = base();
    let _ = std::fs::create_dir_all(&b);
    std::env::set_var("HOME", &b);
    // the XDG base folders are left unset, so everything derives from the private HOME (several tests set HOME alone and expect
    // the code to follow it: a host that exports XDG_CONFIG_HOME would send it to the real config instead)
    for var in ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"] {
        std::env::remove_var(var);
    }
    // The tests share process-wide state by design (the environment, the GPU context, caches behind OnceLock, the sound and
    // capture recorders), so they run one after another: parallel, one test's HOME or recorder was another's input and the
    // failures changed from run to run. SANKASI_TEST_PARALLEL=1 opts back into parallel runs.
    if std::env::var_os("RUST_TEST_THREADS").is_none() && std::env::var_os("SANKASI_TEST_PARALLEL").is_none() {
        std::env::set_var("RUST_TEST_THREADS", "1");
    }
    // SAFETY: atexit registers a plain function; it runs once when the test process exits.
    unsafe { libc::atexit(forget) };
}

extern "C" fn forget() {
    let _ = std::fs::remove_dir_all(base());
}

/// Runs from `.init_array`, before `main` and before the test harness starts any thread.
#[used]
#[cfg_attr(any(target_os = "linux", target_os = "android"), link_section = ".init_array")]
static ISOLATE_AT_START: extern "C" fn() = isolate;

/// Restores an environment variable to what it was when this was made, however the test ends (including a panic). A test that
/// changes HOME makes one first: the old code set HOME to a temp folder and then removed it, so every later test ran with no
/// HOME at all.
pub struct RestoreEnv {
    name: &'static str,
    previous: Option<std::ffi::OsString>,
}

impl RestoreEnv {
    pub fn new(name: &'static str) -> RestoreEnv {
        RestoreEnv { name, previous: std::env::var_os(name) }
    }
}

impl Drop for RestoreEnv {
    fn drop(&mut self) {
        match &self.previous {
            Some(v) => std::env::set_var(self.name, v),
            None => std::env::remove_var(self.name),
        }
    }
}

/// Puts the whole environment back as it was when this was made, however the test ends. For a test that changes several
/// variables (HOME, XDG_*, wallpaper and tool overrides) of a process that every other test shares: without it the next
/// test ran with the previous one's wallpaper path, runtime folder or PATH.
pub struct EnvFence {
    saved: Vec<(std::ffi::OsString, std::ffi::OsString)>,
}

impl EnvFence {
    pub fn new() -> EnvFence {
        EnvFence { saved: std::env::vars_os().collect() }
    }
}

impl Drop for EnvFence {
    fn drop(&mut self) {
        let now: Vec<std::ffi::OsString> = std::env::vars_os().map(|(k, _)| k).collect();
        for k in now {
            if !self.saved.iter().any(|(s, _)| *s == k) {
                std::env::remove_var(&k);
            }
        }
        for (k, v) in &self.saved {
            if std::env::var_os(k).as_ref() != Some(v) {
                std::env::set_var(k, v);
            }
        }
    }
}
