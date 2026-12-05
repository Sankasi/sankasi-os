//! Environment lookup used for config/data paths.
//!
//! In production this is `std::env::var`. Under `cfg(test)` every test thread
//! gets its own private HOME (a fresh temp dir, removed when the thread ends)
//! and its own overrides, so tests running in parallel never share config,
//! wallpaper, theme or panel-persistence files. Process-global env mutation
//! (the source of the old races) is no longer needed by tests.

#[cfg(not(test))]
pub fn var(name: &str) -> Result<String, std::env::VarError> {
    std::env::var(name)
}

#[cfg(test)]
mod imp {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::path::PathBuf;

    struct Home(PathBuf);
    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// BL2450: wall-clock budget tests run alone. Every libtest test thread counts itself in on its first environment
    /// lookup (nearly every test makes one) and out when the thread ends; `exclusive` waits for the count to reach zero
    /// and keeps newcomers waiting while the budget test runs. Both waits are bounded, because a test that already holds a
    /// shared lock (the time-format mutex, say) must never be able to deadlock against the budget test that needs it.
    struct Gate {
        active: usize,
        exclusive: bool,
    }
    static GATE: std::sync::Mutex<Gate> = std::sync::Mutex::new(Gate { active: 0, exclusive: false });
    static GATE_CV: std::sync::Condvar = std::sync::Condvar::new();
    const JOIN_WAIT: std::time::Duration = std::time::Duration::from_secs(3);
    const ALONE_WAIT: std::time::Duration = std::time::Duration::from_secs(240);

    struct Member;
    impl Drop for Member {
        fn drop(&mut self) {
            let mut g = GATE.lock().unwrap_or_else(|p| p.into_inner());
            g.active -= 1;
            GATE_CV.notify_all();
        }
    }

    thread_local! {
        static MEMBER: RefCell<Option<Member>> = RefCell::new(None);
        static EXCL: std::cell::Cell<bool> = std::cell::Cell::new(false);
        static HOME: Home = {
            use std::sync::atomic::{AtomicU64, Ordering};
            static N: AtomicU64 = AtomicU64::new(0);
            let p = std::env::temp_dir().join(format!(
                "sankasi-files-test-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::create_dir_all(&p);
            Home(p)
        };
        static OVERRIDES: RefCell<HashMap<String, Option<String>>> = RefCell::new(HashMap::new());
    }

    /// Count this thread in once (only libtest's own test threads, named by test path; helper threads never wait).
    fn join_gate() {
        if !std::thread::current().name().map_or(false, |n| n.contains("::")) || EXCL.with(|x| x.get()) {
            return;
        }
        MEMBER.with(|m| {
            let mut m = m.borrow_mut();
            if m.is_none() {
                let mut g = GATE.lock().unwrap_or_else(|p| p.into_inner());
                if g.exclusive {
                    g = GATE_CV.wait_timeout_while(g, JOIN_WAIT, |g| g.exclusive).unwrap_or_else(|p| p.into_inner()).0;
                }
                g.active += 1;
                *m = Some(Member);
            }
        });
    }

    /// Leave the pack, wait for every other test thread to finish, and hold the host-wide lock so budget tests of other runs
    /// do not overlap this one either. Newcomers wait (bounded) until the guard drops.
    pub fn exclusive() -> Exclusive {
        MEMBER.with(|m| m.borrow_mut().take()); // drops Member: counts this thread out
        let f = std::fs::OpenOptions::new().create(true).write(true).open("/tmp/sankasi-files-timing.lock").unwrap();
        {
            use std::os::fd::AsRawFd;
            // SAFETY: plain flock on an fd we own; released when the file is dropped.
            unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) };
        }
        {
            let mut g = GATE.lock().unwrap_or_else(|p| p.into_inner());
            // one budget test at a time inside this process
            g = GATE_CV.wait_timeout_while(g, ALONE_WAIT, |g| g.exclusive).unwrap_or_else(|p| p.into_inner()).0;
            g.exclusive = true;
            let _ = GATE_CV.wait_timeout_while(g, ALONE_WAIT, |g| g.active > 0).unwrap_or_else(|p| p.into_inner());
        }
        EXCL.with(|x| x.set(true));
        Exclusive { _host: f }
    }

    impl Drop for Exclusive {
        fn drop(&mut self) {
            EXCL.with(|x| x.set(false));
            let mut g = GATE.lock().unwrap_or_else(|p| p.into_inner());
            g.exclusive = false;
            GATE_CV.notify_all();
        }
    }

    pub struct Exclusive {
        _host: std::fs::File,
    }

    pub fn var(name: &str) -> Result<String, std::env::VarError> {
        join_gate();
        if let Some(v) = OVERRIDES.with(|o| o.borrow().get(name).cloned()) {
            return v.ok_or(std::env::VarError::NotPresent);
        }
        match name {
            "HOME" => Ok(HOME.with(|h| h.0.to_string_lossy().into_owned())),
            "XDG_CONFIG_HOME" | "XDG_DATA_HOME" | "XDG_CACHE_HOME" | "XDG_DESKTOP_DIR" | "LC_ALL" | "LC_COLLATE" | "LANG" => Err(std::env::VarError::NotPresent),
            _ => std::env::var(name),
        }
    }

    pub fn set_var(name: &str, value: impl AsRef<std::ffi::OsStr>) {
        let v = value.as_ref().to_string_lossy().into_owned();
        OVERRIDES.with(|o| o.borrow_mut().insert(name.to_string(), Some(v)));
    }

    /// Unset for this thread only (HOME falls back to the private temp dir).
    pub fn remove_var(name: &str) {
        OVERRIDES.with(|o| {
            if name == "HOME" {
                o.borrow_mut().remove(name);
            } else {
                o.borrow_mut().insert(name.to_string(), None);
            }
        });
    }
}

#[cfg(test)]
pub use imp::{exclusive, remove_var, set_var, var};

/// BL1624: wall-clock budget tests (listing speed, frame stalls, cold decode) run beside ~850 other tests on shared build
/// hosts, so one attempt can lose its CPU to unrelated work. Each attempt starts from scratch; a real regression exceeds
/// the budget on every attempt and still fails.
#[cfg(test)]
pub fn retry_timing<F: Fn()>(f: F) {
    for attempt in 1..=3 {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(&f)) {
            Ok(()) => return,
            Err(e) if attempt == 3 => std::panic::resume_unwind(e),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(500)),
        }
    }
}

/// Run a budget test's body alone: the test re-runs itself as the only test in a child process, so ~1 100 sibling tests cannot
/// take its CPU, memory bandwidth or locks (a 5 ms thumbnail took 60 ms inside the full suite). In the child the body runs
/// directly. The budgets are untouched, and the parent still fails when the child fails.
#[cfg(test)]
pub fn isolated<F: FnOnce()>(body: F) {
    const MARK: &str = "SANKASI_FILES_ISOLATED_TEST";
    if std::env::var_os(MARK).is_some() {
        return body();
    }
    let name = std::thread::current().name().expect("a named test thread").to_string();
    let _alone = exclusive(); // BL2450: the child is a wall-clock budget test; nothing else runs beside it
    let out = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([name.as_str(), "--exact", "--test-threads=1", "--nocapture"])
        .env(MARK, "1")
        .output()
        .expect("spawn the isolated test");
    assert!(
        out.status.success(),
        "isolated test {name} failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// CPU time consumed by the calling thread. Budget tests measure the algorithm with this instead of wall-clock time, so a
/// busy shared build host (other builders, ~850 parallel tests) cannot fail them. The budgets themselves stay as specified.
#[cfg(test)]
pub fn thread_cpu_time() -> std::time::Duration {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    let rc = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    assert_eq!(rc, 0, "thread CPU clock unavailable");
    std::time::Duration::new(ts.tv_sec as u64, ts.tv_nsec as u32)
}

/// Set a process-wide variable for a library that reads the real environment (zbus reads the bus address there). Only
/// allowed inside a test that re-executes itself as a single-test child process, marked by `marker` in the child's
/// environment: the change cannot reach any other test. Anything else must use `set_var`.
#[cfg(test)]
pub fn set_var_in_child_process(marker: &str, name: &str, value: &str) {
    assert!(std::env::var_os(marker).is_some(), "process-wide env is only for re-exec'd single-test child processes");
    // SAFETY-by-contract: single test thread in a dedicated child process.
    std::env::set_var(name, value);
}
