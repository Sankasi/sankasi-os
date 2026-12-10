//! The Store's update badge on the bar: how many updates are pending (and how many are security updates), read from the status file
//! `~/.local/state/sankasi/updates.json` that the background checker and the Store write (crates/sankasi-updates). A pure reader and the
//! label rules, so the drawing and its pixel test stay small.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// (all pending updates, of them security) from the status file's JSON; None when it is unreadable or says none are pending.
pub fn parse(json: &str) -> Option<(u32, u32)> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let total = v.get("total")?.as_u64()? as u32;
    let security = v.get("security").and_then(|s| s.as_u64()).unwrap_or(0) as u32;
    (total > 0).then_some((total, security.min(total)))
}

/// The status file's path: `$XDG_STATE_HOME/sankasi/updates.json` or `~/.local/state/sankasi/updates.json`.
pub fn path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME").filter(|base| !base.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/tmp".into())).join(".local/state"));
    base.join("sankasi/updates.json")
}

/// Read the file now.
pub fn read() -> Option<(u32, u32)> {
    parse(&std::fs::read_to_string(path()).ok()?)
}

/// BL1856: is a restart pending to finish an installed update? From `restart-pending.json` next to the status file, which Settings
/// writes when an install needs a restart and clears when the machine restarts (crates/sankasi-updates `restart`).
pub fn restart_pending_in(json: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(json).ok().and_then(|v| v.get("restart_pending")?.as_bool()).unwrap_or(false)
}

pub fn restart_pending_path() -> std::path::PathBuf {
    path().with_file_name("restart-pending.json")
}

pub fn read_restart_pending() -> bool {
    std::fs::read_to_string(restart_pending_path()).map(|t| restart_pending_in(&t)).unwrap_or(false)
}

/// The badge's text: the count, "9+" for 10 or more (BL3000).
pub fn label(total: u32) -> String {
    if total >= 10 { "9+".to_string() } else { total.to_string() }
}

/// Whether the bar element for `app_id` is the Store's (the badge goes on its icon).
pub fn is_store(app_id: &str) -> bool {
    let a = app_id.trim_end_matches(".desktop").to_lowercase();
    a == "sankasi-store" || a.ends_with(".store") || a == "org.sankasi.store" || a.ends_with("sankasi-store")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_file_gives_the_counts() {
        assert_eq!(parse("{\"total\":5,\"security\":2,\"packages\":[]}"), Some((5, 2)));
        assert_eq!(parse("{\"total\":0,\"security\":0}"), None, "nothing pending: no badge");
        assert_eq!(parse("{\"total\":3}"), Some((3, 0)));
        assert_eq!(parse("{\"total\":2,\"security\":9}"), Some((2, 2)), "security never exceeds the total");
        assert_eq!(parse("not json"), None);
    }

    #[test]
    fn the_restart_pending_file_drives_the_bar_dot() {
        assert!(restart_pending_in("{\"restart_pending\":true,\"packages\":[\"libc6\"]}"));
        assert!(!restart_pending_in("{\"restart_pending\":false}"));
        assert!(!restart_pending_in("not json"));
        assert!(!restart_pending_in("{}"));
        // the same file Settings writes (sankasi-updates), read from where the bar looks
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("state");
        std::env::set_var("XDG_STATE_HOME", &base);
        assert!(!read_restart_pending());
        std::fs::create_dir_all(base.join("sankasi")).unwrap();
        std::fs::write(restart_pending_path(), "{\"restart_pending\":true,\"packages\":[]}\n").unwrap();
        assert!(read_restart_pending(), "the dot shows");
        std::fs::remove_file(restart_pending_path()).unwrap();
        assert!(!read_restart_pending(), "and goes when the file is cleared");
        std::env::remove_var("XDG_STATE_HOME");
    }

    #[test]
    fn labels_and_the_store_element() {
        assert_eq!(label(7), "7");
        assert_eq!(label(9), "9");
        assert_eq!(label(10), "9+", "BL3000: caps at 9+ for >= 10");
        assert_eq!(label(100), "9+");
        assert!(is_store("sankasi-store") && is_store("sankasi-store.desktop") && is_store("Sankasi-Store"));
        assert!(!is_store("sankasi-files"));
    }
}
