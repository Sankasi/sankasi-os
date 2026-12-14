//! BL3436: the launcher's tree for AT-SPI: roles, names, bounds from the drawn geometry, the Recent group, focus, and what a press launches.
use super::*;
use sankasi_a11y::{atspi_role_of, Node};
use sankasi_toolkit::focus::Role;

fn apps(n: usize) -> Vec<AppEntry> {
    (0..n).map(|i| AppEntry { app_id: format!("app{i}"), name: format!("App{i:02}"), generic_name: None, icon_png: None, instance_count: 0, update_count: 0 }).collect()
}

fn uses(recent: usize) -> std::collections::HashMap<String, u64> {
    (0..recent).map(|i| (format!("app{i}"), 1000 - i as u64)).collect()
}

#[test]
fn the_tree_has_the_search_field_the_chips_the_recent_group_and_every_tile_where_it_is_drawn() {
    let (a, u) = (apps(12), uses(5));
    let t = a11y::tree(&a, "", &u, (360, 400), 0, FocusRegion::Results, CategoryFilter::All);
    let by = |k: &str| t.nodes.iter().find(|n| n.key == k).unwrap_or_else(|| panic!("no node {k}"));
    assert_eq!((by("search").role, by("search").name.as_str()), (Role::TextField, "Search apps"));
    assert_eq!(atspi_role_of(by("search").role), 79, "ENTRY");
    for c in a11y::CATEGORIES {
        assert_eq!(by(&a11y::chip_key(c)).role, Role::Tab);
    }
    assert!(by("chip:All").selected, "the active category is selected");
    // the recent group holds the first five tiles, the other seven follow as plain list items
    assert_eq!(by("recent").role, Role::Group);
    assert_eq!(by("recent").name, "Recent");
    let kids: Vec<&Node> = t.nodes.iter().filter(|n| n.parent.as_deref() == Some("recent")).collect();
    assert_eq!(kids.len(), 5);
    assert!(kids.iter().all(|n| n.role == Role::ListItem));
    // only the tiles the frame has room for are on screen (the card is 400 px tall): 5 recent and 4 more, of 12
    assert_eq!(t.nodes.iter().filter(|n| n.role == Role::ListItem).count(), 9);
    // the bounds are the tile's: the same origin the frame is drawn at
    let g = grid_geom(360, 400, "", 6, 5);
    let (x, y) = tile_origin(g.card_x, g.pad, g.grid_y, g.cols, g.tile, 5, 12, 6, g.cols * g.tile);
    let n = by("app:app6");
    assert_eq!((n.bounds.x as i32, n.bounds.y as i32, n.bounds.w as u32), (x, y, g.tile));
    // the selected tile has the keyboard focus while the results have it, and the position is "1 of 12"
    assert!(by("app:app0").focused && by("app:app0").selected);
    assert_eq!(t.meta["app:app0"].position, Some((1, 12)));
    // with the focus on the chips it is the active chip, not the tile
    let t2 = a11y::tree(&a, "", &u, (360, 400), 0, FocusRegion::Categories, CategoryFilter::Apps);
    assert!(t2.nodes.iter().find(|n| n.key == "chip:Apps").unwrap().focused);
    assert!(!t2.nodes.iter().find(|n| n.key == "app:app0").unwrap().focused);
}

#[test]
fn searching_removes_the_recent_group_and_the_field_carries_the_text() {
    let (a, u) = (apps(12), uses(5));
    let t = a11y::tree(&a, "app0", &u, (360, 400), 0, FocusRegion::Results, CategoryFilter::All);
    assert!(t.nodes.iter().all(|n| n.key != "recent"));
    let s = t.nodes.iter().find(|n| n.key == "search").unwrap();
    assert_eq!(s.text.as_ref().unwrap().text, "app0");
    assert_eq!(s.text.as_ref().unwrap().caret, 4);
}

#[test]
fn a_press_on_a_tile_launches_it_a_press_on_a_chip_sets_the_category_and_a_focus_request_selects() {
    let (a, u) = (apps(12), uses(5));
    match a11y::act_for("app:app7", &a, "", &u, true) {
        Some(a11y::Act::Launch(id)) => assert_eq!(id, "app7"),
        _ => panic!("a press launches"),
    }
    match a11y::act_for("app:app7", &a, "", &u, false) {
        Some(a11y::Act::Select(i)) => assert_eq!(i, 7, "7th in the order shown"),
        _ => panic!("a focus request selects"),
    }
    assert!(matches!(a11y::act_for("chip:Files", &a, "", &u, true), Some(a11y::Act::Category(CategoryFilter::Files))));
    assert!(a11y::act_for("app:missing", &a, "", &u, true).is_none());
}

/// The app half of the headless test: the launcher's real tree on the accessibility bus (run by the driver below, not on its own).
#[test]
#[ignore]
fn serve_atspi_for_the_headless_test() {
    let (a, u) = (apps(12), uses(5));
    sankasi_a11y::testing::serve("sankasi-launcher", &a11y::tree(&a, "", &u, (360, 400), 0, FocusRegion::Results, CategoryFilter::All), 40);
}

/// BL3436: a screen reader (python3-gi Atspi, a private accessibility bus) finds the launcher, reads its field, chips, Recent group and
/// tiles, and a press on a tile reaches the launcher as the request that launches it.
#[test]
fn bl3436_a_screen_reader_reads_the_launcher_on_a_private_accessibility_bus_and_presses_a_tile() {
    use sankasi_a11y::testing::{run_headless, Outcome};
    let exe = std::env::current_exe().unwrap();
    let args = ["--ignored", "--exact", "bl3436_a11y_tests::serve_atspi_for_the_headless_test", "--nocapture"];
    let expect = [("entry", "Search apps"), ("page tab", "Apps"), ("page tab", "Calculator"), ("list item", "App00"), ("list item", "App08")];
    match run_headless("sankasi-launcher", &exe, &args, &expect, Some(("App03", "Activate app:app3"))) {
        Outcome::Skipped(why) => eprintln!("SKIP: {why}"),
        Outcome::Passed(text) => eprintln!("{text}"),
        Outcome::Failed(text) => panic!("AT-SPI session failed:\n{text}"),
    }
}
