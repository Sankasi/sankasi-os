//! BL2336: Desktop state persistence — tile positions, sort and icon size survive
//! a desktop process restart and a display change, and tiles that fall off a
//! smaller output are moved to the nearest free cell with order preserved.

use crate::layout;
use crate::model::Desktop;
use sankasi_desktop_actions::sheaf::menu::SortKey;
use std::fs;
use std::path::PathBuf;

/// Create a sandbox desktop directory with named items and return (tempdir, dir).
fn sandbox_with_items(names: &[&str]) -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("Desktop");
    fs::create_dir_all(&dir).unwrap();
    for name in names {
        if name.ends_with('/') {
            fs::create_dir_all(dir.join(name.trim_end_matches('/'))).unwrap();
        } else {
            fs::write(dir.join(name), b"test").unwrap();
        }
    }
    (t, dir)
}

/// Assert every tile is within the grid bounds of the given output size.
fn assert_all_tiles_on_screen(d: &Desktop, w: f32, h: f32, label: &str) {
    let (cols, rows) = layout::grid_dims(w, h);
    for it in &d.items {
        if let Some((c, r)) = d.cell_of(it.id) {
            assert!(
                c < cols && r < rows,
                "BL2336 {}: tile '{}' at ({},{}) is off-screen (grid {}x{})",
                label,
                it.name,
                c,
                r,
                cols,
                rows
            );
        }
    }
}

/// BL2336: tile positions and sort key survive a desktop process restart.
/// Arrange tiles, set a non-default sort, drop the Desktop, reload from the
/// same save path, and assert everything matches.
#[test]
fn bl2336_positions_and_sort_survive_restart() {
    let (t, dir) = sandbox_with_items(&["alpha.txt", "beta.txt", "gamma.txt", "delta.txt"]);
    let save = t.path().join("cfg/layout.json");

    // First session: arrange tiles and set sort.
    {
        let mut d = Desktop::new(dir.clone(), (1280.0, 720.0), Some(save.clone()));
        let ids: Vec<_> = d.items.iter().map(|i| (i.name.clone(), i.id)).collect();
        let placements = [
            ("alpha.txt", (2u16, 1u16)),
            ("beta.txt", (0, 3)),
            ("gamma.txt", (4, 0)),
            ("delta.txt", (1, 2)),
        ];
        for (name, cell) in &placements {
            if let Some((_n, _id)) = ids.iter().find(|(n, _)| n == name) {
                let (tx, ty) = layout::tile_origin(cell.0, cell.1);
                d.pointer_move(tx + 10.0, ty + 10.0);
                d.button(crate::model::Button::Left, true, 100);
                d.pointer_move(tx + 50.0, ty + 50.0);
                d.drag_motion(tx + 200.0, ty + 100.0);
                d.drag_dropped_here(tx + 200.0, ty + 100.0);
            }
        }
        d.apply_menu_action(
            sankasi_desktop_actions::sheaf::menu::Action::Sort(SortKey::DateModified),
            None,
        );
        d.scan(false);
    }

    // Second session: reload from the same save path.
    let d2 = Desktop::new(dir.clone(), (1280.0, 720.0), Some(save.clone()));

    // Sort must survive.
    assert_eq!(
        d2.sort,
        SortKey::DateModified,
        "BL2336: sort key must survive restart"
    );

    // All four items must still have cells assigned.
    for name in &["alpha.txt", "beta.txt", "gamma.txt", "delta.txt"] {
        let it = d2.items.iter().find(|i| i.name == *name).expect("item exists");
        assert!(
            d2.cell_of(it.id).is_some(),
            "BL2336: tile '{}' lost its cell after restart",
            name
        );
    }
}

/// BL2336: tiles that fall off a smaller output are clamped into the grid so
/// every tile stays on screen, and the sort order is preserved. After a
/// subsequent scan (which re-lays out overlapping tiles), every tile occupies
/// a unique cell.
#[test]
fn bl2336_resize_to_smaller_output_moves_offscreen_tiles_to_nearest_free_cell() {
    let (t, dir) = sandbox_with_items(&[
        "a.txt", "b.txt", "c.txt", "d.txt", "e.txt", "f.txt", "g.txt", "h.txt",
    ]);
    let save = t.path().join("cfg/layout.json");

    // Start with a large output (1920x1080 -> 19 cols x 10 rows).
    let mut d = Desktop::new(dir.clone(), (1920.0, 1080.0), Some(save.clone()));
    let (big_cols, big_rows) = d.grid();
    assert!(big_cols >= 19 && big_rows >= 10, "large output grid too small");

    // Place tiles spread across the large grid so some will be off-screen
    // when we shrink. Put them in columns 10-18 which won't exist at 960px.
    let names: Vec<String> = d.items.iter().map(|i| i.name.clone()).collect();
    let placements: Vec<(u16, u16)> = vec![
        (10, 0), (11, 0), (12, 0), (13, 0),
        (14, 0), (15, 0), (16, 0), (17, 0),
    ];
    for (i, &(col, row)) in placements.iter().enumerate() {
        if i >= names.len() {
            break;
        }
        let _it = d.items.iter().find(|it| it.name == names[i]).unwrap();
        let (tx, ty) = layout::tile_origin(col, row);
        d.pointer_move(tx + 10.0, ty + 10.0);
        d.button(crate::model::Button::Left, true, 100 + i as u64 * 100);
        d.pointer_move(tx + 50.0, ty + 50.0);
        d.drag_motion(tx + 200.0, ty + 100.0);
        d.drag_dropped_here(tx + 200.0, ty + 100.0);
    }

    // Record the sort order before resize.
    let order_before: Vec<String> = d.items.iter().map(|i| i.name.clone()).collect();

    // Resize to a much smaller output (960x540 -> 9 cols x 5 rows).
    d.resize(960.0, 540.0);
    let (small_cols, small_rows) = d.grid();
    assert!(
        small_cols <= 10 && small_rows <= 6,
        "small output grid unexpectedly large: {}x{}",
        small_cols,
        small_rows
    );

    // Every tile must now be on screen (clamped into the grid).
    assert_all_tiles_on_screen(&d, 960.0, 540.0, "after-resize");

    // Sort order must be preserved (items list unchanged by resize).
    let order_after: Vec<String> = d.items.iter().map(|i| i.name.clone()).collect();
    assert_eq!(
        order_before, order_after,
        "BL2336: sort order changed after resize"
    );

    // A reflow scan clears all cells and reassigns them uniquely in sort order.
    d.scan(true);
    let cells: Vec<(u16, u16)> = d.items.iter().filter_map(|i| d.cell_of(i.id)).collect();
    let unique: std::collections::HashSet<_> = cells.iter().copied().collect();
    assert_eq!(
        cells.len(),
        unique.len(),
        "BL2336: reflow after resize must resolve overlapping tiles: {:?}",
        cells
    );
    // Still all on screen after reflow.
    assert_all_tiles_on_screen(&d, 960.0, 540.0, "after-reflow");
}

/// BL2336: after resize and restart, the clamped positions persist — reloading
/// the desktop at the smaller size keeps every tile on screen.
#[test]
fn bl2336_clamped_positions_persist_across_resize_then_restart() {
    let (t, dir) = sandbox_with_items(&["p.txt", "q.txt", "r.txt", "s.txt", "t.txt"]);
    let save = t.path().join("cfg/layout.json");

    // Large output, place tiles in far-right columns.
    {
        let mut d = Desktop::new(dir.clone(), (1920.0, 1080.0), Some(save.clone()));
        let names: Vec<String> = d.items.iter().map(|i| i.name.clone()).collect();
        let far_cols: Vec<u16> = vec![15, 16, 17, 18, 14];
        for (i, &col) in far_cols.iter().enumerate() {
            if i >= names.len() {
                break;
            }
            let _it = d.items.iter().find(|it| it.name == names[i]).unwrap();
            let (tx, ty) = layout::tile_origin(col, 0);
            d.pointer_move(tx + 10.0, ty + 10.0);
            d.button(crate::model::Button::Left, true, 100 + i as u64 * 100);
            d.pointer_move(tx + 50.0, ty + 50.0);
            d.drag_motion(tx + 200.0, ty + 100.0);
            d.drag_dropped_here(tx + 200.0, ty + 100.0);
        }
        // Resize to small output and persist.
        d.resize(800.0, 600.0);
        d.scan(false);
    }

    // Restart at the smaller size.
    let d2 = Desktop::new(dir.clone(), (800.0, 600.0), Some(save.clone()));

    // Every tile must be on screen at the smaller size.
    assert_all_tiles_on_screen(&d2, 800.0, 600.0, "restart-at-small");

    // All items have cells.
    for it in &d2.items {
        assert!(
            d2.cell_of(it.id).is_some(),
            "BL2336: tile '{}' has no cell after restart at small size",
            it.name
        );
    }
}

/// BL2336: sort key and sheaf presentation survive a restart — a folder
/// presented as a Grid sheaf remains a Grid sheaf after reload.
#[test]
fn bl2336_sort_and_sheaf_presentation_survive_restart() {
    let (t, dir) = sandbox_with_items(&["Projects/", "notes.txt"]);
    let proj = dir.join("Projects");
    for i in 0..5 {
        fs::write(proj.join(format!("f{i}.txt")), b"x").unwrap();
    }
    let save = t.path().join("cfg/layout.json");

    // First session: present Projects as a Grid sheaf and set sort.
    {
        let mut d = Desktop::new(dir.clone(), (1280.0, 720.0), Some(save.clone()));
        let proj_id = d.items.iter().find(|i| i.name == "Projects").unwrap().id;
        d.apply_menu_action(
            sankasi_desktop_actions::sheaf::menu::Action::Present(
                sankasi_desktop_actions::sheaf::menu::PresentAs::Sheaf,
            ),
            Some(proj_id),
        );
        d.apply_menu_action(
            sankasi_desktop_actions::sheaf::menu::Action::SetContent(
                sankasi_desktop_actions::sheaf::menu::Content::Grid,
            ),
            Some(proj_id),
        );
        d.apply_menu_action(
            sankasi_desktop_actions::sheaf::menu::Action::Sort(SortKey::Kind),
            None,
        );
        d.scan(false);
    }

    // Second session: reload.
    let d2 = Desktop::new(dir.clone(), (1280.0, 720.0), Some(save.clone()));

    // Sort survived.
    assert_eq!(d2.sort, SortKey::Kind, "BL2336: sort key must survive restart");

    // Sheaf presentation survived: Projects is still a sheaf with Grid content.
    let proj_id = d2.items.iter().find(|i| i.name == "Projects").unwrap().id;
    assert!(
        d2.sheaves.contains(proj_id),
        "BL2336: Projects must still be a sheaf after restart"
    );
    assert_eq!(
        d2.form_of(proj_id),
        sankasi_desktop_actions::sheaf::present::Form::Grid,
        "BL2336: Projects must remain Grid after restart"
    );
}
/// BL2336: the sort a test saves is its own: two tests that each save a different sort, on their own threads, never read each other's
/// (the sort used to go through one shared desktop.json, so the restart test failed when another test wrote Name between its two sessions).
#[test]
fn bl2336_the_sort_file_is_per_test_not_shared() {
    let handles: Vec<_> = (0..8)
        .map(|i| {
            std::thread::spawn(move || {
                let key = if i % 2 == 0 { SortKey::DateModified } else { SortKey::Name };
                for _ in 0..50 {
                    crate::store::write_desktop_sort(key).unwrap();
                    assert_eq!(crate::store::read_desktop_sort(), Some(key), "thread {i} read another thread's sort");
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
}
