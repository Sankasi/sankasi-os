//! Environment lookup used for config/data paths.
//!
//! In production this is `std::env::var`. Under `cfg(test)` every test thread
//! gets its own private HOME (a fresh temp dir, removed when the thread ends)
//! and its own overrides, so tests running in parallel never share config,
//! wallpaper, theme or panel-persistence files. Process-global env mutation
//! (the source of the old races) is no longer needed by tests.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

#[cfg(not(test))]
pub fn var(name: &str) -> Result<String, std::env::VarError> {
    sankasi_env::var(name)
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

    thread_local! {
        static HOME: Home = {
            use std::sync::atomic::{AtomicU64, Ordering};
            static N: AtomicU64 = AtomicU64::new(0);
            let p = std::env::temp_dir().join(format!(
                "sankasi-settings-test-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::create_dir_all(&p);
            Home(p)
        };
        static OVERRIDES: RefCell<HashMap<String, Option<String>>> = RefCell::new(HashMap::new());
    }

    pub fn var(name: &str) -> Result<String, std::env::VarError> {
        if let Some(v) = OVERRIDES.with(|o| o.borrow().get(name).cloned()) {
            return v.ok_or(std::env::VarError::NotPresent);
        }
        match name {
            "HOME" => Ok(HOME.with(|h| h.0.to_string_lossy().into_owned())),
            "XDG_CONFIG_HOME" | "XDG_DATA_HOME" | "XDG_STATE_HOME" | "XDG_CACHE_HOME" => Err(std::env::VarError::NotPresent),
            _ => sankasi_env::var(name),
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
pub use imp::{remove_var, set_var, var};

/// The real process environment, for threads the test cannot give a per-thread one (a broker thread that reads `std::env`).
/// The test that uses it must restore the variable and cannot run beside another test that reads it.
#[cfg(test)]
pub fn set_process_var(name: &str, value: impl AsRef<std::ffi::OsStr>) {
    std::env::set_var(name, value);
}

#[cfg(test)]
pub fn remove_process_var(name: &str) {
    std::env::remove_var(name);
}

/// BL9942: the whole test process runs in a temp home. `var` above covers the code that asks it; this covers the rest: code that reads
/// `std::env`, other crates, and programs a test starts. It runs before main (so before any thread), because tests have no common start.
#[cfg(all(test, target_os = "linux"))]
mod sandbox {
    use std::path::PathBuf;

    fn root() -> PathBuf {
        std::env::temp_dir().join(format!("sankasi-settings-home-{}", std::process::id()))
    }

    extern "C" fn enter() {
        // a test that starts this program again gives it the home it prepared: that one stays
        if std::env::var_os("HOME").is_some_and(|h| std::path::Path::new(&h).starts_with(std::env::temp_dir())) {
            return;
        }
        // (the toolchain a test may start is found through the real home)
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            for (name, dir) in [("CARGO_HOME", ".cargo"), ("RUSTUP_HOME", ".rustup")] {
                if std::env::var_os(name).is_none() {
                    std::env::set_var(name, home.join(dir));
                }
            }
        }
        let root = root();
        for (name, dir) in [("HOME", ""), ("XDG_CONFIG_HOME", ".config"), ("XDG_DATA_HOME", ".local/share"), ("XDG_STATE_HOME", ".local/state"), ("XDG_CACHE_HOME", ".cache")] {
            let dir = if dir.is_empty() { root.clone() } else { root.join(dir) };
            let _ = std::fs::create_dir_all(&dir);
            std::env::set_var(name, &dir);
        }
    }

    extern "C" fn leave() {
        let _ = std::fs::remove_dir_all(root());
    }

    #[used]
    #[link_section = ".init_array"]
    static ENTER: extern "C" fn() = enter;
    #[used]
    #[link_section = ".fini_array"]
    static LEAVE: extern "C" fn() = leave;

    #[test]
    fn bl9942_a_test_never_sees_the_real_home() {
        let temp = std::env::temp_dir();
        for name in ["HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"] {
            let dir = PathBuf::from(std::env::var_os(name).unwrap());
            assert!(dir.starts_with(&temp) && dir.is_dir(), "{name} is {dir:?}");
        }
        let child = std::process::Command::new("sh").args(["-c", "echo $HOME $XDG_DATA_HOME"]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&child.stdout).trim(), format!("{} {}", std::env::var("HOME").unwrap(), std::env::var("XDG_DATA_HOME").unwrap()));
        assert!(std::path::Path::new(&super::var("HOME").unwrap()).starts_with(&temp));
    }
}
