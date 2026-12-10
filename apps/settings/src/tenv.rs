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
            "XDG_CONFIG_HOME" | "XDG_DATA_HOME" => Err(std::env::VarError::NotPresent),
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
