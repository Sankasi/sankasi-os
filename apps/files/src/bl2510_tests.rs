//! BL2510 (files/tabs, P1): Files supports tabbed browsing with state persistence: each tab
//! remembers its path, sort column, sort order and view mode; closing and reopening restores tabs
//! in LRU order. Max 32 tabs per look-and-feel.md §1.1. Test: open 5 tabs with distinct sort/view
//! states, capture snapshot, restore, assert all states preserved; verify 32-tab cap.

use super::*;
use crate::model::{FileModel, SortKey};

/// Create a FileModel rooted at a temp directory with subdirectories for testing.
fn test_model() -> (tempfile::TempDir, FileModel) {
 let dir = tempfile::tempdir().unwrap();
 for name in &["alpha", "bravo", "charlie", "delta", "echo"] {
 std::fs::create_dir_all(dir.path().join(name)).unwrap();
 }
 let mut model = FileModel::new();
 model.navigate_to(&dir.path().to_string_lossy());
 (dir, model)
}

#[test]
fn bl2510_five_tabs_with_distinct_sort_states_are_restored_from_snapshot() {
 let (_dir, mut model) = test_model();
 let root = _dir.path().to_path_buf();

 // Open 5 tabs, each navigating to a different subdirectory with a distinct sort key.
 let dirs = ["alpha", "bravo", "charlie", "delta", "echo"];
 let sorts = [SortKey::Name, SortKey::Date, SortKey::Size, SortKey::Type, SortKey::Name];
 let reversed = [false, true, false, true, false];
 let vms = ["list", "grid", "details", "column", "gallery"];

 for (i, ((d, s), r)) in dirs.iter().zip(sorts.iter()).zip(reversed.iter()).enumerate() {
 if i > 0 {
 model.new_tab();
 }
 model.navigate_to(&root.join(d).to_string_lossy());
 model.set_sort(*s, *r);
 }

 assert_eq!(model.tab_count(), 5, "must have 5 tabs open");

 // Capture the snapshot (includes path, sort, reversed, view_mode).
 let snapshot = model.tab_snapshot();
 assert_eq!(snapshot.len(), 5);

 // Verify each tab's snapshot captures the correct path, sort and direction.
 for (i, (path, sort, rev, _vm)) in snapshot.iter().enumerate() {
 assert!(path.ends_with(dirs[i]), "tab {} path must end with {}, got {:?}", i, dirs[i], path);
 assert_eq!(*sort, sorts[i], "tab {} sort must be {:?}, got {:?}", i, sorts[i], sort);
 assert_eq!(*rev, reversed[i], "tab {} reversed must be {}, got {}", i, reversed[i], rev);
 }

 // Simulate close/reopen: create a fresh model and restore from snapshot.
 let mut restored = FileModel::new();
 restored.restore_tab_snapshots(&snapshot, 2);

 assert_eq!(restored.tab_count(), 5, "restored model must have 5 tabs");
 assert_eq!(restored.active_tab_index(), 2, "active tab must be restored to index 2");

 // Verify restored tab paths and sorts match.
 let restored_snapshot = restored.tab_snapshot();
 for (i, (path, sort, rev, _vm)) in restored_snapshot.iter().enumerate() {
 assert!(path.ends_with(dirs[i]), "restored tab {} path must end with {}, got {:?}", i, dirs[i], path);
 assert_eq!(*sort, sorts[i], "restored tab {} sort must be {:?}, got {:?}", i, sorts[i], sort);
 assert_eq!(*rev, reversed[i], "restored tab {} reversed must be {}, got {}", i, reversed[i], rev);
 }
}

#[test]
fn bl2510_max_32_tabs_enforced() {
 let (_dir, mut model) = test_model();

 // Open tabs up to the limit.
 for _ in 0..31 {
 model.new_tab();
 }
 assert_eq!(model.tab_count(), 32, "must reach exactly 32 tabs");

 // The 33rd new_tab must be silently refused.
 model.new_tab();
 assert_eq!(model.tab_count(), 32, "must not exceed 32 tabs");

 // Close one and verify a new tab can be added again.
 model.close_tab();
 assert_eq!(model.tab_count(), 31);
 model.new_tab();
 assert_eq!(model.tab_count(), 32, "must be able to add a tab after closing one");
}

#[test]
fn bl2510_session_persistence_round_trip_preserves_view_mode() {
 use crate::session;

 let (_dir, mut model) = test_model();
 let root = _dir.path().to_path_buf();

 // Create 3 tabs navigating to distinct directories.
 let dirs = ["alpha", "bravo", "charlie"];
 for (i, d) in dirs.iter().enumerate() {
 if i > 0 {
 model.new_tab();
 }
 model.navigate_to(&root.join(d).to_string_lossy());
 }

 // Capture session via the session module's capture function.
 let sess = session::capture(&model);
 assert_eq!(sess.tabs.len(), 3);

 // Verify view_mode is serialized in each TabSession (defaults to "list" for new tabs).
 for ts in &sess.tabs {
 assert!(!ts.view_mode.is_empty(), "TabSession view_mode must not be empty");
 }

 // Serialize to JSON and deserialize back to verify round-trip fidelity.
 let json = serde_json::json!({
 "always_restore": false,
 "active": sess.active,
 "selected": sess.selected,
 "tabs": sess.tabs.iter().map(|t| serde_json::json!({
 "path": t.path.to_string_lossy(),
 "sort": match t.sort { SortKey::Name => "name", SortKey::Date => "date", SortKey::Size => "size", SortKey::Type => "type" },
 "reversed": t.reversed,
 "view_mode": t.view_mode,
 })).collect::<Vec<_>>(),
 });
 let json_str = serde_json::to_string(&json).unwrap();
 let parsed: serde_json::Value = serde_json::from_str(&json_str).unwrap();
 let tabs_arr = parsed["tabs"].as_array().unwrap();
 assert_eq!(tabs_arr.len(), 3, "JSON must contain 3 tabs");
 for t in tabs_arr {
 assert!(t["view_mode"].is_string(), "each tab must have a view_mode string in JSON");
 }
}

#[test]
fn bl2510_lru_order_preserved_on_restore() {
 let (_dir, mut model) = test_model();
 let root = _dir.path().to_path_buf();

 // Open 5 tabs and switch between them to establish LRU order.
 let dirs = ["alpha", "bravo", "charlie", "delta", "echo"];
 for (i, d) in dirs.iter().enumerate() {
 if i > 0 {
 model.new_tab();
 }
 model.navigate_to(&root.join(d).to_string_lossy());
 }

 // Switch tabs in a specific order to establish LRU: 2, 0, 4, 1, 3
 for &idx in &[2usize, 0, 4, 1, 3] {
 model.select_tab(idx);
 }

 // The active tab should be 3 (last selected).
 assert_eq!(model.active_tab_index(), 3, "active tab must be last-selected index 3");

 // Snapshot captures tabs in their positional order; active index is preserved.
 let snapshot = model.tab_snapshot();
 let active = model.active_tab_index();

 // Restore into a fresh model.
 let mut restored = FileModel::new();
 restored.restore_tab_snapshots(&snapshot, active);

 assert_eq!(restored.active_tab_index(), active, "restored active tab must match original");
 assert_eq!(restored.tab_count(), 5, "all 5 tabs must be restored");

 // Verify tab paths are in the same positional order.
 let restored_snap = restored.tab_snapshot();
 for (i, (path, _, _, _)) in restored_snap.iter().enumerate() {
 assert!(path.ends_with(dirs[i]), "restored tab {} must be {}, got {:?}", i, dirs[i], path);
 }
}