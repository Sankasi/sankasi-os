//! BL3256: what "Remove configuration and data" deletes besides the package: the app's own folders under `~/.config` and `~/.local/share`
//! (XDG_CONFIG_HOME and XDG_DATA_HOME when set). Unchecked, the uninstall touches neither. The folders are named after the package and
//! the app's id (`org.example.App`); a name that could point anywhere else (empty, a path, `..`) is never used. The file system sits behind
//! `UserData` so the state can be tested with a fake and the real one with a temporary home.

use std::path::{Path, PathBuf};

pub trait UserData {
    /// The folders of an app with these names that exist now.
    fn existing(&self, names: &[String]) -> Vec<PathBuf>;
    /// Delete them; the folders that went, or why one did not.
    fn remove(&self, dirs: &[PathBuf]) -> Result<Vec<PathBuf>, String>;
}

/// The user's real folders.
pub struct HomeUserData {
    pub config: PathBuf,
    pub data: PathBuf,
}

impl HomeUserData {
    pub fn from_env() -> Option<HomeUserData> {
        let home = std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute())?;
        let dir = |var: &str, rel: &str| std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(rel));
        Some(HomeUserData { config: dir("XDG_CONFIG_HOME", ".config"), data: dir("XDG_DATA_HOME", ".local/share") })
    }
}

/// A folder name that is one plain path component.
pub fn safe_name(n: &str) -> bool {
    !n.is_empty() && n != "." && n != ".." && !n.contains('/') && !n.contains('\0') && !n.starts_with("..")
}

impl UserData for HomeUserData {
    fn existing(&self, names: &[String]) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = Vec::new();
        for root in [&self.config, &self.data] {
            for n in names.iter().filter(|n| safe_name(n)) {
                let p = root.join(n);
                // a real folder, not a link that leads elsewhere
                if std::fs::symlink_metadata(&p).map(|m| m.is_dir()).unwrap_or(false) && !out.contains(&p) {
                    out.push(p);
                }
            }
        }
        out
    }

    fn remove(&self, dirs: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
        let mut gone = Vec::new();
        for d in dirs {
            // only inside the two roots, one level down
            let ok = [&self.config, &self.data].iter().any(|r| d.parent() == Some(r.as_path())) && d.file_name().and_then(|n| n.to_str()).is_some_and(safe_name);
            if !ok {
                return Err(format!("{} is not an app folder", d.display()));
            }
            std::fs::remove_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
            gone.push(d.clone());
        }
        Ok(gone)
    }
}

/// Delete the user data of the app known by `names` (package name, app id). Returns what went.
pub fn remove_user_data(fs: &dyn UserData, names: &[String]) -> Result<Vec<PathBuf>, String> {
    let dirs = fs.existing(names);
    fs.remove(&dirs)
}

pub fn display(p: &Path) -> String {
    p.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> (tempfile::TempDir, HomeUserData) {
        let d = tempfile::tempdir().unwrap();
        let fs = HomeUserData { config: d.path().join(".config"), data: d.path().join(".local/share") };
        for p in ["gitg", "org.gnome.gitg", "other"] {
            std::fs::create_dir_all(fs.config.join(p)).unwrap();
            std::fs::write(fs.config.join(p).join("settings.ini"), "x").unwrap();
        }
        std::fs::create_dir_all(fs.data.join("gitg/history")).unwrap();
        (d, fs)
    }

    #[test]
    fn checked_removes_the_apps_config_and_data_folders_and_only_those() {
        let (_d, fs) = home();
        let names = vec!["gitg".to_string(), "org.gnome.gitg".to_string()];
        let gone = remove_user_data(&fs, &names).unwrap();
        assert_eq!(gone.len(), 3, "config/gitg, config/org.gnome.gitg, data/gitg: {gone:?}");
        assert!(!fs.config.join("gitg").exists() && !fs.config.join("org.gnome.gitg").exists() && !fs.data.join("gitg").exists());
        assert!(fs.config.join("other/settings.ini").exists(), "another app's folder stays");
        assert!(fs.config.exists() && fs.data.exists(), "the roots stay");
    }

    #[test]
    fn unchecked_is_nothing_called_so_the_folders_are_preserved_and_reinstalling_finds_them() {
        let (_d, fs) = home();
        // the unchecked path never calls remove_user_data: what exists() lists is intact
        let names = vec!["gitg".to_string()];
        assert_eq!(fs.existing(&names).len(), 2);
        assert!(fs.config.join("gitg/settings.ini").exists());
    }

    #[test]
    fn names_that_point_elsewhere_are_never_deleted() {
        let (d, fs) = home();
        let names: Vec<String> = ["", ".", "..", "../x", "a/b", "..hidden"].iter().map(|s| s.to_string()).collect();
        assert!(fs.existing(&names).is_empty());
        assert!(fs.remove(&[fs.config.clone()]).is_err(), "the root itself");
        assert!(fs.remove(&[d.path().to_path_buf()]).is_err());
        assert!(fs.remove(&[fs.config.join("gitg/..")]).is_err(), "a dot-dot path");
        assert!(fs.config.join("gitg").exists());
    }

    #[test]
    fn a_link_to_a_folder_is_not_followed() {
        let (d, fs) = home();
        let elsewhere = d.path().join("precious");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::remove_dir_all(fs.config.join("other")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, fs.config.join("other")).unwrap();
        assert!(fs.existing(&["other".to_string()]).is_empty());
        assert!(elsewhere.exists());
    }
}

/// The step after the package manager finished a removal: only when it succeeded and "Remove configuration and data" was chosen.
/// None: nothing to do (unchecked, or the removal failed so the app is still installed).
pub fn after_remove(chosen: bool, removal_ok: bool, fs: &dyn UserData, names: &[String]) -> Option<Result<Vec<PathBuf>, String>> {
    (chosen && removal_ok).then(|| remove_user_data(fs, names))
}

#[cfg(test)]
mod flow_tests {
    use super::*;

    #[test]
    fn only_a_successful_removal_with_the_box_checked_deletes_and_the_sequence_uninstall_reinstall_uninstall_keeps_unchecked_data() {
        let d = tempfile::tempdir().unwrap();
        let fs = HomeUserData { config: d.path().join("c"), data: d.path().join("d") };
        std::fs::create_dir_all(fs.config.join("gitg")).unwrap();
        let names = vec!["gitg".to_string()];
        assert!(after_remove(false, true, &fs, &names).is_none(), "unchecked: preserved");
        assert!(fs.config.join("gitg").exists());
        assert!(after_remove(true, false, &fs, &names).is_none(), "the uninstall failed: the app and its data stay");
        assert!(fs.config.join("gitg").exists());
        // reinstalled (the folder is still there), uninstalled again unchecked: still preserved
        assert!(after_remove(false, true, &fs, &names).is_none());
        assert!(fs.config.join("gitg").exists());
        let gone = after_remove(true, true, &fs, &names).unwrap().unwrap();
        assert_eq!(gone, vec![fs.config.join("gitg")]);
        assert!(!fs.config.join("gitg").exists(), "checked: the config dir is removed");
    }
}
