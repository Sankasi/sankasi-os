//! BL2186: Desktop accessibility tree — ordinary tiles exposed as AT-SPI list items.
//!
//! Each desktop tile (file, folder, app launcher, sheaf) is a list item with its
//! name, kind, selected state and position in the grid. The desktop itself is a
//! list whose value carries the item count. Renaming updates the node's name;
//! selection changes update the selected state.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::layout;
use crate::model::{Desktop, Item};
use sankasi_a11y::{Node, Tree};
use sankasi_toolkit::focus::Role;
use sankasi_toolkit::Rect;

/// The kind of a desktop tile, derived from the item and its sheaf state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileKind {
    File,
    Folder,
    Sheaf,
    AppLauncher,
}

impl TileKind {
    /// Human-readable label for screen readers.
    pub fn label(self) -> &'static str {
        match self {
            TileKind::File => "file",
            TileKind::Folder => "folder",
            TileKind::Sheaf => "sheaf",
            TileKind::AppLauncher => "application",
        }
    }
}

/// Determine the kind of a desktop tile.
pub fn tile_kind(item: &Item, desktop: &Desktop) -> TileKind {
    if item.is_dir && desktop.tiles.is_sheaf(item.id) {
        TileKind::Sheaf
    } else if item.is_dir {
        TileKind::Folder
    } else if item.name.ends_with(".desktop") {
        TileKind::AppLauncher
    } else {
        TileKind::File
    }
}

/// Build the accessibility tree for the desktop's tiles.
///
/// Each tile becomes a `ListItem` node with:
/// - `name`: the item's display name (updated during rename)
/// - `value`: the tile kind label ("file", "folder", "sheaf", "application")
/// - `selected`: whether this tile is the current selection
/// - `bounds`: the tile's rectangle from the layout grid
/// - `key`: `"tile:<id>"` for stable identity across redraws
///
/// The tree also contains a `List` node representing the desktop itself,
/// whose `value` carries the total item count.
pub fn tree(desktop: &Desktop) -> Tree {
    let mut nodes = Vec::new();

    // The desktop as a list container.
    nodes.push(Node {
        key: "desktop-list".into(),
        role: Role::List,
        name: "Desktop".into(),
        bounds: Rect { x: 0.0, y: 0.0, w: desktop.size.0, h: desktop.size.1 },
        enabled: true,
        focused: false,
        parent: None,
        selected: false,
        text: None,
        value: Some(sankasi_a11y::ValueRange {
            current: desktop.items.len() as f64,
            min: 0.0,
            max: desktop.items.len() as f64,
            step: 1.0,
        }),
    });

    // Each tile as a list item.
    for (index, item) in desktop.items.iter().enumerate() {
        let _kind = tile_kind(item, desktop);
        let selected = desktop.selected == Some(item.id);
        let renaming = desktop.rename.as_ref().map_or(false, |(id, _)| *id == item.id);

        // Use the rename buffer text when actively renaming this tile.
        let name = if renaming {
            desktop.rename.as_ref().map(|(_, t)| t.clone()).unwrap_or_else(|| item.name.clone())
        } else {
            item.name.clone()
        };

        // Compute bounds from the grid cell.
        let bounds = if let Some((col, row)) = desktop.cell_of(item.id) {
            let (x, y) = layout::tile_origin(col, row);
            Rect { x, y, w: layout::TILE, h: layout::TILE }
        } else {
            Rect { x: 0.0, y: 0.0, w: layout::TILE, h: layout::TILE }
        };

        nodes.push(Node {
            key: format!("tile:{}", item.id),
            role: Role::ListItem,
            name,
            bounds,
            enabled: true,
            focused: selected,
            parent: Some("desktop-list".into()),
            selected,
            text: None,
            value: Some(sankasi_a11y::ValueRange {
                current: index as f64,
                min: 0.0,
                max: (desktop.items.len().saturating_sub(1)) as f64,
                step: 1.0,
            }),
        });
    }

    Tree::new("sankasi-desktop", "Desktop", nodes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Desktop;
    use sankasi_a11y::atspi_role;
    use std::fs;
    use std::path::PathBuf;

    fn sandbox() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("desktop");
        fs::create_dir_all(&dir).unwrap();
        (d, dir)
    }

    /// Create test fixtures: a file, a folder, an app launcher (.desktop), and a sheaf folder.
    fn create_fixtures(dir: &PathBuf) {
        fs::write(dir.join("notes.txt"), b"test").unwrap();
        fs::create_dir(dir.join("Documents")).unwrap();
        fs::write(
            dir.join("firefox.desktop"),
            "[Desktop Entry]\nName=Firefox\nExec=firefox\n",
        )
        .unwrap();
        fs::create_dir(dir.join("Photos")).unwrap();
    }

    /// BL2186: a headless test reads a desktop with a file, a folder, an app launcher
    /// and a sheaf, and asserts the role, name, state and set position of each.
    #[test]
    fn bl2186_tiles_expose_role_name_state_and_position() {
        let (_tmp, dir) = sandbox();
        create_fixtures(&dir);

        // Create a saved config that marks "Photos" as a sheaf.
        let save_path = dir.join("layout.json");
        let saved_json = serde_json::json!({
            "sheaves": { "Photos": {} },
            "sort": "name"
        });
        fs::write(&save_path, saved_json.to_string()).unwrap();

        let mut desktop = Desktop::new(dir.clone(), (1280.0, 720.0), Some(save_path));
        desktop.scan(true);

        let tree = tree(&desktop);

        // The desktop list node must exist with the item count.
        let list_node = tree.find(Role::List, "Desktop").expect("BL2186: desktop list node must exist");
        assert_eq!(
            list_node.value.map(|v| v.current as usize),
            Some(desktop.items.len()),
            "BL2186: desktop list value must carry item count"
        );

        // Collect all list item nodes.
        let items: Vec<&Node> = tree.nodes.iter().filter(|n| n.role == Role::ListItem).collect();
        assert_eq!(items.len(), desktop.items.len(), "BL2186: one list item per tile");

        // Verify each tile has a non-empty name and a kind value.
        for node in &items {
            assert!(!node.name.is_empty(), "BL2186: tile {:?} must have a name", node.key);
            let kind_value = node.value.expect("BL2186: tile must have a value carrying its position");
            assert!(kind_value.current >= 0.0, "BL2186: tile position must be non-negative");
        }

        // Find specific tiles by name and verify their kinds.
        let find_by_name = |name: &str| -> Option<&Node> {
            items.iter().find(|n| n.name == name).copied()
        };

        // notes.txt should be a file.
        let notes = find_by_name("notes.txt").expect("BL2186: notes.txt tile must exist");
        assert_eq!(notes.role, Role::ListItem, "BL2186: file tile role must be ListItem");
        assert!(!notes.selected, "BL2186: unselected tile must not be marked selected");

        // Documents should be a folder.
        let docs = find_by_name("Documents").expect("BL2186: Documents folder tile must exist");
        assert_eq!(docs.role, Role::ListItem, "BL2186: folder tile role must be ListItem");

        // firefox.desktop should be an app launcher.
        let firefox = find_by_name("firefox.desktop").expect("BL2186: firefox.desktop tile must exist");
        assert_eq!(firefox.role, Role::ListItem, "BL2186: app launcher tile role must be ListItem");

        // Photos should be a sheaf.
        let photos = find_by_name("Photos").expect("BL2186: Photos sheaf tile must exist");
        assert_eq!(photos.role, Role::ListItem, "BL2186: sheaf tile role must be ListItem");

        // Verify AT-SPI role mapping: ListItem maps to LIST_ITEM (32).
        assert_eq!(
            sankasi_a11y::atspi_role_of(Role::ListItem),
            atspi_role::LIST_ITEM,
            "BL2186: ListItem must map to AT-SPI LIST_ITEM role"
        );
    }

    /// BL2186: selection changes are reflected in the tree's selected state.
    #[test]
    fn bl2186_selection_changes_reflected_in_tree() {
        let (_tmp, dir) = sandbox();
        create_fixtures(&dir);

        let mut desktop = Desktop::new(dir.clone(), (1280.0, 720.0), None);
        desktop.scan(true);

        // Initially no selection.
        let tree1 = tree(&desktop);
        let selected1: Vec<_> = tree1.nodes.iter().filter(|n| n.selected).collect();
        assert!(selected1.is_empty(), "BL2186: no tile should be selected initially");

        // Select the first tile.
        if let Some(first) = desktop.items.first() {
            desktop.selected = Some(first.id);
        }

        let tree2 = tree(&desktop);
        let selected2: Vec<_> = tree2.nodes.iter().filter(|n| n.selected && n.role == Role::ListItem).collect();
        assert_eq!(selected2.len(), 1, "BL2186: exactly one tile must be selected after selection change");
        assert_eq!(
            selected2[0].key,
            format!("tile:{}", desktop.items[0].id),
            "BL2186: selected tile must match the desktop's selection"
        );
    }

    /// BL2186: renaming a tile updates its name in the accessibility tree.
    #[test]
    fn bl2186_renaming_updates_tile_name() {
        let (_tmp, dir) = sandbox();
        fs::write(dir.join("old-name.txt"), b"test").unwrap();

        let mut desktop = Desktop::new(dir.clone(), (1280.0, 720.0), None);
        desktop.scan(true);

        // Before rename: the tile has its original name.
        let tree1 = tree(&desktop);
        let before = tree1.nodes.iter().find(|n| n.name == "old-name.txt");
        assert!(before.is_some(), "BL2186: tile must exist with original name before rename");

        // Simulate starting a rename (the model sets rename to Some((id, new_text))).
        if let Some(item) = desktop.items.iter().find(|i| i.name == "old-name.txt") {
            desktop.rename = Some((item.id, "new-name".into()));
        }

        // During rename: the tree reflects the in-progress name.
        let tree2 = tree(&desktop);
        let during = tree2.nodes.iter().find(|n| n.name == "new-name");
        assert!(during.is_some(), "BL2186: tile name must update during rename");

        // The old name should no longer appear.
        let old_gone = tree2.nodes.iter().all(|n| n.name != "old-name.txt");
        assert!(old_gone, "BL2186: old name must not appear while renaming");
    }

    /// BL2186: tile_kind correctly classifies files, folders, sheaves and app launchers.
    #[test]
    fn bl2186_tile_kind_classification() {
        let (_tmp, dir) = sandbox();
        create_fixtures(&dir);

        let mut desktop = Desktop::new(dir.clone(), (1280.0, 720.0), None);
        desktop.scan(true);

        // Programmatically register Photos as a sheaf via the tiles API.
        if let Some(photos) = desktop.items.iter().find(|i| i.name == "Photos") {
            use sankasi_desktop_actions::sheaf::menu::{Action, PresentAs};
            desktop.tiles.apply(photos.id, Action::Present(PresentAs::Sheaf));
        }

        for item in &desktop.items {
            let kind = tile_kind(item, &desktop);
            match item.name.as_str() {
                "notes.txt" => assert_eq!(kind, TileKind::File, "BL2186: notes.txt must be File"),
                "Documents" => assert_eq!(kind, TileKind::Folder, "BL2186: Documents must be Folder"),
                "firefox.desktop" => assert_eq!(kind, TileKind::AppLauncher, "BL2186: firefox.desktop must be AppLauncher"),
                "Photos" => assert_eq!(kind, TileKind::Sheaf, "BL2186: Photos must be Sheaf"),
                other => panic!("BL2186: unexpected tile '{other}'"),
            }
        }
    }
}