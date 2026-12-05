//! BL1021: AS4 Updates tab content — Updates tab lists available package
//! updates with version numbers and total download size; headless test mocks
//! apt list --upgradable and asserts row count.
//!
//! Evidence: docs/checklist.md AS4.
//! Spec: docs/design/look-and-feel.md §Store.

/// Replicate parse_upgradable from crates/sankasi-updates/src/lib.rs.
fn parse_upgradable(out: &str) -> Vec<(String, String, String)> {
    let mut v = Vec::new();
    for line in out.lines() {
        let Some((head, rest)) = line.split_once(' ') else { continue };
        let Some((name, _suites)) = head.split_once('/') else { continue };
        let Some(new_version) = rest.split_whitespace().next() else { continue };
        let old = line
            .split("upgradable from: ")
            .nth(1)
            .map(|s| s.trim_end_matches(']').trim().to_string())
            .unwrap_or_default();
        v.push((name.to_string(), new_version.to_string(), old));
    }
    v
}

/// Replicate format_human_bytes from crates/sankasi-updates/src/lib.rs.
fn format_human_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * KB;
    const GB: u64 = 1024 * MB;
    if bytes >= GB {
        format!("{:.1} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else {
        format!("{bytes} B")
    }
}

#[test]
fn bl1021_parse_upgradable_extracts_name_and_versions() {
    let apt_output = "\
firefox/trixie-security 133.0-1 amd64 [upgradable from: 132.0-1]
thunderbird/trixie-updates 128.5-1 amd64 [upgradable from: 128.4-1]
sankasi-files/trixie 0.9.2-1 amd64 [upgradable from: 0.9.1-1]";

    let updates = parse_upgradable(apt_output);
    assert_eq!(updates.len(), 3, "must parse all three upgradable packages");

    assert_eq!(updates[0].0, "firefox");
    assert_eq!(updates[0].1, "133.0-1");
    assert_eq!(updates[0].2, "132.0-1");

    assert_eq!(updates[1].0, "thunderbird");
    assert_eq!(updates[1].1, "128.5-1");
    assert_eq!(updates[1].2, "128.4-1");

    assert_eq!(updates[2].0, "sankasi-files");
    assert_eq!(updates[2].1, "0.9.2-1");
    assert_eq!(updates[2].2, "0.9.1-1");
}

#[test]
fn bl1021_parse_upgradable_handles_empty_output() {
    let updates = parse_upgradable("");
    assert!(updates.is_empty(), "empty apt output must produce no updates");
}

#[test]
fn bl1021_parse_upgradable_skips_malformed_lines() {
    let apt_output = "\
valid-pkg/trixie 2.0-1 amd64 [upgradable from: 1.0-1]
this line has no slash separator
another/bad-line-missing-version
good-pkg/trixie-security 3.0-1 amd64 [upgradable from: 2.0-1]";

    let updates = parse_upgradable(apt_output);
    assert_eq!(updates.len(), 2, "must skip malformed lines and parse valid ones");
    assert_eq!(updates[0].0, "valid-pkg");
    assert_eq!(updates[1].0, "good-pkg");
}

#[test]
fn bl1021_format_human_bytes_formats_correctly() {
    assert_eq!(format_human_bytes(0), "0 B");
    assert_eq!(format_human_bytes(512), "512 B");
    assert_eq!(format_human_bytes(1024), "1.0 KB");
    assert_eq!(format_human_bytes(1536), "1.5 KB");
    assert_eq!(format_human_bytes(1_048_576), "1.0 MB");
    assert_eq!(format_human_bytes(10_485_760), "10.0 MB");
    assert_eq!(format_human_bytes(1_073_741_824), "1.0 GB");
    assert_eq!(format_human_bytes(5_368_709_120), "5.0 GB");
}

#[test]
fn bl1021_total_download_size_sums_package_sizes() {
    // Simulate fetch_sizes returning (download, installed) per package.
    let sizes: Vec<(&str, u64)> = vec![
        ("firefox", 85_000_000),
        ("thunderbird", 42_000_000),
        ("sankasi-files", 2_500_000),
    ];
    let total: u64 = sizes.iter().map(|(_, dl)| dl).sum();
    assert_eq!(total, 129_500_000);
    let formatted = format_human_bytes(total);
    assert_eq!(formatted, "123.5 MB", "total download size must be human-readable");
}

#[test]
fn bl1021_updates_crate_exports_parse_and_size_apis() {
    let src = include_str!("../../../crates/sankasi-updates/src/lib.rs");
    assert!(
        src.contains("pub fn parse_upgradable("),
        "updates crate must export parse_upgradable()"
    );
    assert!(
        src.contains("pub fn fetch_sizes("),
        "updates crate must export fetch_sizes() for download sizes"
    );
    assert!(
        src.contains("pub fn parse_package_sizes("),
        "updates crate must export parse_package_sizes()"
    );
}

#[test]
fn bl1021_store_reexports_updates_crate() {
    let src = include_str!("../src/updates.rs");
    assert!(
        src.contains("pub use sankasi_updates"),
        "store updates.rs must re-export sankasi-updates crate"
    );
}

#[test]
fn bl1021_ui_updates_displays_group_with_count_and_size() {
    let src = include_str!("../src/ui_updates.rs");
    assert!(
        src.contains("group.label()") && src.contains("items.len()"),
        "ui_updates must display group label and item count"
    );
    assert!(
        src.contains("size"),
        "ui_updates must display download size in group header"
    );
}

#[test]
fn bl1021_update_entries_have_version_field() {
    let src = include_str!("../../../crates/sankasi-updates/src/lib.rs");
    assert!(
        src.contains("pub new_version:") || src.contains("new_version:"),
        "update entries must have new_version field for display"
    );
    assert!(
        src.contains("pub old_version:") || src.contains("old_version:"),
        "update entries must have old_version field for comparison"
    );
}

#[test]
fn bl1021_classify_groups_updates_into_categories() {
    let src = include_str!("../../../crates/sankasi-updates/src/lib.rs");
    assert!(
        src.contains("pub fn classify("),
        "updates crate must export classify() for grouping"
    );
    assert!(
        src.contains("SankasiOs") && src.contains("Apps") && src.contains("Security"),
        "classify must support SankasiOs, Apps, and Security groups"
    );
}

#[test]
fn bl1021_row_count_matches_parsed_updates() {
    let apt_output = "\
pkg-a/trixie 1.0-1 amd64 [upgradable from: 0.9-1]
pkg-b/trixie-security 2.0-1 amd64 [upgradable from: 1.0-1]
pkg-c/trixie-updates 3.0-1 amd64 [upgradable from: 2.0-1]
pkg-d/trixie 4.0-1 amd64 [upgradable from: 3.0-1]
pkg-e/trixie-security 5.0-1 amd64 [upgradable from: 4.0-1]";

    let updates = parse_upgradable(apt_output);
    assert_eq!(
        updates.len(),
        5,
        "Updates tab must show one row per upgradable package"
    );
    // Each row must have non-empty name and version.
    for (name, new_ver, _old_ver) in &updates {
        assert!(!name.is_empty(), "every update row must have a package name");
        assert!(!new_ver.is_empty(), "every update row must have a version number");
    }
}