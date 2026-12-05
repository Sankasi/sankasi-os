//! Small always-on log for the Store: `~/.local/state/sankasi/store.log`.
//! Records start-up stages, panics, pointer clicks and tab switches so a
//! failure on a machine nobody can look at (the test machine checks) leaves a trail.

use std::io::Write;

fn path() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/state/sankasi/store.log"))
}

/// Append a timestamped line; never fails the caller. The file is truncated
/// by `reset()` at start, and capped by that (one run per file).
pub fn log(msg: impl AsRef<str>) {
    if let Some(p) = path() {
        write_to(&p, msg.as_ref());
    }
}

pub fn write_to(p: &std::path::Path, msg: &str) {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{ms} pid={} {msg}", std::process::id());
    }
}

/// Start a fresh log and route panics into it.
pub fn init() {
    if let Some(p) = path() {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(&p, "");
    }
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log(format!("PANIC {}", info));
        default(info);
    }));
    log("store starting");
}

#[cfg(test)]
mod tests {
    #[test]
    fn write_to_appends_lines_with_timestamp_and_pid() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x/store.log");
        super::write_to(&p, "one");
        super::write_to(&p, "two words");
        let t = std::fs::read_to_string(&p).unwrap();
        let l: Vec<&str> = t.lines().collect();
        assert_eq!(l.len(), 2);
        assert!(l[0].contains(" pid=") && l[0].ends_with(" one"));
        assert!(l[1].ends_with("two words"));
        assert!(l[0].split(' ').next().unwrap().parse::<u128>().is_ok());
    }
}
