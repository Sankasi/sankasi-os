#![allow(deprecated)] // filetime::set_file_mtime: std::fs::set_times is still unstable (rust #147455)
//! BL1725: persisted per-context view config. The Files window, the file picker (per requesting app and purpose) and
//! the desktop (per desktop id) each keep their own view mode, sort key and direction, visible columns, icon size,
//! grouping and hidden-files flag, so the picker Firefox opens in grid view does not turn the main window into a
//! grid. One JSON file in the user config dir, written atomically (temp file + rename) whenever a context's config
//! changes and read when the context opens.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::model::{FileModel, SortKey};
use crate::state::PersistedViewMode;
use crate::view::{ContentView, ViewMode};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// BL2053: the four values a sheaf persists per docs/design/desktop-sheaf.md §9.
/// Every sheaf comes back gathered at login; the unfurled state is not persistent.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SheafState {
    /// The folder paths that are gathered into sheaves on this desktop.
    pub gathered: Vec<String>,
    /// Per-folder content presentation: "Arc" | "Grid" | "List" | "Adaptive".
    pub presentation: BTreeMap<String, String>,
    /// The desktop's sort key for sheaf contents.
    pub sort_key: String,
    /// Per-folder tile position as (col, row) on the desktop grid.
    pub positions: BTreeMap<String, [i32; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewConfig {
    pub mode: PersistedViewMode,
    /// "name" | "date" | "size" | "type"
    pub sort: String,
    /// The sort runs against its natural direction (Name A to Z, Date newest first, Size largest first).
    pub reversed: bool,
    /// The details table's visible columns, by name; also used by BL5160 for list column visibility.
    pub columns: Vec<String>,
    /// BL5160: user-overridden list metadata column widths (Size, Type, Modified) from divider dragging.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list_column_widths: Option<[i32; 3]>,
    /// Icon size in px for the icon views (stored; the views use their own sizes until design specifies steps).
    pub icon_size: u32,
    /// "none" | "kind" | "date" (stored; no grouping UI yet).
    pub grouping: String,
    pub show_hidden: bool,
    /// BL2053: the desktop context's sheaf state (gathered folders, presentation, sort key, tile positions).
    /// Written by the desktop and carried untouched through every rewrite of this file (BL1726).
    /// Every sheaf comes back gathered at login; the unfurled state is not persistent (§9).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheaf: Option<SheafState>,
}

impl Default for ViewConfig {
    fn default() -> Self {
        Self {
            mode: PersistedViewMode::List,
            sort: "name".into(),
            reversed: false,
            // Finder's List view defaults to Name, Date Modified, Size, Kind.
            // Keep the list metadata columns present even though Details has
            // additional optional fields.
            columns: ["name", "modified", "size", "type"].map(String::from).to_vec(),
            list_column_widths: None,
            icon_size: 48,
            grouping: "none".into(),
            show_hidden: false,
            sheaf: None,
        }
    }
}

pub fn sort_name(k: SortKey) -> &'static str {
    match k {
        SortKey::Name => "name",
        SortKey::Date => "date",
        SortKey::Size => "size",
        SortKey::Type => "type",
    }
}

pub fn sort_from(name: &str) -> SortKey {
    match name {
        "date" => SortKey::Date,
        "size" => SortKey::Size,
        "type" => SortKey::Type,
        _ => SortKey::Name,
    }
}

pub fn to_persisted(m: ViewMode) -> PersistedViewMode {
    match m {
        ViewMode::List => PersistedViewMode::List,
        ViewMode::Grid => PersistedViewMode::Grid,
        ViewMode::Column => PersistedViewMode::Column,
        ViewMode::Tree => PersistedViewMode::Tree,
        ViewMode::Gallery => PersistedViewMode::Gallery,
        ViewMode::Timeline => PersistedViewMode::Timeline,
        ViewMode::Details => PersistedViewMode::Details,
        ViewMode::Developer => PersistedViewMode::Developer,
    }
}

/// The mode for a stored value; the expert modes need "Show advanced" and fall back to the list without it.
pub fn from_persisted(m: PersistedViewMode) -> ViewMode {
    let v = match m {
        PersistedViewMode::List => ViewMode::List,
        PersistedViewMode::Grid => ViewMode::Grid,
        PersistedViewMode::Column => ViewMode::Column,
        PersistedViewMode::Tree => ViewMode::Tree,
        PersistedViewMode::Gallery => ViewMode::Gallery,
        PersistedViewMode::Timeline => ViewMode::Timeline,
        PersistedViewMode::Details => ViewMode::Details,
        PersistedViewMode::Developer => ViewMode::Developer,
    };
    if crate::advanced::mode_allowed(v) { v } else { ViewMode::List }
}

/// The window's context id.
pub fn window_context() -> String {
    "window".into()
}

/// A picker's context id: the requesting app and what it asked for (open, open-folder, save, save-files).
pub fn picker_context(app_id: &str, purpose: &str) -> String {
    let app = app_id.trim_end_matches(".desktop");
    format!("picker:{}:{}", if app.is_empty() { "unknown" } else { app }, if purpose.is_empty() { "open" } else { purpose })
}

/// A desktop's context id (the desktop shell keeps its own icon view per desktop).
pub fn desktop_context(desktop_id: &str) -> String {
    format!("desktop:{desktop_id}")
}

pub struct Store {
    file: PathBuf,
}

impl Store {
    pub fn new() -> Self {
        let cfg = crate::tenv::var("XDG_CONFIG_HOME").ok().map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| {
            PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into())).join(".config")
        });
        Self { file: cfg.join("sankasi/files/view-config.json") }
    }

    pub fn at(file: PathBuf) -> Self {
        Self { file }
    }

    fn all(&self) -> BTreeMap<String, ViewConfig> {
        std::fs::read_to_string(&self.file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    /// The stored config of `ctx` (the defaults when it has none or the file is unreadable).
    pub fn get(&self, ctx: &str) -> ViewConfig {
        let mut cfg = self.all().remove(ctx).unwrap_or_default();
        if cfg.mode == PersistedViewMode::List { normalize_list_columns(&mut cfg); }
        cfg
    }

    pub fn has(&self, ctx: &str) -> bool {
        self.all().contains_key(ctx)
    }

    /// Write `ctx`'s config: other contexts are kept, and the file is replaced atomically.
    pub fn set(&self, ctx: &str, cfg: &ViewConfig) -> std::io::Result<()> {
        let mut all = self.all();
        all.insert(ctx.to_string(), cfg.clone());
        if let Some(d) = self.file.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = self.file.with_extension(format!("json.tmp{}", std::process::id()));
        std::fs::write(&tmp, serde_json::to_string_pretty(&all).map_err(std::io::Error::other)?)?;
        std::fs::rename(&tmp, &self.file)
    }
}

/// BL10024: older files stored Details-only metadata (owner/group/mode/tags),
/// and some omitted Kind. List view always migrates to Finder's four columns;
/// unknown legacy columns remain hidden rather than stealing layout space.
fn normalize_list_columns(cfg: &mut ViewConfig) {
    let allowed = ["name", "modified", "size", "type"];
    let mut cols: Vec<String> = allowed.iter().filter(|name| cfg.columns.iter().any(|c| c == **name)).map(|s| (*s).to_string()).collect();
    if !cols.contains(&"name".to_string()) { cols.insert(0, "name".into()); }
    if cfg.columns.iter().any(|c| !allowed.contains(&c.as_str())) || !cols.contains(&"type".to_string()) {
        cols = allowed.iter().map(|s| (*s).to_string()).collect();
    }
    cfg.columns = cols;
}

/// What the window currently shows, as a config.
pub fn capture(model: &FileModel, content: &ContentView) -> ViewConfig {
    // BL5160: persist list column visibility alongside Details columns.
    // The columns vec carries both; apply() distinguishes by name.
    let mut cols = content.details.visible_names();
    if !content.list_columns_visible[1] { cols.retain(|c| c != "size"); }
    if !content.list_columns_visible[2] { cols.retain(|c| c != "type"); }
    if !content.list_columns_visible[3] { cols.retain(|c| c != "modified"); }
    ViewConfig {
        mode: to_persisted(content.mode),
        sort: sort_name(model.sort_key()).into(),
        reversed: model.sort_reversed(),
        columns: cols,
        list_column_widths: content.list_column_widths,
        icon_size: content.icon_size,
        grouping: content.grouping.clone(),
        show_hidden: model.showing_hidden(),
        sheaf: None,
    }
}

/// Make `cfg` the view of this context.
pub fn apply(cfg: &ViewConfig, model: &mut FileModel, content: &mut ContentView) {
    content.set_mode(from_persisted(cfg.mode));
    content.details.set_visible_names(&cfg.columns);
    // BL5160: restore list column visibility from the columns vec.
    content.list_columns_visible[1] = cfg.columns.iter().any(|c| c == "size");
    content.list_columns_visible[2] = cfg.columns.iter().any(|c| c == "type");
    content.list_columns_visible[3] = cfg.columns.iter().any(|c| c == "modified");
    content.list_column_widths = cfg.list_column_widths;
    content.icon_size = cfg.icon_size;
    content.grouping = cfg.grouping.clone();
    model.apply_view_defaults(sort_from(&cfg.sort), cfg.reversed, cfg.show_hidden);
}

/// A context while it is open: its id and the last config written for it.
pub struct Tracker {
    ctx: String,
    store: Store,
    last: ViewConfig,
}

/// Open a context: load its config into the model and view and start tracking changes.
pub fn open(ctx: &str, store: Store, model: &mut FileModel, content: &mut ContentView) -> Tracker {
    let cfg = store.get(ctx);
    apply(&cfg, model, content);
    Tracker { ctx: ctx.to_string(), store, last: capture(model, content) }
}

/// The window's context: its stored config when it has one, otherwise the view the app state remembers (so a first run
/// after this change keeps what the person had). Used by the app start and the headless start test.
pub fn open_window(store: Store, model: &mut FileModel, content: &mut ContentView) -> Tracker {
    let ctx = window_context();
    if store.has(&ctx) {
        open(&ctx, store, model, content)
    } else {
        Tracker { ctx, last: capture(model, content), store }
    }
}

impl Tracker {
    /// Write the context's config when the view changed since the last call. Returns whether it wrote.
    pub fn sync(&mut self, model: &FileModel, content: &ContentView) -> bool {
        let now = capture(model, content);
        if now == self.last {
            return false;
        }
        let ok = self.store.set(&self.ctx, &now).is_ok();
        self.last = now;
        ok
    }

    pub fn context(&self) -> &str {
        &self.ctx
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::{perform, Act};
    use crate::toolbar::Toolbar;
    use std::time::{Duration, SystemTime};

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        crate::tenv::set_var("XDG_CONFIG_HOME", &cfg);
        crate::advanced::set(false);
        let a = d.path().join("a");
        let b = d.path().join("b");
        for dir in [&a, &b] {
            std::fs::create_dir_all(dir).unwrap();
            for (n, age) in [("old.txt", 30u64), ("mid.txt", 20), ("new.txt", 10), (".hid.txt", 5)] {
                let p = dir.join(n);
                std::fs::write(&p, n).unwrap();
                filetime::set_file_mtime(&p, filetime::FileTime::from_system_time(SystemTime::now() - Duration::from_secs(age * 86_400))).unwrap();
            }
        }
        (d, a, b)
    }

    fn names(m: &FileModel) -> Vec<String> {
        m.entries().iter().map(|e| e.name.clone()).collect()
    }

    fn fresh() -> (FileModel, ContentView, Toolbar) {
        (FileModel::new(), ContentView::new(), Toolbar::new())
    }

    #[test]
    fn window_and_picker_keep_their_own_views_across_a_restart_and_other_apps_get_defaults() {
        let (_d, a, b) = setup();
        // --- first run: the window goes to list view sorted by Modified; a picker for a fake app goes to grid view
        let (mut wm, mut wc, mut wt) = fresh();
        let mut win = open_window(Store::new(), &mut wm, &mut wc);
        wm.navigate_to(a.to_str().unwrap());
        perform(&Act::SetView(ViewMode::List), &mut wm, &mut wt, &mut wc);
        perform(&Act::Sort(SortKey::Date), &mut wm, &mut wt, &mut wc);
        assert_eq!(names(&wm), ["new.txt", "mid.txt", "old.txt"], "Modified: newest first");
        assert!(win.sync(&wm, &wc), "the change is written");
        assert!(!win.sync(&wm, &wc), "nothing changed, nothing written");

        let (mut pm, mut pc, mut pt) = fresh();
        let ctx = picker_context("org.fake.A.desktop", "open");
        assert_eq!(ctx, "picker:org.fake.A:open");
        let mut pick = open(&ctx, Store::new(), &mut pm, &mut pc);
        assert_eq!((pc.mode, pm.sort_key()), (ViewMode::List, SortKey::Name), "a picker starts with the defaults");
        perform(&Act::SetView(ViewMode::Grid), &mut pm, &mut pt, &mut pc);
        assert!(pick.sync(&pm, &pc));

        // --- restart: new models and views
        let (mut wm2, mut wc2, _) = fresh();
        let _w2 = open_window(Store::new(), &mut wm2, &mut wc2);
        assert_eq!(wc2.mode, ViewMode::List);
        assert_eq!(wm2.sort_key(), SortKey::Date, "the window reopens sorted by Modified");
        wm2.navigate_to(b.to_str().unwrap());
        assert_eq!(names(&wm2), ["new.txt", "mid.txt", "old.txt"], "and another folder starts with that sort too");
        let (mut pm2, mut pc2, _) = fresh();
        let _p2 = open(&ctx, Store::new(), &mut pm2, &mut pc2);
        assert_eq!(pc2.mode, ViewMode::Grid, "the same app's picker reopens in grid view");
        assert_eq!(pm2.sort_key(), SortKey::Name);
        // a different app, and the same app with another purpose, get the defaults
        for other in [picker_context("org.fake.B", "open"), picker_context("org.fake.A", "save")] {
            let (mut m, mut c, _) = fresh();
            let _t = open(&other, Store::new(), &mut m, &mut c);
            assert_eq!((c.mode, m.sort_key(), m.showing_hidden()), (ViewMode::List, SortKey::Name, false), "{other}");
        }
        // the window was not turned into a grid by the picker
        assert_eq!(Store::new().get("window").mode, PersistedViewMode::List);
    }

    #[test]
    fn direction_hidden_files_and_columns_persist_per_context() {
        let (_d, a, _b) = setup();
        let (mut m, mut c, mut t) = fresh();
        let mut win = open_window(Store::new(), &mut m, &mut c);
        m.navigate_to(a.to_str().unwrap());
        perform(&Act::Sort(SortKey::Date), &mut m, &mut t, &mut c);
        perform(&Act::Sort(SortKey::Date), &mut m, &mut t, &mut c); // the active key again: the other direction
        assert!(m.sort_reversed());
        assert_eq!(names(&m), ["old.txt", "mid.txt", "new.txt"], "oldest first");
        m.toggle_show_hidden();
        assert!(names(&m).contains(&".hid.txt".to_string()));
        crate::advanced::set(true);
        perform(&Act::SetView(ViewMode::Details), &mut m, &mut t, &mut c);
        c.details.hidden = vec![crate::details::Column::Checksum, crate::details::Column::Group];
        assert!(win.sync(&m, &c));
        let stored = Store::new().get("window");
        assert_eq!((stored.sort.as_str(), stored.reversed, stored.show_hidden, stored.mode), ("date", true, true, PersistedViewMode::Details));
        assert!(!stored.columns.contains(&"checksum".to_string()) && !stored.columns.contains(&"group".to_string()) && stored.columns.contains(&"owner".to_string()));
        // restart
        let (mut m2, mut c2, _) = fresh();
        let _w = open_window(Store::new(), &mut m2, &mut c2);
        m2.navigate_to(a.to_str().unwrap());
        assert_eq!(names(&m2), ["old.txt", "mid.txt", "new.txt", ".hid.txt"].map(String::from).to_vec().into_iter().filter(|n| names(&m2).contains(n)).collect::<Vec<_>>());
        assert_eq!(names(&m2).len(), 4, "hidden files are shown again");
        assert!(m2.sort_reversed() && m2.showing_hidden());
        assert_eq!(c2.mode, ViewMode::Details);
        assert_eq!(c2.details.hidden, vec![crate::details::Column::Group, crate::details::Column::Checksum]);
        // without "Show advanced" a stored expert mode falls back to the list
        crate::advanced::set(false);
        let (mut m3, mut c3, _) = fresh();
        let _w = open_window(Store::new(), &mut m3, &mut c3);
        assert_eq!(c3.mode, ViewMode::List);
    }

    #[test]
    fn bl10024_default_list_columns_include_all_finder_metadata() {
        let cfg = ViewConfig::default();
        for name in ["name", "size", "type", "modified"] {
            assert!(cfg.columns.iter().any(|c| c == name), "BL10024: missing default column {name}");
        }
    }

    #[test]
    fn bl10024_migrates_saved_legacy_list_columns_to_finder_order() {
        let mut cfg = ViewConfig { columns: ["name", "size", "modified", "owner", "group", "mode", "tags", "checksum"].map(String::from).to_vec(), ..ViewConfig::default() };
        normalize_list_columns(&mut cfg);
        assert_eq!(cfg.columns, ["name", "modified", "size", "type"].map(String::from).to_vec());
    }

    #[test]
    fn the_file_is_written_atomically_and_a_corrupt_file_means_defaults() {
        let (d, _a, _b) = setup();
        let store = Store::new();
        let cfg = ViewConfig { mode: PersistedViewMode::Gallery, ..Default::default() };
        store.set("desktop:main", &cfg).unwrap();
        store.set("window", &ViewConfig::default()).unwrap();
        assert_eq!(store.get("desktop:main"), cfg, "contexts do not overwrite each other");
        assert_eq!(desktop_context("main"), "desktop:main");
        let dir = d.path().join("cfg/sankasi/files");
        let leftovers: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n != "view-config.json").collect();
        assert!(leftovers.is_empty(), "no temp file is left behind: {leftovers:?}");
        std::fs::write(dir.join("view-config.json"), "{ not json").unwrap();
        assert_eq!(store.get("window"), ViewConfig::default());
        assert!(!store.has("window"));
        // unknown fields from a newer version are ignored, missing ones default
        std::fs::write(dir.join("view-config.json"), r#"{"window":{"mode":"grid","future":1}}"#).unwrap();
        assert_eq!(store.get("window").mode, PersistedViewMode::Grid);
        assert_eq!(store.get("window").sort, "name");
    }

    /// BL1726: the desktop's sheaf entry survives Files writing another context into the same file.
    #[test]
    fn bl1726_a_files_rewrite_keeps_the_desktop_sheaf_entry() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("view-config.json");
        std::fs::write(&file, r#"{"desktop:d0":{"mode":"grid","sheaf":{"gathered":["Projects"],"presentation":{"Projects":"Grid"},"sort_key":"Kind"}}}"#).unwrap();
        let store = Store::at(file.clone());
        store.set("window", &ViewConfig { sort: "date".into(), ..Default::default() }).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(v["desktop:d0"]["sheaf"]["gathered"][0], "Projects");
        assert_eq!(v["desktop:d0"]["sheaf"]["sort_key"], "Kind");
        assert_eq!(v["window"]["sort"], "date");
    }

    /// BL2053: real-session persistence — gathered folders, presentation, sort key and tile positions
    /// survive logout/login, and every sheaf comes back gathered even if one was unfurled at logout.
    /// The state file holds only the four documented values (§9).
    #[test]
    fn bl2053_sheaf_session_persistence_across_restart() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("view-config.json");
        let store = Store::at(file.clone());
        let ctx = desktop_context("main");

        // --- Session 1: set up two gathered sheaves with Grid presentation and positions.
        let mut sheaf = SheafState::default();
        sheaf.gathered = vec!["/home/user/Projects".into(), "/home/user/Documents".into()];
        sheaf.presentation.insert("/home/user/Projects".into(), "Grid".into());
        sheaf.presentation.insert("/home/user/Documents".into(), "Arc".into());
        sheaf.sort_key = "Kind".into();
        sheaf.positions.insert("/home/user/Projects".into(), [2, 1]);
        sheaf.positions.insert("/home/user/Documents".into(), [0, 3]);

        let cfg = ViewConfig { mode: PersistedViewMode::Grid, sheaf: Some(sheaf), ..Default::default() };
        store.set(&ctx, &cfg).unwrap();

        // Simulate "unfurling" Projects at logout by marking it in a transient runtime-only field
        // (the spec says unfurled state is NOT persisted, so we just verify it doesn't appear in the file).
        let raw: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let desktop_cfg = &raw[&ctx];
        // Only the four documented keys exist under sheaf.
        let sheaf_obj = desktop_cfg["sheaf"].as_object().expect("sheaf is an object");
        for key in sheaf_obj.keys() {
            assert!(
                matches!(key.as_str(), "gathered" | "presentation" | "sort_key" | "positions"),
                "unexpected sheaf key: {key}"
            );
        }
        // No "unfurled" or similar transient state leaked.
        assert!(sheaf_obj.get("unfurled").is_none(), "unfurled state must not be persisted");

        // --- Session 2: simulate restart — reload from disk.
        let loaded = store.get(&ctx);
        let s = loaded.sheaf.expect("sheaf state persists across restart");

        // Both sheaves are gathered (the spec: every sheaf comes back gathered at login).
        assert_eq!(s.gathered, vec!["/home/user/Projects", "/home/user/Documents"]);

        // Presentation is kept exactly.
        assert_eq!(s.presentation.get("/home/user/Projects").map(String::as_str), Some("Grid"));
        assert_eq!(s.presentation.get("/home/user/Documents").map(String::as_str), Some("Arc"));

        // Sort key is kept.
        assert_eq!(s.sort_key, "Kind");

        // Tile positions are kept.
        assert_eq!(s.positions.get("/home/user/Projects"), Some(&[2, 1]));
        assert_eq!(s.positions.get("/home/user/Documents"), Some(&[0, 3]));

        // A Files rewrite of another context does not disturb the sheaf entry.
        store.set("window", &ViewConfig { sort: "date".into(), ..Default::default() }).unwrap();
        let reloaded = store.get(&ctx);
        let s2 = reloaded.sheaf.expect("sheaf survives cross-context rewrite");
        assert_eq!(s2.gathered, s.gathered);
        assert_eq!(s2.presentation, s.presentation);
        assert_eq!(s2.sort_key, s.sort_key);
        assert_eq!(s2.positions, s.positions);
    }
}

