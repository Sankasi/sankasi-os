//! Actual sidebar clicks filter a parsed AppStream catalogue, including painted row edges.
//! BL5597: the sidebar is the v3 one (Discover, Create, Work, Play, Installed, Updates); Create, Work and Play open their category pages
//! (Graphics, Office, Games) and Discover goes back to the curated home. The legacy category list is gone.
use sankasi_store::{
    browse_model::{v3_nav_rows, V3Nav},
    state::{ClickAction, StoreState},
    store_core::{appstream::parse_appstream_xml, catalog::Catalog},
};

fn state() -> StoreState {
    let mut apps = parse_appstream_xml(include_str!("fixtures/appstream-sample.xml")).unwrap();
    apps.extend(parse_appstream_xml(include_str!("fixtures/bl424-categories.xml")).unwrap());
    let mut state = StoreState::new_for_test();
    state.catalog = Catalog::new(apps);
    assert_eq!(state.browse_apps().len(), 14);
    state
}

fn rect(n: V3Nav) -> (i32, i32, i32, i32) {
    v3_nav_rows().iter().find(|(k, _)| *k == n).unwrap().1
}

#[test]
fn bl1133_sidebar_clicks_filter_counts_and_membership_at_every_row_edge() {
    for window_width in [1000, 1920] {
        // the first, a middle and the last painted row of each capsule
        for edge in ["top", "middle", "bottom"] {
            let mut s = state();
            for (nav, category, expected) in [
                (V3Nav::Work, "Office", vec!["libreoffice-writer", "multi-purpose", "planner"]),
                (V3Nav::Create, "Graphics", vec!["gimp"]),
                (V3Nav::Play, "Games", vec!["gnome-nibbles"]),
            ] {
                let (x, y, w, h) = rect(nav);
                let cy = match edge {
                    "top" => y,
                    "middle" => y + h / 2,
                    _ => y + h - 1,
                };
                s.browse_page = 7;
                assert_eq!(s.handle_click(x + w / 2, cy, window_width), ClickAction::Redraw, "{nav:?} {edge}");
                let mut packages: Vec<_> = s.browse_apps().iter().map(|app| app.package_name.as_str()).collect();
                packages.sort_unstable();
                assert_eq!(packages, expected, "{category}: category membership must match AppStream ({edge})");
                assert_eq!(s.selected_category.as_deref(), Some(category));
                assert_eq!(s.browse_page, 0, "category selection resets pagination");
                assert!(!s.discover_all);
                let count = s.browse_categories().iter().find(|(n, _)| n == category).map(|c| c.1);
                assert_eq!(count, Some(expected.len()), "the category count matches results");
            }
            let (x, y, w, h) = rect(V3Nav::Discover);
            assert_eq!(s.handle_click(x + w / 2, y + h / 2, window_width), ClickAction::Redraw);
            assert!(s.selected_category.is_none());
            assert!(!s.discover_all, "Discover restores the curated home");
            assert_eq!(s.browse_apps().len(), 14, "Discover restores the unfiltered catalogue");
        }
    }
}

#[test]
fn bl1133_sidebar_margins_and_gaps_do_not_change_the_filter() {
    let mut s = state();
    let (x, y, w, h) = rect(V3Nav::Work);
    s.handle_click(x + w / 2, y + h / 2, 1200);
    assert_eq!(s.selected_category.as_deref(), Some("Office"));
    // the painted rows are 36 px capsules on an 8 px gutter at 12 px side margins: the unpainted places are left and right of the capsule,
    // the gutter below it and above the first row
    let first = rect(V3Nav::Discover);
    for (cx, cy) in [(x - 1, y + h / 2), (x + w, y + h / 2), (x + w / 2, y + h), (x + w / 2, first.1 - 1)] {
        assert_eq!(s.handle_click(cx, cy, 1200), ClickAction::None, "unpainted sidebar place ({cx}, {cy}) must not change the filter");
        assert_eq!(s.selected_category.as_deref(), Some("Office"));
        assert_eq!(s.browse_apps().len(), 3);
    }
}
