//! Opt-in debug log for diagnosing real-input problems (the test machine checks).
//!
//! Enabled when `SANKASI_FILES_DEBUG=1` is set, or the flag file
//! `~/.config/sankasi/files-debug` exists. Lines are appended to
//! `~/.local/state/sankasi/files-debug.log`. Disabled: zero cost beyond one
//! cached bool.

use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Path of the log file.
pub fn log_path() -> Option<PathBuf> {
    home().map(|h| h.join(".local/state/sankasi/files-debug.log"))
}

/// Path of the flag file that enables logging.
pub fn flag_path() -> Option<PathBuf> {
    home().map(|h| h.join(".config/sankasi/files-debug"))
}

fn compute_enabled() -> bool {
    if std::env::var("SANKASI_FILES_DEBUG").map(|v| v == "1").unwrap_or(false) {
        return true;
    }
    flag_path().map(|p| p.exists()).unwrap_or(false)
}

/// Whether debug logging is on (decided once per process).
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(compute_enabled)
}

/// Append one line (with epoch-millis timestamp and pid) to the log.
pub fn log(msg: impl AsRef<str>) {
    if enabled() {
        write_line(msg.as_ref());
    }
}

fn write_line(msg: &str) {
    if let Some(path) = log_path() {
        write_line_to(&path, msg);
    }
}

fn write_line_to(path: &std::path::Path, msg: &str) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{ms} pid={} {msg}", std::process::id());
    }
}

/// Log `msg` unless it equals the last one logged under `key` (the window redraws on every event).
pub fn log_on_change(key: &'static str, msg: impl AsRef<str>) {
    if !enabled() {
        return;
    }
    use std::sync::{Mutex, OnceLock};
    static LAST: OnceLock<Mutex<std::collections::HashMap<&'static str, String>>> = OnceLock::new();
    let map = LAST.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    let mut g = map.lock().unwrap_or_else(|e| e.into_inner());
    if g.get(key).map(|s| s.as_str()) == Some(msg.as_ref()) {
        return;
    }
    g.insert(key, msg.as_ref().to_string());
    write_line(msg.as_ref());
}

/// Printable form of a key event's modifiers.
pub fn mods(shift: bool, ctrl: bool, alt: bool) -> String {
    format!("shift={} ctrl={} alt={}", shift as u8, ctrl as u8, alt as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mods_formats_flags() {
        assert_eq!(mods(true, false, true), "shift=1 ctrl=0 alt=1");
    }

    #[test]
    fn write_line_appends_timestamped_lines_creating_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let log = tmp.path().join("a/b/files-debug.log");
        write_line_to(&log, "first");
        write_line_to(&log, "second key code=46");
        let text = std::fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains(" pid=") && lines[0].ends_with("first"), "{}", lines[0]);
        assert!(lines[1].ends_with("second key code=46"));
        assert!(lines[0].split(' ').next().unwrap().parse::<u128>().is_ok(), "timestamp first");
    }
}
