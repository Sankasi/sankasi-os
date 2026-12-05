//! Actual sidebar clicks filter a parsed AppStream catalogue, including painted row edges.
use sankasi_store::{
    browse_model::{CAT_PITCH, CAT_Y},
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

#[test]
fn bl1133_sidebar_clicks_filter_counts_and_membership_at_every_row_edge() {
    for window_width in [1000, 1920] {
        for offset in [-3, 9, 20] {
            let mut s = state();
            for (category, expected) in [
                (
                    "Office",
                    vec!["libreoffice-writer", "multi-purpose", "planner"],
                ),
                ("Graphics", vec!["gimp"]),
                ("Internet", vec!["firefox-esr", "multi-purpose"]),
                ("Development", vec!["gnome-builder", "legacy-ide"]),
                ("Utilities", vec!["gnome-calculator"]),
                ("Games", vec!["gnome-nibbles"]),
            ] {
                let cats = s.browse_categories();
                let row = cats.iter().position(|(name, _)| name == category).unwrap() + 1;
                s.browse_page = 7;
                let y = CAT_Y + row as i32 * CAT_PITCH + offset;
                assert_eq!(s.handle_click(100, y, window_width), ClickAction::Redraw);
                let mut packages: Vec<_> = s
                    .browse_apps()
                    .iter()
                    .map(|app| app.package_name.as_str())
                    .collect();
                packages.sort_unstable();
                assert_eq!(
                    packages.len(),
                    expected.len(),
                    "{category}: painted row offset {offset} must select the right filtered count"
                );
                assert_eq!(
                    packages, expected,
                    "{category}: category membership must match AppStream"
                );
                assert_eq!(s.selected_category.as_deref(), Some(category));
                assert_eq!(s.browse_page, 0, "category selection resets pagination");
                assert!(!s.discover_all);
                assert_eq!(
                    cats[row - 1].1,
                    expected.len(),
                    "sidebar count matches results"
                );
            }
            assert_eq!(
                s.handle_click(100, CAT_Y + offset, window_width),
                ClickAction::Redraw
            );
            assert!(s.selected_category.is_none());
            assert!(s.discover_all);
            assert_eq!(
                s.browse_apps().len(),
                14,
                "All apps restores the unfiltered catalogue"
            );
        }
    }
}

#[test]
fn bl1133_sidebar_margins_and_gaps_do_not_change_the_filter() {
    let mut s = state();
    let row = s
        .browse_categories()
        .iter()
        .position(|(name, _)| name == "Office")
        .unwrap()
        + 1;
    let y = CAT_Y + row as i32 * CAT_PITCH;
    s.handle_click(100, y, 1200);
    // the painted row is `category_rect(row)`: 28 px tall on a 28 px pitch, so the rows touch and there is no gap between them (the
    // old 22 px pitch had one, which is where `y + 21` used to fall): the unpainted places are left and right of the row, above the
    // first row, and below the last one
    let (rx, ry, rw, rh) = sankasi_store::browse_model::category_rect(row);
    assert_eq!(CAT_PITCH, rh, "rows touch: no gap between category rows");
    let last = sankasi_store::browse_model::category_rect(s.browse_categories().len());
    for (x, y) in [(rx - 1, y), (rx + rw, y), (100, ry - 1 - row as i32 * CAT_PITCH), (100, last.1 + last.3 + 1)] {
        assert_eq!(
            s.handle_click(x, y, 1200),
            ClickAction::None,
            "unpainted category margin/gap ({x}, {y}) must not change the filter"
        );
        assert_eq!(s.selected_category.as_deref(), Some("Office"));
        assert_eq!(s.browse_apps().len(), 3);
    }
}
