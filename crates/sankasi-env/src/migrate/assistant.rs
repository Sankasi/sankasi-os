//! First start after the assistant was renamed to Ask Sankasi: the person's `desktop.json` keeps the assistant's settings
//! under their old keys (`sankasi_env::legacy::ASSISTANT_SETTING_KEYS`). They are renamed once: the old key's value moves
//! to the new key unless the new key is already set, and the old key is removed. The original file is copied to
//! `.ids-backup/desktop.json.before-assistant-rename` first. A file that is not a JSON object is left alone.

use std::fs;
use std::path::Path;

use crate::legacy::ASSISTANT_SETTING_KEYS;

/// Where the original file is kept, under the settings folder.
pub const BACKUP_NAME: &str = "desktop.json.before-assistant-rename";

/// Rename the assistant keys of one desktop.json. Returns whether the file changed.
pub fn migrate_desktop_json(path: &Path) -> std::io::Result<bool> {
    let Ok(text) = fs::read_to_string(path) else { return Ok(false) };
    let Ok(serde_json::Value::Object(mut obj)) = serde_json::from_str::<serde_json::Value>(&text) else { return Ok(false) };
    let mut changed = false;
    for (old, new) in ASSISTANT_SETTING_KEYS {
        if let Some(v) = obj.remove(*old) {
            obj.entry(new.to_string()).or_insert(v);
            changed = true;
        }
    }
    if !changed {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        let backup = dir.join(super::ids::BACKUP);
        fs::create_dir_all(&backup)?;
        let to = backup.join(BACKUP_NAME);
        if !to.exists() {
            fs::write(&to, &text)?;
        }
    }
    let tmp = path.with_extension("json.assistant-migrating");
    fs::write(&tmp, serde_json::to_string_pretty(&serde_json::Value::Object(obj)).unwrap_or_default())?;
    fs::rename(tmp, path)?;
    Ok(true)
}

/// Migrate the person's `~/.config/sankasi/desktop.json` (each base of `super::user_bases`). Returns lines for the log.
pub fn migrate_user_settings() -> Vec<String> {
    let mut log = Vec::new();
    for base in super::user_bases() {
        let f = base.join(super::DIR).join("desktop.json");
        match migrate_desktop_json(&f) {
            Ok(true) => log.push(format!("renamed the assistant settings in {}", f.display())),
            Ok(false) => {}
            Err(e) => log.push(format!("{} kept: {e}", f.display())),
        }
    }
    log
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(p: &Path) -> serde_json::Map<String, serde_json::Value> {
        serde_json::from_str::<serde_json::Value>(&fs::read_to_string(p).unwrap()).unwrap().as_object().unwrap().clone()
    }

    #[test]
    fn the_old_keys_move_to_the_new_ones_and_the_rest_is_kept() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("desktop.json");
        let (k0, k1, k2) = (ASSISTANT_SETTING_KEYS[0], ASSISTANT_SETTING_KEYS[1], ASSISTANT_SETTING_KEYS[2]);
        fs::write(&f, format!(r#"{{"{}": true, "{}": "local", "{}": false, "theme": "dark"}}"#, k0.0, k1.0, k2.0)).unwrap();
        assert!(migrate_desktop_json(&f).unwrap());
        let o = obj(&f);
        assert_eq!(o[k0.1], true);
        assert_eq!(o[k1.1], "local");
        assert_eq!(o[k2.1], false);
        assert_eq!(o["theme"], "dark");
        assert!(!o.contains_key(k0.0) && !o.contains_key(k1.0) && !o.contains_key(k2.0));
        assert!(d.path().join(super::super::ids::BACKUP).join(BACKUP_NAME).is_file(), "the original is kept");
        assert!(!migrate_desktop_json(&f).unwrap(), "a second run changes nothing");
    }

    #[test]
    fn a_new_key_already_set_wins() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("desktop.json");
        let (old, new) = ASSISTANT_SETTING_KEYS[0];
        fs::write(&f, format!(r#"{{"{old}": true, "{new}": false}}"#)).unwrap();
        assert!(migrate_desktop_json(&f).unwrap());
        let o = obj(&f);
        assert_eq!(o[new], false);
        assert!(!o.contains_key(old));
    }

    #[test]
    fn a_file_without_old_keys_or_not_json_is_left_alone() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("desktop.json");
        fs::write(&f, r#"{"a": 1}"#).unwrap();
        assert!(!migrate_desktop_json(&f).unwrap());
        assert_eq!(fs::read_to_string(&f).unwrap(), r#"{"a": 1}"#);
        fs::write(&f, "not json").unwrap();
        assert!(!migrate_desktop_json(&f).unwrap());
        assert!(!migrate_desktop_json(&d.path().join("missing.json")).unwrap());
    }
}
