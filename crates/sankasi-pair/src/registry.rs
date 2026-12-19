//! BL10090: the paired-host registry a client keeps.
//!
//! Settings > Paired Computers lists these, and unpairing removes one. The file lives under the client's
//! config directory and is written atomically at mode 0600: it holds the host names and the path to the
//! client's key, and a world-readable copy would tell anyone on the machine which machines the owner trusts.

use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Bumped when the on-disk shape changes. A future shape that cannot be read is reported, not guessed at.
pub const VERSION: u32 = 1;

/// One machine this client is paired with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedHost {
    /// The name the owner gave it in Settings ("the build host"). Shown in the launcher badge.
    pub name: String,
    pub user: String,
    pub host: String,
    pub port: u16,
    /// The client's private key for this pairing, as passed to `ssh -i`.
    pub key_path: String,
    /// Unix seconds the pair was made.
    pub paired_at: i64,
    /// Unix seconds of the last successful launch, so Settings can sort by most used.
    pub last_used: Option<i64>,
}

impl PairedHost {
    /// The `user@host` form ssh takes.
    pub fn ssh_target(&self) -> String {
        if self.user.is_empty() {
            self.host.clone()
        } else {
            format!("{}@{}", self.user, self.host)
        }
    }

    /// The badge the row asks for: a small "on <host>" marker so the owner knows where an app runs.
    pub fn badge(&self) -> String {
        format!("on {}", self.name)
    }

    /// A tooltip with more detail than the badge: which machine, and that it is a remote app.
    pub fn tooltip(&self) -> String {
        format!("Running on {} ({})", self.name, self.ssh_target())
    }
}

/// Every host this client is paired with.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Registry {
    pub version: u32,
    pub hosts: Vec<PairedHost>,
}

impl Registry {
    /// An empty registry at the current version.
    pub fn new() -> Self {
        Self {
            version: VERSION,
            hosts: Vec::new(),
        }
    }

    /// Read a registry, or an empty one when the file does not exist yet.
    ///
    /// A file that exists but cannot be parsed is an error, not an empty registry: silently starting fresh
    /// would look to the owner like every pairing had been lost.
    pub fn load(path: &Path) -> std::io::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(contents) => {
                let registry: Registry = serde_json::from_str(&contents)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                if registry.version != VERSION {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        format!("paired hosts file is version {}, this build reads version {VERSION}", registry.version),
                    ));
                }
                Ok(registry)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Registry::new()),
            Err(e) => Err(e),
        }
    }

    /// Write the registry atomically at mode 0600.
    ///
    /// The write goes to a temporary file in the same directory and is renamed over the target, so a crash
    /// mid-write cannot leave a half-written registry that the client then reads as empty.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)?;
        file.write_all(serde_json::to_string_pretty(self).map_err(std::io::Error::other)?.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        set_mode_0600(&tmp)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// The host with this name, if paired.
    pub fn get(&self, name: &str) -> Option<&PairedHost> {
        self.hosts.iter().find(|h| h.name == name)
    }

    /// Pair a host, replacing any existing entry with the same name.
    pub fn add(&mut self, host: PairedHost) {
        self.hosts.retain(|h| h.name != host.name);
        self.hosts.push(host);
        self.hosts.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    }

    /// Unpair a host. Returns whether there was one to remove.
    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.hosts.len();
        self.hosts.retain(|h| h.name != name);
        self.hosts.len() != before
    }

    /// Record that a launch just succeeded.
    pub fn mark_used(&mut self, name: &str, now: i64) {
        if let Some(host) = self.hosts.iter_mut().find(|h| h.name == name) {
            host.last_used = Some(now);
        }
    }

    /// The hosts in the order Settings shows them: most recently used first, then never used, by name.
    pub fn ordered(&self) -> Vec<&PairedHost> {
        let mut hosts = self.hosts.iter().collect::<Vec<_>>();
        hosts.sort_by(|a, b| match (a.last_used, b.last_used) {
            (Some(x), Some(y)) => y.cmp(&x),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        });
        hosts
    }
}

/// Set a file to owner-read-write only.
#[cfg(unix)]
fn set_mode_0600(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
}

/// No-op on other platforms; the registry is only written on the machines this ships to.
#[cfg(not(unix))]
fn set_mode_0600(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn host(name: &str, last_used: Option<i64>) -> PairedHost {
        PairedHost {
            name: name.to_string(),
            user: "ciyora".to_string(),
            host: "10.10.0.85".to_string(),
            port: 22,
            key_path: format!("/home/u/.config/sankasi/pair/{name}-id"),
            paired_at: 1_000,
            last_used,
        }
    }

    #[test]
    fn a_new_registry_is_empty_and_at_the_current_version() {
        let r = Registry::new();
        assert!(r.hosts.is_empty());
        assert_eq!(r.version, VERSION);
    }

    #[test]
    fn loading_a_missing_file_gives_an_empty_registry() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("paired.json");
        let r = Registry::load(&path).unwrap();
        assert!(r.hosts.is_empty());
    }

    #[test]
    fn a_round_trip_keeps_every_host() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("paired.json");
        let mut r = Registry::new();
        r.add(host("the build host", Some(2_000)));
        r.add(host("PC5", None));
        r.save(&path).unwrap();

        let loaded = Registry::load(&path).unwrap();
        assert_eq!(loaded, r);
    }

    #[test]
    fn a_corrupt_file_is_an_error_not_an_empty_registry() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("paired.json");
        std::fs::write(&path, "not json").unwrap();
        let err = Registry::load(&path).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    }

    #[test]
    fn a_future_version_is_refused() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("paired.json");
        std::fs::write(&path, r#"{"version":99,"hosts":[]}"#).unwrap();
        let err = Registry::load(&path).unwrap_err();
        assert!(err.to_string().contains("version 99"), "got {err}");
    }

    #[test]
    fn the_file_is_not_world_readable() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("paired.json");
        let mut r = Registry::new();
        r.add(host("the build host", None));
        r.save(&path).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "mode was {mode:o}");
        // The temporary file must not be left behind.
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn pairing_the_same_name_twice_replaces_the_entry() {
        let mut r = Registry::new();
        let mut h = host("the build host", None);
        r.add(h.clone());
        h.host = "10.0.0.5".to_string();
        r.add(h);
        assert_eq!(r.hosts.len(), 1);
        assert_eq!(r.get("the build host").unwrap().host, "10.0.0.5");
    }

    #[test]
    fn unpairing_reports_whether_there_was_one() {
        let mut r = Registry::new();
        r.add(host("the build host", None));
        assert!(r.remove("the build host"));
        assert!(!r.remove("the build host"));
        assert!(r.hosts.is_empty());
    }

    #[test]
    fn hosts_are_sorted_by_name_when_added() {
        let mut r = Registry::new();
        r.add(host("PC5", None));
        r.add(host("pc1", None));
        r.add(host("TextEditor", None));
        let names = r.hosts.iter().map(|h| h.name.as_str()).collect::<Vec<_>>();
        // Case-insensitive, so pc1 < PC5 < TextEditor.
        assert_eq!(names, vec!["pc1", "PC5", "TextEditor"]);
    }

    #[test]
    fn ordering_puts_the_most_recently_used_first() {
        let mut r = Registry::new();
        r.add(host("old", Some(100)));
        r.add(host("new", Some(900)));
        r.add(host("never", None));
        let names = r.ordered().iter().map(|h| h.name.as_str()).collect::<Vec<_>>();
        assert_eq!(names, vec!["new", "old", "never"]);
    }

    #[test]
    fn mark_used_records_a_launch() {
        let mut r = Registry::new();
        r.add(host("the build host", None));
        assert_eq!(r.get("the build host").unwrap().last_used, None);
        r.mark_used("the build host", 4242);
        assert_eq!(r.get("the build host").unwrap().last_used, Some(4242));
        r.mark_used("nope", 1);
    }

    #[test]
    fn the_ssh_target_and_badge_read_well() {
        let h = host("the build host", None);
        assert_eq!(h.ssh_target(), "ciyora@10.10.0.85");
        assert_eq!(h.badge(), "on the build host");
        assert_eq!(h.tooltip(), "Running on the build host (ciyora@10.10.0.85)");

        let mut no_user = h.clone();
        no_user.user = String::new();
        assert_eq!(no_user.ssh_target(), "10.10.0.85");
    }
}