//! BL2504: per-scheme handler recency store for the OpenURI chooser.
//!
//! Tracks last-used timestamps for each (scheme, desktop_id) pair so the
//! handler chooser can sort candidates by recency (most recently used first).
//! Persisted as JSON at `$XDG_DATA_HOME/sankasi/app-recency.json`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Key: `"scheme:desktop_id"` (e.g. `"https:firefox.desktop"`).
type RecencyMap = HashMap<String, u64>;

fn recency_path() -> PathBuf {
    let data = std::env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
                .join(".local/share")
        });
    data.join("sankasi").join("app-recency.json")
}

fn key(scheme: &str, desktop_id: &str) -> String {
    format!("{}:{}", scheme, desktop_id)
}

/// Record that `desktop_id` was used to open `scheme` right now.
pub fn record_use(scheme: &str, desktop_id: &str) {
    let path = recency_path();
    let mut map: RecencyMap = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    map.insert(key(scheme, desktop_id), ts);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, serde_json::to_string_pretty(&map).unwrap_or_default());
}

/// Return `desktop_ids` sorted by last-used timestamp descending (most recent first).
/// IDs with no recorded use sort after all recorded ones, in their original order.
pub fn sort_by_recency(scheme: &str, desktop_ids: &[String]) -> Vec<String> {
    let path = recency_path();
    let map: RecencyMap = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let mut indexed: Vec<(usize, &String)> = desktop_ids.iter().enumerate().collect();
    indexed.sort_by(|a, b| {
        let ka = key(scheme, a.1);
        let kb = key(scheme, b.1);
        let ta = map.get(&ka).copied();
        let tb = map.get(&kb).copied();
        match (ta, tb) {
            (Some(a), Some(b)) => b.cmp(&a), // most recent first
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.0.cmp(&b.0), // preserve original order
        }
    });
    indexed.into_iter().map(|(_, id)| id.clone()).collect()
}

/// BL2504: persist a default handler for a MIME type (e.g. `x-scheme-handler/https`)
/// to the user's `mimeapps.list`, creating the file and `[Default Applications]`
/// section if they don't exist. Replaces any existing entry for the same MIME type.
pub fn persist_default(mime: &str, desktop_id: &str) {
 let config_dir = std::env::var("XDG_CONFIG_HOME")
 .map(PathBuf::from)
 .unwrap_or_else(|_| {
 PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
 .join(".config")
 });
 let _ = std::fs::create_dir_all(&config_dir);
 let path = config_dir.join("mimeapps.list");
 let contents = std::fs::read_to_string(&path).unwrap_or_default();
 let mut out = String::new();
 let mut in_defaults = false;
 let mut wrote = false;
 for line in contents.lines() {
 let trimmed = line.trim();
 if trimmed == "[Default Applications]" {
 in_defaults = true;
 out.push_str(line);
 out.push('\n');
 continue;
 }
 if trimmed.starts_with('[') {
 if in_defaults && !wrote {
 out.push_str(&format!("{}={};\n", mime, desktop_id));
 wrote = true;
 }
 in_defaults = false;
 out.push_str(line);
 out.push('\n');
 continue;
 }
 if in_defaults && trimmed.starts_with(&format!("{}=", mime)) {
 out.push_str(&format!("{}={};\n", mime, desktop_id));
 wrote = true;
 continue;
 }
 out.push_str(line);
 out.push('\n');
 }
 if !wrote {
 if !contents.is_empty() && !contents.ends_with('\n') {
 out.push('\n');
 }
 out.push_str("[Default Applications]\n");
 out.push_str(&format!("{}={};\n", mime, desktop_id));
 }
 let _ = std::fs::write(&path, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl2504_sort_by_recency_returns_most_recent_first() {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_DATA_HOME", dir.path());

        // Record uses in order: firefox, then chromium, then firefox again.
        // Timestamps are whole seconds, so sleeps must cross second boundaries.
        record_use("https", "firefox.desktop");
        std::thread::sleep(std::time::Duration::from_secs(1));
        record_use("https", "chromium.desktop");
        std::thread::sleep(std::time::Duration::from_secs(1));
        record_use("https", "firefox.desktop");

        let ids = vec![
            "chromium.desktop".to_string(),
            "firefox.desktop".to_string(),
            "epiphany.desktop".to_string(),
        ];
        let sorted = sort_by_recency("https", &ids);
        assert_eq!(sorted[0], "firefox.desktop", "BL2504: most recently used must be first");
        assert_eq!(sorted[1], "chromium.desktop", "BL2504: second most recent must be second");
        assert_eq!(sorted[2], "epiphany.desktop", "BL2504: never-used must be last");

        std::env::remove_var("XDG_DATA_HOME");
    }

    #[test]
    fn bl2504_record_use_creates_file_and_survives_reload() {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_DATA_HOME", dir.path());

        record_use("mailto", "thunderbird.desktop");
        let path = dir.path().join("sankasi").join("app-recency.json");
        assert!(path.exists(), "BL2504: recency file must be created");

        let content = std::fs::read_to_string(&path).unwrap();
        let map: RecencyMap = serde_json::from_str(&content).unwrap();
        assert!(
            map.contains_key("mailto:thunderbird.desktop"),
            "BL2504: recorded entry must survive reload"
        );

        std::env::remove_var("XDG_DATA_HOME");
    }

    #[test]
    fn bl2504_sort_preserves_order_when_no_recency_data() {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_DATA_HOME", dir.path());

        let ids = vec!["a.desktop".to_string(), "b.desktop".to_string(), "c.desktop".to_string()];
        let sorted = sort_by_recency("ftp", &ids);
        assert_eq!(sorted, ids, "BL2504: without recency data, original order must be preserved");

        std::env::remove_var("XDG_DATA_HOME");
    }

    /// BL2504: persist_default writes to mimeapps.list and survives re-read.
    #[test]
    fn bl2504_persist_default_writes_mimeapps_and_survives_reload() {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_CONFIG_HOME", dir.path());

        persist_default("x-scheme-handler/https", "firefox.desktop");
        let path = dir.path().join("mimeapps.list");
        assert!(path.exists(), "BL2504: mimeapps.list must be created");

        let content = std::fs::read_to_string(&path).unwrap();
        assert!(
            content.contains("[Default Applications]"),
            "BL2504: must contain [Default Applications] section"
        );
        assert!(
            content.contains("x-scheme-handler/https=firefox.desktop;"),
            "BL2504: must contain the persisted entry, got:\n{}",
            content
        );

        // Overwrite with a different handler — old entry must be replaced.
        persist_default("x-scheme-handler/https", "chromium.desktop");
        let content2 = std::fs::read_to_string(&path).unwrap();
        assert!(
            content2.contains("x-scheme-handler/https=chromium.desktop;"),
            "BL2504: must replace existing entry, got:\n{}",
            content2
        );
        assert!(
            !content2.contains("firefox.desktop"),
            "BL2504: old entry must be removed after replacement"
        );

        std::env::remove_var("XDG_CONFIG_HOME");
    }
}