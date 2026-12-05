//! Opt-in debug log for Settings (the test machine checks): `SANKASI_SETTINGS_DEBUG=1` or the flag file
//! `~/.config/sankasi/settings-debug`; lines go to `~/.local/state/sankasi/settings-debug.log`.

use std::io::Write;
use std::sync::{Mutex, OnceLock};

fn home() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME").map(std::path::PathBuf::from)
}

/// Whether logging is on (decided once).
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("SANKASI_SETTINGS_DEBUG").map(|v| v == "1").unwrap_or(false)
            || home().map(|h| h.join(".config/sankasi/settings-debug").exists()).unwrap_or(false)
    })
}

pub fn write_to(path: &std::path::Path, msg: &str) {
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{ms} pid={} {msg}", std::process::id());
    }
}

/// Log `msg` every time (a click is an event, so repeats are not deduplicated). No-op unless logging is on.
pub fn log_always(msg: impl AsRef<str>) {
    if !enabled() {
        return;
    }
    if let Some(h) = home() {
        write_to(&h.join(".local/state/sankasi/settings-debug.log"), msg.as_ref());
    }
}

/// Log `msg` unless it equals the previous message logged under `key` (a pane redraws every frame).
pub fn log_on_change(key: &'static str, msg: impl AsRef<str>) {
    if !enabled() {
        return;
    }
    static LAST: OnceLock<Mutex<std::collections::HashMap<&'static str, String>>> = OnceLock::new();
    let map = LAST.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    let mut g = map.lock().unwrap_or_else(|e| e.into_inner());
    if g.get(key).map(|s| s.as_str()) == Some(msg.as_ref()) {
        return;
    }
    g.insert(key, msg.as_ref().to_string());
    if let Some(h) = home() {
        write_to(&h.join(".local/state/sankasi/settings-debug.log"), msg.as_ref());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn write_to_appends_timestamped_lines() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a/b.log");
        super::write_to(&p, "one");
        super::write_to(&p, "two");
        let t = std::fs::read_to_string(&p).unwrap();
        assert_eq!(t.lines().count(), 2);
        assert!(t.lines().next().unwrap().ends_with(" one"));
    }
}
