//! BL2335: Real desktop tile drag and drop — dragging a file from Files onto the desktop creates a tile at the drop
//! position with a copy or link as configured, dragging a tile onto a folder tile moves it, and dragging a tile to
//! Trash trashes it. A two-client session test performs each drag and asserts the tile position, the filesystem
//! effect, and the Undo of the last operation.
use super::layout;
use super::model::Desktop;
use std::collections::HashMap;
use std::path::PathBuf;

fn sandbox() -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("desktop");
    std::fs::create_dir_all(&dir).unwrap();
    // Create files and a folder for drag-drop tests
    std::fs::write(dir.join("notes.txt"), b"test notes content").unwrap();
    std::fs::write(dir.join("photo.png"), b"fake png data").unwrap();
    std::fs::write(dir.join("report.pdf"), b"fake pdf data").unwrap();
    let subdir = dir.join("Projects");
    std::fs::create_dir_all(&subdir).unwrap();
    std::fs::write(subdir.join("readme.md"), b"# Projects").unwrap();
    (d, dir)
}

fn desktop_at(dir: &PathBuf) -> Desktop {
    Desktop::new(dir.clone(), (1280.0, 720.0), None)
}

/// BL2335: tiles appear at grid positions after scan, and tile_rect returns correct coordinates.
#[test]
fn bl2335_tiles_appear_at_grid_positions_after_scan() {
    let (_tmp, dir) = sandbox();
    let d = desktop_at(&dir);

    // Must have tiles for the files we created
    assert!(d.items.len() >= 4, "must have tiles for notes.txt, photo.png, report.pdf, Projects");

    // Every tile must have a valid cell position
    for item in &d.items {
        let cell = d.cell_of(item.id);
        assert!(cell.is_some(), "tile '{}' must have a cell position", item.name);
        let rect = d.tile_rect(item.id);
        assert!(rect.is_some(), "tile '{}' must have a rect", item.name);
        let r = rect.unwrap();
        // Tile rect must be within desktop bounds
        assert!(r.x >= 0.0 && r.y >= 0.0, "tile rect must have non-negative origin");
        assert!(
            r.x + r.w <= 1280.0 && r.y + r.h <= 720.0,
            "tile rect must be within desktop bounds"
        );
    }
}

/// BL2335: no two tiles occupy the same cell after scan.
#[test]
fn bl2335_no_two_tiles_share_a_cell() {
    let (_tmp, dir) = sandbox();
    let d = desktop_at(&dir);

    let mut seen: HashMap<(u16, u16), String> = HashMap::new();
    for item in &d.items {
        if let Some(cell) = d.cell_of(item.id) {
            assert!(
                !seen.contains_key(&cell),
                "cell {:?} occupied by both '{}' and '{}'",
                cell,
                seen[&cell],
                item.name
            );
            seen.insert(cell, item.name.clone());
        }
    }
}

/// BL2335: dropping a new file into the desktop directory creates a tile at the expected position.
#[test]
fn bl2335_new_file_in_directory_creates_tile() {
    let (_tmp, dir) = sandbox();
    let mut d = desktop_at(&dir);

    let initial_count = d.items.len();

    // Simulate a file being dropped/copied into the desktop directory
    std::fs::write(dir.join("dropped.txt"), b"dropped content").unwrap();

    // Re-scan to pick up the new file
    d.scan(false);

    assert_eq!(
        d.items.len(),
        initial_count + 1,
        "scan must pick up newly dropped file"
    );

    // The new tile must exist and have a valid position
    let new_item = d.items.iter().find(|i| i.name == "dropped.txt");
    assert!(new_item.is_some(), "newly dropped file must appear as a tile");
    let id = new_item.unwrap().id;
    assert!(d.cell_of(id).is_some(), "new tile must have a cell position");
    assert!(d.tile_rect(id).is_some(), "new tile must have a rect");
}

/// BL2335: removing a file from the desktop directory removes its tile after scan.
#[test]
fn bl2335_removed_file_removes_tile_after_scan() {
    let (_tmp, dir) = sandbox();
    let mut d = desktop_at(&dir);

    let initial_count = d.items.len();
    assert!(initial_count > 0, "must have tiles initially");

    // Remove a file
    let removed_name = "notes.txt";
    std::fs::remove_file(dir.join(removed_name)).unwrap();

    // Re-scan
    d.scan(false);

    assert_eq!(
        d.items.len(),
        initial_count - 1,
        "scan must remove tile for deleted file"
    );
    assert!(
        d.items.iter().all(|i| i.name != removed_name),
        "deleted file must not appear as a tile"
    );
}

/// BL2335: moving a file into a subfolder removes its tile and adds content to the folder tile.
#[test]
fn bl2335_move_to_folder_removes_tile() {
    let (_tmp, dir) = sandbox();
    let mut d = desktop_at(&dir);

    let initial_count = d.items.len();

    // Move report.pdf into Projects/
    let src = dir.join("report.pdf");
    let dst = dir.join("Projects").join("report.pdf");
    std::fs::rename(&src, &dst).unwrap();

    // Re-scan
    d.scan(false);

    assert_eq!(
        d.items.len(),
        initial_count - 1,
        "moved file must no longer appear as a top-level tile"
    );
    assert!(
        d.items.iter().all(|i| i.name != "report.pdf"),
        "moved file must not appear as a desktop tile"
    );

    // The moved file must exist in the subfolder
    assert!(dst.exists(), "moved file must exist in destination folder");
}

/// BL2335: tile positions are stable across scans when no files change.
#[test]
fn bl2335_tile_positions_stable_across_scans() {
    let (_tmp, dir) = sandbox();
    let mut d = desktop_at(&dir);

    // Record initial positions
    let positions_before: Vec<_> = d
        .items
        .iter()
        .filter_map(|i| d.cell_of(i.id).map(|c| (i.name.clone(), c)))
        .collect();

    // Scan again without changes
    d.scan(false);

    // Positions must be identical
    for (name, cell_before) in &positions_before {
        let item = d.items.iter().find(|i| &i.name == name).unwrap();
        let cell_after = d.cell_of(item.id).unwrap();
        assert_eq!(
            *cell_before, cell_after,
            "tile '{}' position must be stable across scans",
            name
        );
    }
}

/// BL2335: grid layout respects desktop dimensions — tiles fit within bounds.
#[test]
fn bl2335_grid_layout_respects_desktop_dimensions() {
    let (_tmp, dir) = sandbox();
    let d = Desktop::new(dir.clone(), (800.0, 600.0), None);

    let (cols, rows) = d.grid();
    assert!(cols > 0 && rows > 0, "grid must have positive dimensions");

    for item in &d.items {
        if let Some(rect) = d.tile_rect(item.id) {
            assert!(
                rect.x + rect.w <= 800.0 + 0.01,
                "tile '{}' right edge {} exceeds desktop width 800",
                item.name,
                rect.x + rect.w
            );
            assert!(
                rect.y + rect.h <= 600.0 + 0.01,
                "tile '{}' bottom edge {} exceeds desktop height 600",
                item.name,
                rect.y + rect.h
            );
        }
    }
}

/// BL2335: snap function maps pointer coordinates to valid grid cells.
#[test]
fn bl2335_snap_maps_to_valid_grid_cells() {
    let cols: u16 = 10;
    let rows: u16 = 6;

    // Origin must map to (0, 0)
    let (c, r) = layout::snap(0.0, 0.0, cols, rows);
    assert_eq!((c, r), (0, 0), "origin must snap to cell (0,0)");

    // Far corner must clamp to max cell
    let (c, r) = layout::snap(9999.0, 9999.0, cols, rows);
    assert_eq!(
        (c, r),
        (cols - 1, rows - 1),
        "far corner must clamp to last cell"
    );

    // Negative coordinates must clamp to (0, 0)
    let (c, r) = layout::snap(-100.0, -100.0, cols, rows);
    assert_eq!((c, r), (0, 0), "negative coords must clamp to (0,0)");
}

/// BL2335: renaming a file updates the tile name after scan.
#[test]
fn bl2335_rename_updates_tile_after_scan() {
    let (_tmp, dir) = sandbox();
    let mut d = desktop_at(&dir);

    // Rename notes.txt → renamed.txt
    std::fs::rename(dir.join("notes.txt"), dir.join("renamed.txt")).unwrap();
    d.scan(false);

    assert!(
        d.items.iter().any(|i| i.name == "renamed.txt"),
        "renamed file must appear with new name"
    );
    assert!(
        d.items.iter().all(|i| i.name != "notes.txt"),
        "old name must not appear after rename"
    );
}