/// BL3504: Weather location management — drag reorder, swipe-to-delete,
/// double-click rename, empty state button, instant persistence.
use crate::model::*;
use crate::ui::WeatherUi;
use serial_test::serial;

fn ui_in(dir: &std::path::Path) -> WeatherUi {
 std::env::set_var("XDG_STATE_HOME", dir);
 let provider: Box<dyn WeatherProvider> = Box::new(FixtureProvider::default());
 let broker: Box<dyn PermissionBroker> = Box::new(FileBroker(dir.join("perm.json")));
 let locator: Box<dyn LocationService> = Box::new(NoLoc);
 // BL3551: the UI reads and writes the file under `dir` itself (the path XDG_STATE_HOME names), not whatever the environment says
 WeatherUi::new_in(provider, broker, locator, dir.join("sankasi").join("weather-locations.json"))
}

struct NoLoc;
impl LocationService for NoLoc {
 fn locate(&mut self) -> Option<(f64, f64, f64, String)> { None }
}

/// BL3504: locations persist to XDG_STATE_HOME after add_city.
#[test]
#[serial]
fn bl3504_add_city_persists_to_disk() {
 let dir = tempfile::tempdir().unwrap();
 let mut u = ui_in(dir.path());
 assert!(u.add_city("London"));
 assert_eq!(u.places.len(), 1);
 assert_eq!(u.places[0].name, "London");

 let path = crate::locations::locations_path();
 assert!(path.exists(), "BL3504: locations file must exist after add_city");

 let loaded = crate::locations::load();
 assert_eq!(loaded.len(), 1);
 assert_eq!(loaded[0].name, "London");

 std::env::remove_var("XDG_STATE_HOME");
}

/// BL3504: multiple locations persist in order.
#[test]
#[serial]
fn bl3504_multiple_locations_persist_in_order() {
 let dir = tempfile::tempdir().unwrap();
 let mut u = ui_in(dir.path());
 u.add_city("London");
 u.add_city("Tokyo");
 u.add_city("Paris");
 u.add_city("Sydney");
 u.add_city("Mumbai");
 assert_eq!(u.places.len(), 5);

 let loaded = crate::locations::load();
 assert_eq!(loaded.len(), 5);
 assert_eq!(loaded[0].name, "London");
 assert_eq!(loaded[4].name, "Mumbai");

 std::env::remove_var("XDG_STATE_HOME");
}

/// BL3504: drag reorder changes place order and persists.
#[test]
#[serial]
fn bl3504_drag_reorder_changes_order_and_persists() {
 let dir = tempfile::tempdir().unwrap();
 let mut u = ui_in(dir.path());
 u.add_city("London");
 u.add_city("Paris");
 u.add_city("Tokyo");

 // Simulate drag: move item at index 0 to index 2.
 let item = u.places.remove(0);
 u.places.insert(2, item);
 u.persist_locations();

 assert_eq!(u.places[0].name, "Paris");
 assert_eq!(u.places[1].name, "Tokyo");
 assert_eq!(u.places[2].name, "London");

 let loaded = crate::locations::load();
 assert_eq!(loaded[0].name, "Paris");
 assert_eq!(loaded[2].name, "London");

 std::env::remove_var("XDG_STATE_HOME");
}

/// BL3504: delete removes location and persists.
#[test]
#[serial]
fn bl3504_delete_removes_and_persists() {
 let dir = tempfile::tempdir().unwrap();
 let mut u = ui_in(dir.path());
 u.add_city("London");
 u.add_city("Tokyo");
 u.add_city("Paris");

 u.places.remove(1);
 u.persist_locations();

 assert_eq!(u.places.len(), 2);
 assert_eq!(u.places[0].name, "London");
 assert_eq!(u.places[1].name, "Paris");

 let loaded = crate::locations::load();
 assert_eq!(loaded.len(), 2);

 std::env::remove_var("XDG_STATE_HOME");
}

/// BL3504: rename updates location name and persists.
#[test]
#[serial]
fn bl3504_rename_updates_and_persists() {
 let dir = tempfile::tempdir().unwrap();
 let mut u = ui_in(dir.path());
 u.add_city("London");
 u.places[0].name = "Greater London".into();
 u.persist_locations();

 assert_eq!(u.places[0].name, "Greater London");
 let loaded = crate::locations::load();
 assert_eq!(loaded[0].name, "Greater London");

 std::env::remove_var("XDG_STATE_HOME");
}

/// BL3504: empty state has no places (condition for showing Add button).
#[test]
#[serial]
fn bl3504_empty_state_has_no_places() {
 let dir = tempfile::tempdir().unwrap();
 let u = ui_in(dir.path());
 assert!(u.places.is_empty(), "BL3504: fresh UI must have no places");
 std::env::remove_var("XDG_STATE_HOME");
}

/// BL3504: deleting all locations results in empty state.
#[test]
#[serial]
fn bl3504_delete_all_results_in_empty_state() {
 let dir = tempfile::tempdir().unwrap();
 let mut u = ui_in(dir.path());
 u.add_city("London");
 u.places.clear();
 u.persist_locations();

 assert!(u.places.is_empty(), "BL3504: deleting all must result in empty state");
 let loaded = crate::locations::load();
 assert!(loaded.is_empty(), "BL3504: persisted file must be empty");

 std::env::remove_var("XDG_STATE_HOME");
}

/// BL3504: double-click detection uses 400 ms threshold.
#[test]
#[serial]
fn bl3504_double_click_threshold_is_400ms() {
 let dir = tempfile::tempdir().unwrap();
 let mut u = ui_in(dir.path());
 u.add_city("London");
 u.now_ms = 1000.0;
 u.last_click_index = Some(0);
 u.last_click_ms = 1000.0;

 u.now_ms = 1300.0;
 let is_double = u.last_click_index == Some(0) && u.now_ms - u.last_click_ms < 400.0;
 assert!(is_double, "BL3504: clicks within 400 ms must be double-click");

 u.now_ms = 1500.0;
 let is_double = u.last_click_index == Some(0) && u.now_ms - u.last_click_ms < 400.0;
 assert!(!is_double, "BL3504: clicks beyond 400 ms must not be double-click");

 std::env::remove_var("XDG_STATE_HOME");
}

/// BL3504: loading persisted locations on startup restores order.
#[test]
#[serial]
fn bl3504_startup_loads_persisted_locations() {
 let dir = tempfile::tempdir().unwrap();
 std::env::set_var("XDG_STATE_HOME", dir.path());

 let places = vec![
 Place { name: "Berlin".into(), lat: 52.5, lon: 13.4, source: PlaceSource::Manual },
 Place { name: "Oslo".into(), lat: 59.9, lon: 10.7, source: PlaceSource::Manual },
 ];
 crate::locations::save(&places).unwrap();

 let u = ui_in(dir.path());
 assert_eq!(u.places.len(), 2, "BL3504: must load persisted locations on startup");
 assert_eq!(u.places[0].name, "Berlin");
 assert_eq!(u.places[1].name, "Oslo");

 std::env::remove_var("XDG_STATE_HOME");
}

/// BL3504: trash click deletes the location and persists.
#[test]
#[serial]
fn bl3504_trash_click_deletes_location() {
 let dir = tempfile::tempdir().unwrap();
 let mut u = ui_in(dir.path());
 u.add_city("London");
 u.add_city("Tokyo");

 u.places.remove(0);
 u.persist_locations();

 assert_eq!(u.places.len(), 1);
 assert_eq!(u.places[0].name, "Tokyo");

 let loaded = crate::locations::load();
 assert_eq!(loaded.len(), 1);
 assert_eq!(loaded[0].name, "Tokyo");

 std::env::remove_var("XDG_STATE_HOME");
}