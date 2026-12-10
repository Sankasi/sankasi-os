//! BL101: Installed applications list with size from dpkg and PackageKit uninstall.
//!
//! Lists installed .desktop entries enriched with installed size from dpkg-query.
//! Supports uninstall via a PackageKit backend trait (fake for tests, real polkit
//! for production). Open action launches the app via gtk-launch or xdg-open.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::collections::HashMap;
#[cfg(test)]
use std::path::PathBuf;
use std::process::Command;

use crate::default_apps::default_desktop_dirs;
#[cfg(test)]
use crate::default_apps::scan_installed_apps;

/// An installed application with metadata for display in Settings > Apps.
#[derive(Debug, Clone, PartialEq)]
pub struct InstalledApp {
    /// Desktop entry filename (e.g. "firefox.desktop").
    pub filename: String,
    /// Human-readable name from .desktop file.
    pub name: String,
    /// Installed size in kilobytes from dpkg, or None if not a dpkg package.
    pub size_kb: Option<u64>,
    /// BL422: installed version string from dpkg, or None if not a dpkg package.
    pub version: Option<String>,
    /// BL422: package source/repository (e.g. "debian", "flatpak"), or "system" default.
    pub source: String,
    /// BL422: whether notifications are enabled for this app (persisted per-user).
    pub notifications_enabled: bool,
}

impl InstalledApp {
    /// Format size for display (e.g. "7.0 MB", "231 KB").
    pub fn size_display(&self) -> String {
        match self.size_kb {
            Some(kb) if kb >= 1024 => format!("{:.1} MB", kb as f64 / 1024.0),
            Some(kb) => format!("{} KB", kb),
            None => "-".to_string(),
        }
    }
}

/// Query dpkg for installed sizes of packages matching the given desktop filenames.
/// Returns a map from desktop filename to installed size in KB.
///
/// Uses `dpkg-query -W --showformat='${Package}\t${Installed-Size}\n'` and matches
/// package names against desktop filenames (stripping .desktop suffix).
pub fn query_dpkg_sizes(desktop_filenames: &[&str]) -> HashMap<String, u64> {
    let mut result = HashMap::new();
    if desktop_filenames.is_empty() {
        return result;
    }

    // Build a set of package name stems from desktop filenames.
    let stems: HashMap<&str, &str> = desktop_filenames
        .iter()
        .filter_map(|f| f.strip_suffix(".desktop"))
        .map(|stem| (stem, *desktop_filenames.iter().find(|&&df| df == &format!("{}.desktop", stem)).unwrap()))
        .collect();

    let output = match Command::new("dpkg-query")
        .args(["-W", "--showformat=${Package}\t${Installed-Size}\n"])
        .output()
    {
        Ok(o) if o.status.success() => o,
        _ => return result,
    };

    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let parts: Vec<&str> = line.splitn(2, '\t').collect();
        if parts.len() != 2 {
            continue;
        }
        let pkg = parts[0].trim();
        let size_str = parts[1].trim();
        if size_str.is_empty() {
            continue;
        }
        let size: u64 = match size_str.parse() {
            Ok(s) => s,
            Err(_) => continue,
        };

        // Match package name against desktop filename stems.
        // Try exact match first, then case-insensitive.
        for (&stem, &filename) in &stems {
            if stem.eq_ignore_ascii_case(pkg) {
                result.insert(filename.to_string(), size);
            }
        }
    }

    result
}

/// BL422: Query dpkg for installed versions of packages matching the given desktop filenames.
/// Returns a map from desktop filename to version string.
pub fn query_dpkg_versions(desktop_filenames: &[&str]) -> HashMap<String, String> {
    let mut result = HashMap::new();
    if desktop_filenames.is_empty() {
        return result;
    }

    let stems: HashMap<&str, &str> = desktop_filenames
        .iter()
        .filter_map(|f| f.strip_suffix(".desktop"))
        .map(|stem| (stem, *desktop_filenames.iter().find(|&&df| df == &format!("{}.desktop", stem)).unwrap()))
        .collect();

    let output = match Command::new("dpkg-query")
        .args(["-W", "--showformat=${Package}\t${Version}\n"])
        .output()
    {
        Ok(o) if o.status.success() => o,
        _ => return result,
    };

    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let parts: Vec<&str> = line.splitn(2, '\t').collect();
        if parts.len() != 2 {
            continue;
        }
        let pkg = parts[0].trim();
        let ver = parts[1].trim();
        if ver.is_empty() {
            continue;
        }
        for (&stem, &filename) in &stems {
            if stem.eq_ignore_ascii_case(pkg) {
                result.insert(filename.to_string(), ver.to_string());
            }
        }
    }

    result
}

/// BL422: Load per-app notification preferences from ~/.config/sankasi/files/notifications.json.
/// Returns a map from desktop filename to enabled state. Missing entries default to true.
fn load_notification_prefs() -> HashMap<String, bool> {
    let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let path = std::path::PathBuf::from(home)
        .join(".config")
        .join("sankasi")
        .join("files")
        .join("notifications.json");
    match std::fs::read_to_string(&path) {
        Ok(data) => serde_json::from_str(&data).unwrap_or_default(),
        Err(_) => HashMap::new(),
    }
}

/// BL422: Save per-app notification preferences to disk.
pub fn save_notification_prefs(prefs: &HashMap<String, bool>) {
    let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let path = std::path::PathBuf::from(home)
        .join(".config")
        .join("sankasi")
        .join("files")
        .join("notifications.json");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(prefs) {
        let _ = std::fs::write(&path, json);
    }
}

/// BL422: Toggle notification preference for an app and persist.
pub fn toggle_app_notifications(desktop_filename: &str) -> bool {
    let mut prefs = load_notification_prefs();
    let current = prefs.get(desktop_filename).copied().unwrap_or(true);
    prefs.insert(desktop_filename.to_string(), !current);
    save_notification_prefs(&prefs);
    !current
}

/// List all installed apps by scanning .desktop files and enriching with dpkg sizes.
/// Scans all MIME types (passes a broad set) to get all user-visible apps.
pub fn list_installed_apps() -> Vec<InstalledApp> {
    // every app a person would launch (visible entries of this desktop; not NoDisplay, Hidden or a helper's launcher)
    let entries = crate::default_apps::scan_user_apps(&default_desktop_dirs());
    let filenames: Vec<&str> = entries.iter().map(|e| e.filename.as_str()).collect();
    let sizes = query_dpkg_sizes(&filenames);
    // BL422: enrich with version, source and notification preference.
    let versions = query_dpkg_versions(&filenames);
    let notif_prefs = load_notification_prefs();

    entries
        .into_iter()
        .map(|e| {
            let size_kb = sizes.get(&e.filename).copied();
            let version = versions.get(&e.filename).cloned();
            let source = if version.is_some() { "debian".to_string() } else { "system".to_string() };
            let notifications_enabled = notif_prefs.get(&e.filename).copied().unwrap_or(true);
            InstalledApp {
                filename: e.filename,
                name: e.name,
                size_kb,
                version,
                source,
                notifications_enabled,
            }
        })
        .collect()
}

/// Trait for PackageKit operations (uninstall). Allows fake implementations for tests.
pub trait PackageKitBackend {
    /// Uninstall a package by its desktop filename. Returns Ok on success, Err with message on failure.
    fn uninstall(&self, desktop_filename: &str) -> Result<(), String>;
}

/// Real PackageKit backend that calls pkcon/polkit for uninstall.
pub struct RealPackageKit;

impl PackageKitBackend for RealPackageKit {
    fn uninstall(&self, desktop_filename: &str) -> Result<(), String> {
        // Strip .desktop to get package name for pkcon.
        let pkg = desktop_filename
            .strip_suffix(".desktop")
            .unwrap_or(desktop_filename);

        let status = Command::new("pkcon")
            .args(["remove", "-y", pkg])
            .status();

        match status {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(format!("pkcon exited with status {}", s)),
            Err(e) => Err(format!("failed to run pkcon: {}", e)),
        }
    }
}

/// Fake PackageKit backend for tests. Records uninstall calls and returns configured results.
#[derive(Debug, Clone)]
pub struct FakePackageKit {
    /// Packages that will succeed on uninstall.
    pub removable: Vec<String>,
    /// Log of uninstall attempts.
    pub uninstalled: std::cell::RefCell<Vec<String>>,
}

impl FakePackageKit {
    pub fn new(removable: Vec<String>) -> Self {
        Self {
            removable,
            uninstalled: std::cell::RefCell::new(Vec::new()),
        }
    }
}

impl PackageKitBackend for FakePackageKit {
    fn uninstall(&self, desktop_filename: &str) -> Result<(), String> {
        self.uninstalled.borrow_mut().push(desktop_filename.to_string());
        if self.removable.contains(&desktop_filename.to_string()) {
            Ok(())
        } else {
            Err(format!("package '{}' is not removable", desktop_filename))
        }
    }
}

thread_local! {
    static FAKE_PK: std::cell::RefCell<Option<std::rc::Rc<FakePackageKit>>> = const { std::cell::RefCell::new(None) };
}

/// Tests: remove through `fake` on this thread instead of PackageKit.
pub fn install_fake_packagekit(fake: std::rc::Rc<FakePackageKit>) {
    FAKE_PK.with(|f| *f.borrow_mut() = Some(fake));
}

pub fn remove_fake_packagekit() {
    FAKE_PK.with(|f| *f.borrow_mut() = None);
}

/// Remove an installed app by its desktop filename through PackageKit (`pkcon remove`, which asks polkit for the
/// password). The Settings Apps pane calls this only after its own inline confirm.
pub fn uninstall(desktop_filename: &str) -> Result<(), String> {
    if let Some(fake) = FAKE_PK.with(|f| f.borrow().clone()) {
        return fake.uninstall(desktop_filename);
    }
    RealPackageKit.uninstall(desktop_filename)
}

/// Launch an app by its desktop filename using gtk-launch or xdg-open.
pub fn launch_app(desktop_filename: &str) -> Result<(), String> {
    // Try gtk-launch first (works with .desktop files directly).
    let status = Command::new("gtk-launch")
        .arg(desktop_filename)
        .status();

    match status {
        Ok(s) if s.success() => return Ok(()),
        _ => {}
    }

    // Fall back to xdg-open.
    let status = Command::new("xdg-open")
        .arg(desktop_filename)
        .status();

    match status {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("xdg-open exited with status {}", s)),
        Err(e) => Err(format!("failed to launch {}: {}", desktop_filename, e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Helper: create a temp dir with fixture .desktop files for BL101 testing.
    fn with_bl101_fixtures<F: FnOnce(&std::path::Path)>(f: F) {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl101-apps-{}", unique));
        let apps_dir = tmp.join("applications");
        fs::create_dir_all(&apps_dir).unwrap();

        fs::write(
            apps_dir.join("firefox.desktop"),
            "[Desktop Entry]\nName=Firefox Web Browser\nMimeType=x-scheme-handler/http;x-scheme-handler/https;text/html;\n",
        ).unwrap();

        fs::write(
            apps_dir.join("gedit.desktop"),
            "[Desktop Entry]\nName=Text Editor\nMimeType=text/plain;\n",
        ).unwrap();

        fs::write(
            apps_dir.join("eog.desktop"),
            "[Desktop Entry]\nName=Image Viewer\nMimeType=image/png;image/jpeg;\n",
        ).unwrap();

        // Set XDG_DATA_DIRS to only our fixture dir so scan_installed_apps finds only these.
        crate::tenv::set_var("XDG_DATA_DIRS", &tmp);
        crate::tenv::set_var("XDG_DATA_HOME", tmp.join("local"));

        f(&apps_dir);

        crate::tenv::remove_var("XDG_DATA_DIRS");
        crate::tenv::remove_var("XDG_DATA_HOME");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// BL101: list_installed_apps returns apps from fixture .desktop files.
    /// Uses scan_installed_apps directly with fixture dir to avoid env var races.
    #[test]
    fn bl101_list_returns_fixture_apps() {
        with_bl101_fixtures(|dir| {
            let target_mimes = &[
                "x-scheme-handler/http", "text/html", "text/plain",
                "image/png", "image/jpeg",
            ];
            let entries = scan_installed_apps(target_mimes, &[dir.to_path_buf()]);
            assert!(entries.len() >= 3, "must find at least 3 fixture apps, got {}", entries.len());
            let names: Vec<&str> = entries.iter().map(|e| e.filename.as_str()).collect();
            assert!(names.contains(&"firefox.desktop"), "must contain firefox.desktop");
            assert!(names.contains(&"gedit.desktop"), "must contain gedit.desktop");
            assert!(names.contains(&"eog.desktop"), "must contain eog.desktop");
        });
    }

    /// BL101: InstalledApp has name populated from .desktop Name= key.
    /// Uses scan_installed_apps directly with fixture dir to avoid env var races.
    #[test]
    fn bl101_app_has_name_from_desktop_entry() {
        with_bl101_fixtures(|dir| {
            let entries = scan_installed_apps(
                &["x-scheme-handler/http", "text/html"],
                &[dir.to_path_buf()],
            );
            let firefox = entries.iter().find(|e| e.filename == "firefox.desktop");
            assert!(firefox.is_some(), "firefox.desktop must be present");
            assert_eq!(firefox.unwrap().name, "Firefox Web Browser");
        });
    }

    /// BL101: size_display formats KB correctly.
    #[test]
    fn bl101_size_display_formats_kb() {
        let app = InstalledApp {
            filename: "test.desktop".into(),
            name: "Test".into(),
            size_kb: Some(231),
            version: None,
            source: "system".into(),
            notifications_enabled: true,
        };
        assert_eq!(app.size_display(), "231 KB");
    }

    /// BL101: size_display formats MB correctly for large packages.
    #[test]
    fn bl101_size_display_formats_mb() {
        let app = InstalledApp {
            filename: "big.desktop".into(),
            name: "Big".into(),
            size_kb: Some(7168),
            version: None,
            source: "system".into(),
            notifications_enabled: true,
        };
        assert_eq!(app.size_display(), "7.0 MB");
    }

    /// BL101: size_display returns dash when size is unknown.
    #[test]
    fn bl101_size_display_dash_when_none() {
        let app = InstalledApp {
            filename: "unknown.desktop".into(),
            name: "Unknown".into(),
            size_kb: None,
            version: None,
            source: "system".into(),
            notifications_enabled: true,
        };
        assert_eq!(app.size_display(), "-");
    }

    /// BL101: query_dpkg_sizes returns empty map for non-existent packages.
    #[test]
    fn bl101_dpkg_sizes_empty_for_nonexistent() {
        let sizes = query_dpkg_sizes(&["nonexistent-package-xyz.desktop"]);
        assert!(sizes.is_empty(), "non-existent package must not have a size");
    }

    /// BL101: query_dpkg_sizes handles empty input without panicking.
    #[test]
    fn bl101_dpkg_sizes_empty_input() {
        let sizes = query_dpkg_sizes(&[]);
        assert!(sizes.is_empty());
    }

    /// BL101: FakePackageKit succeeds for removable packages.
    #[test]
    fn bl101_fake_pk_uninstall_succeeds_for_removable() {
        let pk = FakePackageKit::new(vec!["firefox.desktop".into()]);
        let result = pk.uninstall("firefox.desktop");
        assert!(result.is_ok(), "removable package must uninstall successfully");
        assert_eq!(pk.uninstalled.borrow().len(), 1);
        assert_eq!(pk.uninstalled.borrow()[0], "firefox.desktop");
    }

    /// BL101: FakePackageKit fails for non-removable packages.
    #[test]
    fn bl101_fake_pk_uninstall_fails_for_non_removable() {
        let pk = FakePackageKit::new(vec!["firefox.desktop".into()]);
        let result = pk.uninstall("system-critical.desktop");
        assert!(result.is_err(), "non-removable package must fail");
        assert!(result.unwrap_err().contains("not removable"));
    }

    /// BL101: FakePackageKit records all uninstall attempts.
    #[test]
    fn bl101_fake_pk_records_attempts() {
        let pk = FakePackageKit::new(vec!["a.desktop".into(), "b.desktop".into()]);
        let _ = pk.uninstall("a.desktop");
        let _ = pk.uninstall("c.desktop");
        let _ = pk.uninstall("b.desktop");
        let log = pk.uninstalled.borrow();
        assert_eq!(log.len(), 3);
        assert_eq!(log[0], "a.desktop");
        assert_eq!(log[1], "c.desktop");
        assert_eq!(log[2], "b.desktop");
    }

    /// BL101: query_dpkg_sizes can find real system packages (if dpkg available).
    #[test]
    fn bl101_dpkg_sizes_real_system_no_panic() {
        // This test verifies no panic on real dpkg-query invocation.
        // We don't assert specific results since the test environment may vary.
        let _sizes = query_dpkg_sizes(&["bash.desktop", "coreutils.desktop"]);
    }

    /// BL101: list_installed_apps does not panic on real system directories.
    #[test]
    fn bl101_list_real_system_no_panic() {
        // Restore default XDG vars for real system scan.
        crate::tenv::remove_var("XDG_DATA_DIRS");
        crate::tenv::remove_var("XDG_DATA_HOME");
        let _apps = list_installed_apps();
        // No assertion — just verifying no panic on real filesystem access.
    }
}
#[cfg(test)]
mod bl422_tests {
    use super::*;
    

    fn temp_home() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().to_path_buf();
        crate::tenv::set_var("HOME", &home);
        (tmp, home)
    }

    // ── InstalledApp new fields ──

    #[test]
    fn bl422_installed_app_has_version_source_notifications() {
        let app = InstalledApp {
            filename: "firefox.desktop".into(),
            name: "Firefox".into(),
            size_kb: Some(7168),
            version: Some("133.0-1".into()),
            source: "debian".into(),
            notifications_enabled: true,
        };
        assert_eq!(app.version.as_deref(), Some("133.0-1"));
        assert_eq!(app.source, "debian");
        assert!(app.notifications_enabled);
    }

    #[test]
    fn bl422_installed_app_defaults_when_not_dpkg() {
        let app = InstalledApp {
            filename: "custom.desktop".into(),
            name: "Custom App".into(),
            size_kb: None,
            version: None,
            source: "system".into(),
            notifications_enabled: true,
        };
        assert!(app.version.is_none());
        assert_eq!(app.source, "system");
    }

    // ── query_dpkg_versions ──

    #[test]
    fn bl422_query_dpkg_versions_empty_input() {
        let versions = query_dpkg_versions(&[]);
        assert!(versions.is_empty());
    }

    #[test]
    fn bl422_query_dpkg_versions_nonexistent_package() {
        let versions = query_dpkg_versions(&["nonexistent-xyz-pkg.desktop"]);
        assert!(versions.is_empty(), "non-existent package must have no version");
    }

    #[test]
    fn bl422_query_dpkg_versions_real_system_no_panic() {
        let _versions = query_dpkg_versions(&["bash.desktop", "coreutils.desktop"]);
        // No assertion — just verifying no panic on real dpkg-query invocation.
    }

    // ── Notification preferences ──

    #[test]
    fn bl422_notification_prefs_default_to_true() {
        let (_tmp, _home) = temp_home();
        let prefs = load_notification_prefs();
        // Missing entries default to true via unwrap_or(true) in list_installed_apps.
        assert!(prefs.get("any.desktop").copied().unwrap_or(true));
    }

    #[test]
    fn bl422_toggle_app_notifications_flips_state() {
        let (_tmp, _home) = temp_home();
        // First toggle: default true → false
        let new_state = toggle_app_notifications("test-app.desktop");
        assert!(!new_state, "first toggle must disable notifications");

        // Verify persisted
        let prefs = load_notification_prefs();
        assert_eq!(prefs.get("test-app.desktop"), Some(&false));

        // Second toggle: false → true
        let new_state2 = toggle_app_notifications("test-app.desktop");
        assert!(new_state2, "second toggle must re-enable notifications");
    }

    #[test]
    fn bl422_save_and_load_notification_prefs_roundtrip() {
        let (_tmp, _home) = temp_home();
        let mut prefs = HashMap::new();
        prefs.insert("app-a.desktop".to_string(), true);
        prefs.insert("app-b.desktop".to_string(), false);
        save_notification_prefs(&prefs);

        let loaded = load_notification_prefs();
        assert_eq!(loaded.get("app-a.desktop"), Some(&true));
        assert_eq!(loaded.get("app-b.desktop"), Some(&false));
    }

    #[test]
    fn bl422_notification_prefs_creates_parent_dirs() {
        let (_tmp, home) = temp_home();
        let prefs_dir = home.join(".config").join("sankasi").join("files");
        assert!(!prefs_dir.exists(), "prefs dir must not exist yet");

        let mut prefs = HashMap::new();
        prefs.insert("x.desktop".to_string(), false);
        save_notification_prefs(&prefs);

        assert!(prefs_dir.exists(), "save must create parent directories");
        let loaded = load_notification_prefs();
        assert_eq!(loaded.get("x.desktop"), Some(&false));
    }

    // ── list_installed_apps enrichment ──

    #[test]
    fn bl422_list_installed_apps_populates_new_fields() {
        // Restore default XDG vars for real system scan.
        crate::tenv::remove_var("XDG_DATA_DIRS");
        crate::tenv::remove_var("XDG_DATA_HOME");
        let apps = list_installed_apps();
        // On a real system with dpkg packages, at least some apps should have
        // version and source populated. On minimal systems this may be empty.
        for app in &apps {
            // Source must always be populated (either "debian" or "system")
            assert!(!app.source.is_empty(), "source must not be empty for {}", app.filename);
            // notifications_enabled defaults to true when no pref exists
            // (we don't assert specific value since prefs may vary)
            let _ = app.notifications_enabled;
        }
    }

    #[test]
    fn bl422_list_installed_apps_no_panic_on_real_system() {
        crate::tenv::remove_var("XDG_DATA_DIRS");
        crate::tenv::remove_var("XDG_DATA_HOME");
        let _apps = list_installed_apps();
        // No assertion — just verifying no panic with new fields.
    }

    // ── FakePackageKit with new fields ──

    #[test]
    fn bl422_fake_pk_uninstall_with_versioned_app() {
        let pk = FakePackageKit::new(vec!["firefox.desktop".into()]);
        let result = pk.uninstall("firefox.desktop");
        assert!(result.is_ok());
        assert_eq!(pk.uninstalled.borrow().len(), 1);
    }

    // ── size_display still works with new fields ──

    #[test]
    fn bl422_size_display_unchanged_with_new_fields() {
        let app = InstalledApp {
            filename: "test.desktop".into(),
            name: "Test".into(),
            size_kb: Some(512),
            version: Some("1.0".into()),
            source: "debian".into(),
            notifications_enabled: false,
        };
        assert_eq!(app.size_display(), "512 KB");
    }
}
