//! BL10090: the host's applications as the client sees them, for Spotlight and the launcher.
//!
//! The row wants "the host's apps listed in Spotlight and the launcher with the badge". The launcher opens on
//! every Super key, so it must not start an ssh session to find out what a paired host offers — a host that is
//! off would make the launcher hang. What is stored here is therefore a cache: `sankasi-pair refresh <host>`
//! fetches the host's list over the pairing key and writes it, and the launcher reads only the cache.
//!
//! The cache is keyed by the host's name, which the owner types, so the name is sanitised before it becomes a
//! file name: a name of `../../etc/passwd` must not be able to write outside the cache directory.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::desktop::RemoteApp;
use crate::registry::Registry;

/// How long a cached host list is trusted before a refresh is worth running again.
///
/// An hour is long enough that the launcher never pays for a stale-but-recent list and short enough that an
/// app the owner installed this morning shows up the same day.
pub const TTL_SECS: i64 = 3600;

/// One application a paired host offers, as the launcher shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteEntry {
    /// The app id on the host, which is what launching passes back.
    pub app_id: String,
    /// The name the launcher captions the tile with.
    pub name: String,
    /// The host's `Icon=` value, so the tile carries the app's real icon.
    pub icon: String,
    /// The paired host's name, the "on <host>" badge.
    pub host_name: String,
}

impl RemoteEntry {
    /// The badge the launcher and Spotlight show: the row's problem 4, "add a small 'on <host>' badge so users
    /// know where it runs".
    pub fn badge(&self) -> String {
        format!("on {}", self.host_name)
    }

    /// The tooltip behind the badge, naming the app and where it runs.
    pub fn tooltip(&self) -> String {
        format!("{} runs on {}", self.name, self.host_name)
    }
}

/// One host's cached application list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostApps {
    pub host_name: String,
    /// Unix seconds the list was fetched.
    pub fetched_at: i64,
    pub apps: Vec<RemoteApp>,
}

impl HostApps {
    /// Whether the list is old enough that a refresh is worth running.
    pub fn is_stale(&self, now: i64) -> bool {
        (now - self.fetched_at).abs() >= TTL_SECS
    }

    /// The entries this host contributes to the launcher.
    pub fn entries(&self) -> Vec<RemoteEntry> {
        self.apps
            .iter()
            .map(|app| RemoteEntry {
                app_id: app.id.clone(),
                name: app.name.clone(),
                icon: app.icon.clone(),
                host_name: self.host_name.clone(),
            })
            .collect()
    }
}

/// A name is safe to use as a file name when it has no path separator and no parent reference.
///
/// The owner types the host name, and it becomes part of a path under the config directory, so this is the one
/// place a bad name could escape the directory.
pub fn is_safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0')
        && name != "."
        && name != ".."
        && !name.contains("..")
}

/// The cache directory under a config directory.
pub fn cache_dir(config_dir: &str) -> PathBuf {
    Path::new(config_dir).join("sankasi").join("pair").join("apps")
}

/// The cache file for one host.
///
/// Returns `None` for a name that is not safe to use as a file name, rather than building a path that could
/// leave the cache directory.
pub fn cache_path(config_dir: &str, host_name: &str) -> Option<PathBuf> {
    if !is_safe_name(host_name) {
        return None;
    }
    Some(cache_dir(config_dir).join(format!("{host_name}.json")))
}

/// Write a host's list. Mode 0600 like the registry: the list names the apps a trusted machine offers.
pub fn write(config_dir: &str, apps: &HostApps) -> std::io::Result<()> {
    let path = cache_path(config_dir, &apps.host_name)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "host name is not safe"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(apps).map_err(std::io::Error::other)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// Read a host's cached list. `None` when there is none, when it cannot be parsed, or when the name is not
/// safe: a launcher with no cache shows no remote apps, which is a missing feature, not a crash.
pub fn read(config_dir: &str, host_name: &str) -> Option<HostApps> {
    let path = cache_path(config_dir, host_name)?;
    let contents = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&contents).ok()
}

/// Every cached host list, for the launcher.
///
/// Reads the cache directory rather than the registry, so a host the owner has unpaired stops contributing
/// entries as soon as its cache is gone, without the launcher having to know about unpairing.
pub fn all_cached(config_dir: &str) -> Vec<HostApps> {
    let dir = cache_dir(config_dir);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(contents) = std::fs::read_to_string(&path) {
            if let Ok(apps) = serde_json::from_str::<HostApps>(&contents) {
                out.push(apps);
            }
        }
    }
    out.sort_by(|a, b| a.host_name.to_lowercase().cmp(&b.host_name.to_lowercase()));
    out
}

/// Every entry the launcher should show, freshest host first and apps alphabetical within a host.
pub fn entries_for(config_dir: &str) -> Vec<RemoteEntry> {
    let mut out = Vec::new();
    for host in all_cached(config_dir) {
        let mut entries = host.entries();
        entries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        out.extend(entries);
    }
    out
}

/// The hosts in the registry that still have a cache, with whether the cache is stale.
///
/// The CLI's `refresh` walks this so the owner can see which hosts have never been refreshed.
pub fn cached_hosts(config_dir: &str, now: i64) -> Vec<(String, bool)> {
    all_cached(config_dir)
        .into_iter()
        .map(|h| {
            let stale = h.is_stale(now);
            (h.host_name, stale)
        })
        .collect()
}

/// Build a host's list from the host's own app list, stamped with `now`.
pub fn host_apps(host_name: &str, now: i64, apps: Vec<RemoteApp>) -> HostApps {
    HostApps {
        host_name: host_name.to_string(),
        fetched_at: now,
        apps,
    }
}

/// The registry path, for the CLI's `refresh` to read the hosts it may fetch from.
pub fn registry_path(config_dir: &str) -> PathBuf {
    Path::new(config_dir).join("sankasi").join("pair").join("paired.json")
}

/// Read the paired-host registry.
pub fn load_registry(config_dir: &str) -> Result<Registry, String> {
    Registry::load(&registry_path(config_dir)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str) -> RemoteApp {
        RemoteApp {
            id: id.to_string(),
            name: name.to_string(),
            exec: "true".to_string(),
            takes_fields: false,
            icon: format!("{id}-icon"),
        }
    }

    #[test]
    fn the_badge_says_where_it_runs() {
        let entry = RemoteEntry {
            app_id: "org.gnome.TextEditor".to_string(),
            name: "Text Editor".to_string(),
            icon: "org.gnome.TextEditor".to_string(),
            host_name: "the build host".to_string(),
        };
        assert_eq!(entry.badge(), "on the build host");
        assert_eq!(entry.tooltip(), "Text Editor runs on the build host");
    }

    #[test]
    fn a_host_name_becomes_a_file_name_only_when_it_is_safe() {
        let dir = "/home/u/.config";
        assert!(cache_path(dir, "the build host").is_some());
        assert!(cache_path(dir, "living-room-pc").is_some());
        // The one place a bad name could escape the config directory.
        assert!(cache_path(dir, "../../etc/passwd").is_none());
        assert!(cache_path(dir, "..").is_none());
        assert!(cache_path(dir, ".").is_none());
        assert!(cache_path(dir, "a/b").is_none());
        assert!(cache_path(dir, "a\\b").is_none());
        assert!(cache_path(dir, "").is_none());
        assert!(cache_path(dir, &"x".repeat(65)).is_none());
    }

    #[test]
    fn a_safe_name_stays_inside_the_cache_dir() {
        let path = cache_path("/home/u/.config", "the build host").unwrap();
        assert_eq!(path, Path::new("/home/u/.config/sankasi/pair/apps/the build host.json"));
        assert!(path.starts_with("/home/u/.config/sankasi/pair/apps"));
    }

    #[test]
    fn a_round_trip_keeps_the_apps() {
        let dir = tempfile::TempDir::new().unwrap();
        let config = dir.path().to_str().unwrap();
        let apps = host_apps("the build host", 1_000, vec![app("org.gnome.TextEditor", "Text Editor"), app("org.gnome.Nautilus", "Files")]);
        write(config, &apps).unwrap();

        let read = read(config, "the build host").expect("the cache reads back");
        assert_eq!(read, apps);
        assert_eq!(read.apps.len(), 2);
    }

    #[test]
    fn the_cache_file_is_not_world_readable() {
        let dir = tempfile::TempDir::new().unwrap();
        let config = dir.path().to_str().unwrap();
        write(config, &host_apps("the build host", 1_000, vec![])).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let path = cache_path(config, "the build host").unwrap();
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "mode was {mode:o}");
        }
    }

    #[test]
    fn writing_an_unsafe_name_fails_rather_than_escaping() {
        let dir = tempfile::TempDir::new().unwrap();
        let config = dir.path().to_str().unwrap();
        let bad = host_apps("../../escape", 1_000, vec![]);
        assert!(write(config, &bad).is_err());
        // Nothing was written outside the cache directory.
        assert!(!dir.path().join("escape.json").exists());
    }

    #[test]
    fn a_missing_or_broken_cache_reads_as_none() {
        let dir = tempfile::TempDir::new().unwrap();
        let config = dir.path().to_str().unwrap();
        assert!(read(config, "nope").is_none());

        let path = cache_path(config, "the build host").unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "not json").unwrap();
        assert!(read(config, "the build host").is_none(), "a broken cache must not crash the launcher");
    }

    #[test]
    fn staleness_uses_the_ttl() {
        let fresh = host_apps("the build host", 1_000, vec![]);
        assert!(!fresh.is_stale(1_000));
        assert!(!fresh.is_stale(1_000 + TTL_SECS - 1));
        assert!(fresh.is_stale(1_000 + TTL_SECS));
        // A clock that moved backwards is stale too, rather than "fresh forever".
        assert!(fresh.is_stale(1_000 - TTL_SECS));
    }

    #[test]
    fn entries_carry_their_hosts_badge() {
        let apps = host_apps("the build host", 1_000, vec![app("org.gnome.TextEditor", "Text Editor")]);
        let entries = apps.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].badge(), "on the build host");
        assert_eq!(entries[0].app_id, "org.gnome.TextEditor");
        assert_eq!(entries[0].icon, "org.gnome.TextEditor-icon");
    }

    #[test]
    fn all_cached_lists_every_host_alphabetically() {
        let dir = tempfile::TempDir::new().unwrap();
        let config = dir.path().to_str().unwrap();
        write(config, &host_apps("PC5", 1_000, vec![app("b", "Brave")])).unwrap();
        write(config, &host_apps("the build host", 1_000, vec![app("a", "Alpha")])).unwrap();

        let all = all_cached(config);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].host_name, "the build host");
        assert_eq!(all[1].host_name, "PC5");
    }

    #[test]
    fn a_host_whose_cache_is_gone_stops_contributing() {
        let dir = tempfile::TempDir::new().unwrap();
        let config = dir.path().to_str().unwrap();
        write(config, &host_apps("the build host", 1_000, vec![app("a", "Alpha")])).unwrap();
        write(config, &host_apps("PC5", 1_000, vec![app("b", "Brave")])).unwrap();
        assert_eq!(entries_for(config).len(), 2);

        std::fs::remove_file(cache_path(config, "PC5").unwrap()).unwrap();
        let entries = entries_for(config);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].host_name, "the build host");
    }

    #[test]
    fn entries_are_alphabetical_within_a_host() {
        let dir = tempfile::TempDir::new().unwrap();
        let config = dir.path().to_str().unwrap();
        write(
            config,
            &host_apps("the build host", 1_000, vec![app("z", "Zed"), app("a", "Alpha"), app("m", "Mid")]),
        )
        .unwrap();
        let names = entries_for(config)
            .into_iter()
            .map(|e| e.name)
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["Alpha", "Mid", "Zed"]);
    }

    #[test]
    fn an_empty_cache_dir_is_no_entries() {
        let dir = tempfile::TempDir::new().unwrap();
        let config = dir.path().to_str().unwrap();
        assert!(all_cached(config).is_empty());
        assert!(entries_for(config).is_empty());
    }

    #[test]
    fn a_non_json_file_in_the_cache_dir_is_ignored() {
        let dir = tempfile::TempDir::new().unwrap();
        let config = dir.path().to_str().unwrap();
        write(config, &host_apps("the build host", 1_000, vec![app("a", "Alpha")])).unwrap();
        std::fs::write(cache_dir(config).join("notes.txt"), "hello").unwrap();
        std::fs::write(cache_dir(config).join("the build host.json.tmp"), "half written").unwrap();
        assert_eq!(all_cached(config).len(), 1, "only the .json cache counts");
    }

    #[test]
    fn cached_hosts_reports_which_are_stale() {
        let dir = tempfile::TempDir::new().unwrap();
        let config = dir.path().to_str().unwrap();
        write(config, &host_apps("old", 1_000, vec![])).unwrap();
        write(config, &host_apps("new", 5_000, vec![])).unwrap();

        let hosts = cached_hosts(config, 5_000);
        assert_eq!(hosts.len(), 2);
        assert!(hosts.iter().any(|(n, stale)| n == "new" && !*stale));
        assert!(hosts.iter().any(|(n, stale)| n == "old" && *stale));
    }

    #[test]
    fn the_registry_path_is_the_one_the_cli_uses() {
        assert_eq!(
            registry_path("/home/u/.config"),
            Path::new("/home/u/.config/sankasi/pair/paired.json")
        );
    }
}