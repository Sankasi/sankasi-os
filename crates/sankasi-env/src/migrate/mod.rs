//! First run after the rename: the person's folders under the legacy name move to the `sankasi` ones.
//!
//! For each of `$XDG_CONFIG_HOME` (`~/.config`), `$XDG_DATA_HOME` (`~/.local/share`), `$XDG_STATE_HOME`
//! (`~/.local/state`) and `$XDG_CACHE_HOME` (`~/.cache`): every entry of `<base>/ciyora` moves to `<base>/sankasi`
//! unless an entry of that name is already there. Two `desktop.json` files are merged into one (keys of both; where both
//! have a key, the more recently written file wins). Two folders of the same name are merged the same way, entry by
//! entry. Anything that cannot be moved stays where it was. When the old folder ends up empty it is replaced by a symlink
//! to the new one, so a script that still names the old path keeps working. Running it again does nothing.

use std::fs;

pub mod assistant;
pub mod ids;
use std::io;
use std::path::{Path, PathBuf};

/// The legacy folder name.
pub const LEGACY_DIR: &str = crate::legacy::DIR;
/// The current folder name.
pub const DIR: &str = "sankasi";

/// The person's base folders, from the XDG variables or their defaults under `$HOME`.
pub fn user_bases() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let pick = |var: &str, default: &str| -> Option<PathBuf> {
        std::env::var_os(var)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(default)))
    };
    [
        pick("XDG_CONFIG_HOME", ".config"),
        pick("XDG_DATA_HOME", ".local/share"),
        pick("XDG_STATE_HOME", ".local/state"),
        pick("XDG_CACHE_HOME", ".cache"),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Move the person's legacy folders (see the module docs). Returns one line per thing done or left, for the log.
pub fn migrate_user_dirs() -> Vec<String> {
    let mut log = Vec::new();
    for base in user_bases() {
        migrate_base(&base, &mut log);
    }
    log
}

/// Move `<base>/ciyora` into `<base>/sankasi`.
pub fn migrate_base(base: &Path, log: &mut Vec<String>) {
    let old = base.join(LEGACY_DIR);
    let new = base.join(DIR);
    match fs::symlink_metadata(&old) {
        Ok(m) if m.is_dir() => {}
        _ => return, // absent, or already the compatibility symlink
    }
    if let Err(e) = fs::create_dir_all(&new) {
        log.push(format!("cannot create {}: {e}", new.display()));
        return;
    }
    merge_dir(&old, &new, log);
    if fs::remove_dir(&old).is_ok() {
        match std::os::unix::fs::symlink(DIR, &old) {
            Ok(()) => log.push(format!("moved {} to {}", old.display(), new.display())),
            Err(e) => log.push(format!("moved {} to {} (no compatibility link: {e})", old.display(), new.display())),
        }
    } else {
        log.push(format!("{} kept: some entries already exist in {}", old.display(), new.display()));
    }
}

fn merge_dir(old: &Path, new: &Path, log: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(old) else { return };
    for entry in entries.flatten() {
        let from = entry.path();
        let to = new.join(entry.file_name());
        let from_is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        match fs::symlink_metadata(&to) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if let Err(e) = move_entry(&from, &to) {
                    log.push(format!("cannot move {}: {e}", from.display()));
                }
            }
            Ok(m) if m.is_dir() && from_is_dir => {
                merge_dir(&from, &to, log);
                let _ = fs::remove_dir(&from);
            }
            Ok(m) if m.is_file() && entry.file_name() == "desktop.json" => match merge_desktop_json(&from, &to) {
                Ok(()) => {
                    let _ = fs::remove_file(&from);
                }
                Err(e) => log.push(format!("{} kept: cannot merge into {}: {e}", from.display(), to.display())),
            },
            _ => log.push(format!("{} kept: {} already exists", from.display(), to.display())),
        }
    }
}

fn move_entry(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        // another filesystem: copy a plain file, leave anything else
        Err(_) if from.is_file() => {
            fs::copy(from, to)?;
            fs::remove_file(from)
        }
        Err(e) => Err(e),
    }
}

/// Merge the legacy `desktop.json` into the current one: the keys of both; on a key in both, the newer file's value.
pub fn merge_desktop_json(old: &Path, new: &Path) -> io::Result<()> {
    let read = |p: &Path| -> io::Result<serde_json::Map<String, serde_json::Value>> {
        let text = fs::read_to_string(p)?;
        match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(serde_json::Value::Object(m)) => Ok(m),
            Ok(_) => Err(io::Error::new(io::ErrorKind::InvalidData, "not a JSON object")),
            Err(e) => Err(io::Error::new(io::ErrorKind::InvalidData, e)),
        }
    };
    let (a, b) = (read(old)?, read(new)?);
    let mtime = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    let old_is_newer = matches!((mtime(old), mtime(new)), (Some(o), Some(n)) if o > n);
    let (base, top) = if old_is_newer { (b, a) } else { (a, b) };
    let mut merged = base;
    for (k, v) in top {
        merged.insert(k, v);
    }
    let text = serde_json::to_string_pretty(&serde_json::Value::Object(merged))? + "\n";
    let tmp = new.with_extension("json.migrating");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn write(p: &Path, s: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    }

    fn age(p: &Path, secs: u64) {
        let f = fs::File::options().write(true).open(p).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(secs)).unwrap();
    }

    #[test]
    fn a_legacy_folder_moves_and_leaves_a_link() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("ciyora/look"), "dark");
        write(&d.path().join("ciyora/ai/window-map.json"), "{}");
        let mut log = Vec::new();
        migrate_base(d.path(), &mut log);
        assert_eq!(fs::read_to_string(d.path().join("sankasi/look")).unwrap(), "dark");
        assert!(d.path().join("sankasi/ai/window-map.json").is_file());
        let link = fs::read_link(d.path().join("ciyora")).unwrap();
        assert_eq!(link, Path::new("sankasi"));
        // the old path still reaches the files
        assert_eq!(fs::read_to_string(d.path().join("ciyora/look")).unwrap(), "dark");
        assert_eq!(log.len(), 1, "{log:?}");
    }

    #[test]
    fn running_again_does_nothing() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("ciyora/look"), "dark");
        let mut log = Vec::new();
        migrate_base(d.path(), &mut log);
        let mut again = Vec::new();
        migrate_base(d.path(), &mut again);
        assert!(again.is_empty(), "{again:?}");
        assert_eq!(fs::read_to_string(d.path().join("sankasi/look")).unwrap(), "dark");
    }

    #[test]
    fn nothing_to_move_is_fine() {
        let d = tempfile::tempdir().unwrap();
        let mut log = Vec::new();
        migrate_base(d.path(), &mut log);
        assert!(log.is_empty());
        assert!(!d.path().join("sankasi").exists());
    }

    #[test]
    fn desktop_json_files_are_merged_and_the_newer_one_wins_a_shared_key() {
        let d = tempfile::tempdir().unwrap();
        let (old, new) = (d.path().join("ciyora/desktop.json"), d.path().join("sankasi/desktop.json"));
        write(&old, r#"{"wallpaper": "/usr/share/ciyora/wallpapers/fjord.jpg", "theme_mode": "dark"}"#);
        write(&new, r#"{"clock_format_24h": true, "theme_mode": "light"}"#);
        age(&old, 3600); // the current file is newer
        let mut log = Vec::new();
        migrate_base(d.path(), &mut log);
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&new).unwrap()).unwrap();
        assert_eq!(v["wallpaper"], "/usr/share/ciyora/wallpapers/fjord.jpg");
        assert_eq!(v["clock_format_24h"], true);
        assert_eq!(v["theme_mode"], "light");
        assert!(fs::read_link(d.path().join("ciyora")).is_ok(), "{log:?}");
    }

    #[test]
    fn a_newer_legacy_desktop_json_wins_its_shared_keys() {
        let d = tempfile::tempdir().unwrap();
        let (old, new) = (d.path().join("ciyora/desktop.json"), d.path().join("sankasi/desktop.json"));
        write(&old, r#"{"theme_mode": "dark"}"#);
        write(&new, r#"{"theme_mode": "light", "x": 1}"#);
        age(&new, 3600);
        migrate_base(d.path(), &mut Vec::new());
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&new).unwrap()).unwrap();
        assert_eq!((v["theme_mode"].as_str(), v["x"].as_i64()), (Some("dark"), Some(1)));
    }

    #[test]
    fn an_entry_that_exists_under_both_names_is_kept_in_the_old_folder() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("ciyora/layout.json"), "old");
        write(&d.path().join("sankasi/layout.json"), "new");
        write(&d.path().join("ciyora/outputs.json"), "moves");
        let mut log = Vec::new();
        migrate_base(d.path(), &mut log);
        assert_eq!(fs::read_to_string(d.path().join("sankasi/layout.json")).unwrap(), "new");
        assert_eq!(fs::read_to_string(d.path().join("ciyora/layout.json")).unwrap(), "old");
        assert_eq!(fs::read_to_string(d.path().join("sankasi/outputs.json")).unwrap(), "moves");
        assert!(fs::symlink_metadata(d.path().join("ciyora")).unwrap().is_dir(), "kept as a folder: {log:?}");
        assert!(log.iter().any(|l| l.contains("layout.json kept")), "{log:?}");
    }

    #[test]
    fn folders_of_the_same_name_are_merged() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("ciyora/ai/a.json"), "a");
        write(&d.path().join("sankasi/ai/b.json"), "b");
        migrate_base(d.path(), &mut Vec::new());
        assert!(d.path().join("sankasi/ai/a.json").is_file() && d.path().join("sankasi/ai/b.json").is_file());
        assert!(fs::read_link(d.path().join("ciyora")).is_ok());
    }

    #[test]
    fn a_broken_desktop_json_is_left_alone() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("ciyora/desktop.json"), "not json");
        write(&d.path().join("sankasi/desktop.json"), r#"{"a": 1}"#);
        let mut log = Vec::new();
        migrate_base(d.path(), &mut log);
        assert_eq!(fs::read_to_string(d.path().join("sankasi/desktop.json")).unwrap(), r#"{"a": 1}"#);
        assert!(d.path().join("ciyora/desktop.json").is_file());
        assert!(log.iter().any(|l| l.contains("cannot merge")), "{log:?}");
    }

    #[test]
    fn the_bases_follow_the_xdg_variables() {
        // pure function of the environment; only checks the defaults' shape when HOME is set
        if std::env::var_os("HOME").is_some() {
            assert!(user_bases().len() >= 4);
        }
    }
}
