//! The desktop sheaf's persistence in the Files per-context view config (desktop-sheaf.md section 9, BL1726).
//!
//! The gathered folders, each folder's content presentation and the sort key live in the desktop's own context entry
//! (`desktop:<id>`, key `sheaf`) of the file browser's `view-config.json`, next to that context's view mode, sort and
//! columns. This module reads and writes only that entry, as JSON values, so every other context and every other field of
//! the file survive a write; the file is replaced atomically. The sheaf's old own file, `sheaf-<desktop>.json`, is read
//! once by [`migrate_legacy`], imported without loss and renamed `.migrated`.

use super::persist::SheafConfig;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

/// What the desktop keeps of its sheaves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesktopSheaf {
    /// The gathered folders, in tile order (a folder name, or a path from an imported legacy file).
    pub gathered: Vec<String>,
    /// Folder (as in `gathered`) -> content presentation label ("Arc", "Grid", "List", "Adaptive").
    pub presentation: BTreeMap<String, String>,
    /// The desktop's sort key label ("Name", "Date Modified", ...).
    pub sort_key: String,
}

/// The version of the sheaf entry this build writes and reads. A newer entry is not ours to read (BL2064).
pub const VERSION: u64 = 1;

/// What the file holds for a desktop's sheaf, told apart so the desktop can name why it starts with plain tiles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stored {
    /// no file, no context entry or no sheaf entry: a fresh desktop
    Missing,
    Valid(DesktopSheaf),
    /// the file or the entry cannot be read (truncated, not JSON, the wrong shape): the reason
    Corrupt(String),
    /// the entry was written by a newer version of the desktop
    Newer(u64),
}

/// The view-config file under the config directory `config_dir` (`~/.config/sankasi`).
pub fn view_config_file(config_dir: &Path) -> PathBuf {
    config_dir.join("files").join("view-config.json")
}

/// A desktop's context id in the view config.
pub fn context_id(desktop_id: &str) -> String {
    format!("desktop:{desktop_id}")
}

fn read_all(file: &Path) -> Map<String, Value> {
    std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

/// The sheaf entry of `ctx`, looked at closely: valid, missing, corrupt (with the reason) or from a newer version.
pub fn inspect(file: &Path, ctx: &str) -> Stored {
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Stored::Missing,
        Err(e) => return Stored::Corrupt(format!("cannot be read: {e}")),
    };
    let all = match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(o)) => o,
        Ok(_) => return Stored::Corrupt("is not a JSON object".into()),
        Err(e) => return Stored::Corrupt(format!("is not valid JSON ({e})")),
    };
    let Some(entry) = all.get(ctx) else { return Stored::Missing };
    let Some(entry) = entry.as_object() else { return Stored::Corrupt(format!("{ctx} is not an object")) };
    let Some(sheaf) = entry.get("sheaf") else { return Stored::Missing };
    let Some(sheaf) = sheaf.as_object() else { return Stored::Corrupt(format!("{ctx}.sheaf is not an object")) };
    let version = sheaf.get("version").and_then(|v| v.as_u64()).unwrap_or(1);
    if version > VERSION {
        return Stored::Newer(version);
    }
    let Some(gathered) = sheaf.get("gathered").and_then(|g| g.as_array()) else {
        return Stored::Corrupt(format!("{ctx}.sheaf has no list of gathered folders"));
    };
    Stored::Valid(DesktopSheaf {
        gathered: gathered.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
        presentation: sheaf
            .get("presentation")
            .and_then(|p| p.as_object())
            .map(|o| o.iter().filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string()))).collect())
            .unwrap_or_default(),
        sort_key: sheaf.get("sort_key").and_then(|v| v.as_str()).unwrap_or("").to_string(),
    })
}

/// The sheaf entry of `ctx`, None when the context has none (or it cannot be used: see [`inspect`]).
pub fn read(file: &Path, ctx: &str) -> Option<DesktopSheaf> {
    match inspect(file, ctx) {
        Stored::Valid(s) => Some(s),
        _ => None,
    }
}

/// A point of [`write_with`] a test can stop at, as a crash would.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// the new file is complete next to the old one and has not replaced it yet
    TempWritten,
}

/// Write `ctx`'s sheaf entry; everything else in the file is kept, and the file is replaced atomically (written beside it and
/// renamed over it). A file that cannot be read, or an entry from a newer version, is first set aside (`.corrupt`, `.v<N>.bak`)
/// rather than overwritten unseen.
pub fn write(file: &Path, ctx: &str, s: &DesktopSheaf) -> io::Result<()> {
    write_with(file, ctx, s, &mut |_| Ok(()))
}

/// As [`write`], calling `at` at each [`Stage`]; an error from it stops the write there, as a crash would: the old file is
/// still the file and the half-written copy is removed.
pub fn write_with(file: &Path, ctx: &str, s: &DesktopSheaf, at: &mut dyn FnMut(Stage) -> io::Result<()>) -> io::Result<()> {
    match inspect(file, ctx) {
        Stored::Corrupt(_) if file.exists() => set_aside(file, "corrupt")?,
        Stored::Newer(v) => set_aside(file, &format!("v{v}.bak"))?,
        _ => {}
    }
    let mut all = read_all(file);
    let entry = all.entry(ctx.to_string()).or_insert_with(|| json!({}));
    if !entry.is_object() {
        *entry = json!({});
    }
    entry["sheaf"] = json!({ "version": VERSION, "gathered": s.gathered, "presentation": s.presentation, "sort_key": s.sort_key });
    if let Some(d) = file.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = file.with_extension(format!("json.tmp{}", std::process::id()));
    std::fs::write(&tmp, serde_json::to_string_pretty(&Value::Object(all)).map_err(io::Error::other)?)?;
    if let Err(e) = at(Stage::TempWritten) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, file)
}

/// Keep what is in `file` under another name (`<file>.<why>`) so a write does not destroy it.
fn set_aside(file: &Path, why: &str) -> io::Result<()> {
    let mut aside = file.as_os_str().to_owned();
    aside.push(format!(".{why}"));
    std::fs::copy(file, PathBuf::from(aside)).map(|_| ())
}

/// What a roaming export may carry of the view config: the sheaf state is a machine fact (a tile position is wrong on another
/// machine), so every context's `sheaf` entry is left out. Everything else in the file is as it was.
pub fn roam_export(all: &Value) -> Value {
    let mut out = all.clone();
    if let Some(o) = out.as_object_mut() {
        for (_, ctx) in o.iter_mut() {
            if let Some(c) = ctx.as_object_mut() {
                c.remove("sheaf");
            }
        }
    }
    out
}

/// The sort label the desktop shows for a stored sort key (the old file used the file browser's words).
fn sort_label(raw: &str) -> String {
    match raw {
        "name" => "Name",
        "date" | "date_modified" => "Date Modified",
        "date_added" => "Date Added",
        "date_created" => "Date Created",
        "type" | "kind" => "Kind",
        other => other,
    }
    .to_string()
}

/// Import the legacy `sheaf-<desktop>.json` in `config_dir` into the desktop's context entry of `file`, once. Returns
/// whether it imported. Nothing is imported (and the legacy file is left alone) when the context already has a sheaf entry
/// or when the legacy file is missing or unreadable; after an import the legacy file is renamed `.migrated`.
pub fn migrate_legacy(config_dir: &Path, desktop_id: &str, file: &Path) -> io::Result<bool> {
    let ctx = context_id(desktop_id);
    if read(file, &ctx).is_some() {
        return Ok(false);
    }
    let legacy = SheafConfig::path_for(config_dir, desktop_id);
    let Ok(bytes) = std::fs::read(&legacy) else { return Ok(false) };
    if serde_json::from_slice::<SheafConfig>(&bytes).is_err() {
        return Ok(false);
    }
    let cfg = SheafConfig::load(&legacy);
    let label = format!("{:?}", cfg.presentation);
    let imported = DesktopSheaf {
        presentation: cfg.gathered.iter().map(|g| (g.clone(), label.clone())).collect(),
        gathered: cfg.gathered,
        sort_key: sort_label(&cfg.sort_key),
    };
    write(file, &ctx, &imported)?;
    let mut migrated = legacy.clone().into_os_string();
    migrated.push(".migrated");
    std::fs::rename(&legacy, PathBuf::from(migrated))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_keeps_every_other_context_and_field() {
        let dir = tempfile::tempdir().unwrap();
        let file = view_config_file(dir.path());
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, r#"{"window":{"mode":"List","sort":"size"},"desktop:d":{"sort":"date","icon_size":64}}"#).unwrap();
        let s = DesktopSheaf { gathered: vec!["Projects".into()], presentation: [("Projects".to_string(), "Grid".to_string())].into(), sort_key: "Kind".into() };
        write(&file, "desktop:d", &s).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(v["window"]["sort"], "size", "another context is untouched");
        assert_eq!(v["desktop:d"]["icon_size"], 64, "the context's own view fields are untouched");
        assert_eq!(read(&file, "desktop:d"), Some(s));
        assert_eq!(read(&file, "window"), None);
    }

    #[test]
    fn a_legacy_file_is_imported_once_without_loss_and_renamed() {
        let dir = tempfile::tempdir().unwrap();
        let file = view_config_file(dir.path());
        let legacy = SheafConfig::path_for(dir.path(), "desk0");
        std::fs::write(&legacy, r#"{"gathered":["/h/Downloads","/h/Projects","/h/Photos"],"presentation":"Grid","sort_key":"date"}"#).unwrap();
        assert!(migrate_legacy(dir.path(), "desk0", &file).unwrap());
        let s = read(&file, "desktop:desk0").unwrap();
        assert_eq!(s.gathered, ["/h/Downloads", "/h/Projects", "/h/Photos"]);
        assert!(s.presentation.values().all(|p| p == "Grid") && s.presentation.len() == 3);
        assert_eq!(s.sort_key, "Date Modified");
        assert!(!legacy.exists() && dir.path().join("sheaf-desk0.json.migrated").exists());
        // a second start: nothing is imported again, even if a legacy file reappears
        std::fs::write(&legacy, r#"{"gathered":["/x"],"presentation":"Arc","sort_key":"name"}"#).unwrap();
        assert!(!migrate_legacy(dir.path(), "desk0", &file).unwrap());
        assert_eq!(read(&file, "desktop:desk0").unwrap().gathered.len(), 3);
        assert!(legacy.exists(), "and it is left alone");
    }

    #[test]
    fn an_unreadable_legacy_file_is_not_renamed() {
        let dir = tempfile::tempdir().unwrap();
        let file = view_config_file(dir.path());
        let legacy = SheafConfig::path_for(dir.path(), "d");
        std::fs::write(&legacy, "not json").unwrap();
        assert!(!migrate_legacy(dir.path(), "d", &file).unwrap());
        assert!(legacy.exists());
    }

    fn sheaf() -> DesktopSheaf {
        DesktopSheaf { gathered: vec!["Projects".into()], presentation: [("Projects".to_string(), "Grid".to_string())].into(), sort_key: "Kind".into() }
    }

    #[test]
    fn inspect_tells_valid_missing_corrupt_and_newer_apart() {
        let dir = tempfile::tempdir().unwrap();
        let file = view_config_file(dir.path());
        assert_eq!(inspect(&file, "desktop:d"), Stored::Missing, "no file");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        write(&file, "desktop:d", &sheaf()).unwrap();
        assert_eq!(inspect(&file, "desktop:d"), Stored::Valid(sheaf()));
        assert_eq!(inspect(&file, "desktop:other"), Stored::Missing);
        // the file records its version
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(v["desktop:d"]["sheaf"]["version"], VERSION);
        // truncated
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, &text[..text.len() / 2]).unwrap();
        assert!(matches!(inspect(&file, "desktop:d"), Stored::Corrupt(r) if r.contains("not valid JSON")));
        // a version 99 entry
        std::fs::write(&file, r#"{"desktop:d":{"sheaf":{"version":99,"gathered":["X"]}}}"#).unwrap();
        assert_eq!(inspect(&file, "desktop:d"), Stored::Newer(99));
        assert_eq!(read(&file, "desktop:d"), None, "a newer entry is not read");
        // the wrong shape
        std::fs::write(&file, r#"{"desktop:d":{"sheaf":{"version":1}}}"#).unwrap();
        assert!(matches!(inspect(&file, "desktop:d"), Stored::Corrupt(_)));
        // an entry from before versions (none) is version 1
        std::fs::write(&file, r#"{"desktop:d":{"sheaf":{"gathered":["Old"]}}}"#).unwrap();
        assert!(matches!(inspect(&file, "desktop:d"), Stored::Valid(s) if s.gathered == ["Old"]));
    }

    #[test]
    fn a_crash_between_the_temp_file_and_the_rename_leaves_the_old_file_whole() {
        let dir = tempfile::tempdir().unwrap();
        let file = view_config_file(dir.path());
        write(&file, "desktop:d", &sheaf()).unwrap();
        let before = std::fs::read(&file).unwrap();
        let mut newer = sheaf();
        newer.gathered.push("Photos".into());
        let r = write_with(&file, "desktop:d", &newer, &mut |_| Err(io::Error::other("crash")));
        assert!(r.is_err());
        assert_eq!(std::fs::read(&file).unwrap(), before, "the old file is untouched");
        assert_eq!(read(&file, "desktop:d"), Some(sheaf()));
        let stray: Vec<_> = std::fs::read_dir(file.parent().unwrap()).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(stray, ["view-config.json"], "and no half-written copy is left: {stray:?}");
    }

    #[test]
    fn writing_over_a_corrupt_or_newer_file_sets_the_old_one_aside() {
        let dir = tempfile::tempdir().unwrap();
        let file = view_config_file(dir.path());
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "{ trunc").unwrap();
        write(&file, "desktop:d", &sheaf()).unwrap();
        assert_eq!(std::fs::read_to_string(dir.path().join("files/view-config.json.corrupt")).unwrap(), "{ trunc");
        assert_eq!(read(&file, "desktop:d"), Some(sheaf()));
        let newer = r#"{"desktop:d":{"sheaf":{"version":99,"gathered":["X"]}}}"#;
        std::fs::write(&file, newer).unwrap();
        write(&file, "desktop:d", &sheaf()).unwrap();
        assert_eq!(std::fs::read_to_string(dir.path().join("files/view-config.json.v99.bak")).unwrap(), newer);
    }

    #[test]
    fn the_roam_export_leaves_the_sheaf_state_out_and_keeps_everything_else() {
        let all = json!({
            "window": {"mode": "List"},
            "desktop:d": {"sort": "date", "icon_size": 64, "sheaf": {"version": 1, "gathered": ["Projects"]}},
            "desktop:e": {"sheaf": {"version": 1, "gathered": ["Photos"]}}
        });
        let out = roam_export(&all);
        assert_eq!(out["window"], all["window"]);
        assert_eq!(out["desktop:d"], json!({"sort": "date", "icon_size": 64}));
        assert_eq!(out["desktop:e"], json!({}));
        assert!(!out.to_string().contains("Projects") && !out.to_string().contains("Photos") && !out.to_string().contains("gathered"));
    }
}
