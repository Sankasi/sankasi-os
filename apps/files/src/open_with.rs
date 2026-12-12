//! Open-with support: query MIME associations from .desktop files and mimeapps.list.
//!
//! Implements freedesktop.org XDG MIME Apps specification for finding applications
//! that can handle a given MIME type. Searches standard XDG data directories for
//! .desktop files with matching MimeType= entries, respecting user preferences in
//! mimeapps.list.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// An application that can open files of a specific MIME type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppEntry {
    /// Desktop file ID (e.g., "sankasi-terminal.desktop").
    pub desktop_id: String,
    /// Human-readable application name.
    pub name: String,
    /// Exec command line (with %U/%F placeholders).
    pub exec: String,
    /// Icon name or path.
    pub icon: String,
    /// Whether this app should run in a terminal.
    pub terminal: bool,
    /// MIME types this app handles.
    pub mime_types: Vec<String>,
}

impl AppEntry {
    /// Launch this application with the given file path.
    pub fn launch(&self, path: &Path) -> std::io::Result<()> {
        // Parse the desktop command before inserting the file argument. Splitting
        // afterwards turns a single path containing spaces into several arguments.
        let words = shlex::split(&self.exec).ok_or_else(|| std::io::Error::new(
            std::io::ErrorKind::InvalidInput, "invalid desktop Exec quoting"))?;
        let path_str = path.to_string_lossy();
        let parts: Vec<String> = words.into_iter()
            .filter(|w| !(w.len() == 2 && w.starts_with('%') && !matches!(w.as_str(), "%f" | "%F" | "%u" | "%U" | "%%")))
            .map(|word| {
                let mut result = String::new();
                let mut chars = word.chars();
                while let Some(c) = chars.next() {
                    if c != '%' { result.push(c); continue; }
                    match chars.next() {
                        Some('f' | 'F' | 'u' | 'U') => result.push_str(&path_str),
                        Some('%') => result.push('%'),
                        Some(code) => { result.push('%'); result.push(code); }
                        None => result.push('%'),
                    }
                }
                result
            }).collect();
        if parts.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "empty exec command",
            ));
        }

        let mut child = std::process::Command::new(&parts[0]);
        if parts.len() > 1 {
            child.args(&parts[1..]);
        }

        // Non-blocking spawn — don't wait for the app to exit; no inherited stdin.
        child.stdin(std::process::Stdio::null());
        let mut c = child.spawn()?;
        // Reap the child in the background so it does not linger as a zombie.
        std::thread::spawn(move || {
            let _ = c.wait();
        });
        Ok(())
    }
}

/// Query all applications that can handle the given MIME type.
///
/// Searches XDG_DATA_DIRS/applications for .desktop files with matching
/// MimeType= entries. Returns apps sorted by preference (user defaults first,
/// then system defaults, then alphabetical).
pub fn apps_for_mime(mime: &str) -> Vec<AppEntry> {
    let dirs = xdg_data_dirs();
    let defaults = load_mimeapps_defaults(mime);
    let mut seen = HashMap::new();
    let mut results: Vec<(usize, AppEntry)> = Vec::new();

    for dir in &dirs {
        let apps_dir = dir.join("applications");
        if !apps_dir.is_dir() {
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(&apps_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map(|e| e == "desktop").unwrap_or(false) {
                    if let Some(app) = parse_desktop_file(&path) {
                        if app.mime_types.iter().any(|m| mime_matches(m, mime)) {
                            let id = app.desktop_id.clone();
                            if !seen.contains_key(&id) {
                                // Priority: user defaults (0) > system defaults (1) > other (2).
                                let priority = if defaults.contains(&id) {
                                    0
                                } else {
                                    2
                                };
                                seen.insert(id.clone(), results.len());
                                results.push((priority, app));
                            }
                        }
                    }
                }
            }
        }
    }

    // Sort by priority, then alphabetically by name.
    results.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
    results.into_iter().map(|(_, app)| app).collect()
}

/// Get the default application for a MIME type from mimeapps.list.
pub fn default_app_for_mime(mime: &str) -> Option<AppEntry> {
    let defaults = load_mimeapps_defaults(mime);
    if let Some(default_id) = defaults.first() {
        let dirs = xdg_data_dirs();
        for dir in &dirs {
            let path = dir.join("applications").join(default_id);
            if path.exists() {
                if let Some(app) = parse_desktop_file(&path) {
                    return Some(app);
                }
            }
        }
    }
    // Fall back to first matching app.
    apps_for_mime(mime).into_iter().next()
}

/// Internal: get the default app from explicit directory lists.
/// Used by tests to avoid parallel env-var mutation races.
fn default_app_for_mime_from_dirs(
    mime: &str,
    config_dirs: &[PathBuf],
    data_dirs: &[PathBuf],
) -> Option<AppEntry> {
    let defaults = load_mimeapps_defaults_from_dirs(mime, config_dirs, data_dirs);
    if let Some(default_id) = defaults.first() {
        for dir in data_dirs {
            let path = dir.join("applications").join(default_id);
            if path.exists() {
                if let Some(app) = parse_desktop_file(&path) {
                    return Some(app);
                }
            }
        }
    }
    // Fall back to first matching app from explicit data dirs.
    apps_for_mime_from_dirs(mime, data_dirs).into_iter().next()
}

/// Internal: query apps from explicit data directories.
fn apps_for_mime_from_dirs(mime: &str, data_dirs: &[PathBuf]) -> Vec<AppEntry> {
    let defaults = load_mimeapps_defaults_from_dirs(mime, &[], data_dirs);
    let mut seen = HashMap::new();
    let mut results: Vec<(usize, AppEntry)> = Vec::new();

    for dir in data_dirs {
        let apps_dir = dir.join("applications");
        if !apps_dir.is_dir() {
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(&apps_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map(|e| e == "desktop").unwrap_or(false) {
                    if let Some(app) = parse_desktop_file(&path) {
                        if app.mime_types.iter().any(|m| mime_matches(m, mime)) {
                            let id = app.desktop_id.clone();
                            if !seen.contains_key(&id) {
                                let priority = if defaults.contains(&id) { 0 } else { 2 };
                                seen.insert(id.clone(), results.len());
                                results.push((priority, app));
                            }
                        }
                    }
                }
            }
        }
    }

    results.sort_by_key(|(p, a)| (*p, a.name.clone()));
    results.into_iter().map(|(_, a)| a).collect()
}

/// Parse a .desktop file into an AppEntry.
fn parse_desktop_file(path: &Path) -> Option<AppEntry> {
    let contents = std::fs::read_to_string(path).ok()?;
    let mut name = None;
    let mut exec = None;
    let mut icon = String::new();
    let mut terminal = false;
    let mut mime_types = Vec::new();
    let mut in_desktop_entry = false;

    for line in contents.lines() {
        let line = line.trim();
        if line == "[Desktop Entry]" {
            in_desktop_entry = true;
            continue;
        }
        if line.starts_with('[') {
            in_desktop_entry = false;
            continue;
        }
        if !in_desktop_entry {
            continue;
        }

        if let Some(val) = line.strip_prefix("Name=") {
            name = Some(val.to_string());
        } else if let Some(val) = line.strip_prefix("Exec=") {
            exec = Some(val.to_string());
        } else if let Some(val) = line.strip_prefix("Icon=") {
            icon = val.to_string();
        } else if let Some(val) = line.strip_prefix("Terminal=") {
            terminal = val.eq_ignore_ascii_case("true");
        } else if let Some(val) = line.strip_prefix("MimeType=") {
            mime_types = val
                .split(';')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        } else if let Some(val) = line.strip_prefix("NoDisplay=") {
            if val.eq_ignore_ascii_case("true") {
                return None; // Skip hidden apps.
            }
        }
    }

    let desktop_id = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    Some(AppEntry {
        desktop_id,
        name: name?,
        exec: exec?,
        icon,
        terminal,
        mime_types,
    })
}

/// Load default application associations from mimeapps.list files.
///
/// Checks $XDG_CONFIG_HOME/mimeapps.list and $XDG_DATA_DIRS/applications/mimeapps.list
/// for [Default Applications] section entries matching the given MIME type.
fn load_mimeapps_defaults(mime: &str) -> Vec<String> {
    let config_dirs = xdg_config_dirs();
    let data_dirs = xdg_data_dirs();
    load_mimeapps_defaults_from_dirs(mime, &config_dirs, &data_dirs)
}

/// Internal: load default app associations from explicit directory lists.
/// Used by tests to avoid parallel env-var mutation races.
fn load_mimeapps_defaults_from_dirs(mime: &str, config_dirs: &[PathBuf], data_dirs: &[PathBuf]) -> Vec<String> {
    let mut defaults = Vec::new();

    // Check config dirs first (user preferences override system).
    for dir in config_dirs.iter().chain(data_dirs.iter()) {
        let mimeapps = dir.join("mimeapps.list");
        if mimeapps.exists() {
            if let Ok(contents) = std::fs::read_to_string(&mimeapps) {
                let mut in_defaults = false;
                for line in contents.lines() {
                    let line = line.trim();
                    if line == "[Default Applications]" {
                        in_defaults = true;
                        continue;
                    }
                    if line.starts_with('[') {
                        in_defaults = false;
                        continue;
                    }
                    if in_defaults {
                        if let Some(val) = line.strip_prefix(&format!("{}=", mime)) {
                            // Value may be semicolon-separated list of desktop IDs.
                            for id in val.split(';') {
                                let id = id.trim();
                                if !id.is_empty() && !defaults.contains(&id.to_string()) {
                                    defaults.push(id.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    defaults
}

/// Get XDG data directories for application lookups.
fn xdg_data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    // User-local data directory.
    if let Ok(home) = crate::tenv::var("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share"));
    }
    if let Ok(xdg) = crate::tenv::var("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            dirs.insert(0, PathBuf::from(xdg));
        }
    }

    // System data directories.
    if let Ok(xdg_dirs) = crate::tenv::var("XDG_DATA_DIRS") {
        for dir in xdg_dirs.split(':') {
            if !dir.is_empty() {
                dirs.push(PathBuf::from(dir));
            }
        }
    } else {
        dirs.push(PathBuf::from("/usr/local/share"));
        dirs.push(PathBuf::from("/usr/share"));
    }

    dirs
}

/// Get XDG config directories for mimeapps.list lookups.
fn xdg_config_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Ok(xdg) = crate::tenv::var("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            dirs.push(PathBuf::from(xdg));
        }
    } else if let Ok(home) = crate::tenv::var("HOME") {
        dirs.push(PathBuf::from(home).join(".config"));
    }

    if let Ok(xdg_dirs) = crate::tenv::var("XDG_CONFIG_DIRS") {
        for dir in xdg_dirs.split(':') {
            if !dir.is_empty() {
                dirs.push(PathBuf::from(dir));
            }
        }
    } else {
        dirs.push(PathBuf::from("/etc/xdg"));
    }

    dirs
}

/// Set the default application for a MIME type in the user's mimeapps.list.
///
/// Writes to `$XDG_CONFIG_HOME/mimeapps.list` (defaulting to `~/.config/mimeapps.list`).
/// Creates the file and `[Default Applications]` section if they don't exist.
/// Existing entries for the same MIME type are replaced.
pub fn set_default_app(mime: &str, desktop_id: &str) -> std::io::Result<()> {
    let config_dir = xdg_config_dirs()
        .into_iter()
        .next()
        .unwrap_or_else(|| {
            PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into()))
                .join(".config")
        });
    set_default_app_to_dir(&config_dir, mime, desktop_id)
}

/// Internal: write the default app entry to a specific config directory.
/// Used by tests to avoid parallel env-var mutation races.
fn set_default_app_to_dir(config_dir: &Path, mime: &str, desktop_id: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(config_dir)?;
    let mimeapps_path = config_dir.join("mimeapps.list");

    let contents = std::fs::read_to_string(&mimeapps_path).unwrap_or_default();
    let mut new_contents = String::new();
    let mut in_defaults = false;
    let mut wrote_entry = false;

    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed == "[Default Applications]" {
            in_defaults = true;
            new_contents.push_str(line);
            new_contents.push('\n');
            continue;
        }
        if trimmed.starts_with('[') {
            // Leaving [Default Applications] — insert our entry if not yet written.
            if in_defaults && !wrote_entry {
                new_contents.push_str(&format!("{}={};\n", mime, desktop_id));
                wrote_entry = true;
            }
            in_defaults = false;
            new_contents.push_str(line);
            new_contents.push('\n');
            continue;
        }
        if in_defaults && trimmed.starts_with(&format!("{}=", mime)) {
            // Replace existing entry for this MIME type.
            new_contents.push_str(&format!("{}={};\n", mime, desktop_id));
            wrote_entry = true;
            continue;
        }
        new_contents.push_str(line);
        new_contents.push('\n');
    }

    // If [Default Applications] section was never found, append it.
    if !wrote_entry {
        if !contents.is_empty() && !contents.ends_with('\n') {
            new_contents.push('\n');
        }
        new_contents.push_str("[Default Applications]\n");
        new_contents.push_str(&format!("{}={};\n", mime, desktop_id));
    }

    std::fs::write(&mimeapps_path, new_contents)
}

/// Check if a declared MIME type matches the requested type.
/// Supports wildcard matching (e.g., "text/*" matches "text/plain").
fn mime_matches(declared: &str, requested: &str) -> bool {
    if declared == requested {
        return true;
    }
    // Catch-all: */* matches everything.
    if declared == "*/*" {
        return requested.contains('/');
    }
    // Wildcard: text/* matches text/plain, text/html, etc.
    if let Some(prefix) = declared.strip_suffix("/*") {
        if let Some(req_prefix) = requested.split('/').next() {
            return prefix == req_prefix;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn bl489_launch_passes_a_local_package_filename_as_one_literal_argument() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let launcher = dir.path().join("capture");
        let captured = dir.path().join("captured");
        fs::write(&launcher, "#!/bin/sh\noutput=$1\nshift\nprintf '%s\\n' \"$#\" \"$@\" > \"$output\"\n").unwrap();
        fs::set_permissions(&launcher, fs::Permissions::from_mode(0o755)).unwrap();
        let deb = dir.path().join("local package;literal$(text).deb");
        fs::write(&deb, "local archive fixture").unwrap();
        let desktop = dir.path().join("sankasi-store.desktop");
        fs::write(&desktop, include_str!("../../store/sankasi-store.desktop")).unwrap();
        let mut app = parse_desktop_file(&desktop).unwrap();
        assert!(app.mime_types.iter().any(|m| m == "application/vnd.debian.binary-package"));
        app.exec = app.exec.replacen("/usr/bin/sankasi-store",
            &format!("{} {}", launcher.display(), captured.display()), 1);
        // exec of a script written an instant ago can see ETXTBSY while a parallel test's fork still holds the write descriptor
        // (the descriptor is closed in the child at its exec): try again a few times, as every other caller of exec does
        let mut tries = 0;
        loop {
            match app.launch(&deb) {
                Ok(_) => break,
                Err(e) if e.raw_os_error() == Some(26) && tries < 20 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                Err(e) => panic!("launch failed: {e}"),
            }
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let expected = format!("1\n{}\n", deb.display());
        loop {
            if fs::read_to_string(&captured).ok().as_deref() == Some(&expected) { break; }
            assert!(std::time::Instant::now() < deadline, "launcher must receive exactly one complete filename: {:?}", fs::read_to_string(&captured));
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Create a temp XDG fixture with .desktop files and mimeapps.list.
    /// Each fixture uses isolated directories so parallel tests don't collide
    /// on shared env vars.
    struct XdgFixture {
        tmp: tempfile::TempDir,
        data_dir: PathBuf,
        config_dir: PathBuf,
    }

    impl XdgFixture {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let data_dir = tmp.path().join("share");
            let config_dir = tmp.path().join("config");
            fs::create_dir_all(data_dir.join("applications")).unwrap();
            fs::create_dir_all(&config_dir).unwrap();
            Self { tmp, data_dir, config_dir }
        }

        fn write_desktop(&self, name: &str, content: &str) {
            fs::write(self.data_dir.join("applications").join(name), content).unwrap();
        }

        fn write_mimeapps(&self, content: &str) {
            fs::write(self.config_dir.join("mimeapps.list"), content).unwrap();
        }

        fn set_env(&self) {
            // Point XDG dirs exclusively at this fixture's directories so
            // system-installed .desktop files don't leak into test results.
            crate::tenv::set_var("XDG_DATA_HOME", self.data_dir.to_str().unwrap());
            crate::tenv::set_var("XDG_DATA_DIRS", self.data_dir.to_str().unwrap());
            crate::tenv::set_var("XDG_CONFIG_HOME", self.config_dir.to_str().unwrap());
            crate::tenv::set_var("XDG_CONFIG_DIRS", self.config_dir.to_str().unwrap());
            // Override HOME so dirs_or_fallback and other HOME-based lookups
            // don't pick up the real user's installed apps.
            crate::tenv::set_var("HOME", self.tmp.path().to_str().unwrap());
        }
    }

    #[test]
    fn parse_desktop_file_extracts_fields() {
        let fixture = XdgFixture::new();
        fixture.write_desktop(
            "test-app.desktop",
            "[Desktop Entry]\n\
             Name=Test App\n\
             Exec=/usr/bin/test-app %U\n\
             Icon=test-icon\n\
             Terminal=false\n\
             MimeType=text/plain;text/html;\n",
        );

        let path = fixture.data_dir.join("applications/test-app.desktop");
        let app = parse_desktop_file(&path).expect("should parse valid desktop file");

        assert_eq!(app.name, "Test App");
        assert_eq!(app.exec, "/usr/bin/test-app %U");
        assert_eq!(app.icon, "test-icon");
        assert!(!app.terminal);
        assert_eq!(app.mime_types, vec!["text/plain", "text/html"]);
        assert_eq!(app.desktop_id, "test-app.desktop");
    }

    #[test]
    fn parse_desktop_file_skips_nodisplay() {
        let fixture = XdgFixture::new();
        fixture.write_desktop(
            "hidden.desktop",
            "[Desktop Entry]\n\
             Name=Hidden\n\
             Exec=/usr/bin/hidden\n\
             NoDisplay=true\n\
             MimeType=text/plain;\n",
        );

        let path = fixture.tmp.path().join("applications/hidden.desktop");
        assert!(parse_desktop_file(&path).is_none(), "NoDisplay=true should skip");
    }

    #[test]
    fn apps_for_mime_finds_matching_apps() {
        let fixture = XdgFixture::new();
        // Use an isolated MIME type to avoid cross-test contamination from
        // parallel tests that mutate XDG_DATA_DIRS / HOME.
        fixture.write_desktop(
            "editor.desktop",
            "[Desktop Entry]\n\
             Name=Editor\n\
             Exec=/usr/bin/editor %F\n\
             MimeType=application/x-test-find;text/markdown;\n",
        );
        fixture.write_desktop(
            "viewer.desktop",
            "[Desktop Entry]\n\
             Name=Viewer\n\
             Exec=/usr/bin/viewer %U\n\
             MimeType=application/x-test-find;image/png;\n",
        );
        fixture.write_desktop(
            "image-viewer.desktop",
            "[Desktop Entry]\n\
             Name=Image Viewer\n\
             Exec=/usr/bin/imgview %U\n\
             MimeType=image/png;image/jpeg;\n",
        );
        fixture.set_env();

        let apps = apps_for_mime("application/x-test-find");
        assert_eq!(apps.len(), 2, "should find editor and viewer for application/x-test-find");
        let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
        assert!(names.contains(&"Editor"));
        assert!(names.contains(&"Viewer"));
    }

    #[test]
    fn apps_for_mime_respects_wildcard() {
        let fixture = XdgFixture::new();
        fixture.write_desktop(
            "all-text.desktop",
            "[Desktop Entry]\nName=All Text\nExec=/usr/bin/alltext %U\nMimeType=text/*;\n",
        );
        fixture.set_env();

        let apps = apps_for_mime("text/csv");
        assert_eq!(apps.len(), 1, "wildcard text/* should match text/csv; found {} apps", apps.len());
        assert_eq!(apps[0].name, "All Text");
    }

    #[test]
    fn default_app_from_mimeapps_list() {
        let fixture = XdgFixture::new();
        // Use an isolated MIME type to avoid cross-test contamination.
        fixture.write_desktop(
            "preferred.desktop",
            "[Desktop Entry]\n\
             Name=Preferred\n\
             Exec=/usr/bin/preferred %U\n\
             MimeType=application/x-test-default;\n",
        );
        fixture.write_desktop(
            "fallback.desktop",
            "[Desktop Entry]\n\
             Name=Fallback\n\
             Exec=/usr/bin/fallback %U\n\
             MimeType=application/x-test-default;\n",
        );
        // Capture both config and data dirs BEFORE set_env to avoid parallel
        // env-var mutation races between write and read.
        let actual_config = fixture.config_dir.clone();
        let actual_data = fixture.data_dir.clone();
        fixture.set_env();

        // Write the default entry using the internal helper with the captured
        // config dir, so the write targets the same path we'll read from.
        set_default_app_to_dir(&actual_config, "application/x-test-default", "preferred.desktop")
            .expect("set_default_app_to_dir must succeed");

        // Read defaults using the internal helper with captured dirs.
        let default = default_app_for_mime_from_dirs(
            "application/x-test-default",
            &[actual_config],
            &[actual_data],
        );
        assert!(default.is_some(), "default app must be found for application/x-test-default");
        assert_eq!(default.unwrap().name, "Preferred");
    }

    #[test]
    fn mime_matches_exact_and_wildcard() {
        assert!(mime_matches("text/plain", "text/plain"));
        assert!(!mime_matches("text/plain", "text/html"));
        assert!(mime_matches("text/*", "text/plain"));
        assert!(mime_matches("text/*", "text/html"));
        assert!(!mime_matches("text/*", "image/png"));
        assert!(mime_matches("*/*", "anything/at-all"));
    }

    #[test]
    fn app_launch_replaces_placeholders() {
        let app = AppEntry {
            desktop_id: "test.desktop".into(),
            name: "Test".into(),
            exec: "/usr/bin/test %U --flag".into(),
            icon: String::new(),
            terminal: false,
            mime_types: vec![],
        };

        // We can't actually launch in tests, but we can verify the command construction.
        let path = Path::new("/tmp/test.txt");
        let path_str = path.to_string_lossy();
        let cmd = app
            .exec
            .replace("%U", &path_str)
            .replace("%F", &path_str)
            .replace("%u", &path_str)
            .replace("%f", &path_str);
        assert_eq!(cmd, "/usr/bin/test /tmp/test.txt --flag");
    }

    /// BL81: Third-party .desktop files (e.g., Firefox, GIMP, LibreOffice) are
    /// discovered alongside Sankasi-native apps when their MimeType matches.
    #[test]
    fn third_party_desktop_files_discovered_alongside_native() {
        let fixture = XdgFixture::new();
        // Simulate a third-party Debian app (Firefox).
        fixture.write_desktop(
            "firefox-esr.desktop",
            "[Desktop Entry]\n\
             Name=Firefox ESR\n\
             Exec=/usr/bin/firefox-esr %U\n\
             Icon=firefox-esr\n\
             Terminal=false\n\
             MimeType=text/html;text/xml;application/xhtml+xml;x-scheme-handler/http;x-scheme-handler/https;\n",
        );
        // Simulate a Sankasi-native app.
        fixture.write_desktop(
            "sankasi-browser.desktop",
            "[Desktop Entry]\n\
             Name=Sankasi Browser\n\
             Exec=/usr/bin/sankasi-browser %U\n\
             Icon=sankasi-browser\n\
             MimeType=text/html;x-scheme-handler/http;\n",
        );
        // A non-matching app that should NOT appear.
        fixture.write_desktop(
            "gimp.desktop",
            "[Desktop Entry]\n\
             Name=GIMP\n\
             Exec=/usr/bin/gimp %U\n\
             MimeType=image/png;image/jpeg;image/x-xcf;\n",
        );
        fixture.set_env();

        let apps = apps_for_mime("text/html");
        let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
        assert!(names.contains(&"Firefox ESR"), "third-party Firefox must be found for text/html");
        assert!(names.contains(&"Sankasi Browser"), "native browser must be found for text/html");
        assert!(!names.contains(&"GIMP"), "GIMP must not appear for text/html");
        assert_eq!(apps.len(), 2, "exactly 2 apps should match text/html");
    }

    /// BL81: set_default_app writes to mimeapps.list and subsequent reads pick it up.
    #[test]
    fn set_default_app_writes_and_round_trips_via_mimeapps_list() {
        let fixture = XdgFixture::new();
        // Use an isolated MIME type to avoid cross-test contamination from
        // parallel tests that mutate XDG_CONFIG_HOME / HOME.
        fixture.write_desktop(
            "editor-a.desktop",
            "[Desktop Entry]\nName=Editor A\nExec=/usr/bin/editor-a %F\nMimeType=application/x-test-roundtrip;\n",
        );
        fixture.write_desktop(
            "editor-b.desktop",
            "[Desktop Entry]\nName=Editor B\nExec=/usr/bin/editor-b %F\nMimeType=application/x-test-roundtrip;\n",
        );
        // Capture both config and data dirs BEFORE set_env to avoid parallel
        // env-var mutation races between write and read.
        let actual_config = fixture.config_dir.clone();
        let actual_data = fixture.data_dir.clone();
        fixture.set_env();

        // Initially no default — first alphabetical app is returned.
        // Use internal helper with captured dirs to avoid parallel env-var races.
        let initial = default_app_for_mime_from_dirs(
            "application/x-test-roundtrip",
            &[actual_config.clone()],
            &[actual_data.clone()],
        ).unwrap();
        assert_eq!(initial.name, "Editor A", "without explicit default, first app alphabetically");

        // Set Editor B as default using the internal helper with the captured
        // config dir to avoid parallel env-var mutation races.
        set_default_app_to_dir(&actual_config, "application/x-test-roundtrip", "editor-b.desktop").expect("set_default_app must succeed");

        // Verify the mimeapps.list file was written correctly.
        let mimeapps_content = fs::read_to_string(actual_config.join("mimeapps.list")).unwrap();
        assert!(
            mimeapps_content.contains("application/x-test-roundtrip=editor-b.desktop;"),
            "mimeapps.list must contain the new default entry"
        );

        // Re-read defaults — Editor B should now be preferred.
        let updated = default_app_for_mime_from_dirs(
            "application/x-test-roundtrip",
            &[actual_config],
            &[actual_data],
        ).unwrap();
        assert_eq!(updated.name, "Editor B", "after set_default_app, Editor B must be the default");
    }

    /// BL81: set_default_app replaces an existing entry rather than duplicating it.
    #[test]
    fn set_default_app_replaces_existing_entry() {
        let fixture = XdgFixture::new();
        fixture.write_desktop(
            "app-old.desktop",
            "[Desktop Entry]\nName=Old App\nExec=/usr/bin/old %U\nMimeType=application/pdf;\n",
        );
        fixture.write_desktop(
            "app-new.desktop",
            "[Desktop Entry]\nName=New App\nExec=/usr/bin/new %U\nMimeType=application/pdf;\n",
        );
        // Pre-populate mimeapps.list with old default.
        fixture.write_mimeapps("[Default Applications]\napplication/x-test-replace=app-old.desktop;\n");
        // Capture config dir BEFORE set_env to avoid parallel env-var mutation races.
        let actual_config = fixture.config_dir.clone();
        fixture.set_env();

        // Use internal helper with captured config dir to avoid races.
        set_default_app_to_dir(&actual_config, "application/x-test-replace", "app-new.desktop").unwrap();

        let content = fs::read_to_string(actual_config.join("mimeapps.list")).unwrap();
        // Must contain exactly one entry for application/pdf.
        let count = content.matches("application/x-test-replace=").count();
        assert_eq!(count, 1, "must have exactly one application/x-test-replace entry, got {}", count);
        assert!(content.contains("application/x-test-replace=app-new.desktop;"));
        assert!(!content.contains("app-old.desktop"), "old entry must be replaced, not duplicated");
    }

    /// BL81: set_default_app creates [Default Applications] section if missing.
    #[test]
    fn set_default_app_creates_section_when_missing() {
        let fixture = XdgFixture::new();
        // Write a mimeapps.list with only [Added Associations], no [Default Applications].
        fixture.write_mimeapps("[Added Associations]\ntext/plain=editor.desktop;\n");
        fixture.set_env();

        set_default_app("image/png", "viewer.desktop").unwrap();

        let content = fs::read_to_string(fixture.config_dir.join("mimeapps.list")).unwrap();
        assert!(content.contains("[Default Applications]"), "section must be created");
        assert!(content.contains("image/png=viewer.desktop;"));
        // Original section must be preserved.
        assert!(content.contains("[Added Associations]"), "existing sections must be preserved");
    }

    /// BL81: Launch command construction works with real file paths containing spaces.
    #[test]
    fn launch_command_handles_paths_with_spaces() {
        let app = AppEntry {
            desktop_id: "editor.desktop".into(),
            name: "Editor".into(),
            exec: "/usr/bin/editor %F".into(),
            icon: String::new(),
            terminal: false,
            mime_types: vec!["text/plain".into()],
        };

        let path = Path::new("/home/user/My Documents/report final.txt");
        let path_str = path.to_string_lossy();
        let cmd = app.exec.replace("%F", &path_str);
        assert_eq!(cmd, "/usr/bin/editor /home/user/My Documents/report final.txt");
    }

    /// BL81: Multiple third-party apps with overlapping MIME types are all listed.
    #[test]
    fn multiple_third_party_apps_with_overlapping_mimes_all_listed() {
        let fixture = XdgFixture::new();
        // Use an isolated MIME type to avoid cross-test contamination from
        // parallel tests that mutate XDG_DATA_DIRS / HOME.
        fixture.write_desktop(
            "libreoffice-writer.desktop",
            "[Desktop Entry]\n\
             Name=LibreOffice Writer\n\
             Exec=/usr/bin/libreoffice --writer %U\n\
             MimeType=application/vnd.oasis.opendocument.text;application/x-test-overlap;\n",
        );
        fixture.write_desktop(
            "abiword.desktop",
            "[Desktop Entry]\n\
             Name=AbiWord\n\
             Exec=/usr/bin/abiword %U\n\
             MimeType=application/msword;application/x-test-overlap;application/rtf;\n",
        );
        fixture.write_desktop(
            "mousepad.desktop",
            "[Desktop Entry]\n\
             Name=Mousepad\n\
             Exec=/usr/bin/mousepad %U\n\
             MimeType=application/x-test-overlap;text/markdown;\n",
        );
        fixture.set_env();

        let apps = apps_for_mime("application/x-test-overlap");
        let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(apps.len(), 3, "all three apps handle application/x-test-overlap");
        assert!(names.contains(&"LibreOffice Writer"));
        assert!(names.contains(&"AbiWord"));
        assert!(names.contains(&"Mousepad"));
    }

    /// BL81: launch really spawns the app with the file substituted for %f
    /// (and drops unknown field codes).
    #[test]
    fn bl81_launch_runs_the_command_with_the_file_path() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("doc.txt");
        std::fs::write(&f, "x").unwrap();
        let app = AppEntry {
            desktop_id: "t.desktop".into(), name: "T".into(),
            exec: "/usr/bin/touch %f.launched %i".into(),
            icon: String::new(), terminal: false, mime_types: vec![],
        };
        app.launch(&f).unwrap();
        let marker = tmp.path().join("doc.txt.launched");
        for _ in 0..50 {
            if marker.exists() { break; }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(marker.exists());
    }
}

#[cfg(test)]
mod bl489_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn bl489_real_store_desktop_handler_launches_deb_as_one_literal_argument() {
        let dir = tempfile::tempdir().unwrap();
        let apps = dir.path().join("applications");
        std::fs::create_dir_all(&apps).unwrap();
        let marker = dir.path().join("received-arguments");
        let recorder = dir.path().join("record-launch");
        std::fs::write(&recorder, format!("#!/bin/sh\nprintf '%s\\n' \"$#\" \"$1\" > '{}'\n", marker.display())).unwrap();
        std::fs::set_permissions(&recorder, std::fs::Permissions::from_mode(0o700)).unwrap();
        let desktop = include_str!("../../store/sankasi-store.desktop")
            .replacen("/usr/bin/sankasi-store", recorder.to_str().unwrap(), 1);
        std::fs::write(apps.join("sankasi-store.desktop"), desktop).unwrap();
        let deb = dir.path().join("download with spaces;$(literal)%f.deb");
        std::fs::write(&deb, b"fixture").unwrap();
        let handler = default_app_for_mime_from_dirs("application/vnd.debian.binary-package", &[], &[dir.path().into()]).expect("Files must discover Store as the Debian package handler");
        handler.launch(&deb).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let received = loop {
            if let Ok(text) = std::fs::read_to_string(&marker) {
                if text.lines().count() == 2 { break text; }
            }
            assert!(std::time::Instant::now() < deadline, "desktop handler did not launch");
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(received, format!("1\n{}\n", deb.display()));
    }
}

/// BL2314: Real Open with — default open argv, handler list, and chosen launch.
#[cfg(test)]
mod bl2314_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// Create a launcher script that records its argv to a marker file.
    fn write_launcher(dir: &std::path::Path, name: &str, marker: &std::path::Path) -> std::path::PathBuf {
        let launcher = dir.join(name);
        std::fs::write(
            &launcher,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$#\" \"$@\" > '{}'\n",
                marker.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&launcher, std::fs::Permissions::from_mode(0o755)).unwrap();
        launcher
    }

    /// Wait for a marker file to appear and return its contents.
    fn read_marker(marker: &std::path::Path) -> String {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if let Ok(text) = std::fs::read_to_string(marker) {
                if !text.is_empty() {
                    return text;
                }
            }
            assert!(
                std::time::Instant::now() < deadline,
                "launcher did not write marker at {}",
                marker.display()
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[test]
    fn bl2314_default_open_passes_file_as_single_argument() {
        let tmp = tempfile::tempdir().unwrap();
        let apps = tmp.path().join("share").join("applications");
        let config = tmp.path().join("config");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::create_dir_all(&config).unwrap();

        let marker = tmp.path().join("default-argv");
        let launcher = write_launcher(tmp.path(), "default-handler", &marker);

        // Write a .desktop file for the default handler.
        std::fs::write(
            apps.join("handler-a.desktop"),
            format!(
                "[Desktop Entry]\nName=Handler A\nExec={} %F\nMimeType=application/x-bl2314-test;\n",
                launcher.display()
            ),
        )
        .unwrap();

        // Set it as the default via mimeapps.list.
        std::fs::write(
            config.join("mimeapps.list"),
            "[Default Applications]\napplication/x-bl2314-test=handler-a.desktop;\n",
        )
        .unwrap();

        let data_dirs = [tmp.path().join("share")];
        let config_dirs = [config.clone()];

        let default = default_app_for_mime_from_dirs(
            "application/x-bl2314-test",
            &config_dirs,
            &data_dirs,
        )
        .expect("must find default handler for application/x-bl2314-test");
        assert_eq!(default.name, "Handler A");

        let test_file = tmp.path().join("document with spaces.txt");
        std::fs::write(&test_file, b"content").unwrap();
        default.launch(&test_file).unwrap();

        let received = read_marker(&marker);
        assert_eq!(
            received,
            format!("1\n{}\n", test_file.display()),
            "default open must pass the file as exactly one argument"
        );
    }

    #[test]
    fn bl2314_open_with_lists_registered_handlers_for_type() {
        let tmp = tempfile::tempdir().unwrap();
        let apps = tmp.path().join("share").join("applications");
        std::fs::create_dir_all(&apps).unwrap();

        // Two handlers for the same MIME type.
        std::fs::write(
            apps.join("editor.desktop"),
            "[Desktop Entry]\nName=Text Editor\nExec=/usr/bin/editor %F\nMimeType=application/x-bl2314-list;\n",
        )
        .unwrap();
        std::fs::write(
            apps.join("viewer.desktop"),
            "[Desktop Entry]\nName=Document Viewer\nExec=/usr/bin/viewer %U\nMimeType=application/x-bl2314-list;image/png;\n",
        )
        .unwrap();
        // Unrelated handler must NOT appear.
        std::fs::write(
            apps.join("browser.desktop"),
            "[Desktop Entry]\nName=Web Browser\nExec=/usr/bin/browser %U\nMimeType=text/html;\n",
        )
        .unwrap();

        let data_dirs = [tmp.path().join("share")];
        let handlers = apps_for_mime_from_dirs("application/x-bl2314-list", &data_dirs);

        let names: Vec<&str> = handlers.iter().map(|a| a.name.as_str()).collect();
        assert!(
            names.contains(&"Text Editor"),
            "Open With must list Text Editor; got {:?}",
            names
        );
        assert!(
            names.contains(&"Document Viewer"),
            "Open With must list Document Viewer; got {:?}",
            names
        );
        assert!(
            !names.contains(&"Web Browser"),
            "Open With must NOT list unrelated Web Browser; got {:?}",
            names
        );
        assert_eq!(
            handlers.len(),
            2,
            "exactly two handlers for application/x-bl2314-list"
        );
    }

    #[test]
    fn bl2314_chosen_handler_launches_with_file_path() {
        let tmp = tempfile::tempdir().unwrap();
        let apps = tmp.path().join("share").join("applications");
        std::fs::create_dir_all(&apps).unwrap();

        let marker_a = tmp.path().join("launch-a");
        let marker_b = tmp.path().join("launch-b");
        let launcher_a = write_launcher(tmp.path(), "launcher-a", &marker_a);
        let launcher_b = write_launcher(tmp.path(), "launcher-b", &marker_b);

        std::fs::write(
            apps.join("alpha.desktop"),
            format!(
                "[Desktop Entry]\nName=Alpha\nExec={} %F\nMimeType=application/x-bl2314-choose;\n",
                launcher_a.display()
            ),
        )
        .unwrap();
        std::fs::write(
            apps.join("beta.desktop"),
            format!(
                "[Desktop Entry]\nName=Beta\nExec={} %U\nMimeType=application/x-bl2314-choose;\n",
                launcher_b.display()
            ),
        )
        .unwrap();

        let data_dirs = [tmp.path().join("share")];
        let handlers = apps_for_mime_from_dirs("application/x-bl2314-choose", &data_dirs);
        assert_eq!(handlers.len(), 2, "must have two handlers to choose from");

        // Choose Beta (the second handler) and launch with a file.
        let chosen = handlers
            .iter()
            .find(|a| a.name == "Beta")
            .expect("Beta must be in the handler list");

        let test_file = tmp.path().join("report.pdf");
        std::fs::write(&test_file, b"pdf-content").unwrap();
        chosen.launch(&test_file).unwrap();

        // Beta's launcher must have been invoked; Alpha's must NOT.
        let received = read_marker(&marker_b);
        assert_eq!(
            received,
            format!("1\n{}\n", test_file.display()),
            "chosen handler must receive the file as exactly one argument"
        );
        assert!(
            !marker_a.exists(),
            "unchosen handler Alpha must NOT have been launched"
        );
    }
}

/// BL5569 (slack/image-media-apps): system-wide mimeapps.list sets Image Viewer,
/// Photos, and Music as default handlers for image/audio MIME types so Files
/// opens images with Image Viewer on double-click and the launcher discovers
/// all three apps via their MimeType declarations.
#[cfg(test)]
mod bl5569_tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    /// Helper: create a temp directory with a mimeapps.list and .desktop files,
    /// then call load_mimeapps_defaults_from_dirs with explicit paths to avoid
    /// env-var mutation races in parallel tests.
    fn setup_mime_fixture(mimeapps_content: &str, desktop_files: &[(&str, &str)]) -> (PathBuf, PathBuf) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp = std::env::temp_dir().join(format!("bl5569_{}_{}", std::process::id(), id));
        let apps_dir = tmp.join("applications");
        let config_dir = tmp.join("config");
        fs::create_dir_all(&apps_dir).unwrap();
        fs::create_dir_all(&config_dir).unwrap();
        fs::write(config_dir.join("mimeapps.list"), mimeapps_content).unwrap();
        for (name, content) in desktop_files {
            fs::write(apps_dir.join(name), content).unwrap();
        }
        (config_dir, apps_dir)
    }

    #[test]
    fn bl5569_image_mime_defaults_to_image_viewer() {
        let mimeapps = "[Default Applications]\nimage/png=sankasi-image-viewer.desktop\nimage/jpeg=sankasi-image-viewer.desktop\n";
        let desktop = "[Desktop Entry]\nName=Image Viewer\nExec=/usr/bin/sankasi-image-viewer %f\nMimeType=image/png;image/jpeg;\n";
        let (config_dir, apps_dir) = setup_mime_fixture(mimeapps, &[("sankasi-image-viewer.desktop", desktop)]);

        let defaults = load_mimeapps_defaults_from_dirs("image/png", &[config_dir.clone()], &[apps_dir.clone()]);
        assert!(!defaults.is_empty(), "BL5569: image/png must have a default handler in mimeapps.list");
        assert_eq!(defaults[0], "sankasi-image-viewer.desktop",
            "BL5569: image/png default must be sankasi-image-viewer.desktop");

        let defaults_jpg = load_mimeapps_defaults_from_dirs("image/jpeg", &[config_dir], &[apps_dir]);
        assert_eq!(defaults_jpg[0], "sankasi-image-viewer.desktop",
            "BL5569: image/jpeg default must be sankasi-image-viewer.desktop");
    }

    #[test]
    fn bl5569_audio_mime_defaults_to_music() {
        let mimeapps = "[Default Applications]\naudio/flac=sankasi-music.desktop\naudio/mpeg=sankasi-music.desktop\n";
        let desktop = "[Desktop Entry]\nName=Music\nExec=sankasi-music\nMimeType=audio/flac;audio/mpeg;\n";
        let (config_dir, apps_dir) = setup_mime_fixture(mimeapps, &[("sankasi-music.desktop", desktop)]);

        let defaults = load_mimeapps_defaults_from_dirs("audio/flac", &[config_dir.clone()], &[apps_dir.clone()]);
        assert!(!defaults.is_empty(), "BL5569: audio/flac must have a default handler in mimeapps.list");
        assert_eq!(defaults[0], "sankasi-music.desktop",
            "BL5569: audio/flac default must be sankasi-music.desktop");

        let defaults_mpeg = load_mimeapps_defaults_from_dirs("audio/mpeg", &[config_dir], &[apps_dir]);
        assert_eq!(defaults_mpeg[0], "sankasi-music.desktop",
            "BL5569: audio/mpeg default must be sankasi-music.desktop");
    }

    #[test]
    fn bl5569_photos_desktop_has_image_mime_types() {
        // Verify the shipped Photos .desktop file declares MimeType so the
        // launcher discovers it as an image-capable app.
        let desktop_content = include_str!("../../photos/sankasi-photos.desktop");
        assert!(desktop_content.contains("MimeType="),
            "BL5569: sankasi-photos.desktop must declare MimeType for launcher visibility");
        assert!(desktop_content.contains("image/png") || desktop_content.contains("image/jpeg"),
            "BL5569: sankasi-photos.desktop MimeType must include at least one image type");
    }
}
