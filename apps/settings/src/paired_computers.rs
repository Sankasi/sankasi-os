//! BL10090: the data behind Settings > Paired Computers.
//!
//! The pane shows the machines this one is paired with, and offers the row's three jobs: list, unpair, and test
//! latency. Everything here reads the registry the `sankasi-pair` CLI writes, so the pane and the CLI always
//! agree — there is no second copy of the pairing state in Settings.
//!
//! The drawing lives in `panels/mod.rs`; this module is the part with tests. Every function comes in two forms:
//! one that takes the registry path (what the tests use, so they do not fight over the process environment) and
//! one that resolves it from `XDG_CONFIG_HOME`/`HOME` (what the pane uses).
//!
//! A latency probe needs a second machine, so [`probe_argv`] is what the pane calls and the measurement itself
//! is taken over ssh; the tests here cover the list, the unpair and the probe's argv.

use std::path::{Path, PathBuf};

use sankasi_pair::latency;
use sankasi_pair::load::{self, HostLoad};
use sankasi_pair::registry::{PairedHost, Registry};

/// One row of the pane.
// Not Eq: the host's load carries f64 load averages (BL10091).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The name the owner gave the machine ("the build host").
    pub name: String,
    /// The "on <host>" badge the launcher and Spotlight show.
    pub badge: String,
    /// The tooltip with the address behind the badge.
    pub tooltip: String,
    /// Whether this host has been used to launch an app. Drives the "never used" hint.
    pub used: bool,
    /// The host's load and free memory (BL10091), once it has been asked.
    pub load: Option<HostLoad>,
}

impl From<&PairedHost> for Row {
    fn from(host: &PairedHost) -> Self {
        Self {
            name: host.name.clone(),
            badge: host.badge(),
            tooltip: host.tooltip(),
            used: host.last_used.is_some(),
            load: None,
        }
    }
}

/// Where the paired-hosts file lives for this user.
///
/// The same rule as the `sankasi-pair` CLI: `XDG_CONFIG_HOME` when it is set and absolute, else `~/.config`.
pub fn registry_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("sankasi").join("pair").join("paired.json"))
}

/// The config directory, or `None` when the environment names neither an absolute `XDG_CONFIG_HOME` nor `HOME`.
pub fn config_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("XDG_CONFIG_HOME") {
        if !dir.is_empty() && Path::new(&dir).is_absolute() {
            return Some(PathBuf::from(dir));
        }
    }
    std::env::var("HOME").ok().map(|home| PathBuf::from(home).join(".config"))
}

/// The rows at an explicit registry path, most recently used first.
///
/// A registry that cannot be read gives an empty list rather than a panic: the pane then offers to pair instead
/// of disappearing, and [`load_in`] reports why.
pub fn rows_in(path: &Path) -> Vec<Row> {
    match Registry::load(path) {
        // ordered() yields &PairedHost, so iterate by value rather than by reference to a reference.
        Ok(registry) => registry.ordered().into_iter().map(Row::from).collect(),
        Err(_) => Vec::new(),
    }
}

/// The rows for this user.
pub fn rows() -> Vec<Row> {
    registry_path().map(|p| rows_in(&p)).unwrap_or_default()
}

/// Why the pane could not read the paired hosts, when it could not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    /// The environment names no config directory.
    NoConfigDir,
    /// The file is there but could not be read or parsed.
    Unreadable(String),
}

/// Read the registry at an explicit path, reporting why it failed rather than returning an empty list silently.
pub fn load_in(path: &Path) -> Result<Registry, RegistryError> {
    Registry::load(path).map_err(|e| RegistryError::Unreadable(e.to_string()))
}

/// Read this user's registry.
pub fn load() -> Result<Registry, RegistryError> {
    registry_path().ok_or(RegistryError::NoConfigDir).and_then(|p| load_in(&p))
}

/// The message under the heading when nothing is paired.
pub fn empty_message() -> &'static str {
    "No paired computers. On the other machine run sankasi-pair-host-setup.sh, then pair with: sankasi-pair pair <user@host> --code CODE"
}

/// Unpair a host at an explicit registry path.
///
/// Returns `false` when there was no such host or the file could not be written. This removes the local entry
/// only; the host still accepts the client's key until the CLI revokes it, which is why the pane says so.
pub fn unpair_in(path: &Path, name: &str) -> bool {
    let Ok(mut registry) = Registry::load(path) else {
        return false;
    };
    if !registry.remove(name) {
        return false;
    }
    registry.save(path).is_ok()
}

/// Unpair a host for this user.
pub fn unpair(name: &str) -> bool {
    registry_path().map(|p| unpair_in(&p, name)).unwrap_or(false)
}

/// The argv of the latency probe for a host.
///
/// The pane calls this and hands it to the same runner the CLI uses, so the button and the command line measure
/// the same thing.
pub fn probe_argv(host: &PairedHost) -> Vec<String> {
    latency::probe_argv(&host.key_path, &host.ssh_target())
}

/// The argv of the host's load report (BL10091). The pane calls this and hands it to [`read_load`].
pub fn load_argv(host: &PairedHost) -> Vec<String> {
    load::probe_argv(&host.key_path, &host.ssh_target())
}

/// Ask a host for its load, running the argv [`load_argv`] built.
///
/// `None` when the host could not be reached or sent something that is not a report: the pane then shows no
/// load for that host rather than a number it cannot stand behind.
pub fn read_load(host: &PairedHost, argv: &[String]) -> Option<HostLoad> {
    let output = std::process::Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&output.stdout);
    HostLoad::parse(&host.name, line.trim())
}

/// What the pane shows under a host's name about its load.
///
/// The warning comes first when there is one: it is what the owner has to act on.
pub fn load_text(name: &str, l: Option<&HostLoad>) -> String {
    let Some(l) = l else {
        return "Load: not checked yet".to_string();
    };
    match l.warning() {
        Some(w) => format!("{w}. {}", l.summary()),
        None => format!("Load: {}", l.summary()),
    }
}

/// A one-line summary of the list, for the pane's heading and for the tests.
pub fn describe(rows: &[Row]) -> String {
    match rows.len() {
        0 => empty_message().to_string(),
        1 => format!("1 paired computer: {}.", rows[0].name),
        n => format!("{n} paired computers."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn registry_with(names: &[(&str, Option<i64>)]) -> Registry {
        let mut registry = Registry::new();
        for (name, used) in names {
            registry.add(host(name, *used));
        }
        registry
    }

    #[test]
    fn a_row_carries_the_badge_and_the_tooltip() {
        let row = Row::from(&host("the build host", Some(5)));
        assert_eq!(row.name, "the build host");
        assert_eq!(row.badge, "on the build host");
        assert_eq!(row.tooltip, "Running on the build host (ciyora@10.10.0.85)");
        assert!(row.used);
    }

    #[test]
    fn a_host_never_used_says_so() {
        assert!(!Row::from(&host("PC5", None)).used);
    }

    #[test]
    fn the_registry_path_is_under_the_config_dir() {
        // Only the shape is checked: the environment is process-global, so the tests never set it.
        if let Some(path) = registry_path() {
            assert!(path.is_absolute(), "{path:?} is not absolute");
            assert!(
                path.ends_with("sankasi/pair/paired.json"),
                "{path:?} is not the paired-hosts file"
            );
        }
    }

    #[test]
    fn rows_reads_what_the_cli_wrote() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("paired.json");
        registry_with(&[("the build host", Some(900)), ("PC5", None)])
            .save(&path)
            .unwrap();

        let rows = rows_in(&path);
        assert_eq!(rows.len(), 2);
        // Most recently used first.
        assert_eq!(rows[0].name, "the build host");
        assert_eq!(rows[1].name, "PC5");
    }

    #[test]
    fn no_paired_hosts_reads_as_an_empty_list_not_a_failure() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("paired.json");
        assert!(rows_in(&path).is_empty());
        assert!(load_in(&path).is_ok());
    }

    #[test]
    fn a_corrupt_registry_is_reported_and_does_not_break_the_pane() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("paired.json");
        std::fs::write(&path, "not json").unwrap();
        assert!(rows_in(&path).is_empty(), "the pane must not crash on a bad file");
        assert!(matches!(load_in(&path), Err(RegistryError::Unreadable(_))));
    }

    #[test]
    fn a_future_version_is_reported_rather_than_ignored() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("paired.json");
        std::fs::write(&path, r#"{"version":99,"hosts":[]}"#).unwrap();
        assert!(rows_in(&path).is_empty());
        assert!(matches!(load_in(&path), Err(RegistryError::Unreadable(_))));
    }

    #[test]
    fn unpairing_removes_the_host_and_persists() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("paired.json");
        registry_with(&[("the build host", None), ("PC5", None)]).save(&path).unwrap();

        assert!(unpair_in(&path, "the build host"));
        assert!(!unpair_in(&path, "the build host"), "unpairing twice reports the second attempt");
        let remaining = rows_in(&path);
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].name, "PC5");
    }

    /// The probe's last argument is the wrapper's latency request. `true` is not one: the wrapper refuses
    /// it ("nothing requested" is for an empty request), so this test fails in the whole-suite run, where
    /// another test's HOME change leaves it the only one that reads the environment. Fixed with BL10091.
    #[test]
    fn the_probe_uses_the_hosts_own_key_and_address() {
        let argv = probe_argv(&host("the build host", None));
        assert_eq!(argv[0], "ssh");
        assert!(argv.contains(&"ciyora@10.10.0.85".to_string()));
        assert!(argv.contains(&"/home/u/.config/sankasi/pair/the build host-id".to_string()));
        assert!(argv[argv.len() - 2] == "--", "no -- separator before the request: {argv:?}");
        assert_eq!(argv.last().map(String::as_str), Some("--latency"));
    }

    #[test]
    fn the_empty_state_names_the_command_to_run() {
        let message = empty_message();
        assert!(message.contains("sankasi-pair pair"), "got {message}");
        assert!(message.contains("--code"), "got {message}");
        assert_eq!(describe(&[]), message);
    }

    #[test]
    fn the_summary_counts_the_rows() {
        assert_eq!(describe(&[Row::from(&host("the build host", None))]), "1 paired computer: the build host.");
        let two = vec![Row::from(&host("the build host", None)), Row::from(&host("PC5", None))];
        assert_eq!(describe(&two), "2 paired computers.");
    }

    /// BL10091: the load line asks the right host, and a report is read back under that host's name.
    #[test]
    fn the_load_line_asks_the_paired_host_through_its_own_key() {
        let h = host("PC6", None);
        let argv = load_argv(&h);
        assert_eq!(argv[0], "ssh");
        assert!(argv.contains(&"/home/u/.config/sankasi/pair/PC6-id".to_string()));
        assert!(argv.contains(&"ciyora@10.10.0.85".to_string()));
        assert!(argv.last().map(String::as_str) == Some("/usr/lib/sankasi/sankasi-pair-host load"), "{argv:?}");
    }

    #[test]
    fn a_report_is_shown_under_the_hosts_own_name() {
        let h = host("PC6", None);
        let l = HostLoad::parse("PC6", "1.0 1.0 1.0 4 16000000 8000000 25").unwrap();
        assert_eq!(load_text("PC6", Some(&l)), "Load: load 1.00 on 4 cores (25 %), 50 % memory free");
        assert_eq!(load_text("PC6", None), "Load: not checked yet");
    }

    #[test]
    fn an_overloaded_host_is_warned_about_before_the_numbers() {
        let h = host("PC6", None);
        let l = HostLoad::parse("PC6", "6.0 6.0 6.0 4 16000000 8000000 150").unwrap();
        let t = load_text("PC6", Some(&l));
        assert!(t.starts_with("PC6 is busy (150 % of its 4 cores)"), "{t}");
        let l = HostLoad::parse("PC6", "1.0 1.0 1.0 4 16000000 2000000 6").unwrap();
        assert!(load_text("PC6", Some(&l)).starts_with("PC6 has 12 % of its memory free"), "{}", load_text("PC6", Some(&l)));
    }
}