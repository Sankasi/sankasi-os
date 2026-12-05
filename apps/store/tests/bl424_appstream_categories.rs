//! Parse actual AppStream XML through the same catalogue used by Store views.
use sankasi_store::{
    state::StoreState,
    store_core::{appstream::parse_appstream_xml, catalog::Catalog},
};

fn catalog() -> Catalog {
    let mut apps = parse_appstream_xml(include_str!("fixtures/appstream-sample.xml")).unwrap();
    apps.extend(parse_appstream_xml(include_str!("fixtures/bl424-categories.xml")).unwrap());
    Catalog::new(apps)
}

#[test]
fn bl424_declared_main_categories_disambiguate_shared_subcategories() {
    let cat = catalog();
    for (group, expected) in [
        ("Audio & Video", vec!["vlc"]),
        ("Development", vec!["gnome-builder", "legacy-ide"]),
        ("Education", vec!["solfege"]),
        ("Games", vec!["gnome-nibbles"]),
        ("Graphics", vec!["gimp"]),
        ("Internet", vec!["firefox-esr", "multi-purpose"]),
        (
            "Office",
            vec!["libreoffice-writer", "multi-purpose", "planner"],
        ),
        ("System", vec!["virt-manager"]),
        ("Utilities", vec!["gnome-calculator"]),
    ] {
        let mut packages: Vec<_> = cat
            .in_display_category(group)
            .iter()
            .map(|a| a.package_name.as_str())
            .collect();
        packages.sort_unstable();
        assert_eq!(packages, expected, "wrong AppStream membership in {group}");
    }
}

#[test]
fn bl424_display_counts_match_filtered_apps_without_duplicate_subcategory_counts() {
    let mut state = StoreState::new_for_test();
    state.catalog = catalog();
    assert_eq!(
        state.browse_categories(),
        vec![
            ("Audio & Video".into(), 1),
            ("Development".into(), 2),
            ("Education".into(), 1),
            ("Games".into(), 1),
            ("Graphics".into(), 1),
            ("Internet".into(), 2),
            ("Office".into(), 3),
            ("System".into(), 1),
            ("Utilities".into(), 1),
        ]
    );
    for (name, count) in state.browse_categories() {
        state.selected_category = Some(name.clone());
        assert_eq!(
            state.browse_apps().len(),
            count,
            "{name} count must match what selecting it shows"
        );
    }
}

#[test]
fn bl424_featured_row_uses_curated_order_and_only_available_catalogue_entries() {
    let cat = catalog();
    let featured: Vec<_> = cat
        .featured_apps()
        .iter()
        .map(|a| a.package_name.as_str())
        .collect();
    assert_eq!(featured, ["firefox-esr", "gimp", "vlc"]);
    let empty = Catalog::new(Vec::new());
    assert!(empty.featured_apps().is_empty());
    assert!(empty.freedesktop_category_counts().is_empty());
}
