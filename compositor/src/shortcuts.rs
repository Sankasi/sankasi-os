//! WN6: re-export of the shared `sankasi-shortcuts` crate.
//!
//! The canonical shortcuts table lives in `crates/sankasi-shortcuts` so that
//! both the compositor and the Settings app can depend on it without pulling
//! in the full compositor (which requires the `wayland` feature and smithay).

pub use sankasi_shortcuts::*;

/// Watches `~/.config/sankasi/desktop.json` for changes to the shortcut bindings (Settings > Keyboard writes them and sends
/// SIGUSR1): `poll` stats the file at most once a second and, when it changed (or `force`), returns the bindings read from it
/// with the problems found (a refused entry keeps its default). Start with `load` for the first reading.
pub struct BindingsWatcher {
    path: Option<std::path::PathBuf>,
    stamp: Option<(std::time::SystemTime, u64)>,
    checked: std::time::Instant,
}

impl BindingsWatcher {
    pub fn new() -> Self {
        let path = std::env::var_os("HOME")
            .filter(|h| !h.is_empty())
            .map(|h| std::path::PathBuf::from(h).join(".config/sankasi/desktop.json"));
        BindingsWatcher { path, stamp: None, checked: std::time::Instant::now() }
    }

    /// For tests and tools: a watcher on an explicit file.
    pub fn at(path: std::path::PathBuf) -> Self {
        BindingsWatcher { path: Some(path), stamp: None, checked: std::time::Instant::now() - std::time::Duration::from_secs(5) }
    }

    fn stamp_of(&self) -> Option<(std::time::SystemTime, u64)> {
        let m = std::fs::metadata(self.path.as_ref()?).ok()?;
        Some((m.modified().ok()?, m.len()))
    }

    /// Read the file now.
    pub fn load(&mut self) -> (Bindings, Vec<String>) {
        self.stamp = self.stamp_of();
        self.checked = std::time::Instant::now();
        let text = self.path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        Bindings::from_desktop_json(&text)
    }

    /// The new bindings when the file changed since the last reading (or `force`), at most one stat per second.
    pub fn poll(&mut self, force: bool) -> Option<(Bindings, Vec<String>)> {
        if !force && self.checked.elapsed() < std::time::Duration::from_secs(1) {
            return None;
        }
        self.checked = std::time::Instant::now();
        let now = self.stamp_of();
        if !force && now == self.stamp {
            return None;
        }
        Some(self.load())
    }
}

impl Default for BindingsWatcher {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod watcher_tests {
    use super::*;

    #[test]
    fn the_watcher_reads_at_start_and_picks_up_a_change_without_a_restart() {
        let dir = std::env::temp_dir().join(format!("bw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("desktop.json");
        // no file: the defaults
        let mut w = BindingsWatcher::at(file.clone());
        let (b0, p0) = w.load();
        assert_eq!(b0, Bindings::defaults());
        assert!(p0.is_empty());
        assert!(w.poll(false).is_none(), "nothing changed");
        // Settings writes a new Terminal binding
        std::fs::write(&file, r#"{"shortcuts":[{"action":"terminal","key":21,"ctrl":true,"shift":false,"super_key":false,"alt":true}]}"#).unwrap();
        let (b1, p1) = w.poll(true).expect("forced reload");
        assert!(p1.is_empty());
        assert!(b1.matches("terminal", 21, true, false, true, false));
        // a bad binding written later: reported, default stays
        std::fs::write(&file, r#"{"shortcuts":[{"action":"terminal","key":38}]}"#).unwrap();
        let (b2, p2) = w.poll(true).unwrap();
        assert!(b2.is_default("terminal") && p2.len() == 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
