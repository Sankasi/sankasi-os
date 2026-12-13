//! Exercise the exact result rows consumed by Store's painter and keyboard activation.
use sankasi_store::dbus::package_search::{PackageSearchCache, PkgEntry};
use sankasi_store::state::StoreState;
use sankasi_store::store_core::{AppInfo, Catalog};
use std::time::{Duration, Instant};

fn app(name: &str, package: &str, summary: &str) -> AppInfo {
    serde_json::from_value(serde_json::json!({
        "id": format!("{package}.{name}.desktop"), "name": name, "pkgname": package,
        "summary": summary, "categories": {"category": ["Graphics"]}, "origin": "debian-stable-main"
    }))
    .unwrap()
}

fn state(query: &str, apps: Vec<AppInfo>, raw: Vec<PkgEntry>) -> StoreState {
    let mut state = StoreState::new_for_test();
    state.catalog = Catalog::new(apps);
    state.package_search_cache = PackageSearchCache::with_builder(|| Ok(Default::default()));
    let deadline = Instant::now() + Duration::from_secs(3);
    while !state.package_search_cache.is_ready() {
        assert!(Instant::now() < deadline, "mock package cache must publish");
        std::thread::yield_now();
    }
    state.search_query = query.into();
    *state.live_search_memo.borrow_mut() = Some((query.trim().into(), raw));
    state
}

fn ranked_fixture() -> Vec<AppInfo> {
    vec![
        app("A Gallery", "gallery", "Tools for paint projects"),
        app("Piant", "piant-app", "Drawing"),
        app("Z Toolbox", "extra-paint-tools", "Drawing"),
        app("Repaint", "repaint-app", "Drawing"),
        app("Image Paint", "image-painter", "Drawing"),
        app("Paint Brushes", "brushes", "Drawing"),
        app("Paint", "paint-main", "Drawing"),
        app("Unrelated", "unrelated", "Audio player"),
    ]
}

#[test]
fn bl1132_mock_catalog_results_follow_relevance_not_alphabetic_order() {
    let s = state("  pAiNt  ", ranked_fixture(), vec![]);
    let rows = s.search_rows();
    assert_eq!(
        rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        [
            "Paint",
            "Paint Brushes",
            "Image Paint",
            "Repaint",
            "Z Toolbox",
            "Piant", // BL9026: the Damerau candidate pass finds the swapped spelling again
            "A Gallery"
        ]
    );
    assert!(rows.windows(2).all(|pair| pair[0].score > pair[1].score));
    assert_eq!(s.search_rows(), rows, "a redraw keeps the ranking");
}

#[test]
fn bl1132_duplicate_package_keeps_the_most_relevant_desktop_entry() {
    let mut apps = ranked_fixture();
    apps.push(app("A Companion", "paint-main", "Manual for paint"));
    let s = state("paint", apps, vec![]);
    let rows = s.search_rows();
    assert_eq!(
        rows[0].name, "Paint",
        "a summary hit for the same package must not hide the exact app name"
    );
    assert_eq!(
        rows.iter()
            .filter(|r| r.package_name == "paint-main")
            .count(),
        1
    );
    assert_eq!(rows.len(), 7);
}

#[test]
fn bl1132_same_length_catalog_refresh_recomputes_matches_and_order() {
    let mut s = state(
        "paint",
        vec![
            app("Paint", "old-editor", "Drawing"),
            app("Paint Studio", "studio", "Drawing"),
        ],
        vec![],
    );
    assert_eq!(s.search_rows()[0].package_name, "old-editor");
    let count = s.catalog.len();
    s.catalog = Catalog::new(vec![
        app("Music", "old-editor", "Audio"),
        app("Paint", "studio", "Drawing"),
    ]);
    assert_eq!(
        s.catalog.len(),
        count,
        "real refreshes can replace metadata without adding apps"
    );
    let rows = s.search_rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].package_name.as_str(), rows[0].name.as_str()),
        ("studio", "Paint")
    );
}

#[test]
fn bl1132_all_query_words_must_match_even_for_raw_package_results() {
    let raw = vec![
        PkgEntry {
            package_name: "paint-tool".into(),
            summary: "Drawing with paint".into(),
        },
        PkgEntry {
            package_name: "paint-zebra-extras".into(),
            summary: "More brushes".into(),
        },
    ];
    let s = state(
        "paint zebra",
        vec![
            app("Paint Zebra", "zebra-editor", "Drawing"),
            app("Paint", "paint", "Drawing"),
        ],
        raw,
    );
    assert_eq!(
        s.search_rows()
            .iter()
            .map(|r| r.package_name.as_str())
            .collect::<Vec<_>>(),
        ["zebra-editor", "paint-zebra-extras"]
    );
}

#[test]
fn bl1132_equal_scores_have_a_stable_package_tie_break() {
    for packages in [["z-paint", "a-paint"], ["a-paint", "z-paint"]] {
        let s = state(
            "paint",
            packages
                .iter()
                // (BL5161, newer: apps with the same name are one card, so the two packages have two names that rank equally)
                .map(|p| app(&format!("Paint {}", p.chars().next().unwrap().to_ascii_uppercase()), p, "Drawing"))
                .collect(),
            vec![],
        );
        assert_eq!(
            s.search_rows()
                .iter()
                .map(|r| r.package_name.as_str())
                .collect::<Vec<_>>(),
            ["a-paint", "z-paint"]
        );
    }
}

#[test]
fn bl1132_same_length_refresh_rebuilds_spelling_vocabulary() {
    let mut s = state("gmip", vec![app("GIMP", "gimp", "Drawing")], vec![]);
    assert_eq!(s.did_you_mean().as_deref(), Some("gimp"));
    s.catalog = Catalog::new(vec![app("Gmip", "gmip", "Drawing")]);
    assert_eq!(
        s.did_you_mean(),
        None,
        "do not suggest a removed app after an equal-sized refresh"
    );
}

#[test]
fn bl1132_empty_and_unmatched_queries_have_no_rows() {
    for query in ["", "   ", "!!!", "zzzzzzzzzzzz"] {
        assert!(
            state(query, ranked_fixture(), vec![])
                .search_rows()
                .is_empty(),
            "{query:?}"
        );
    }
}
