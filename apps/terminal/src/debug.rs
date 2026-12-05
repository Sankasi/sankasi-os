//! Opt-in debug log for diagnosing real-input problems (the test machine checks), same scheme as sankasi-files.
//!
//! On when `SANKASI_TERMINAL_DEBUG=1` is set or the flag file `~/.config/sankasi/terminal-debug` exists. Lines go to
//! `~/.local/state/sankasi/terminal-debug.log`. Off: one cached bool.

use std::io::Write;
use std::path::PathBuf;

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Path of the log file.
pub fn log_path() -> Option<PathBuf> {
    home().map(|h| h.join(".local/state/sankasi/terminal-debug.log"))
}

/// Path of the flag file that enables logging.
pub fn flag_path() -> Option<PathBuf> {
    home().map(|h| h.join(".config/sankasi/terminal-debug"))
}

fn compute_enabled() -> bool {
    if std::env::var("SANKASI_TERMINAL_DEBUG").map(|v| v == "1").unwrap_or(false) {
        return true;
    }
    flag_path().map(|p| p.exists()).unwrap_or(false)
}

/// Whether debug logging is on (decided once per process).
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(compute_enabled)
}

/// Append one line (epoch millis, pid) to the log when enabled.
pub fn log(msg: impl AsRef<str>) {
    if enabled() {
        if let Some(path) = log_path() {
            write_line_to(&path, msg.as_ref());
        }
    }
}

pub fn write_line_to(path: &std::path::Path, msg: &str) {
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
        let dir = std::env::temp_dir().join(format!("terminal-debug-{}", std::process::id()));
        let log = dir.join("a/b/terminal-debug.log");
        write_line_to(&log, "first");
        write_line_to(&log, "second key code=46");
        let text = std::fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains(" pid=") && lines[0].ends_with("first"), "{}", lines[0]);
        assert!(lines[1].ends_with("second key code=46"));
        assert!(lines[0].split(' ').next().unwrap().parse::<u128>().is_ok(), "timestamp first");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
