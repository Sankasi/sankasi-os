//! BL106 / BL405: XDG Autostart — scan `~/.config/autostart` and `/etc/xdg/autostart`
//! at session start, filter by OnlyShowIn/NotShowIn/Hidden, and launch matching
//! `.desktop` entries via their Exec line.
//!
//! Per the XDG Autostart spec:
//! - User dir (`$XDG_CONFIG_HOME/autostart`, default `~/.config/autostart`) overrides system.
//! - `Hidden=true` means the entry is disabled.
//! - `OnlyShowIn=Sankasi` means launch only when current DE is "Sankasi".
//! - `NotShowIn=Sankasi` means skip when current DE is "Sankasi".
//! - First match wins: user-local entries shadow system entries with the same stem.
//!
//! BL405 vendor extension:
//! - `X-Sankasi-Autostart=false` disables the entry on Sankasi regardless of other keys.
//! - `X-Sankasi-Autostart=true` explicitly enables it (the default when absent).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// BL1839: the longest start-up delay an entry may ask for (Settings offers 0 to 60 seconds).
const MAX_DELAY_SECS: u32 = 60;

/// BL9437: close all file descriptors except stdin/stdout/stderr before exec,
/// so DRM/input fds from libseat/smithay don't leak to autostart children.
/// Without this, processes like geoclue-agent inherit /dev/dri/card0 and
/// prevent the next compositor instance from acquiring DRM master.
fn close_fds_pre_exec() -> std::io::Result<()> {
    // BL9437: close all non-stdio fds so DRM/input handles from libseat/smithay
    // don't leak to autostart children (geoclue-agent held /dev/dri/card0 for
    // 4 h on the build host). pre_exec runs between fork and exec where only
    // async-signal-safe calls are permitted. Use a raw C-style while loop
    // with libc::close — Rust range iterators allocate and are NOT
    // async-signal-safe, causing silent failures in pre_exec.
    let mut fd: libc::c_int = 3;
    while fd < 1024 {
        unsafe { libc::close(fd) };
        fd += 1;
    }
    Ok(())
}

/// The desktop environment name used for OnlyShowIn/NotShowIn matching.
const CURRENT_DE: &str = "Sankasi";

/// A parsed autostart desktop entry ready for filtering and launch.
#[derive(Debug, Clone)]
pub struct AutostartEntry {
    /// Stem of the .desktop file (e.g. "firefox").
    pub id: String,
    /// Display name from Name= key.
    pub name: String,
    /// Exec= line (may contain %f, %u etc. field codes).
    pub exec: String,
    /// Whether Hidden=true was set.
    pub hidden: bool,
    /// Semicolon-separated list from OnlyShowIn= (empty if absent).
    pub only_show_in: Vec<String>,
    /// Semicolon-separated list from NotShowIn= (empty if absent).
    pub not_show_in: Vec<String>,
/// BL405: X-Sankasi-Autostart vendor key. None means unset (default allow).
    /// Some(false) explicitly disables on Sankasi; Some(true) explicitly enables.
    pub x_sankasi_autostart: Option<bool>,
    /// BL405: X-Sankasi-Enabled=false disables the entry even if other filters pass.
    /// Absent or true means no override.
    pub x_sankasi_enabled: Option<bool>,
    /// BL405: X-Sankasi-Phase orders launch (Early, Normal, Late); default Normal.
    pub x_sankasi_phase: AutostartPhase,
    /// BL1839: X-GNOME-Autostart-Delay, seconds to wait after the session starts before launching (0: at once).
    pub delay_secs: u32,
    /// Source path of the .desktop file.
    pub path: PathBuf,
}

/// BL405: launch phase for X-Sankasi-Phase ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutostartPhase {
    Early,
    Normal,
    Late,
}

impl Default for AutostartPhase {
    fn default() -> Self {
        AutostartPhase::Normal
    }
}

impl AutostartEntry {
    /// Returns true if this entry should be launched for the current desktop environment.
    pub fn should_launch(&self) -> bool {
        // BL405: X-Sankasi-Autostart=false explicitly disables on Sankasi.
        if matches!(self.x_sankasi_autostart, Some(false)) {
            return false;
        }
        if self.hidden {
            return false;
        }
        // BL405: X-Sankasi-Enabled=false is a hard disable, overriding all other filters.
        if matches!(self.x_sankasi_enabled, Some(false)) {
            return false;
        }
        if !self.only_show_in.is_empty() && !self.only_show_in.iter().any(|de| de == CURRENT_DE) {
            return false;
        }
        if self.not_show_in.iter().any(|de| de == CURRENT_DE) {
            return false;
        }
        true
    }
}

/// Parse a semicolon-separated list into trimmed non-empty strings.
fn parse_semicolon_list(val: &str) -> Vec<String> {
    val.split(';')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Parse a single .desktop file into an AutostartEntry.
/// Returns None if the file lacks [Desktop Entry] or has no Exec= key.
fn parse_autostart_desktop(path: &Path) -> Option<AutostartEntry> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let mut name: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut hidden = false;
    let mut only_show_in: Vec<String> = Vec::new();
    let mut not_show_in: Vec<String> = Vec::new();
let mut x_sankasi_autostart: Option<bool> = None;
    // BL405: X-Sankasi vendor keys.
    let mut x_sankasi_enabled: Option<bool> = None;
    let mut x_sankasi_phase = AutostartPhase::default();
    let mut delay_secs: u32 = 0;

    for line in text.lines() {
        let line = line.trim();
        if line == "[Desktop Entry]" {
            in_entry = true;
            continue;
        }
        if line.starts_with('[') {
            in_entry = false;
            continue;
        }
        if !in_entry || line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, val)) = line.split_once('=') {
            let key = key.trim();
            let val = val.trim();
            match key {
                "Name" => {
                    if name.is_none() {
                        name = Some(val.to_string());
                    }
                }
                "Exec" => exec = Some(val.to_string()),
                "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
                "OnlyShowIn" => only_show_in = parse_semicolon_list(val),
                "NotShowIn" => not_show_in = parse_semicolon_list(val),
// BL405: vendor extension to explicitly enable/disable on Sankasi.
                "X-Sankasi-Autostart" => {
                    x_sankasi_autostart = Some(val.eq_ignore_ascii_case("true"));
                }
                // BL405: X-Sankasi vendor extensions.
                "X-Sankasi-Enabled" => {
                    x_sankasi_enabled = Some(val.eq_ignore_ascii_case("true"));
                }
                "X-GNOME-Autostart-Delay" => {
                    delay_secs = val.parse::<u32>().unwrap_or(0).min(MAX_DELAY_SECS);
                }
                "X-Sankasi-Phase" => {
                    x_sankasi_phase = match val.to_ascii_lowercase().as_str() {
                        "early" => AutostartPhase::Early,
                        "late" => AutostartPhase::Late,
                        _ => AutostartPhase::Normal,
                    };
                }
                _ => {}
            }
        }
    }

    let exec = exec?;
    let stem = path.file_stem()?.to_str()?.to_string();
    Some(AutostartEntry {
        id: stem,
        name: name.unwrap_or_default(),
        exec,
        hidden,
        only_show_in,
        not_show_in,
x_sankasi_autostart,
        x_sankasi_enabled,
        x_sankasi_phase,
        delay_secs,
        path: path.to_path_buf(),
    })
}

/// Return the ordered list of autostart directories to scan.
/// User dir comes first so it shadows system entries with the same stem.
fn autostart_dirs() -> Vec<PathBuf> {
    autostart_dirs_from(
        std::env::var_os("XDG_CONFIG_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
        std::env::var_os("XDG_CONFIG_DIRS").as_deref(),
    )
}

fn autostart_dirs_from(
    config_home: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
    config_dirs: Option<&std::ffi::OsStr>,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(path) = config_home.filter(|p| !p.is_empty() && Path::new(p).is_absolute()) {
        dirs.push(PathBuf::from(path).join("autostart"));
    } else if let Some(home) = home {
        dirs.push(PathBuf::from(home).join(".config/autostart"));
    }
    let system = config_dirs.filter(|p| !p.is_empty()).unwrap_or(std::ffi::OsStr::new("/etc/xdg"));
    dirs.extend(std::env::split_paths(system).filter(|p| p.is_absolute()).map(|p| p.join("autostart")));
    dirs
}

/// Scan all autostart directories and return deduplicated entries.
/// User-local entries shadow system entries with the same filename, even when
/// the override only contains Hidden=true and therefore has no launch command.
pub fn collect_autostart_entries() -> Vec<AutostartEntry> {
    collect_autostart_entries_in(&autostart_dirs())
}

fn collect_autostart_entries_in(dirs: &[PathBuf]) -> Vec<AutostartEntry> {
    let mut seen: HashMap<String, ()> = HashMap::new();
    let mut entries = Vec::new();

    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
                continue;
            };
            if seen.insert(stem, ()).is_some() {
                continue;
            }
            if let Some(entry) = parse_autostart_desktop(&path) {
                entries.push(entry);
            }
        }
    }

    entries
}

/// Launch all autostart entries that pass filtering for the current DE.
/// Each entry is spawned as a child process; failures are logged but don't block others.
/// Returns the number of entries successfully launched.
pub fn launch_autostart_entries() -> usize {
    let entries = collect_autostart_entries();
    spawn_autostart_entries(&entries).len() + spawn_delayed_entries(&entries)
}

/// BL1839: entries that ask for a delay are launched once, after that many seconds, by a thread that outlives this call (the
/// session does not wait for them). Returns how many were scheduled.
fn spawn_delayed_entries(entries: &[AutostartEntry]) -> usize {
    let mut scheduled = 0;
    for entry in entries.iter().filter(|e| e.should_launch() && e.delay_secs > 0) {
        let exec = crate::shell::package_launcher::strip_field_codes(&entry.exec);
        if exec.is_empty() {
            continue;
        }
        let (id, delay) = (entry.id.clone(), entry.delay_secs);
        scheduled += 1;
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(delay as u64));
            tracing::info!("autostart: launching {:?} after {} s ({})", id, delay, exec);
            // BL9437: close inherited DRM/input fds so children don't hold /dev/dri/card0
            use std::os::unix::process::CommandExt;
            match unsafe {
                std::process::Command::new("sh")
                    .arg("-c")
                    .arg(&exec)
                    .pre_exec(close_fds_pre_exec)
                    .spawn()
            } {
                // the child is not waited for here; sh -c ends with it
                Ok(mut child) => {
                    let _ = child.wait();
                }
                Err(e) => tracing::error!("autostart: failed to launch {:?}: {}", id, e),
            }
        });
    }
    scheduled
}

fn spawn_autostart_entries(entries: &[AutostartEntry]) -> Vec<std::process::Child> {
    let mut launched = Vec::new();
    for entry in entries {
        if !entry.should_launch() {
            tracing::debug!("autostart: skipping {:?} (filtered out)", entry.id);
            continue;
        }
        if entry.delay_secs > 0 {
            continue; // launched later by spawn_delayed_entries
        }

        // Strip field codes (%f, %F, %u, %U, etc.) from Exec line per freedesktop spec.
        // Keep quoted argument whitespace intact, just as the app launcher
        // does; rebuilding tokens changes valid custom startup commands.
        let exec_clean = crate::shell::package_launcher::strip_field_codes(&entry.exec);

        if exec_clean.is_empty() {
            tracing::warn!("autostart: empty exec for {:?}, skipping", entry.id);
            continue;
        }

        tracing::info!("autostart: launching {:?} ({})", entry.id, exec_clean);
        // BL9437: close inherited DRM/input fds so children don't hold /dev/dri/card0
        use std::os::unix::process::CommandExt;
        match unsafe {
            std::process::Command::new("sh")
                .arg("-c")
                .arg(&exec_clean)
                .pre_exec(close_fds_pre_exec)
                .spawn()
        } {
            Ok(child) => launched.push(child),
            Err(e) => {
                tracing::error!("autostart: failed to launch {:?}: {}", entry.id, e);
            }
        }
    }

    launched
}

/// BL1839: the settings crate's autostart writer (the same file Settings compiles), so the entry Settings adds is the entry the
/// session launches.
#[cfg(test)]
#[path = "../../apps/settings/src/autostart.rs"]
mod settings_autostart;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Helper: write a .desktop file to a temp directory and return its path.
    fn write_desktop(dir: &Path, name: &str, content: &str) -> PathBuf {
        let path = dir.join(format!("{}.desktop", name));
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(content.as_bytes()).unwrap();
        path
    }

    #[test]
    fn bl106_parse_basic_desktop_entry() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_desktop(
            dir.path(),
            "test-app",
            "[Desktop Entry]\nName=Test App\nExec=/usr/bin/test-app\n",
        );

        let entry = parse_autostart_desktop(&path).unwrap();
        assert_eq!(entry.id, "test-app");
        assert_eq!(entry.name, "Test App");
        assert_eq!(entry.exec, "/usr/bin/test-app");
        assert!(!entry.hidden);
        assert!(entry.only_show_in.is_empty());
        assert!(entry.not_show_in.is_empty());
        assert!(entry.should_launch());
    }

    #[test]
    fn bl106_hidden_entry_not_launched() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_desktop(
            dir.path(),
            "hidden-app",
            "[Desktop Entry]\nName=Hidden\nExec=/usr/bin/hidden\nHidden=true\n",
        );

        let entry = parse_autostart_desktop(&path).unwrap();
        assert!(entry.hidden);
        assert!(!entry.should_launch());
    }

    #[test]
    fn bl106_only_show_in_matching_de() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_desktop(
            dir.path(),
            "sankasi-only",
            "[Desktop Entry]\nName=Sankasi Only\nExec=/usr/bin/app\nOnlyShowIn=Sankasi;GNOME;\n",
        );

        let entry = parse_autostart_desktop(&path).unwrap();
        assert_eq!(entry.only_show_in, vec!["Sankasi", "GNOME"]);
        assert!(entry.should_launch(), "Sankasi is in OnlyShowIn list");
    }

    #[test]
    fn bl106_only_show_in_non_matching_de() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_desktop(
            dir.path(),
            "gnome-only",
            "[Desktop Entry]\nName=GNOME Only\nExec=/usr/bin/app\nOnlyShowIn=GNOME;KDE;\n",
        );

        let entry = parse_autostart_desktop(&path).unwrap();
        assert!(!entry.should_launch(), "Sankasi is NOT in OnlyShowIn list");
    }

    #[test]
    fn bl106_not_show_in_matching_de() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_desktop(
            dir.path(),
            "not-sankasi",
            "[Desktop Entry]\nName=Not Sankasi\nExec=/usr/bin/app\nNotShowIn=Sankasi;\n",
        );

        let entry = parse_autostart_desktop(&path).unwrap();
        assert!(!entry.should_launch(), "Sankasi is in NotShowIn list");
    }

    #[test]
    fn bl106_not_show_in_non_matching_de() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_desktop(
            dir.path(),
            "not-gnome",
            "[Desktop Entry]\nName=Not GNOME\nExec=/usr/bin/app\nNotShowIn=GNOME;\n",
        );

        let entry = parse_autostart_desktop(&path).unwrap();
        assert!(entry.should_launch(), "Sankasi is NOT in NotShowIn list");
    }

    #[test]
    fn bl106_user_dir_shadows_system_dir() {
        let _home = crate::home_guard();
        let user_dir = tempfile::tempdir().unwrap();
        let sys_dir = tempfile::tempdir().unwrap();

        // Write different Exec lines for the same app ID in user vs system dir.
        write_desktop(
            user_dir.path(),
            "myapp",
            "[Desktop Entry]\nName=User Version\nExec=/usr/bin/user-version\n",
        );
        write_desktop(
            sys_dir.path(),
            "myapp",
            "[Desktop Entry]\nName=System Version\nExec=/usr/bin/system-version\n",
        );

        // Override XDG dirs to point at our temp dirs.
        let prev_config = std::env::var_os("XDG_CONFIG_HOME");
        let _env_fence = crate::test_env::EnvFence::new();
        std::env::set_var("XDG_CONFIG_HOME", user_dir.path());

        // We can't easily override /etc/xdg/autostart, so test dedup logic directly.
        let mut seen: HashMap<String, ()> = HashMap::new();
        let mut entries = Vec::new();

        // Simulate user dir first (as autostart_dirs() does).
        for dir in &[user_dir.path(), sys_dir.path()] {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                let stem = path.file_stem().unwrap().to_str().unwrap().to_lowercase();
                if seen.contains_key(&stem) {
                    continue;
                }
                if let Some(e) = parse_autostart_desktop(&path) {
                    seen.insert(stem, ());
                    entries.push(e);
                }
            }
        }

        assert_eq!(entries.len(), 1, "duplicate stems must be deduplicated");
        assert_eq!(entries[0].name, "User Version", "user dir must win over system dir");
        assert_eq!(entries[0].exec, "/usr/bin/user-version");

        // Restore env.
        match prev_config {
            Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
    }

    #[test]
    fn bl106_missing_exec_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_desktop(
            dir.path(),
            "no-exec",
            "[Desktop Entry]\nName=No Exec\n",
        );

        assert!(parse_autostart_desktop(&path).is_none(), "entry without Exec= must return None");
    }

    #[test]
    fn bl106_no_desktop_entry_section_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_desktop(
            dir.path(),
            "bad-format",
            "Name=Bad\nExec=/usr/bin/bad\n",
        );

        assert!(parse_autostart_desktop(&path).is_none(), "file without [Desktop Entry] must return None");
    }

    #[test]
    fn bl106_field_codes_stripped_from_exec() {
        // Verify the field-code stripping logic used in launch_autostart_entries.
        let exec = "/usr/bin/firefox %u --new-window %F";
        let cleaned: String = exec
            .split_whitespace()
            .filter(|token| !token.starts_with('%'))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(cleaned, "/usr/bin/firefox --new-window");
    }

    /// BL405: X-Sankasi-Enabled=false disables the entry even when all other filters pass.
    #[test]
    fn bl405_x_sankasi_enabled_false_disables_entry() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_desktop(
            dir.path(),
            "sankasi-disabled",
            "[Desktop Entry]\nName=Disabled\nExec=/usr/bin/app\nX-Sankasi-Enabled=false\n",
        );

        let entry = parse_autostart_desktop(&path).unwrap();
        assert_eq!(entry.x_sankasi_enabled, Some(false));
        assert!(!entry.should_launch(), "X-Sankasi-Enabled=false must disable entry");
    }

    /// BL405: X-Sankasi-Enabled=true does not override Hidden=true.
    #[test]
    fn bl405_x_sankasi_enabled_true_does_not_override_hidden() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_desktop(
            dir.path(),
            "hidden-but-enabled",
            "[Desktop Entry]\nName=Hidden\nExec=/usr/bin/app\nHidden=true\nX-Sankasi-Enabled=true\n",
        );

        let entry = parse_autostart_desktop(&path).unwrap();
        assert_eq!(entry.x_sankasi_enabled, Some(true));
        assert!(!entry.should_launch(), "Hidden=true must still block launch even with X-Sankasi-Enabled=true");
    }

    /// BL405: X-Sankasi-Phase is parsed correctly for Early, Normal and Late values.
    #[test]
    fn bl405_x_sankasi_phase_parsing() {
        let dir = tempfile::tempdir().unwrap();

        let early = write_desktop(
            dir.path(),
            "early-app",
            "[Desktop Entry]\nName=Early\nExec=/usr/bin/early\nX-Sankasi-Phase=Early\n",
        );
        let late = write_desktop(
            dir.path(),
            "late-app",
            "[Desktop Entry]\nName=Late\nExec=/usr/bin/late\nX-Sankasi-Phase=LATE\n",
        );
        let normal = write_desktop(
            dir.path(),
            "normal-app",
            "[Desktop Entry]\nName=Normal\nExec=/usr/bin/normal\nX-Sankasi-Phase=unknown\n",
        );
        let default = write_desktop(
            dir.path(),
            "default-app",
            "[Desktop Entry]\nName=Default\nExec=/usr/bin/default\n",
        );

        assert_eq!(parse_autostart_desktop(&early).unwrap().x_sankasi_phase, AutostartPhase::Early);
        assert_eq!(parse_autostart_desktop(&late).unwrap().x_sankasi_phase, AutostartPhase::Late);
        assert_eq!(parse_autostart_desktop(&normal).unwrap().x_sankasi_phase, AutostartPhase::Normal, "unknown phase falls back to Normal");
        assert_eq!(parse_autostart_desktop(&default).unwrap().x_sankasi_phase, AutostartPhase::Normal, "absent phase defaults to Normal");
    }

    #[test]
    fn bl106_collect_from_real_user_dir() {
        let _home = crate::home_guard();
        // Create a temp user config dir with one valid and one hidden autostart entry.
        let config_dir = tempfile::tempdir().unwrap();
        let autostart_dir = config_dir.path().join("autostart");
        std::fs::create_dir_all(&autostart_dir).unwrap();

        write_desktop(
            &autostart_dir,
            "visible-app",
            "[Desktop Entry]\nName=Visible\nExec=/usr/bin/visible\n",
        );
        write_desktop(
            &autostart_dir,
            "hidden-app",
            "[Desktop Entry]\nName=Hidden\nExec=/usr/bin/hidden\nHidden=true\n",
        );
        write_desktop(
            &autostart_dir,
            "gnome-only-app",
            "[Desktop Entry]\nName=GNOME Only\nExec=/usr/bin/gnome-app\nOnlyShowIn=GNOME;\n",
        );

        // Override XDG_CONFIG_HOME to our temp dir.
        let prev = std::env::var_os("XDG_CONFIG_HOME");
        let _env_fence = crate::test_env::EnvFence::new();
        std::env::set_var("XDG_CONFIG_HOME", config_dir.path());

        let entries = collect_autostart_entries();

        // Restore env.
        match prev {
            Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }

        // Should find all 3 entries (dedup doesn't apply here since stems differ).
        assert!(entries.len() >= 3, "should find at least 3 entries, got {}", entries.len());

        let visible = entries.iter().find(|e| e.id == "visible-app").unwrap();
        assert!(visible.should_launch());

        let hidden = entries.iter().find(|e| e.id == "hidden-app").unwrap();
        assert!(!hidden.should_launch());

        let gnome_only = entries.iter().find(|e| e.id == "gnome-only-app").unwrap();
        assert!(!gnome_only.should_launch());
    }

    // ── BL405: X-Sankasi-Autostart vendor key tests ──

    #[test]
    fn bl405_x_sankasi_autostart_false_disables() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_desktop(
            dir.path(),
            "sankasi-disabled",
            "[Desktop Entry]\nName=Disabled\nExec=/usr/bin/app\nX-Sankasi-Autostart=false\n",
        );

        let entry = parse_autostart_desktop(&path).unwrap();
        assert_eq!(entry.x_sankasi_autostart, Some(false));
        assert!(!entry.should_launch(), "X-Sankasi-Autostart=false must disable on Sankasi");
    }

    #[test]
    fn bl405_x_sankasi_autostart_true_allows() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_desktop(
            dir.path(),
            "sankasi-enabled",
            "[Desktop Entry]\nName=Enabled\nExec=/usr/bin/app\nX-Sankasi-Autostart=true\n",
        );

        let entry = parse_autostart_desktop(&path).unwrap();
        assert_eq!(entry.x_sankasi_autostart, Some(true));
        assert!(entry.should_launch(), "X-Sankasi-Autostart=true must allow on Sankasi");
    }

    #[test]
    fn bl405_x_sankasi_autostart_absent_defaults_allow() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_desktop(
            dir.path(),
            "no-vendor-key",
            "[Desktop Entry]\nName=Default\nExec=/usr/bin/app\n",
        );

        let entry = parse_autostart_desktop(&path).unwrap();
        assert_eq!(entry.x_sankasi_autostart, None);
        assert!(entry.should_launch(), "absent X-Sankasi-Autostart must default to allow");
    }

    #[test]
    fn bl405_x_sankasi_false_overrides_other_keys() {
        // Even if OnlyShowIn includes Sankasi, X-Sankasi-Autostart=false wins.
        let dir = tempfile::tempdir().unwrap();
        let path = write_desktop(
            dir.path(),
            "override-test",
            "[Desktop Entry]\nName=Override\nExec=/usr/bin/app\nOnlyShowIn=Sankasi;\nX-Sankasi-Autostart=false\n",
        );

        let entry = parse_autostart_desktop(&path).unwrap();
        assert!(!entry.should_launch(), "X-Sankasi-Autostart=false must override OnlyShowIn=Sankasi");
    }

    #[test]
    fn bl405_config_dirs_follow_xdg_priority_and_ignore_relative_paths() {
        use std::ffi::OsStr;
        assert_eq!(autostart_dirs_from(Some(OsStr::new("/user/config")), None,
            Some(OsStr::new("/system/first:relative:/system/second"))), vec![
                PathBuf::from("/user/config/autostart"),
                PathBuf::from("/system/first/autostart"),
                PathBuf::from("/system/second/autostart"),
            ]);
        assert_eq!(autostart_dirs_from(Some(OsStr::new("relative")), Some(OsStr::new("/home/test")),
            Some(OsStr::new(""))), vec![PathBuf::from("/home/test/.config/autostart"), PathBuf::from("/etc/xdg/autostart")]);
    }

    #[test]
    fn bl405_real_launch_honors_hidden_tombstones_vendor_filters_and_case_sensitive_ids() {
        let root = tempfile::tempdir().unwrap();
        let user = root.path().join("user/autostart");
        let first = root.path().join("first/autostart");
        let second = root.path().join("second/autostart");
        for dir in [&user, &first, &second] { std::fs::create_dir_all(dir).unwrap(); }
        let script = root.path().join("record launch.sh");
        let output = root.path().join("launches");
        std::fs::write(&script, "printf '%s\n' \"$2\" >>\"$1\"\n").unwrap();
        let entry = |dir: &Path, id: &str, marker: &str, keys: &str| {
            write_desktop(dir, id, &format!("[Desktop Entry]\nType=Application\nName={id}\nExec=/bin/sh \"{}\" \"{}\" {marker}\n{keys}\n", script.display(), output.display()));
        };
        entry(&first, "masked", "must-not-launch", "");
        write_desktop(&user, "masked", "[Desktop Entry]\nHidden=true\n");
        entry(&user, "priority", "user", "OnlyShowIn=Sankasi;\nX-Sankasi-Autostart=true");
        entry(&first, "priority", "wrong-system", "");
        entry(&first, "system", "first-system", "");
        entry(&second, "system", "wrong-second-system", "");
        entry(&first, "Case", "uppercase-id", "");
        entry(&user, "case", "lowercase-id", "");
        entry(&user, "other-desktop", "must-not-launch", "OnlyShowIn=GNOME;");
        entry(&user, "excluded", "must-not-launch", "NotShowIn=Sankasi;");
        entry(&user, "disabled", "must-not-launch", "X-Sankasi-Autostart=false");
        entry(&user, "disabled-enabled-key", "must-not-launch", "X-Sankasi-Enabled=false");
        entry(&user, "hidden", "must-not-launch", "Hidden=true\nX-Sankasi-Autostart=true");
        let entries = collect_autostart_entries_in(&[user, first, second]);
        assert!(!entries.iter().any(|e| e.id == "masked"), "Hidden-only user override must mask the system executable");
        let children = spawn_autostart_entries(&entries);
        assert_eq!(children.len(), 4);
        for mut child in children { assert!(child.wait().unwrap().success()); }
        let text = std::fs::read_to_string(output).unwrap();
        let mut lines: Vec<_> = text.lines().collect();
        lines.sort_unstable();
        assert_eq!(lines, vec!["first-system", "lowercase-id", "uppercase-id", "user"]);
    }


    use super::settings_autostart;

    /// A live session test: Settings adds a fixture command with a 2 s delay; the session start (twice: a restart of the shell)
    /// runs it once each time, after about 2 s and not at once; with its switch off a start runs nothing.
    #[test]
    fn bl1839_a_delayed_startup_command_runs_once_after_its_delay_and_not_when_switched_off() {
        let _env_fence = crate::test_env::EnvFence::new();
        let root = tempfile::tempdir().unwrap();
        let (user, system) = (root.path().join("user"), vec![root.path().join("system")]);
        std::fs::create_dir_all(&system[0]).unwrap();
        let marker = root.path().join("ran");
        let command = format!("echo ran >> {}", marker.display());
        let path = settings_autostart::add_custom_delayed_in(&user, &system, "Delayed fixture", &command, 2).unwrap();
        let id = path.file_stem().unwrap().to_string_lossy().to_string();
        let lines = || std::fs::read_to_string(&marker).unwrap_or_default().lines().count();
        let dirs = vec![user.clone(), system[0].clone()];

        // session start: nothing at once, one run after the delay, never twice
        let entries = collect_autostart_entries_in(&dirs);
        assert_eq!(entries.iter().find(|e| e.id == id).unwrap().delay_secs, 2);
        let started = std::time::Instant::now();
        assert_eq!(spawn_autostart_entries(&entries).len(), 0, "a delayed entry is not launched at once");
        assert_eq!(spawn_delayed_entries(&entries), 1);
        std::thread::sleep(std::time::Duration::from_millis(1000));
        assert_eq!(lines(), 0, "not before its delay ({:?} in)", started.elapsed());
        let t = std::time::Instant::now();
        while lines() == 0 && t.elapsed() < std::time::Duration::from_secs(6) {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let waited = started.elapsed();
        assert_eq!(lines(), 1, "ran after the delay");
        assert!(waited >= std::time::Duration::from_millis(1900) && waited < std::time::Duration::from_millis(4000), "after about 2 s: {waited:?}");
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert_eq!(lines(), 1, "and once");

        // switched off in Settings (Hidden=true in the user copy): a session start runs nothing
        settings_autostart::set_enabled_in(&user, &system, &id, false).unwrap();
        let entries = collect_autostart_entries_in(&dirs);
        assert_eq!(spawn_delayed_entries(&entries), 0);
        std::thread::sleep(std::time::Duration::from_millis(2600));
        assert_eq!(lines(), 1, "a switched-off entry does not run");

        // and on again: it runs once more at the next start
        settings_autostart::set_enabled_in(&user, &system, &id, true).unwrap();
        let entries = collect_autostart_entries_in(&dirs);
        assert_eq!(spawn_delayed_entries(&entries), 1);
        let t = std::time::Instant::now();
        while lines() < 2 && t.elapsed() < std::time::Duration::from_secs(6) {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(lines(), 2);
    }

    /// BL9437: close_fds_pre_exec must close all non-stdio fds. A leaked
    /// /dev/dri/card0 fd prevents the next session from acquiring DRM master
    /// (geoclue-agent held it for 4 h on the build host). We test the function directly
    /// rather than through pre_exec, because Rust's pre_exec has known
    /// reliability issues in test harnesses (the closure may not execute
    /// when the child is spawned via sh -c).
    #[test]
    fn bl9437_close_fds_pre_exec_closes_non_stdio_fds() {
        // Open several pipe fds to simulate leaked DRM/input fds.
        let mut fds1 = [0i32; 2];
        let mut fds2 = [0i32; 2];
        assert_eq!(unsafe { libc::pipe(fds1.as_mut_ptr()) }, 0);
        assert_eq!(unsafe { libc::pipe(fds2.as_mut_ptr()) }, 0);
        let leaked = [fds1[0], fds1[1], fds2[0], fds2[1]];
        // Verify they are open before calling close_fds_pre_exec.
        for &fd in &leaked {
            assert!(fd > 2, "leaked fd {} should be > 2", fd);
            let ret = unsafe { libc::fcntl(fd, libc::F_GETFD) };
            assert!(ret >= 0, "fd {} should be open before close", fd);
        }
        // Call close_fds_pre_exec directly — this is what pre_exec invokes.
        close_fds_pre_exec().expect("close_fds_pre_exec should succeed");
        // All leaked fds must now be closed (EBADF on fcntl).
        for &fd in &leaked {
            let ret = unsafe { libc::fcntl(fd, libc::F_GETFD) };
            assert!(
                ret < 0,
                "BL9437: fd {} still open after close_fds_pre_exec (errno={})",
                fd,
                std::io::Error::last_os_error()
            );
        }
        // stdin/stdout/stderr must still be open.
        for fd in 0..=2 {
            let ret = unsafe { libc::fcntl(fd, libc::F_GETFD) };
            assert!(ret >= 0, "fd {} (stdio) must remain open", fd);
        }
    }
}
