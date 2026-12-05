//! First run after the app-id rename: the person's saved settings name apps and themes by their legacy ids
//! (`com.ciyora.files`, `ciyora-silver`, ...). The files under the person's `sankasi` folders are rewritten once to the
//! current ids (`org.sankasi.files`, `sankasi-silver`), and folders or files named by a legacy app id are renamed. A
//! marker file in each folder records that it was done, so it runs once.
//!
//! Only text files up to 4 MB are rewritten (no NUL byte, valid UTF-8); logs and anything else are left alone.
//! Before a file is rewritten its original is copied to `<folder>/.ids-backup/<same path>`, and every rename is listed in
//! `<folder>/.ids-backup/renamed.txt`, so the person's old settings can be restored by hand.

use std::fs;
use std::path::Path;

/// Legacy -> current id prefixes and names, applied in this order.
pub const ID_RENAMES: &[(&str, &str)] = &[
    ("com.ciyora.sankasi.", "org.sankasi."),
    ("com.ciyora.", "org.sankasi."),
    ("org.ciyora.", "org.sankasi."),
    ("ciyora-silver", "sankasi-silver"),
    ("ciyora-graphite", "sankasi-graphite"),
];

/// The marker left in a folder once its ids are migrated.
pub const MARKER: &str = ".ids-migrated";
/// The folder that keeps the originals.
pub const BACKUP: &str = ".ids-backup";
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// Rewrite a text to the current ids.
pub fn rename_ids(text: &str) -> String {
    let mut out = text.to_string();
    for (old, new) in ID_RENAMES {
        if out.contains(old) {
            out = out.replace(old, new);
        }
    }
    out
}

/// Migrate the ids under each of the person's `sankasi` folders (see the module docs). Returns lines for the log.
pub fn migrate_user_ids() -> Vec<String> {
    let mut log = Vec::new();
    for base in super::user_bases() {
        let dir = base.join(super::DIR);
        if dir.is_dir() {
            migrate_ids_in(&dir, &mut log);
        }
    }
    log
}

/// Migrate the ids of everything under `dir`, once.
pub fn migrate_ids_in(dir: &Path, log: &mut Vec<String>) {
    if dir.join(MARKER).exists() {
        return;
    }
    let mut changed = 0usize;
    walk(dir, dir, 0, &mut changed, log);
    if fs::write(dir.join(MARKER), "app and theme ids migrated to org.sankasi.* / sankasi-*\n").is_ok() && changed > 0 {
        log.push(format!("updated the app ids in {changed} item(s) under {}", dir.display()));
    }
}

fn backup_file(root: &Path, path: &Path) -> std::io::Result<()> {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let to = root.join(BACKUP).join(rel);
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    if !to.exists() {
        fs::copy(path, &to)?;
    }
    Ok(())
}

fn note_rename(root: &Path, from: &Path, to: &Path) {
    use std::io::Write;
    let _ = fs::create_dir_all(root.join(BACKUP));
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(root.join(BACKUP).join("renamed.txt")) {
        let rel = |p: &Path| p.strip_prefix(root).unwrap_or(p).display().to_string();
        let _ = writeln!(f, "{} -> {}", rel(from), rel(to));
    }
}

fn walk(root: &Path, dir: &Path, depth: usize, changed: &mut usize, log: &mut Vec<String>) {
    if depth > 8 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let mut path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if depth == 0 && (name == BACKUP || name == MARKER) {
            continue;
        }
        let new_name = rename_ids(&name);
        if new_name != name {
            let target = dir.join(&new_name);
            if target.exists() {
                log.push(format!("{} kept: {} already exists", path.display(), target.display()));
            } else if fs::rename(&path, &target).is_ok() {
                note_rename(root, &path, &target);
                path = target;
                *changed += 1;
            }
        }
        if ft.is_dir() {
            walk(root, &path, depth + 1, changed, log);
        } else if ft.is_file() && !name.ends_with(".log") {
            let Ok(meta) = fs::metadata(&path) else { continue };
            if meta.len() > MAX_BYTES {
                continue;
            }
            let Ok(bytes) = fs::read(&path) else { continue };
            if bytes.contains(&0) {
                continue;
            }
            let Ok(text) = String::from_utf8(bytes) else { continue };
            let new_text = rename_ids(&text);
            if new_text != text {
                if let Err(e) = backup_file(root, &path) {
                    log.push(format!("{} kept: no backup possible: {e}", path.display()));
                    continue;
                }
                let tmp = path.with_extension("ids-migrating");
                if fs::write(&tmp, &new_text).is_ok() && fs::set_permissions(&tmp, meta.permissions()).is_ok() && fs::rename(&tmp, &path).is_ok() {
                    *changed += 1;
                } else {
                    let _ = fs::remove_file(&tmp);
                    log.push(format!("{} kept: could not rewrite it", path.display()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: &Path, s: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    }

    #[test]
    fn ids_in_settings_files_are_rewritten() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("desktop.json");
        write(&f, r#"{"pins": ["com.ciyora.files", "com.ciyora.terminal", "org.gnome.Calculator"], "theme": "ciyora-silver"}"#);
        let mut log = Vec::new();
        migrate_ids_in(d.path(), &mut log);
        assert_eq!(
            fs::read_to_string(&f).unwrap(),
            r#"{"pins": ["org.sankasi.files", "org.sankasi.terminal", "org.gnome.Calculator"], "theme": "sankasi-silver"}"#
        );
        assert!(d.path().join(MARKER).exists());
        assert_eq!(log.len(), 1, "{log:?}");
    }

    #[test]
    fn the_originals_are_backed_up_and_renames_listed() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("ui/desktop.json"), r#"{"pins": ["com.ciyora.files"]}"#);
        write(&d.path().join("apps/com.ciyora.notes/x.txt"), "plain");
        migrate_ids_in(d.path(), &mut Vec::new());
        assert_eq!(fs::read_to_string(d.path().join(".ids-backup/ui/desktop.json")).unwrap(), r#"{"pins": ["com.ciyora.files"]}"#);
        let renamed = fs::read_to_string(d.path().join(".ids-backup/renamed.txt")).unwrap();
        assert!(renamed.contains("apps/com.ciyora.notes -> apps/org.sankasi.notes"), "{renamed}");
        // the backups themselves are not rewritten on a later run
        fs::remove_file(d.path().join(MARKER)).unwrap();
        migrate_ids_in(d.path(), &mut Vec::new());
        assert_eq!(fs::read_to_string(d.path().join(".ids-backup/ui/desktop.json")).unwrap(), r#"{"pins": ["com.ciyora.files"]}"#);
    }

    #[test]
    fn appstream_and_org_prefixed_ids_map_to_the_same_scheme() {
        assert_eq!(rename_ids("com.ciyora.sankasi.Files"), "org.sankasi.Files");
        assert_eq!(rename_ids("org.ciyora.density"), "org.sankasi.density");
        assert_eq!(rename_ids("ciyora-graphite"), "sankasi-graphite");
        assert_eq!(rename_ids("org.sankasi.files"), "org.sankasi.files");
    }

    #[test]
    fn entries_named_by_an_app_id_are_renamed_and_their_contents_updated() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("apps/com.ciyora.notes/state.json"), r#"{"id": "com.ciyora.notes"}"#);
        migrate_ids_in(d.path(), &mut Vec::new());
        let moved = d.path().join("apps/org.sankasi.notes/state.json");
        assert_eq!(fs::read_to_string(moved).unwrap(), r#"{"id": "org.sankasi.notes"}"#);
        assert!(!d.path().join("apps/com.ciyora.notes").exists());
    }

    #[test]
    fn it_runs_once() {
        let d = tempfile::tempdir().unwrap();
        migrate_ids_in(d.path(), &mut Vec::new());
        // written after the marker: left alone, as a later legacy id cannot appear in a migrated folder
        write(&d.path().join("x.json"), "com.ciyora.files");
        migrate_ids_in(d.path(), &mut Vec::new());
        assert_eq!(fs::read_to_string(d.path().join("x.json")).unwrap(), "com.ciyora.files");
    }

    #[test]
    fn binary_files_and_logs_are_left_alone() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("db.sqlite"), b"com.ciyora.files\0\x01").unwrap();
        write(&d.path().join("session.log"), "com.ciyora.files");
        migrate_ids_in(d.path(), &mut Vec::new());
        assert_eq!(fs::read(d.path().join("db.sqlite")).unwrap(), b"com.ciyora.files\0\x01");
        assert_eq!(fs::read_to_string(d.path().join("session.log")).unwrap(), "com.ciyora.files");
    }

    #[test]
    fn a_name_that_exists_under_both_ids_is_kept() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("com.ciyora.files.json"), "old");
        write(&d.path().join("org.sankasi.files.json"), "new");
        let mut log = Vec::new();
        migrate_ids_in(d.path(), &mut log);
        assert_eq!(fs::read_to_string(d.path().join("org.sankasi.files.json")).unwrap(), "new");
        assert!(log.iter().any(|l| l.contains("kept")), "{log:?}");
    }

    #[test]
    fn file_permissions_survive_the_rewrite() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("rules.toml");
        write(&f, "app = \"com.ciyora.mail\"");
        fs::set_permissions(&f, fs::Permissions::from_mode(0o600)).unwrap();
        migrate_ids_in(d.path(), &mut Vec::new());
        assert_eq!(fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::read_to_string(&f).unwrap(), "app = \"org.sankasi.mail\"");
    }
}
