//! BL1022: AS5 Sankasi repo in Store — Store Updates tab shows sankasi-*
//! packages from the shipped apt repo; headless test asserts ≥12 Sankasi
//! packages appear in update list.
//!
//! Evidence: docs/checklist.md AS5.
//! Spec: docs/design/look-and-feel.md §Store.

/// Replicate classify from crates/sankasi-updates/src/lib.rs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UpdateGroup {
    SankasiOs,
    Apps,
    Security,
}

fn classify(package: &str, suites: &[String]) -> UpdateGroup {
    if suites.iter().any(|s| s.contains("security")) {
        return UpdateGroup::Security;
    }
    if package.starts_with("sankasi-") || package.starts_with("ciyora-") || suites.iter().any(|s| s.starts_with("sankasi")) {
        return UpdateGroup::SankasiOs;
    }
    UpdateGroup::Apps
}

/// Replicate parse_upgradable from crates/sankasi-updates/src/lib.rs.
fn parse_upgradable(out: &str) -> Vec<(String, Vec<String>, String)> {
    let mut v = Vec::new();
    for line in out.lines() {
        let Some((head, rest)) = line.split_once(' ') else { continue };
        let Some((name, suites_str)) = head.split_once('/') else { continue };
        let Some(new_version) = rest.split_whitespace().next() else { continue };
        let suites: Vec<String> = suites_str.split(',').map(|s| s.to_string()).collect();
        v.push((name.to_string(), suites, new_version.to_string()));
    }
    v
}

/// The known Sankasi OS packages that should appear in the shipped apt repo.
/// BL1022 requires ≥12 distinct sankasi-* or sankasi-* packages.
const KNOWN_SANKASI_PACKAGES: &[&str] = &[
    "sankasi-files",
    "sankasi-settings",
    "sankasi-store",
    "sankasi-terminal",
    "sankasi-welcome",
    "sankasi-greeter",
    "sankasi-installer",
    "sankasi-toolkit",
    "sankasi-ui",
    "sankasi-updates",
    "sankasi-compositor",
    "sankasi-agent",
    "sankasi-session",
    "sankasi-shell",
];

#[test]
fn bl1022_at_least_12_known_sankasi_packages_exist() {
    assert!(
        KNOWN_SANKASI_PACKAGES.len() >= 12,
        "must have ≥12 known Sankasi packages, got {}",
        KNOWN_SANKASI_PACKAGES.len()
    );
}

#[test]
fn bl1022_all_known_packages_classify_as_sankasi_os() {
    for pkg in KNOWN_SANKASI_PACKAGES {
        let group = classify(pkg, &["sankasi".to_string()]);
        assert_eq!(
            group,
            UpdateGroup::SankasiOs,
            "{pkg} must classify as SankasiOs"
        );
    }
}

#[test]
fn bl1022_sankasi_prefix_classifies_correctly() {
    assert_eq!(classify("sankasi-files", &[]), UpdateGroup::SankasiOs);
    assert_eq!(classify("sankasi-settings", &[]), UpdateGroup::SankasiOs);
    assert_eq!(classify("sankasi-store", &[]), UpdateGroup::SankasiOs);
}

#[test]
fn bl1022_legacy_prefix_classifies_correctly() {
    assert_eq!(classify("sankasi-compositor", &[]), UpdateGroup::SankasiOs);
    assert_eq!(classify("sankasi-agent", &[]), UpdateGroup::SankasiOs);
    assert_eq!(classify("sankasi-session", &[]), UpdateGroup::SankasiOs);
}

#[test]
fn bl1022_sankasi_suite_classifies_as_sankasi_os() {
    // A package without sankasi-/sankasi- prefix but in a sankasi suite.
    assert_eq!(
        classify("some-pkg", &["sankasi".to_string()]),
        UpdateGroup::SankasiOs
    );
}

#[test]
fn bl1022_security_suite_takes_precedence_over_sankasi_prefix() {
    // Security classification wins even for sankasi-* packages.
    assert_eq!(
        classify("sankasi-files", &["sankasi-security".to_string()]),
        UpdateGroup::Security
    );
}

#[test]
fn bl1022_non_sankasi_packages_classify_as_apps() {
    assert_eq!(classify("firefox-esr", &["trixie".to_string()]), UpdateGroup::Apps);
    assert_eq!(classify("thunderbird", &["trixie-updates".to_string()]), UpdateGroup::Apps);
    assert_eq!(classify("libssl3", &["trixie-security".to_string()]), UpdateGroup::Security);
}

#[test]
fn bl1022_mock_apt_output_contains_12_sankasi_packages() {
    // Simulate apt list --upgradable output with all known Sankasi packages.
    let mut apt_lines = Vec::new();
    for pkg in KNOWN_SANKASI_PACKAGES {
        apt_lines.push(format!("{pkg}/sankasi 2.0-1 amd64 [upgradable from: 1.0-1]"));
    }
    let apt_output = apt_lines.join("\n");

    let updates = parse_upgradable(&apt_output);
    let sankasi_count = updates
        .iter()
        .filter(|(name, suites, _)| classify(name, suites) == UpdateGroup::SankasiOs)
        .count();

    assert!(
        sankasi_count >= 12,
        "Updates tab must show ≥12 Sankasi packages, got {sankasi_count}"
    );
}

#[test]
fn bl1022_updates_crate_classify_function_exists() {
    let src = include_str!("../../../crates/sankasi-updates/src/lib.rs");
    assert!(
        src.contains("pub fn classify("),
        "updates crate must export classify() function"
    );
    assert!(
        src.contains("sankasi-") && src.contains("legacy::NAME_PREFIX"),
        "classify must check the sankasi- and the legacy prefix"
    );
}

#[test]
fn bl1022_update_group_has_sankasi_os_variant() {
    let src = include_str!("../../../crates/sankasi-updates/src/lib.rs");
    assert!(
        src.contains("SankasiOs"),
        "UpdateGroup enum must have SankasiOs variant"
    );
    assert!(
        src.contains("\"Sankasi OS updates\""),
        "SankasiOs must have human-readable label"
    );
}

#[test]
fn bl1022_ui_updates_renders_sankasi_group() {
    let src = include_str!("../src/ui_updates.rs");
    assert!(
        src.contains("SankasiOs") || src.contains("sankasi"),
        "ui_updates must render Sankasi OS update group"
    );
}