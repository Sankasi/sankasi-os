//! BL9026 (store/search-transposed-typos): a transposed or one-letter-off spelling ranks the intended app first, a short query never typo-matches,
//! "did you mean" still works, and the candidate pass costs next to nothing on the 4,566-app catalogue.
use crate::state::StoreState;
use crate::store_core::{AppInfo, Catalog};

fn app(name: &str, pkg: &str, summary: &str) -> AppInfo {
    serde_json::from_value(serde_json::json!({
        "id": format!("{pkg}.desktop"), "name": name, "pkgname": pkg, "summary": summary,
        "origin": "debian-stable-main", "installed_size": 1_000_000, "categories": {"category": ["Utility"]},
    })).unwrap()
}

fn catalogue() -> Vec<AppInfo> {
    vec![
        app("Paint", "paint-main", "Draw and edit pictures"),
        app("Paint Brushes", "brushes", "Brush packs"),
        app("Firefox", "firefox", "Web browser"),
        app("Firefox ESR", "firefox-esr", "Web browser, extended support"),
        app("GIMP", "gimp", "Image editor"),
        app("Krita", "krita", "Digital painting"),
        app("Inkscape", "inkscape", "Vector graphics editor"),
        app("Text Editor", "text-editor", "Edit text files"),
    ]
}

fn state(query: &str) -> StoreState {
    let mut s = StoreState::new_for_test();
    s.catalog = Catalog::new(catalogue());
    s.search_query = query.into();
    s
}

fn first(query: &str) -> Option<String> {
    state(query).search_rows().first().map(|r| r.name.clone())
}

/// Two adjacent letters swapped: the intended app is the first result.
#[test]
fn bl9026_swapped_letters_rank_the_intended_app_first() {
    assert_eq!(first("piant").as_deref(), Some("Paint"), "piant -> Paint");
    assert_eq!(first("fierfox").as_deref(), Some("Firefox"), "fierfox -> Firefox (before Firefox ESR)");
    assert_eq!(first("Fierfox").as_deref(), Some("Firefox"), "case does not matter");
    assert_eq!(first("gmip").as_deref(), Some("GIMP"));
    assert_eq!(first("inksacpe").as_deref(), Some("Inkscape"), "a swap in a long name");
}

/// One letter deleted (or wrong): still the intended app.
#[test]
fn bl9026_a_deleted_or_wrong_letter_ranks_the_intended_app_first() {
    assert_eq!(first("pant").as_deref(), Some("Paint"), "one deleted letter");
    assert_eq!(first("firfox").as_deref(), Some("Firefox"));
    assert_eq!(first("kriat").as_deref(), Some("Krita"));
    assert_eq!(first("krita").as_deref(), Some("Krita"), "the exact name still wins");
}

/// A query of 1-3 letters never typo-matches (too many false positives), and nonsense finds nothing.
#[test]
fn bl9026_short_queries_and_nonsense_have_no_false_positives() {
    for q in ["pnt", "gmi", "ptn", "krt", "fx"] {
        assert!(state(q).search_rows().is_empty(), "{q:?} (1-3 letters, not a substring of any name) finds nothing: {:?}", state(q).search_rows().iter().map(|r| r.name.clone()).collect::<Vec<_>>());
    }
    for q in ["zzzz", "qwxzv", "paintxyzzy"] {
        assert!(state(q).search_rows().is_empty(), "{q:?} finds nothing");
    }
    // a real prefix still works at 3 letters
    assert_eq!(first("gim").as_deref(), Some("GIMP"));
}

/// "Did you mean" keeps working next to the new candidates.
#[test]
fn bl9026_did_you_mean_still_offers_the_right_spelling() {
    assert_eq!(state("piant").did_you_mean().as_deref(), Some("paint"));
    assert_eq!(state("fierfox").did_you_mean().as_deref(), Some("firefox"));
    assert_eq!(state("paint").did_you_mean(), None, "a known word needs no suggestion");
}

/// The candidate pass is capped and cheap on a catalogue the size of the real one (4,566 apps).
#[test]
fn bl9026_the_candidate_pass_is_fast_on_a_4566_app_catalogue() {
    let mut apps: Vec<AppInfo> = (0..4560).map(|i| app(&format!("Application {i} Suite"), &format!("pkg-{i}"), "A generic program")).collect();
    apps.extend(catalogue());
    let mut s = StoreState::new_for_test();
    s.catalog = Catalog::new(apps);
    for q in ["piant", "fierfox", "zzzzzz"] {
        s.search_query = q.into();
        let t = std::time::Instant::now();
        let rows = s.search_rows();
        let took = t.elapsed();
        assert!(took < std::time::Duration::from_millis(400), "{q}: {took:?} (debug build; the pass is a length filter and an early-exit distance)");
        if q != "zzzzzz" { assert!(!rows.is_empty(), "{q} finds its app"); }
        assert!(rows.len() <= 200);
    }
    s.search_query = "piant".into();
    assert_eq!(s.search_rows().first().map(|r| r.name.as_str()), Some("Paint"));
}
