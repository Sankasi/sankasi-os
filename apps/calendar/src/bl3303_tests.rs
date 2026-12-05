//! BL3303: Calendar screen-reader names — month view grid cells expose
//! role="gridcell" with aria-label "<day name>, <month> <date>, <event count> events";
//! event editor fields have aria-required for title and time; save button
//! announces "Save event" not just "Save".

use crate::ui::*;
use chrono::{NaiveDate};
use sankasi_toolkit::focus::Role;
use sankasi_calendar::{Event, Store};

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 3, d).unwrap()
}

fn ui() -> CalendarUi {
    CalendarUi::new(Store::new(), day(14), chrono::NaiveTime::from_hms_opt(10, 30, 0).unwrap())
}

fn ui_with_events(events: &[(&str, u32)]) -> CalendarUi {
    let mut u = ui();
    for (title, d) in events {
        let start = day(*d).and_hms_opt(9, 0, 0).unwrap();
        let end = day(*d).and_hms_opt(10, 0, 0).unwrap();
        let e = Event::new(title, start, end);
        u.store.add(e).unwrap();
    }
    u
}

/// BL3303: a11y_tree method exists and returns a Tree.
#[test]
fn bl3303_a11y_tree_method_exists() {
    let u = ui();
    let tree = u.a11y_tree();
    assert!(!tree.nodes.is_empty(), "BL3303: a11y tree must have nodes");
}

/// BL3303: month view grid cells use Role::GridCell.
#[test]
fn bl3303_grid_cells_use_gridcell_role() {
    let u = ui();
    let tree = u.a11y_tree();
    let gridcells: Vec<_> = tree.nodes.iter().filter(|n| n.role == Role::GridCell).collect();
    assert_eq!(gridcells.len(), 42, "BL3303: month view must have 42 gridcell nodes (6×7)");
}

/// BL3303: grid cell label includes day name, month, and date.
#[test]
fn bl3303_grid_cell_label_contains_day_name_and_date() {
    let u = ui();
    let tree = u.a11y_tree();
    // March 14, 2026 is a Saturday.
    let cell = tree.nodes.iter()
        .find(|n| n.key == "day:2026-03-14")
        .expect("BL3303: must have gridcell for selected date");
    assert!(cell.name.contains("Saturday"), "BL3303: label must contain day name, got: {}", cell.name);
    assert!(cell.name.contains("March"), "BL3303: label must contain month name, got: {}", cell.name);
    assert!(cell.name.contains("14"), "BL3303: label must contain date, got: {}", cell.name);
}

/// BL3303: grid cell with 0 events omits event count from label.
#[test]
fn bl3303_grid_cell_zero_events_omits_count() {
    let u = ui();
    let tree = u.a11y_tree();
    let cell = tree.nodes.iter()
        .find(|n| n.key == "day:2026-03-14")
        .expect("BL3303: must have gridcell for selected date");
    assert!(!cell.name.contains("event"), "BL3303: zero-event cell must omit event count, got: {}", cell.name);
}

/// BL3303: grid cell with 1 event says "1 event" (singular).
#[test]
fn bl3303_grid_cell_one_event_singular() {
    let u = ui_with_events(&[("Meeting", 14)]);
    let tree = u.a11y_tree();
    let cell = tree.nodes.iter()
        .find(|n| n.key == "day:2026-03-14")
        .expect("BL3303: must have gridcell for date with event");
    assert!(cell.name.contains("1 event"), "BL3303: single event must say '1 event', got: {}", cell.name);
    assert!(!cell.name.contains("1 events"), "BL3303: must not say '1 events' (plural), got: {}", cell.name);
}

/// BL3303: grid cell with 3 events says "3 events" (plural).
#[test]
fn bl3303_grid_cell_three_events_plural() {
    let u = ui_with_events(&[("A", 14), ("B", 14), ("C", 14)]);
    let tree = u.a11y_tree();
    let cell = tree.nodes.iter()
        .find(|n| n.key == "day:2026-03-14")
        .expect("BL3303: must have gridcell for date with events");
    assert!(cell.name.contains("3 events"), "BL3303: three events must say '3 events', got: {}", cell.name);
}

/// BL3303: selected date grid cell has focused=true.
#[test]
fn bl3303_selected_date_is_focused() {
    let u = ui();
    let tree = u.a11y_tree();
    let cell = tree.nodes.iter()
        .find(|n| n.key == "day:2026-03-14")
        .expect("BL3303: must have gridcell for selected date");
    assert!(cell.focused, "BL3303: selected date must be focused in a11y tree");
}

/// BL3303: non-selected date grid cell has focused=false.
#[test]
fn bl3303_non_selected_date_not_focused() {
    let u = ui();
    let tree = u.a11y_tree();
    let cell = tree.nodes.iter()
        .find(|n| n.key == "day:2026-03-15")
        .expect("BL3303: must have gridcell for non-selected date");
    assert!(!cell.focused, "BL3303: non-selected date must not be focused");
}

/// BL3303: event editor title field has "required" in its name.
#[test]
fn bl3303_editor_title_field_has_required() {
    let mut u = ui();
    u.new_event(day(14), 9);
    let tree = u.a11y_tree();
    let title = tree.nodes.iter()
        .find(|n| n.key == "ed:title")
        .expect("BL3303: must have title field node when editor is open");
    assert!(title.name.to_lowercase().contains("required"), "BL3303: title field must indicate required, got: {}", title.name);
    assert_eq!(title.role, Role::TextField);
}

/// BL3303: event editor start time field has "required" in its name.
#[test]
fn bl3303_editor_start_field_has_required() {
    let mut u = ui();
    u.new_event(day(14), 9);
    let tree = u.a11y_tree();
    let start = tree.nodes.iter()
        .find(|n| n.key == "ed:start")
        .expect("BL3303: must have start field node when editor is open");
    assert!(start.name.to_lowercase().contains("required"), "BL3303: start field must indicate required, got: {}", start.name);
    assert_eq!(start.role, Role::TextField);
}

/// BL3303: event editor end time field has "required" in its name.
#[test]
fn bl3303_editor_end_field_has_required() {
    let mut u = ui();
    u.new_event(day(14), 9);
    let tree = u.a11y_tree();
    let end = tree.nodes.iter()
        .find(|n| n.key == "ed:end")
        .expect("BL3303: must have end field node when editor is open");
    assert!(end.name.to_lowercase().contains("required"), "BL3303: end field must indicate required, got: {}", end.name);
    assert_eq!(end.role, Role::TextField);
}

/// BL3303: save button announces "Save event" not just "Save".
#[test]
fn bl3303_save_button_says_save_event() {
    let mut u = ui();
    u.new_event(day(14), 9);
    let tree = u.a11y_tree();
    let save = tree.nodes.iter()
        .find(|n| n.key == "ed:save")
        .expect("BL3303: must have save button node when editor is open");
    assert_eq!(save.name, "Save event", "BL3303: save button must announce 'Save event', got: {}", save.name);
    assert_eq!(save.role, Role::Button);
}

/// BL3303: editor fields are absent when editor is closed.
#[test]
fn bl3303_no_editor_nodes_when_closed() {
    let u = ui();
    let tree = u.a11y_tree();
    assert!(tree.nodes.iter().all(|n| n.key != "ed:title"), "BL3303: no title field when editor closed");
    assert!(tree.nodes.iter().all(|n| n.key != "ed:save"), "BL3303: no save button when editor closed");
}

/// BL3303: all grid cells have parent set to app root.
#[test]
fn bl3303_grid_cells_have_app_parent() {
    let u = ui();
    let tree = u.a11y_tree();
    for node in &tree.nodes {
        if node.role == Role::GridCell {
            assert_eq!(node.parent.as_deref(), Some("app"), "BL3303: gridcell {} must have parent 'app'", node.key);
        }
    }
}

/// BL3303: Role::GridCell maps to AT-SPI GRID_CELL constant.
#[test]
fn bl3303_gridcell_atspi_role_mapping() {
    assert_eq!(
        sankasi_a11y::atspi_role_of(Role::GridCell),
        sankasi_a11y::atspi_role::GRID_CELL,
        "BL3303: Role::GridCell must map to atspi_role::GRID_CELL"
    );
}

/// BL3303: Role::GridCell role name is "gridcell".
#[test]
fn bl3303_gridcell_role_name() {
    assert_eq!(
        sankasi_a11y::role_name(Role::GridCell),
        "gridcell",
        "BL3303: Role::GridCell name must be 'gridcell'"
    );
}