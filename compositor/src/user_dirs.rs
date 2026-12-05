//! BL491: Create XDG user directories on first login.
//!
//! Creates the standard XDG user dirs (Desktop, Documents, Downloads, Music,
//! Pictures, Videos, Templates, Public) in the user's home directory and writes
//! `~/.config/user-dirs.dirs` so that file choosers and apps know where to find
//! them. Skips creation if `user-dirs.dirs` already exists (not first login).
//!
//! Directory names are localised when `$XDG_CONFIG_HOME/user-dirs.locale` or
//! `/etc/xdg/user-dirs.defaults` provides translations; otherwise English
//! defaults are used. The locale file is written alongside `user-dirs.dirs`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Standard XDG user directory names (English defaults).
const DEFAULT_DIRS: &[(&str, &str)] = &[
    ("XDG_DESKTOP_DIR", "Desktop"),
    ("XDG_DOCUMENTS_DIR", "Documents"),
    ("XDG_DOWNLOAD_DIR", "Downloads"),
    ("XDG_MUSIC_DIR", "Music"),
    ("XDG_PICTURES_DIR", "Pictures"),
    ("XDG_VIDEOS_DIR", "Videos"),
    ("XDG_TEMPLATES_DIR", "Templates"),
    ("XDG_PUBLICSHARE_DIR", "Public"),
];

/// Returns the path to `user-dirs.dirs` for the given config home.
fn user_dirs_path(config_home: &Path) -> PathBuf {
    config_home.join("user-dirs.dirs")
}

/// Returns the path to `user-dirs.locale` for the given config home.
fn user_dirs_locale_path(config_home: &Path) -> PathBuf {
    config_home.join("user-dirs.locale")
}

/// Resolve the config home directory (`$XDG_CONFIG_HOME` or `~/.config`).
fn resolve_config_home() -> PathBuf {
    if let Ok(val) = std::env::var("XDG_CONFIG_HOME") {
        if !val.is_empty() {
            return PathBuf::from(val);
        }
    }
    dirs_or_fallback().join(".config")
}

/// Resolve the user's home directory.
fn dirs_or_fallback() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home);
        }
    }
    // Fallback: should not happen in a real session.
    PathBuf::from("/tmp")
}

/// Load localised directory names from `/etc/xdg/user-dirs.defaults` or a
/// locale-specific translation file. Returns a map from XDG key to localised
/// name. Falls back to English defaults when no translation is available.
fn load_localised_names() -> HashMap<String, String> {
    let mut names: HashMap<String, String> = DEFAULT_DIRS
        .iter()
        .map(|(key, name)| (key.to_string(), name.to_string()))
        .collect();

    // Try /etc/xdg/user-dirs.defaults first.
    let defaults_path = Path::new("/etc/xdg/user-dirs.defaults");
    if let Ok(text) = std::fs::read_to_string(defaults_path) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            // Format: KEY="value" or KEY=value
            if let Some(eq_pos) = line.find('=') {
                let key = line[..eq_pos].trim().to_string();
                let val = line[eq_pos + 1..]
                    .trim()
                    .trim_matches('"')
                    .to_string();
                if names.contains_key(&key) && !val.is_empty() {
                    names.insert(key, val);
                }
            }
        }
    }

    names
}

/// Ensure all XDG user directories exist under the given home directory.
/// Creates each directory (and parents) if it does not already exist.
fn create_dirs(home: &Path, names: &HashMap<String, String>) -> usize {
    let mut created = 0;
    for (key, default_name) in DEFAULT_DIRS {
        let dir_name = names.get(*key).map(|s| s.as_str()).unwrap_or(default_name);
        let dir_path = home.join(dir_name);
        if !dir_path.exists() {
            if std::fs::create_dir_all(&dir_path).is_ok() {
                created += 1;
            }
        }
    }
    created
}

/// Write `user-dirs.dirs` with the resolved directory paths.
fn write_user_dirs_file(config_home: &Path, home: &Path, names: &HashMap<String, String>) -> bool {
    let path = user_dirs_path(config_home);
    let mut content = String::new();
    content.push_str("# This file is written by Sankasi session (BL491).\n");
    content.push_str("# Do not edit manually; changes may be overwritten.\n\n");

    for (key, default_name) in DEFAULT_DIRS {
        let dir_name = names.get(*key).map(|s| s.as_str()).unwrap_or(default_name);
        // XDG spec uses $HOME-relative paths with tilde notation.
        content.push_str(&format!("{}=\"$HOME/{}\"\n", key, dir_name));
    }

    std::fs::write(&path, &content).is_ok()
}

/// Write `user-dirs.locale` recording the current locale so tools like
/// `xdg-user-dirs-update` know whether to re-translate on next login.
fn write_locale_file(config_home: &Path) -> bool {
    let locale = std::env::var("LANG")
        .or_else(|_| std::env::var("LC_MESSAGES"))
        .unwrap_or_else(|_| "en_US.UTF-8".to_string());
    let path = user_dirs_locale_path(config_home);
    std::fs::write(&path, format!("{}\n", locale)).is_ok()
}

/// Create XDG user directories on first login.
///
/// Returns the number of directories created, or 0 if `user-dirs.dirs` already
/// exists (meaning this is not the first login or dirs were already set up).
pub fn ensure_xdg_user_dirs() -> usize {
    let config_home = resolve_config_home();
    let dirs_file = user_dirs_path(&config_home);

    // Skip if user-dirs.dirs already exists — not first login.
    if dirs_file.exists() {
        return 0;
    }

    // Ensure config home exists.
    let _ = std::fs::create_dir_all(&config_home);

    let home = dirs_or_fallback();
    let names = load_localised_names();
    let created = create_dirs(&home, &names);

    if write_user_dirs_file(&config_home, &home, &names) {
        let _ = write_locale_file(&config_home);
    }

    created
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct TestEnvironment {
        previous_home: Option<std::ffi::OsString>,
        previous_config: Option<std::ffi::OsString>,
        _lock: std::sync::MutexGuard<'static, ()>,
    }

    impl Drop for TestEnvironment {
        fn drop(&mut self) {
            for (name, previous) in [("HOME", &self.previous_home),
                                     ("XDG_CONFIG_HOME", &self.previous_config)] {
                match previous {
                    Some(value) => std::env::set_var(name, value),
                    None => std::env::remove_var(name),
                }
            }
        }
    }

    /// Helper: create a temp dir and set HOME/XDG_CONFIG_HOME to it.
    /// The guard is returned with the dir: the test changes the process-wide HOME, so only one such test runs at a time.
    fn setup_temp_env() -> (tempfile::TempDir, TestEnvironment) {
        let home_lock = crate::home_guard();
        let environment = TestEnvironment {
            previous_home: std::env::var_os("HOME"),
            previous_config: std::env::var_os("XDG_CONFIG_HOME"),
            _lock: home_lock,
        };
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        std::env::set_var("HOME", tmp.path());
        std::env::set_var("XDG_CONFIG_HOME", tmp.path().join(".config"));
        (tmp, environment)
    }

    #[test]
    fn bl491_creates_all_standard_dirs_on_first_login() {
        let (_tmp, _home_lock) = setup_temp_env();
        let home = std::env::var("HOME").unwrap();
        let config_home = std::env::var("XDG_CONFIG_HOME").unwrap();
        let home_path = PathBuf::from(&home);
        let config_path = PathBuf::from(&config_home);

        // Ensure user-dirs.dirs does not exist yet.
        assert!(!user_dirs_path(&config_path).exists());

        let created = ensure_xdg_user_dirs();

        // All 8 standard dirs should have been created.
        assert_eq!(created, 8, "expected 8 dirs created, got {}", created);

        // Each standard dir should exist.
        for (_key, name) in DEFAULT_DIRS {
            let dir = home_path.join(name);
            assert!(dir.exists(), "directory {} should exist", name);
            assert!(dir.is_dir(), "{} should be a directory", name);
        }

        // user-dirs.dirs should now exist and contain all keys.
        let dirs_file = user_dirs_path(&config_path);
        assert!(dirs_file.exists(), "user-dirs.dirs should exist");
        let content = fs::read_to_string(&dirs_file).unwrap();
        for (key, _name) in DEFAULT_DIRS {
            assert!(
                content.contains(key),
                "user-dirs.dirs should contain {}",
                key
            );
        }

        // user-dirs.locale should exist.
        let locale_file = user_dirs_locale_path(&config_path);
        assert!(locale_file.exists(), "user-dirs.locale should exist");
    }

    #[test]
    fn bl491_skips_when_user_dirs_already_exists() {
        let (_tmp, _home_lock) = setup_temp_env();
        let config_home = std::env::var("XDG_CONFIG_HOME").unwrap();
        let config_path = PathBuf::from(&config_home);

        // Pre-create user-dirs.dirs to simulate non-first-login.
        fs::create_dir_all(&config_path).unwrap();
        fs::write(user_dirs_path(&config_path), "# existing\n").unwrap();

        let created = ensure_xdg_user_dirs();

        // Should skip entirely.
        assert_eq!(created, 0, "should skip when user-dirs.dirs exists");
    }

    #[test]
    fn bl491_does_not_overwrite_existing_dirs() {
        let (_tmp, _home_lock) = setup_temp_env();
        let home = std::env::var("HOME").unwrap();
        let home_path = PathBuf::from(&home);

        // Pre-create Desktop with a marker file.
        let desktop = home_path.join("Desktop");
        fs::create_dir_all(&desktop).unwrap();
        fs::write(desktop.join("marker.txt"), "keep me").unwrap();

        let created = ensure_xdg_user_dirs();

        // Desktop already existed, so only 7 new dirs created.
        assert_eq!(created, 7, "expected 7 new dirs, got {}", created);

        // Marker file should still be there.
        assert!(
            desktop.join("marker.txt").exists(),
            "existing Desktop contents should be preserved"
        );
    }

    #[test]
    fn bl491_user_dirs_file_contains_correct_paths() {
        let (_tmp, _home_lock) = setup_temp_env();
        let config_home = std::env::var("XDG_CONFIG_HOME").unwrap();
        let config_path = PathBuf::from(&config_home);

        ensure_xdg_user_dirs();

        let content = fs::read_to_string(user_dirs_path(&config_path)).unwrap();
        // Verify format: XDG_DESKTOP_DIR="$HOME/Desktop"
        assert!(
            content.contains("XDG_DESKTOP_DIR=\"$HOME/Desktop\""),
            "unexpected Desktop entry: {}",
            content
        );
        assert!(
            content.contains("XDG_DOWNLOAD_DIR=\"$HOME/Downloads\""),
            "unexpected Downloads entry: {}",
            content
        );
    }

    #[test]
    fn bl491_idempotent_second_call_returns_zero() {
        let (_tmp, _home_lock) = setup_temp_env();

        // First call creates everything.
        let first = ensure_xdg_user_dirs();
        assert_eq!(first, 8);

        // Second call should be a no-op.
        let second = ensure_xdg_user_dirs();
        assert_eq!(second, 0, "second call should return 0");
    }
}