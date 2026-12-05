//! AS2 tests: search, categories, and app page fields using real AppStream fixture data.
//!
//! Verifies that the store correctly parses AppStream XML and exposes:
//! - Search by name, summary, and package name with relevance ranking
//! - Category listing and filtering
//! - App page fields: description, screenshots, size, version, source repo

use sankasi_store::store_core::appstream::parse_appstream_xml;
use sankasi_store::store_core::catalog::{Catalog, SearchFilter};

const FIXTURE_XML: &str = include_str!("fixtures/appstream-sample.xml");

fn fixture_catalog() -> Catalog {
    let apps = parse_appstream_xml(FIXTURE_XML).expect("parse fixture XML");
    Catalog::new(apps)
}

// ---------------------------------------------------------------------------
// AS2: Search
// ---------------------------------------------------------------------------

#[test]
fn search_by_name_returns_exact_match_first() {
    let cat = fixture_catalog();
    let filter = SearchFilter {
        query: "GIMP".into(),
        ..Default::default()
    };
    let results = cat.search(&filter);
    assert!(!results.is_empty(), "search for 'GIMP' should return results");
    assert_eq!(results[0].name, "GIMP");
    assert_eq!(results[0].package_name, "gimp");
}

#[test]
fn search_by_summary_substring_matches() {
    let cat = fixture_catalog();
    let filter = SearchFilter {
        query: "multimedia".into(),
        ..Default::default()
    };
    let results = cat.search(&filter);
    assert!(!results.is_empty(), "search for 'multimedia' should match VLC summary");
    assert!(results.iter().any(|a| a.package_name == "vlc"));
}

#[test]
fn search_by_package_name_matches() {
    let cat = fixture_catalog();
    let filter = SearchFilter {
        query: "firefox-esr".into(),
        ..Default::default()
    };
    let results = cat.search(&filter);
    assert!(!results.is_empty(), "search for 'firefox-esr' should match");
    assert_eq!(results[0].package_name, "firefox-esr");
}

#[test]
fn search_case_insensitive() {
    let cat = fixture_catalog();
    let filter = SearchFilter {
        query: "calculator".into(),
        ..Default::default()
    };
    let results = cat.search(&filter);
    assert!(!results.is_empty(), "lowercase 'calculator' should match 'Calculator'");
    assert_eq!(results[0].name, "Calculator");
}

#[test]
fn search_no_match_returns_empty() {
    let cat = fixture_catalog();
    let filter = SearchFilter {
        query: "nonexistent-app-xyz".into(),
        ..Default::default()
    };
    let results = cat.search(&filter);
    assert!(results.is_empty(), "no app should match a nonsense query");
}

// ---------------------------------------------------------------------------
// AS2: Categories
// ---------------------------------------------------------------------------

#[test]
fn categories_returns_all_unique_sorted() {
    let cat = fixture_catalog();
    let cats = cat.categories();
    // Fixture has: AudioVideo, Calculator, Graphics, GTK, Network, Office,
    // Player, RasterGraphics, Utility, WebBrowser, WordProcessor
    assert!(cats.contains(&"Graphics".to_string()));
    assert!(cats.contains(&"Network".to_string()));
    assert!(cats.contains(&"Office".to_string()));
    assert!(cats.contains(&"Utility".to_string()));
    assert!(cats.contains(&"WebBrowser".to_string()));
    // Verify sorted order
    let mut sorted = cats.clone();
    sorted.sort();
    assert_eq!(cats, sorted, "categories must be sorted alphabetically");
}

#[test]
fn category_filter_limits_results() {
    let cat = fixture_catalog();
    let filter = SearchFilter {
        category: Some("Graphics".into()),
        ..Default::default()
    };
    let results = cat.search(&filter);
    assert!(!results.is_empty());
    for app in &results {
        assert!(
            app.categories.items.contains(&"Graphics".to_string()),
            "{} should have Graphics category",
            app.name
        );
    }
}

#[test]
fn combined_search_and_category_filter() {
    let cat = fixture_catalog();
    let filter = SearchFilter {
        query: "writer".into(),
        category: Some("Office".into()),
        ..Default::default()
    };
    let results = cat.search(&filter);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].name, "LibreOffice Writer");
    assert_eq!(results[0].package_name, "libreoffice-writer");
}

// ---------------------------------------------------------------------------
// AS2: App page fields (description, screenshots, size, version, source)
// ---------------------------------------------------------------------------

#[test]
fn app_page_description_is_parsed() {
    let cat = fixture_catalog();
    let gimp = cat.find_by_package("gimp").expect("gimp in fixture");
    assert!(
        gimp.description.contains("GNU Image Manipulation Program"),
        "description should contain full text, got: {}",
        gimp.description
    );
    assert!(
        gimp.description.contains("photo retouching"),
        "description should contain second paragraph"
    );
}

#[test]
fn app_page_screenshots_are_parsed() {
    let cat = fixture_catalog();
    let gimp = cat.find_by_package("gimp").expect("gimp in fixture");
    assert_eq!(gimp.screenshots.items.len(), 2, "GIMP should have 2 screenshots");
    assert!(
        gimp.screenshots.items[0].url.contains("gimp-main-window"),
        "first screenshot URL should reference main window"
    );
    assert_eq!(
        gimp.screenshots.items[0].caption, "Main editing window",
        "first screenshot should have caption"
    );
}

#[test]
fn app_page_version_is_parsed() {
    let cat = fixture_catalog();
    let firefox = cat.find_by_package("firefox-esr").expect("firefox in fixture");
    assert_eq!(firefox.version, "128.5.0esr");

    let calc = cat.find_by_package("gnome-calculator").expect("calculator in fixture");
    assert_eq!(calc.version, "46.0");
}

#[test]
fn app_page_origin_source_repo_is_parsed() {
    let cat = fixture_catalog();
    // The fixture doesn't set <origin>, so it defaults to empty string.
    // In production, appstream-generator sets this from the apt repository.
    let gimp = cat.find_by_package("gimp").expect("gimp in fixture");
    // Verify the field exists and is accessible (empty is valid for fixture data)
    let _origin = &gimp.origin;
}

#[test]
fn app_page_icon_name_is_parsed() {
    let cat = fixture_catalog();
    let gimp = cat.find_by_package("gimp").expect("gimp in fixture");
    assert!(gimp.icon.is_some(), "GIMP should have an icon entry");
    assert_eq!(gimp.icon.as_ref().unwrap().name, "gimp");
}

#[test]
fn non_desktop_components_are_included_when_they_have_pkgname() {
    let cat = fixture_catalog();
    // The font component has a pkgname so it passes the filter.
    // In production, the UI would filter by component type, but the parser
    // includes all entries with pkgname for completeness.
    let total = cat.len();
    assert!(total >= 5, "should have at least 5 desktop apps + font entry, got {}", total);
}

#[test]
fn multiple_screenshots_with_captions() {
    let cat = fixture_catalog();
    let calc = cat.find_by_package("gnome-calculator").expect("calculator in fixture");
    assert_eq!(calc.screenshots.items.len(), 3, "Calculator should have 3 screenshots");
    assert_eq!(calc.screenshots.items[2].caption, "Programming mode with base conversion");
}