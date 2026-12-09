//! What the desktop persists (docs/design/desktop-sheaf.md 9): per desktop, never roaming.
//!
//! | Value | Here |
//! |---|---|
//! | which folders are gathered (presented as a Sheaf) | `sheaves` (folder name -> content presentation) |
//! | content presentation | the value of `sheaves` |
//! | the desktop's sort key | `sort` |
//! | the tile position | `positions` (name -> grid cell) |
//!
//! The unfurled state is not persistent: every sheaf is gathered at login.
//! The file is `$XDG_CONFIG_HOME/sankasi/desktop-layout.json` (`~/.config/...`); it is not `desktop.json`, which Settings owns.

use sankasi_desktop_actions::sheaf::menu::{Content, SortKey};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    /// Sort key label ("Name", "Date Modified", ...); empty means the default.
    #[serde(default)]
    pub sort: String,
    /// BL2771: whether desktop icons are shown (off by default per look-and-feel.md §0).
    #[serde(default)]
    pub show_icons: bool,
    /// Folder name -> grid cell (column, row).
    #[serde(default)]
    pub positions: BTreeMap<String, (u16, u16)>,
    /// Folder name -> content presentation label ("Arc", "Grid", ...) for every folder presented as a Sheaf.
    #[serde(default)]
    pub sheaves: BTreeMap<String, String>,
    /// BL4928: the desktop widgets (kind, cell, span) as the Edit Widgets menu left them.
    #[serde(default, skip_serializing_if = "crate::widgets::Widgets::is_empty")]
    pub widgets: crate::widgets::Widgets,
}

impl Saved {
    pub fn sort_key(&self) -> SortKey {
        SortKey::ALL.iter().copied().find(|k| k.label() == self.sort).unwrap_or(SortKey::ALL[0])
    }
    pub fn set_sort(&mut self, k: SortKey) {
        self.sort = k.label().to_string();
    }
    pub fn content_of(&self, folder: &str) -> Option<Content> {
        let label = self.sheaves.get(folder)?;
        Some(Content::ALL.iter().copied().find(|c| c.label() == label).unwrap_or(Content::ALL[0]))
    }
}

/// The config directory: `$XDG_CONFIG_HOME`, else `~/.config`. In a test build each test thread has its own (a temp directory, or the one the
/// test chose with [`override_config_dir`]): tests run in parallel in one process, so a process-wide variable, or the person's real
/// `~/.config`, would be shared and one test would read what another had just written (BL2336's sort key).
fn config_base() -> Option<PathBuf> {
    #[cfg(test)]
    {
        return Some(test_config_dir());
    }
    #[cfg(not(test))]
    std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
}

#[cfg(test)]
thread_local! {
    static TEST_CONFIG: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    static TEST_CONFIG_TMP: std::cell::RefCell<Option<tempfile::TempDir>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn test_config_dir() -> PathBuf {
    if let Some(p) = TEST_CONFIG.with(|c| c.borrow().clone()) {
        return p;
    }
    TEST_CONFIG_TMP.with(|t| t.borrow_mut().get_or_insert_with(|| tempfile::tempdir().unwrap()).path().to_path_buf())
}

/// Test-only: this thread's config directory is `dir` from now on (the other tests are not affected).
#[cfg(test)]
pub fn override_config_dir(dir: &Path) {
    TEST_CONFIG.with(|c| *c.borrow_mut() = Some(dir.to_path_buf()));
}

/// Where the layout file lives.
pub fn path() -> Option<PathBuf> {
    Some(config_base()?.join("sankasi").join("desktop-layout.json"))
}

/// The layout file of one output (BL1716: each output's icon layer has its own): `desktop-layout-<output>.json`.
pub fn path_for(output: &str) -> Option<PathBuf> {
    path().map(|p| p.with_file_name(format!("desktop-layout-{output}.json")))
}

pub fn load(path: &Path) -> Saved {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Write atomically (temp file and rename), like the pins file.
pub fn save(path: &Path, saved: &Saved) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(saved).unwrap_or_else(|_| "{}".into()))?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl4928_widgets_round_trip_through_the_layout_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sankasi/desktop-layout.json");
        let mut s = Saved::default();
        s.widgets = crate::widgets::Widgets::default_set();
        save(&p, &s).unwrap();
        let back = load(&p);
        assert_eq!(back.widgets, s.widgets, "BL4928: the widget layout persists per user");
        // a legacy file without the field loads the default set
        let legacy = dir.path().join("legacy.json");
        std::fs::write(&legacy, r#"{"sort":"","positions":{},"sheaves":{}}"#).unwrap();
        assert!(load(&legacy).widgets.is_empty());
    }

    #[test]
    fn the_four_persisted_values_round_trip_through_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sankasi/desktop-layout.json");
        let mut s = Saved::default();
        s.set_sort(SortKey::ALL[2]);
        s.positions.insert("Projects".into(), (3, 1));
        s.sheaves.insert("Projects".into(), Content::ALL[1].label().to_string());
        save(&p, &s).unwrap();
        let back = load(&p);
        assert_eq!(back, s);
        assert_eq!(back.sort_key(), SortKey::ALL[2]);
        assert_eq!(back.content_of("Projects"), Some(Content::ALL[1]));
        assert_eq!(back.content_of("Other"), None);
    }

    #[test]
    fn a_missing_or_broken_file_is_an_empty_layout() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(&dir.path().join("nope.json")), Saved::default());
        let p = dir.path().join("bad.json");
        std::fs::write(&p, "{ not json").unwrap();
        assert_eq!(load(&p), Saved::default());
        assert_eq!(Saved::default().sort_key(), SortKey::ALL[0]);
    }
}

/// The id of the desktop a layout file belongs to: `desktop-layout-<output>.json` is output `<output>`, the plain file `default`.
pub fn desktop_id(layout: &Path) -> String {
    let stem = layout.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    stem.strip_prefix("desktop-layout-").filter(|o| !o.is_empty()).unwrap_or("default").to_string()
}

/// Load the layout and the sheaf values: positions come from the layout file, the gathered folders, their content and the sort
/// key from the desktop's context entry of the Files view config (BL1726). A legacy `sheaf-<desktop>.json` is imported once;
/// the values an older layout file held are imported once too.
pub fn load_with_sheaf(layout: &Path) -> Saved {
    use sankasi_desktop_actions::sheaf::view_store as vs;
    let mut saved = load(layout);
    let (Some(dir), id) = (layout.parent(), desktop_id(layout)) else { return saved };
    let file = vs::view_config_file(dir);
    let ctx = vs::context_id(&id);
    if let Err(e) = vs::migrate_legacy(dir, &id, &file) {
        log::warn!("legacy sheaf file not migrated: {e}");
    }
    // BL2064: a corrupt file or one of a newer version is not read: the log names it and why, and every folder is a plain tile
    // (the old sheaf values an older layout file might hold are not brought back over it)
    match vs::inspect(&file, &ctx) {
        vs::Stored::Corrupt(why) => {
            log::warn!("sheaf state: {} {why}: ignored, every folder starts as a plain tile", file.display());
            saved.sheaves.clear();
            saved.sort.clear();
            return saved;
        }
        vs::Stored::Newer(v) => {
            log::warn!(
                "sheaf state: {} holds version {v} (this desktop reads up to {}): ignored, every folder starts as a plain tile",
                file.display(),
                vs::VERSION
            );
            saved.sheaves.clear();
            saved.sort.clear();
            return saved;
        }
        _ => {}
    }
    match vs::read(&file, &ctx) {
        Some(s) => {
            saved.sort = s.sort_key;
            saved.sheaves = s
                .gathered
                .iter()
                .map(|g| {
                    let name = Path::new(g).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| g.clone());
                    (name, s.presentation.get(g).cloned().unwrap_or_else(|| "Arc".into()))
                })
                .collect();
        }
        None if !saved.sheaves.is_empty() || !saved.sort.is_empty() => {
            // an older layout file held them: move them into the view config
            let _ = save_sheaf(layout, &saved);
        }
        None => {}
    }
    saved
}

/// Write the sheaf values of `saved` into the desktop's context entry, and only the positions into the layout file.
pub fn save_with_sheaf(layout: &Path, saved: &Saved) -> std::io::Result<()> {
    save_sheaf(layout, saved)?;
    save(layout, &Saved { sort: String::new(), positions: saved.positions.clone(), sheaves: BTreeMap::new(), show_icons: false, widgets: saved.widgets.clone() })
}

fn save_sheaf(layout: &Path, saved: &Saved) -> std::io::Result<()> {
    use sankasi_desktop_actions::sheaf::view_store as vs;
    let Some(dir) = layout.parent() else { return Ok(()) };
    let s = vs::DesktopSheaf {
        gathered: saved.sheaves.keys().cloned().collect(),
        presentation: saved.sheaves.clone(),
        sort_key: saved.sort.clone(),
    };
    vs::write(&vs::view_config_file(dir), &vs::context_id(&desktop_id(layout)), &s)
}

// ---------------------------------------------------------------------------
// BL2773: desktop_sort persistence in desktop.json
// ---------------------------------------------------------------------------

/// Map a SortKey to its machine-friendly key for desktop.json `desktop_sort`.
pub fn sort_key_to_desktop_sort(k: SortKey) -> &'static str {
    match k {
        SortKey::Name => "name",
        SortKey::DateAdded => "ctime",
        SortKey::DateModified => "mtime",
        SortKey::DateCreated => "btime",
        SortKey::Kind => "type",
    }
}

/// Parse a desktop.json `desktop_sort` value back to a SortKey. Unknown or empty → Name.
pub fn desktop_sort_to_sort_key(s: &str) -> SortKey {
    match s {
        "name" => SortKey::Name,
        "ctime" => SortKey::DateAdded,
        "mtime" => SortKey::DateModified,
        "btime" => SortKey::DateCreated,
        "type" => SortKey::Kind,
        _ => SortKey::Name,
    }
}

/// Path to desktop.json (the compositor/settings config file).
pub fn desktop_json_path() -> Option<PathBuf> {
    let base = config_base()?;
    // Try sankasi/desktop.json first (compositor convention), then sankasi/desktop.json.
    let sankasi = base.join("sankasi").join("desktop.json");
    if sankasi.exists() {
        return Some(sankasi);
    }
    Some(base.join("sankasi").join("desktop.json"))
}

/// Read `desktop_sort` from desktop.json. Returns None if the file is missing or unreadable.
pub fn read_desktop_sort() -> Option<SortKey> {
    let path = desktop_json_path()?;
    let data = std::fs::read_to_string(&path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&data).ok()?;
    let s = v.get("desktop_sort")?.as_str()?;
    Some(desktop_sort_to_sort_key(s))
}

/// Write `desktop_sort` to desktop.json, preserving all other keys. Creates the file and
/// parent directory if missing. Atomic (temp + rename).
pub fn write_desktop_sort(k: SortKey) -> Result<(), String> {
    let path = desktop_json_path().ok_or_else(|| "no config dir".to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("mkdir: {e}"))?;
    }
    let mut v: serde_json::Map<String, serde_json::Value> =
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|d| serde_json::from_str(&d).ok())
            .unwrap_or_default();
    v.insert(
        "desktop_sort".into(),
        serde_json::Value::String(sort_key_to_desktop_sort(k).into()),
    );
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(&v).map_err(|e| format!("json: {e}"))?;
    std::fs::write(&tmp, json).map_err(|e| format!("write: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("rename: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod bl2773_tests {
    use super::*;

    #[test]
    fn bl2773_sort_key_round_trips_through_machine_key() {
        for k in SortKey::ALL {
            let s = sort_key_to_desktop_sort(k);
            assert_eq!(desktop_sort_to_sort_key(s), k, "{:?} → {s} → ?", k);
        }
    }

    #[test]
    fn bl2773_unknown_desktop_sort_falls_back_to_name() {
        assert_eq!(desktop_sort_to_sort_key(""), SortKey::Name);
        assert_eq!(desktop_sort_to_sort_key("bogus"), SortKey::Name);
    }

    #[test]
    fn bl2773_write_and_read_desktop_sort_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sankasi").join("desktop.json");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        // Write an initial file with unrelated keys.
        std::fs::write(&p, r#"{"night_light": true}"#).unwrap();
        // this thread's config directory is our temp dir (BL2336: no process-wide variable the other tests would read)
        override_config_dir(dir.path());
        write_desktop_sort(SortKey::DateModified).unwrap();
        let back = read_desktop_sort();
        assert_eq!(back, Some(SortKey::DateModified));
        // Verify the raw JSON contains the expected key.
        let raw = std::fs::read_to_string(&p).unwrap();
        assert!(raw.contains(r#""desktop_sort": "mtime""#), "desktop.json must contain desktop_sort: mtime, got: {raw}");
        // Unrelated key preserved.
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(v["night_light"], true);
    }

    #[test]
    fn bl2773_date_modified_sort_value_is_mtime() {
        assert_eq!(sort_key_to_desktop_sort(SortKey::DateModified), "mtime");
    }

    #[test]
    fn bl2773_default_sort_is_name() {
        assert_eq!(desktop_sort_to_sort_key(""), SortKey::Name);
        assert_eq!(SortKey::ALL[0], SortKey::Name);
    }
}
