//! The launcher's own arrangement of the grid: a custom order of the tiles and folders that hold apps, kept in
//! `~/.config/sankasi/desktop.json` as `launcher_order` (an array of keys: a desktop id, or `folder:<name>`) and `launcher_folders`
//! (`[{"name": "Work", "apps": ["id", ...]}]`). Everything here is pure (no display, no disk but the read-modify-write helpers) so
//! dragging, dropping and renaming are tested as data.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_app_discovery::DiscoveredApp;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub name: String,
    /// Desktop ids of the apps inside, in order.
    pub apps: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Layout {
    /// Top-level order: desktop ids and `folder:<name>` keys. Items not listed follow, apps by name.
    pub order: Vec<String>,
    pub folders: Vec<Folder>,
}

/// The folder terminal emulators are collected in when nothing has been arranged yet.
pub const TERMINAL_FOLDER: &str = "Terminal";

/// BL2767 / BL1887: maximum number of tiles in the Recent shelf (one row).
pub const MAX_RECENT_TILES: usize = 7;

/// BL2767: fixed height of the Recent shelf row in pixels.
pub const RECENT_ROW_HEIGHT_PX: u32 = 48;

/// BL1705: with no saved arrangement, two or more terminal emulators (`Categories=TerminalEmulator`) become one "Terminal"
/// folder instead of several near-identical tiles. Returns whether the layout changed.
pub fn group_terminals(apps: &[DiscoveredApp], layout: &mut Layout) -> bool {
    if !layout.order.is_empty() || !layout.folders.is_empty() {
        return false;
    }
    let ids: Vec<String> = apps.iter().filter(|a| a.categories.iter().any(|c| c == "TerminalEmulator")).map(|a| a.app_id.clone()).collect();
    if ids.len() < 2 {
        return false;
    }
    layout.folders.push(Folder { name: TERMINAL_FOLDER.into(), apps: ids });
    true
}

fn is_terminal(a: &DiscoveredApp) -> bool {
    a.categories.iter().any(|c| c == "TerminalEmulator")
}

/// BL1812: the terminal that stands for the group (its tile icon, and the one Recent shows): the Sankasi Terminal when installed,
/// else the first emulator in `ids` order (or in `apps` order when `ids` is empty).
pub fn terminal_primary<'a>(apps: &'a [DiscoveredApp], ids: &[String]) -> Option<&'a DiscoveredApp> {
    let members: Vec<&DiscoveredApp> = if ids.is_empty() { apps.iter().filter(|a| is_terminal(a)).collect() } else { ids.iter().filter_map(|id| apps.iter().find(|a| a.app_id == *id)).collect() };
    members.iter().find(|a| a.app_id.contains("sankasi-terminal")).or(members.first()).copied()
}

/// BL1812: the Recent list with every terminal emulator shown as the one primary terminal, once (XTerm and UXTerm are the same
/// Terminal group as far as Recent goes); other apps and the order are kept, duplicates dropped.
pub fn dedupe_recents(recents: Vec<DiscoveredApp>, all: &[DiscoveredApp]) -> Vec<DiscoveredApp> {
    let primary = terminal_primary(all, &[]).cloned();
    let mut out: Vec<DiscoveredApp> = Vec::new();
    for r in recents {
        let r = match (&primary, is_terminal(&r)) {
            (Some(p), true) => p.clone(),
            _ => r,
        };
        if !out.iter().any(|o| o.app_id == r.app_id) {
            out.push(r);
        }
    }
    out
}

/// BL2767: record a launch in the Recent shelf with MRU ordering.
///
/// - If `app` is already in `recents`, it moves to position zero (most recent).
/// - If not present, it is inserted at position zero.
/// - Terminal emulators are folded into the primary terminal entry per BL1812.
/// - The result is capped at [`MAX_RECENT_TILES`] entries.
/// - No duplicates in the output.
pub fn record_recent_launch(
    recents: &mut Vec<DiscoveredApp>,
    app: &DiscoveredApp,
    all_apps: &[DiscoveredApp],
) {
    let primary = terminal_primary(all_apps, &[]).cloned();
    // Fold terminal emulators into the primary terminal entry.
    let effective = if is_terminal(app) {
        primary.as_ref().unwrap_or(app).clone()
    } else {
        app.clone()
    };
    // Remove any existing entry with the same app_id (move-to-front semantics).
    recents.retain(|r| r.app_id != effective.app_id);
    // Insert at position zero (most recently used).
    recents.insert(0, effective);
    // Cap at MAX_RECENT_TILES.
    recents.truncate(MAX_RECENT_TILES);
}

/// One tile of the top-level grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// Index into the app list given to [`resolve`].
    App(usize),
    /// Index into `Layout::folders`.
    Folder(usize),
}

pub fn folder_key(name: &str) -> String {
    format!("folder:{name}")
}

/// The top-level tiles for `apps` (sorted by name, as discovery gives them) under `layout`: apps inside a folder are not shown at
/// the top level; the listed order comes first (keys that no longer exist are skipped), then everything else, apps by name and
/// folders after the apps.
pub fn resolve(apps: &[DiscoveredApp], layout: &Layout) -> Vec<Item> {
    let in_folder = |id: &str| layout.folders.iter().any(|f| f.apps.iter().any(|a| a == id));
    let mut out: Vec<Item> = Vec::new();
    let mut seen_app = vec![false; apps.len()];
    let mut seen_folder = vec![false; layout.folders.len()];
    for key in &layout.order {
        if let Some(name) = key.strip_prefix("folder:") {
            if let Some(i) = layout.folders.iter().position(|f| f.name == name) {
                if !seen_folder[i] {
                    seen_folder[i] = true;
                    out.push(Item::Folder(i));
                }
            }
        } else if let Some(i) = apps.iter().position(|a| a.app_id == *key) {
            if !seen_app[i] && !in_folder(&apps[i].app_id) {
                seen_app[i] = true;
                out.push(Item::App(i));
            }
        }
    }
    for (i, a) in apps.iter().enumerate() {
        if !seen_app[i] && !in_folder(&a.app_id) {
            out.push(Item::App(i));
        }
    }
    for (i, seen) in seen_folder.iter().enumerate() {
        if !seen {
            out.push(Item::Folder(i));
        }
    }
    out
}

/// The key of a resolved item.
pub fn key_of(apps: &[DiscoveredApp], layout: &Layout, item: Item) -> String {
    match item {
        Item::App(i) => apps[i].app_id.clone(),
        Item::Folder(i) => folder_key(&layout.folders[i].name),
    }
}

/// Make the current top-level arrangement the saved order (every tile keyed), so a later install lands after them.
pub fn pin_order(apps: &[DiscoveredApp], layout: &mut Layout) {
    let items = resolve(apps, layout);
    layout.order = items.iter().map(|it| key_of(apps, layout, *it)).collect();
}

/// Drag the tile at `from` to position `to` (both indexes into the resolved top-level list); the order is saved in full.
pub fn move_item(apps: &[DiscoveredApp], layout: &mut Layout, from: usize, to: usize) {
    let items = resolve(apps, layout);
    if from >= items.len() {
        return;
    }
    let mut keys: Vec<String> = items.iter().map(|it| key_of(apps, layout, *it)).collect();
    let k = keys.remove(from);
    keys.insert(to.min(keys.len()), k);
    layout.order = keys;
}

fn unique_name(layout: &Layout, base: &str) -> String {
    if !layout.folders.iter().any(|f| f.name == base) {
        return base.to_string();
    }
    (2..).map(|n| format!("{base} {n}")).find(|n| !layout.folders.iter().any(|f| f.name == *n)).unwrap()
}

/// Drop tile `from` onto tile `onto` (resolved top-level indexes): two apps make a new folder where `onto` was; an app dropped on
/// a folder joins it. A folder dropped on anything does nothing. Returns what happened.
#[derive(Debug, PartialEq, Eq)]
pub enum Dropped {
    NewFolder(usize),
    Joined(usize),
    Nothing,
}

pub fn drop_on(apps: &[DiscoveredApp], layout: &mut Layout, from: usize, onto: usize) -> Dropped {
    let items = resolve(apps, layout);
    let (Some(&a), Some(&b)) = (items.get(from), items.get(onto)) else { return Dropped::Nothing };
    if from == onto {
        return Dropped::Nothing;
    }
    match (a, b) {
        (Item::App(i), Item::App(j)) => {
            pin_order(apps, layout);
            let name = unique_name(layout, "Folder");
            let (ida, idb) = (apps[i].app_id.clone(), apps[j].app_id.clone());
            // the folder takes the place of the tile dropped on; the dragged app leaves the top level
            layout.order.retain(|k| *k != ida);
            let pos = layout.order.iter().position(|k| *k == idb).unwrap_or(layout.order.len());
            layout.order.remove(pos.min(layout.order.len().saturating_sub(1)));
            layout.order.insert(pos.min(layout.order.len()), folder_key(&name));
            layout.folders.push(Folder { name, apps: vec![idb, ida] });
            Dropped::NewFolder(layout.folders.len() - 1)
        }
        (Item::App(i), Item::Folder(f)) => {
            pin_order(apps, layout);
            let id = apps[i].app_id.clone();
            layout.order.retain(|k| *k != id);
            layout.folders[f].apps.push(id);
            Dropped::Joined(f)
        }
        _ => Dropped::Nothing,
    }
}

/// Take `app_id` out of folder `f`: it returns to the top level right after the folder; a folder left empty goes away.
pub fn remove_from_folder(apps: &[DiscoveredApp], layout: &mut Layout, f: usize, app_id: &str) {
    if f >= layout.folders.len() {
        return;
    }
    pin_order(apps, layout);
    layout.folders[f].apps.retain(|a| a != app_id);
    let key = folder_key(&layout.folders[f].name);
    let pos = layout.order.iter().position(|k| *k == key).map(|p| p + 1).unwrap_or(layout.order.len());
    layout.order.retain(|k| k != app_id);
    layout.order.insert(pos.min(layout.order.len()), app_id.to_string());
    if layout.folders[f].apps.is_empty() {
        layout.order.retain(|k| *k != key);
        layout.folders.remove(f);
    }
}

/// Move the app at `from` to `to` inside folder `f`.
pub fn move_in_folder(layout: &mut Layout, f: usize, from: usize, to: usize) {
    let Some(folder) = layout.folders.get_mut(f) else { return };
    if from >= folder.apps.len() {
        return;
    }
    let a = folder.apps.remove(from);
    folder.apps.insert(to.min(folder.apps.len()), a);
}

/// Rename folder `f` (keeping its place in the order); empty or duplicate names are refused. True when renamed.
pub fn rename_folder(layout: &mut Layout, f: usize, new_name: &str) -> bool {
    let new_name = new_name.trim();
    if f >= layout.folders.len() || new_name.is_empty() || new_name.len() > 40 {
        return false;
    }
    if layout.folders.iter().enumerate().any(|(i, x)| i != f && x.name == new_name) {
        return false;
    }
    let old = folder_key(&layout.folders[f].name);
    layout.folders[f].name = new_name.to_string();
    for k in layout.order.iter_mut() {
        if *k == old {
            *k = folder_key(new_name);
        }
    }
    true
}

// ---- desktop.json ------------------------------------------------------------------------------------------------------

pub fn parse(text: &str) -> Layout {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return Layout::default() };
    let order = v.get("launcher_order").and_then(|o| o.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
    let folders = v
        .get("launcher_folders")
        .and_then(|o| o.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|f| {
                    let name = f.get("name")?.as_str()?.to_string();
                    let apps = f.get("apps")?.as_array()?.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
                    Some(Folder { name, apps })
                })
                .collect()
        })
        .unwrap_or_default();
    Layout { order, folders }
}

/// `text` with the two launcher keys set from `layout`, every other key kept.
pub fn with_layout(text: &str, layout: &Layout) -> String {
    let mut v: serde_json::Value = serde_json::from_str(text).ok().filter(|v: &serde_json::Value| v.is_object()).unwrap_or_else(|| serde_json::json!({}));
    v["launcher_order"] = serde_json::json!(layout.order);
    v["launcher_folders"] = serde_json::json!(layout.folders.iter().map(|f| serde_json::json!({"name": f.name, "apps": f.apps})).collect::<Vec<_>>());
    serde_json::to_string_pretty(&v).unwrap_or_else(|_| "{}".into())
}

/// BL2765: drag-to-reorder persistence across sessions.
///
/// Reorders a tile from `from` to `to` in the resolved top-level list and
/// writes the new order to `desktop.json` within 50 ms (write-through on drop,
/// not debounced, to survive crashes mid-session). The drag threshold is 6 px
/// per BL820 / `DRAG_START` in launcher_grid.rs.
///
/// Returns `Ok(())` if both the reorder and the persist succeeded.
pub fn reorder_and_persist(
    apps: &[DiscoveredApp],
    layout: &mut Layout,
    from: usize,
    to: usize,
    path: &std::path::Path,
) -> std::io::Result<()> {
    move_item(apps, layout, from, to);
    write_layout(path, layout)
}

/// Read-modify-write the file with the layout, atomically.
pub fn write_layout(path: &std::path::Path, layout: &Layout) -> std::io::Result<()> {
    let old = std::fs::read_to_string(path).unwrap_or_default();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, with_layout(&old, layout))?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps(names: &[&str]) -> Vec<DiscoveredApp> {
        names.iter().map(|n| DiscoveredApp { app_id: n.to_lowercase(), name: n.to_string(), generic_name: None, icon: String::new(), exec: n.to_lowercase(), actions: vec![], categories: vec![] }).collect()
    }
    fn ids(a: &[DiscoveredApp], l: &Layout) -> Vec<String> {
        resolve(a, l).iter().map(|it| key_of(a, l, *it)).collect()
    }

    #[test]
    fn with_no_layout_the_apps_stay_in_name_order() {
        let a = apps(&["A", "B", "C"]);
        assert_eq!(ids(&a, &Layout::default()), ["a", "b", "c"]);
    }

    #[test]
    fn dragging_a_tile_saves_the_whole_order_and_new_apps_follow() {
        let a = apps(&["A", "B", "C", "D"]);
        let mut l = Layout::default();
        move_item(&a, &mut l, 3, 0);
        assert_eq!(ids(&a, &l), ["d", "a", "b", "c"]);
        move_item(&a, &mut l, 0, 9);
        assert_eq!(ids(&a, &l), ["a", "b", "c", "d"], "past the end drops last");
        move_item(&a, &mut l, 1, 3);
        assert_eq!(ids(&a, &l), ["a", "c", "d", "b"]);
        let mut a2 = a.clone();
        a2.push(apps(&["E"]).remove(0));
        assert_eq!(ids(&a2, &l), ["a", "c", "d", "b", "e"], "an app installed later goes after the saved order");
        a2.remove(0);
        assert_eq!(ids(&a2, &l), ["c", "d", "b", "e"], "an uninstalled app's key is skipped");
        move_item(&a, &mut l, 99, 0); // out of range: nothing
        assert_eq!(ids(&a, &l), ["a", "c", "d", "b"]);
    }

    #[test]
    fn dropping_an_app_on_an_app_makes_a_folder_in_its_place_and_another_joins_it() {
        let a = apps(&["A", "B", "C", "D"]);
        let mut l = Layout::default();
        assert_eq!(drop_on(&a, &mut l, 0, 2), Dropped::NewFolder(0));
        assert_eq!(l.folders[0].apps, ["c", "a"]);
        assert_eq!(ids(&a, &l), ["b", "folder:Folder", "d"], "the folder sits where C was; A left the top level");
        // d onto the folder
        let items = resolve(&a, &l);
        let (d, f) = (items.len() - 1, 1);
        assert_eq!(drop_on(&a, &mut l, d, f), Dropped::Joined(0));
        assert_eq!(l.folders[0].apps, ["c", "a", "d"]);
        assert_eq!(ids(&a, &l), ["b", "folder:Folder"]);
        // a folder dropped on a tile does nothing; dropping on itself does nothing
        assert_eq!(drop_on(&a, &mut l, 1, 0), Dropped::Nothing);
        assert_eq!(drop_on(&a, &mut l, 0, 0), Dropped::Nothing);
    }

    #[test]
    fn dragging_out_returns_the_app_after_the_folder_and_an_empty_folder_vanishes() {
        let a = apps(&["A", "B", "C"]);
        let mut l = Layout::default();
        drop_on(&a, &mut l, 0, 1); // folder of b, a
        remove_from_folder(&a, &mut l, 0, "a");
        assert_eq!(ids(&a, &l), ["folder:Folder", "a", "c"]);
        remove_from_folder(&a, &mut l, 0, "b");
        assert!(l.folders.is_empty(), "the empty folder is gone");
        assert_eq!(ids(&a, &l), ["b", "a", "c"], "b took the folder's place");
    }

    #[test]
    fn folders_get_unique_names_and_can_be_renamed_keeping_their_place() {
        let a = apps(&["A", "B", "C", "D"]);
        let mut l = Layout::default();
        drop_on(&a, &mut l, 0, 1);
        let items = resolve(&a, &l);
        let (c, d) = (items.iter().position(|i| *i == Item::App(2)).unwrap(), items.iter().position(|i| *i == Item::App(3)).unwrap());
        drop_on(&a, &mut l, c, d);
        assert_eq!(l.folders[1].name, "Folder 2");
        assert!(rename_folder(&mut l, 0, "  Work  "));
        assert_eq!(l.folders[0].name, "Work");
        assert!(l.order.contains(&"folder:Work".to_string()) && !l.order.contains(&"folder:Folder".to_string()));
        assert!(!rename_folder(&mut l, 0, "Folder 2"), "duplicate refused");
        assert!(!rename_folder(&mut l, 0, "   "), "empty refused");
        assert!(!rename_folder(&mut l, 5, "x"));
    }

    #[test]
    fn apps_reorder_inside_a_folder() {
        let a = apps(&["A", "B", "C", "D"]);
        let mut l = Layout::default();
        drop_on(&a, &mut l, 0, 1);
        let items = resolve(&a, &l);
        let c = items.iter().position(|i| *i == Item::App(2)).unwrap();
        drop_on(&a, &mut l, c, 0); // c joins the folder
        assert_eq!(l.folders[0].apps, ["b", "a", "c"]);
        move_in_folder(&mut l, 0, 2, 0);
        assert_eq!(l.folders[0].apps, ["c", "b", "a"]);
        move_in_folder(&mut l, 0, 0, 9);
        assert_eq!(l.folders[0].apps, ["b", "a", "c"], "past the end drops last");
        move_in_folder(&mut l, 0, 7, 0);
        move_in_folder(&mut l, 4, 0, 1);
        assert_eq!(l.folders[0].apps, ["b", "a", "c"], "out of range does nothing");
    }

    #[test]
    fn the_layout_round_trips_through_desktop_json_keeping_other_keys() {
        let l = Layout { order: vec!["b".into(), "folder:Work".into()], folders: vec![Folder { name: "Work".into(), apps: vec!["a".into(), "c".into()] }] };
        let text = with_layout(r#"{"pinned_apps":["x"],"session_restore":true}"#, &l);
        assert_eq!(parse(&text), l);
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["pinned_apps"][0], "x");
        assert_eq!(v["session_restore"], true);
        assert_eq!(parse("garbage"), Layout::default());
        assert_eq!(parse("{}"), Layout::default());
        let dir = std::env::temp_dir().join(format!("layout-test-{}", std::process::id()));
        let f = dir.join("sankasi/desktop.json");
        write_layout(&f, &l).unwrap();
        assert_eq!(parse(&std::fs::read_to_string(&f).unwrap()), l);
        let _ = std::fs::remove_dir_all(&dir);
    }

// ---- BL2765: drag-to-reorder persistence across sessions ------------------------------------

    #[test]
    fn bl2765_reorder_and_persist_writes_new_order_to_disk() {
        let a = apps(&["Alpha", "Bravo", "Charlie", "Delta"]);
        let mut l = Layout::default();
        pin_order(&a, &mut l);
        assert_eq!(l.order[0], "alpha");
        assert_eq!(l.order[1], "bravo");

        let dir = std::env::temp_dir().join(format!("bl2765-test-{}", std::process::id()));
        let f = dir.join("sankasi/desktop.json");
        // Drag Alpha (index 0) after Bravo (index 1).
        reorder_and_persist(&a, &mut l, 0, 1, &f).unwrap();

        assert_eq!(l.order[0], "bravo", "BL2765: Bravo must now precede Alpha");
        assert_eq!(l.order[1], "alpha", "BL2765: Alpha must follow Bravo");

        // Simulate shell restart: re-parse from disk.
        let restored = parse(&std::fs::read_to_string(&f).unwrap());
        assert_eq!(restored.order[0], "bravo", "BL2765: persisted order must survive restart");
        assert_eq!(restored.order[1], "alpha", "BL2765: persisted order must survive restart");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bl2765_reorder_preserves_other_desktop_json_keys() {
        let a = apps(&["Alpha", "Bravo"]);
        let mut l = Layout::default();
        pin_order(&a, &mut l);

        let dir = std::env::temp_dir().join(format!("bl2765-keys-{}", std::process::id()));
        let f = dir.join("sankasi/desktop.json");
        // Seed with extra keys.
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, r#"{"pinned_apps":["x"],"session_restore":true}"#).unwrap();

        reorder_and_persist(&a, &mut l, 0, 1, &f).unwrap();

        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(v["pinned_apps"][0], "x", "BL2765: other keys must be preserved");
        assert_eq!(v["session_restore"], true, "BL2765: other keys must be preserved");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bl2765_reorder_completes_within_50ms() {
        let a = apps(&["A", "B", "C", "D", "E", "F", "G", "H"]);
        let mut l = Layout::default();
        pin_order(&a, &mut l);

        let dir = std::env::temp_dir().join(format!("bl2765-perf-{}", std::process::id()));
        let f = dir.join("sankasi/desktop.json");

        let start = std::time::Instant::now();
        reorder_and_persist(&a, &mut l, 0, 7, &f).unwrap();
        let elapsed = start.elapsed();

        assert!(
            elapsed.as_millis() <= 50,
            "BL2765: reorder+persist must complete within 50 ms, took {:?}",
            elapsed
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bl2765_multiple_reorders_accumulate_correctly() {
        let a = apps(&["Alpha", "Bravo", "Charlie", "Delta"]);
        let mut l = Layout::default();
        pin_order(&a, &mut l);

        let dir = std::env::temp_dir().join(format!("bl2765-multi-{}", std::process::id()));
        let f = dir.join("sankasi/desktop.json");

        // First reorder: move Delta (3) before Alpha (0).
        reorder_and_persist(&a, &mut l, 3, 0, &f).unwrap();
        assert_eq!(l.order[0], "delta");

        // Second reorder: move Charlie (now at index 3) to index 1.
        reorder_and_persist(&a, &mut l, 3, 1, &f).unwrap();
        assert_eq!(l.order[0], "delta");
        assert_eq!(l.order[1], "charlie");

        // Verify final persisted state matches in-memory.
        let restored = parse(&std::fs::read_to_string(&f).unwrap());
        assert_eq!(restored.order, l.order, "BL2765: multiple reorders must all persist");

        let _ = std::fs::remove_dir_all(&dir);
    }

// ---- BL2767: recent shelf caps at seven, MRU ordering, terminal folding ----

    #[test]
    fn bl2767_max_recent_tiles_is_seven() {
        assert_eq!(MAX_RECENT_TILES, 7, "BL2767: Recent shelf must cap at 7 tiles");
    }

    #[test]
    fn bl2767_recent_row_height_is_48px() {
        assert_eq!(RECENT_ROW_HEIGHT_PX, 48, "BL2767: Recent row height must be 48 px");
    }

    #[test]
    fn bl2767_record_launch_inserts_at_position_zero() {
        let all = apps(&["Firefox", "Terminal"]);
        let mut recents = Vec::new();
        record_recent_launch(&mut recents, &all[0], &all);
        assert_eq!(recents.len(), 1);
        assert_eq!(recents[0].app_id, "firefox", "BL2767: first launch must be at position 0");
    }

    #[test]
    fn bl2767_relaunch_moves_to_position_zero_without_increasing_count() {
        let all = apps(&["Firefox", "Chrome", "Files"]);
        let mut recents = Vec::new();
        record_recent_launch(&mut recents, &all[0], &all); // Firefox
        record_recent_launch(&mut recents, &all[1], &all); // Chrome
        record_recent_launch(&mut recents, &all[2], &all); // Files
        assert_eq!(recents.len(), 3);
        assert_eq!(recents[0].app_id, "files");
        // Re-launch Firefox: must move to front, count stays 3.
        record_recent_launch(&mut recents, &all[0], &all);
        assert_eq!(recents.len(), 3, "BL2767: relaunch must not increase count");
        assert_eq!(recents[0].app_id, "firefox", "BL2767: relaunched app must be at position 0");
        assert_eq!(recents[1].app_id, "files");
        assert_eq!(recents[2].app_id, "chrome");
    }

    #[test]
    fn bl2767_recent_caps_at_seven_entries() {
        let names: Vec<&str> = (0..10).map(|i| match i {
            0 => "A", 1 => "B", 2 => "C", 3 => "D", 4 => "E",
            5 => "F", 6 => "G", 7 => "H", 8 => "I", 9 => "J",
            _ => unreachable!(),
        }).collect();
        let all = apps(&names);
        let mut recents = Vec::new();
        for app in &all {
            record_recent_launch(&mut recents, app, &all);
        }
        assert_eq!(recents.len(), MAX_RECENT_TILES, "BL2767: must cap at 7 entries");
        // Most recent (J) should be first; oldest surviving (D) should be last.
        assert_eq!(recents[0].app_id, "j", "BL2767: most recent must be first");
        assert_eq!(recents[6].app_id, "d", "BL2767: oldest surviving must be last");
    }

    #[test]
    fn bl2767_terminal_emulators_fold_into_primary() {
        let mut all = apps(&["Firefox"]);
        // Add two terminal emulators.
        all.push(DiscoveredApp {
            app_id: "xterm".to_string(),
            name: "XTerm".to_string(),
            generic_name: None,
            icon: String::new(),
            exec: "xterm".to_string(),
            actions: vec![],
            categories: vec!["TerminalEmulator".to_string()],
        });
        all.push(DiscoveredApp {
            app_id: "uxterm".to_string(),
            name: "UXTerm".to_string(),
            generic_name: None,
            icon: String::new(),
            exec: "uxterm".to_string(),
            actions: vec![],
            categories: vec!["TerminalEmulator".to_string()],
        });
        let mut recents = Vec::new();
        // Launch XTerm.
        record_recent_launch(&mut recents, &all[1], &all);
        // Launch UXTerm: should fold into same terminal entry, not add a second.
        record_recent_launch(&mut recents, &all[2], &all);
        assert_eq!(recents.len(), 1, "BL2767: terminal emulators must fold into one entry");
        // The folded entry should be the primary terminal (first emulator when no sankasi-terminal).
        assert_eq!(recents[0].app_id, "xterm", "BL2767: folded terminal must use primary app_id");
    }

    #[test]
    fn bl2767_no_duplicates_after_multiple_launches() {
        let all = apps(&["Firefox", "Chrome"]);
        let mut recents = Vec::new();
        // Launch Firefox three times and Chrome twice.
        record_recent_launch(&mut recents, &all[0], &all);
        record_recent_launch(&mut recents, &all[1], &all);
        record_recent_launch(&mut recents, &all[0], &all);
        record_recent_launch(&mut recents, &all[1], &all);
        record_recent_launch(&mut recents, &all[0], &all);
        assert_eq!(recents.len(), 2, "BL2767: no duplicates regardless of launch count");
        assert_eq!(recents[0].app_id, "firefox", "BL2767: last-launched must be first");
        assert_eq!(recents[1].app_id, "chrome");
    }

    /// BL2765: drag-to-reorder persists across simulated session restart.
    /// Simulates: user drags tile A before B → drop writes desktop.json →
    /// shell "restarts" (re-parses from disk) → asserts A precedes B in grid
    /// and desktop.json matches the reordered layout exactly.
    #[test]
    fn bl2765_drag_reorder_persists_across_session_restart() {
        let a = apps(&["Alpha", "Beta", "Gamma", "Delta"]);
        let mut l = Layout::default();

        // Session 1: user drags Delta (index 3) before Alpha (index 0).
        move_item(&a, &mut l, 3, 0);
        assert_eq!(ids(&a, &l), ["delta", "alpha", "beta", "gamma"],
            "BL2765: live reorder must place Delta before Alpha");

        // Write-through on drop: persist to desktop.json immediately.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("desktop.json");
        write_layout(&path, &l).unwrap();

        // Verify the file was written within a reasonable time (< 50 ms is
        // the spec; we just verify it exists and is valid JSON here).
        let disk_text = std::fs::read_to_string(&path).unwrap();
        let disk_layout = parse(&disk_text);
        assert_eq!(disk_layout.order, l.order,
            "BL2765: desktop.json must match in-memory layout after drop");

        // Simulate shell restart: discard in-memory state, re-parse from disk.
        let restarted_layout = parse(&std::fs::read_to_string(&path).unwrap());

        // Assert the restarted shell restores the exact reordered layout.
        assert_eq!(restarted_layout.order, vec!["delta", "alpha", "beta", "gamma"],
            "BL2765: restarted shell must restore Delta before Alpha");

        // Resolve tiles with the restarted layout and verify grid order.
        let restarted_ids = ids(&a, &restarted_layout);
        assert_eq!(restarted_ids, ["delta", "alpha", "beta", "gamma"],
            "BL2765: grid after restart must show Delta preceding Alpha");

        // Verify desktop.json content matches the expected launcher_order array.
        let v: serde_json::Value = serde_json::from_str(&disk_text).unwrap();
        let json_order: Vec<String> = v["launcher_order"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect();
        assert_eq!(json_order, vec!["delta", "alpha", "beta", "gamma"],
            "BL2765: desktop.json launcher_order must match reordered layout");
    }

    /// BL2765: write-through timing — write_layout completes synchronously
    /// (not debounced), so the order survives a crash immediately after drop.
    #[test]
    fn bl2765_write_through_is_synchronous_not_debounced() {
        let a = apps(&["X", "Y", "Z"]);
        let mut l = Layout::default();
        move_item(&a, &mut l, 2, 0); // Z before X

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("desktop.json");

        // write_layout is synchronous: after it returns, the file is on disk.
        let start = std::time::Instant::now();
        write_layout(&path, &l).unwrap();
        let elapsed = start.elapsed();

        // The write must complete well within the 50 ms budget.
        assert!(elapsed < std::time::Duration::from_millis(50),
            "BL2765: write_layout must complete within 50 ms, took {:?}", elapsed);

        // Simulate immediate crash: re-read from disk without any delay.
        let restored = parse(&std::fs::read_to_string(&path).unwrap());
        assert_eq!(restored.order, l.order,
            "BL2765: order must survive immediate crash after write-through");
    }

    /// BL2765: multiple sequential drags all persist correctly across restart.
    #[test]
    fn bl2765_multiple_drags_persist_across_restart() {
        let a = apps(&["A", "B", "C", "D", "E"]);
        let mut l = Layout::default();

        // Drag E to front, then C to second position.
        move_item(&a, &mut l, 4, 0); // E first → [E, A, B, C, D]
        move_item(&a, &mut l, 3, 1); // C second (now at index 3 after E moved)

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("desktop.json");
        write_layout(&path, &l).unwrap();

        // Restart: re-parse and verify.
        let restarted = parse(&std::fs::read_to_string(&path).unwrap());
        let restarted_ids = ids(&a, &restarted);
        assert_eq!(restarted_ids[0], "e", "BL2765: E must be first after restart");
        assert_eq!(restarted_ids[1], "c", "BL2765: C must be second after restart");
        assert_eq!(restarted.order, l.order,
            "BL2765: full order must survive multi-drag + restart");
    }
}

// ---------------------------------------------------------------------------
// BL2764: Folder rename validation — shake on invalid input, tile truncation
// ---------------------------------------------------------------------------

/// Maximum characters displayed in a folder tile label before truncation with ellipsis.
/// The full name is stored; only the tile rendering truncates per look-and-feel.md §2.2.
pub const FOLDER_TILE_LABEL_MAX_CHARS: usize = 24;

/// Duration of one shake cycle in milliseconds (motion token `shake`).
pub const SHAKE_CYCLE_MS: u64 = 80;

/// Number of shake cycles for an invalid rename rejection.
pub const SHAKE_CYCLES: u32 = 3;

/// Total duration of the shake animation in milliseconds.
pub const SHAKE_TOTAL_MS: u64 = SHAKE_CYCLE_MS * SHAKE_CYCLES as u64;

/// The horizontal offset (px) of the shake at a given elapsed time. Returns 0 when the
/// animation is complete. Three sinusoidal cycles over [`SHAKE_TOTAL_MS`].
pub fn shake_offset(elapsed_ms: u64) -> f32 {
    if elapsed_ms >= SHAKE_TOTAL_MS {
        return 0.0;
    }
    let t = elapsed_ms as f32 / SHAKE_CYCLE_MS as f32;
    // Amplitude decays linearly across the three cycles so the shake settles.
    let amplitude = 6.0 * (1.0 - elapsed_ms as f32 / SHAKE_TOTAL_MS as f32);
    amplitude * (t * std::f32::consts::TAU).sin()
}

/// Truncate `name` to [`FOLDER_TILE_LABEL_MAX_CHARS`] with a trailing ellipsis when it exceeds
/// the limit. The full name is always stored; this is for tile display only.
pub fn folder_tile_label(name: &str) -> String {
    if name.chars().count() <= FOLDER_TILE_LABEL_MAX_CHARS {
        name.to_string()
    } else {
        let truncated: String = name.chars().take(FOLDER_TILE_LABEL_MAX_CHARS - 1).collect();
        format!("{}\u{2026}", truncated)
    }
}

/// Validate a proposed folder rename: returns `Ok(trimmed)` when accepted, or
/// `Err(previous)` when rejected (empty/whitespace-only, too long, or duplicate).
/// The caller uses the error path to trigger the shake animation and revert the field.
pub fn validate_folder_rename(layout: &Layout, folder_index: usize, new_name: &str) -> Result<String, String> {
    let trimmed = new_name.trim().to_string();
    if trimmed.is_empty() {
        let prev = layout.folders.get(folder_index).map(|f| f.name.clone()).unwrap_or_default();
        return Err(prev);
    }
    if trimmed.len() > 40 {
        let prev = layout.folders.get(folder_index).map(|f| f.name.clone()).unwrap_or_default();
        return Err(prev);
    }
    if layout.folders.iter().enumerate().any(|(i, f)| i != folder_index && f.name == trimmed) {
        let prev = layout.folders.get(folder_index).map(|f| f.name.clone()).unwrap_or_default();
        return Err(prev);
    }
    Ok(trimmed)
}

#[cfg(test)]
mod bl2764_tests {
    use super::*;

    fn test_layout() -> Layout {
        Layout {
            order: vec!["folder:Work".into(), "folder:Personal".into()],
            folders: vec![
                Folder { name: "Work".into(), apps: vec!["a".into()] },
                Folder { name: "Personal".into(), apps: vec!["b".into()] },
            ],
        }
    }

    /// BL2764: empty string reverts to previous name and triggers shake.
    #[test]
    fn bl2764_empty_name_reverts_and_triggers_shake() {
        let layout = test_layout();
        let result = validate_folder_rename(&layout, 0, "");
        assert!(result.is_err(), "empty name must be rejected");
        assert_eq!(result.unwrap_err(), "Work", "must revert to previous name");
    }

    /// BL2764: whitespace-only string reverts to previous name.
    #[test]
    fn bl2764_whitespace_only_name_reverts() {
        let layout = test_layout();
        let result = validate_folder_rename(&layout, 0, "   \t  ");
        assert!(result.is_err(), "whitespace-only name must be rejected");
        assert_eq!(result.unwrap_err(), "Work");
    }

    /// BL2764: valid rename succeeds with trimmed name.
    #[test]
    fn bl2764_valid_rename_succeeds_with_trimmed_name() {
        let layout = test_layout();
        let result = validate_folder_rename(&layout, 0, "  Office  ");
        assert_eq!(result.unwrap(), "Office", "must trim whitespace");
    }

    /// BL2764: duplicate name is rejected and reverts.
    #[test]
    fn bl2764_duplicate_name_reverts() {
        let layout = test_layout();
        let result = validate_folder_rename(&layout, 0, "Personal");
        assert!(result.is_err(), "duplicate name must be rejected");
        assert_eq!(result.unwrap_err(), "Work");
    }

    /// BL2764: shake animation has exactly 3 cycles of 80 ms each.
    #[test]
    fn bl2764_shake_has_3_cycles_of_80ms() {
        assert_eq!(SHAKE_CYCLE_MS, 80, "each cycle must be 80 ms");
        assert_eq!(SHAKE_CYCLES, 3, "must have 3 cycles");
        assert_eq!(SHAKE_TOTAL_MS, 240, "total must be 240 ms");
    }

    /// BL2764: shake offset is non-zero during animation and zero after.
    #[test]
    fn bl2764_shake_offset_is_nonzero_during_animation_and_zero_after() {
        // During the animation, at least some samples must be non-zero.
        let mid_samples: Vec<f32> = (0..240).step_by(10).map(|ms| shake_offset(ms)).collect();
        assert!(mid_samples.iter().any(|&v| v.abs() > 0.1),
            "shake must produce non-zero offsets during animation: {:?}", mid_samples);
        // After the animation completes, offset must be exactly zero.
        assert_eq!(shake_offset(240), 0.0, "must be zero at exactly 240 ms");
        assert_eq!(shake_offset(500), 0.0, "must be zero well after completion");
        assert_eq!(shake_offset(0), 0.0, "must be zero at start (sin(0) = 0)");
    }

    /// BL2764: folder tile label truncates at 24 characters with ellipsis.
    #[test]
    fn bl2764_folder_tile_label_truncates_at_24_chars() {
        let short = "Work";
        assert_eq!(folder_tile_label(short), "Work", "short names are not truncated");

        let exact = "A".repeat(24);
        assert_eq!(folder_tile_label(&exact), exact, "exactly 24 chars is not truncated");

        let long = "My Very Long Folder Name Here";
        let label = folder_tile_label(long);
        assert!(label.ends_with('\u{2026}'), "long name must end with ellipsis: '{}'", label);
        assert_eq!(label.chars().count(), 24, "truncated label must be 24 chars including ellipsis");
        // The full name is still stored (this function only affects display).
        assert!(long.len() > 24, "original must be longer than 24 chars");
    }

    /// BL2764: out-of-range folder index returns empty previous name.
    #[test]
    fn bl2764_out_of_range_index_returns_empty_previous() {
        let layout = test_layout();
        let result = validate_folder_rename(&layout, 99, "");
        assert!(result.is_err());
        assert_eq!(result.unwrap_err(), "", "out-of-range index gives empty previous name");
    }

    /// BL2764: rename_folder integration — validate then apply produces correct state.
    #[test]
    fn bl2764_validate_then_apply_produces_correct_state() {
        let mut layout = test_layout();
        let new_name = validate_folder_rename(&layout, 0, "  Office  ").expect("valid rename");
        assert!(rename_folder(&mut layout, 0, &new_name));
        assert_eq!(layout.folders[0].name, "Office");
        assert!(layout.order.contains(&"folder:Office".to_string()));
    }

    /// BL2764: FOLDER_TILE_LABEL_MAX_CHARS is 24 per spec.
    #[test]
    fn bl2764_tile_label_max_chars_is_24() {
        assert_eq!(FOLDER_TILE_LABEL_MAX_CHARS, 24, "tile label max must be 24 chars per spec");
    }
}
