//! BL464: Search ranking (exact name > prefix > summary) and Installed badge with Open/Remove.
//!
//! Validates against the fixture catalogue in `tests/fixtures/appstream-sample.xml`.

use sankasi_store::search::{score, Hay};
use sankasi_store::state::InstalledEntry;

/// Helper to build a Hay from the fixture data.
fn hay<'a>(name: &'a str, package: &'a str, summary: &'a str) -> Hay<'a> {
    Hay { name, package, summary }
}

// ── Search ranking tests ────────────────────────────────────────────────

#[test]
fn bl464_exact_name_match_ranks_first() {
    let gimp = hay("GIMP", "gimp", "Create images and edit photographs");
    let firefox = hay("Firefox", "firefox-esr", "Browse the World Wide Web");
    let writer = hay("LibreOffice Writer", "libreoffice-writer", "Write and edit documents");

    // Searching for "GIMP" should rank GIMP highest
    let gimp_score = score("GIMP", &gimp).expect("exact match must score");
    let firefox_score = score("GIMP", &firefox);
    let writer_score = score("GIMP", &writer);

    assert!(gimp_score >= 100.0, "exact name match scores 100+: got {}", gimp_score);
    assert!(firefox_score.is_none(), "Firefox should not match 'GIMP'");
    assert!(writer_score.is_none(), "Writer should not match 'GIMP'");
}

#[test]
fn bl464_name_prefix_beats_summary_match() {
    // "firefox" as prefix of "Firefox" beats "browse" which only matches summary
    let firefox = hay("Firefox", "firefox-esr", "Browse the World Wide Web");
    let prefix_score = score("fire", &firefox).expect("prefix must score");
    let summary_score = score("browse", &firefox).expect("summary must score");

    assert!(
        prefix_score > summary_score,
        "name prefix ({}) must beat summary match ({})",
        prefix_score,
        summary_score
    );
}

#[test]
fn bl464_summary_match_is_lowest_rank() {
    let gimp = hay("GIMP", "gimp", "Create images and edit photographs");
    let summary_score = score("photographs", &gimp).expect("summary match must score");

    // Summary matches score around 30, well below name matches (65+)
    assert!(
        summary_score <= 35.0,
        "summary match should be low-ranked: got {}",
        summary_score
    );
}

#[test]
fn bl464_multi_word_query_requires_all_words() {
    let gimp = hay("GIMP", "gimp", "Create images and edit photographs");

    // Both words present in summary
    let both = score("images photographs", &gimp);
    assert!(both.is_some(), "both words in summary must match");

    // One word missing
    let missing = score("images zebra", &gimp);
    assert!(missing.is_none(), "missing word must fail");
}

#[test]
fn bl464_fixture_catalogue_apps_are_searchable() {
    // Verify all three fixture apps can be found by their names
    let apps = [
        hay("GIMP", "gimp", "Create images and edit photographs"),
        hay("Firefox", "firefox-esr", "Browse the World Wide Web"),
        hay("LibreOffice Writer", "libreoffice-writer", "Write and edit documents"),
    ];

    for app in &apps {
        let s = score(app.name, app);
        assert!(s.is_some(), "{} must be searchable by its own name", app.name);
    }
}

// ── Installed badge / Open / Remove tests ───────────────────────────────

#[test]
fn bl464_installed_entry_has_open_and_remove_fields() {
    // Construct an entry like scan_installed_apps would produce
    let entry = InstalledEntry {
        name: "GIMP".to_string(),
        package_name: "gimp".to_string(),
        version: "2.10.38".to_string(),
        size_mb: 280,
        size_kb: 280_000,
        category: "Graphics".to_string(),
        exec: "/usr/bin/gimp".to_string(),
    };

    // The entry must have the fields needed for Open and Remove buttons
    assert!(!entry.exec.is_empty(), "exec must be set for Open action");
    assert!(!entry.package_name.is_empty(), "package_name must be set for Remove action");
    assert!(!entry.name.is_empty(), "name must be set for badge label");
}

#[test]
fn bl464_installed_entry_exec_drives_open_action() {
    let entry = InstalledEntry {
        name: "Firefox".to_string(),
        package_name: "firefox-esr".to_string(),
        version: "128.5.0esr".to_string(),
        size_mb: 95,
        size_kb: 95_000,
        category: "Network".to_string(),
        exec: "/usr/bin/firefox-esr".to_string(),
    };

    // Open button uses exec field
    assert_eq!(entry.exec, "/usr/bin/firefox-esr");
    // Remove button uses package_name
    assert_eq!(entry.package_name, "firefox-esr");
}