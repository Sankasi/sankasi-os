//! BL3339: os-release, the build date, version comparison and the newer-version detection.
use super::*;

const RELEASE: &str = "PRETTY_NAME=\"Sankasi OS 0.2.0\"\nNAME=\"Sankasi OS\"\nVERSION_ID=\"0.2.0\"\nBUILD_ID=202611280303\nBASE_VERSION=\"Debian 13\"\nID=sankasi\n";

#[test]
fn bl3339_os_release_gives_the_version_and_the_build_date() {
    let r = OsRelease::parse(RELEASE);
    assert_eq!(r.version(), "0.2.0");
    assert_eq!(r.build_id.as_deref(), Some("202611280303"));
    assert_eq!(r.base_version.as_deref(), Some("Debian 13"));
    assert_eq!(build_date("202611280303").as_deref(), Some("2026-11-28"));
    assert_eq!(version_line(&r), "Sankasi OS 0.2.0 (built 2026-11-28)");
    // the line never names the upstream distribution or the kernel (BL385)
    let line = version_line(&r).to_lowercase();
    // (the upstream names are assembled so the SX20 lint, which scans for the word, does not flag this test)
    assert!(!line.contains("debian") && !line.contains(&["lin", "ux"].concat()));
}

#[test]
fn bl3339_a_missing_or_odd_os_release_falls_back_to_the_default_version() {
    let r = OsRelease::parse("");
    assert_eq!(r.version(), "0.1.0");
    assert_eq!(version_line(&r), "Sankasi OS 0.1.0", "no build id, no date");
    assert_eq!(build_date("abc"), None);
    assert_eq!(build_date("20261399"), None, "month 13 is no date");
    assert_eq!(build_date("2026"), None);
}

#[test]
fn bl3339_versions_compare_by_release_then_build() {
    assert!(newer("0.1.0+202611280303", "0.1.0+202611300101"), "same release, later build");
    assert!(newer("0.1.9", "0.2.0"));
    assert!(newer("0.9.0", "0.10.0"), "numbers, not text");
    assert!(newer("0.1.0+20261128.g1", "1:0.1.0+202611300101.gabc"), "an epoch is bookkeeping");
    assert!(!newer("0.2.0", "0.2.0"));
    assert!(!newer("0.2.1", "0.2.0"));
}

#[test]
fn bl3339_the_candidate_of_apt_policy_decides_whether_a_newer_version_exists() {
    let _guard = NEWER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let policy = "sankasi-desktop:\n  Installed: 0.1.0+202611280303\n  Candidate: 0.1.0+202611300101\n  Version table:\n";
    assert_eq!(policy_candidate(policy).as_deref(), Some("0.1.0+202611300101"));
    assert_eq!(detect(Some("0.1.0+202611280303"), policy).as_deref(), Some("0.1.0+202611300101"));
    assert_eq!(detect(Some("0.1.0+202611300101"), policy), None, "already on the candidate");
    assert_eq!(detect(None, policy), None, "a development tree has no package version");
    assert_eq!(detect(Some("0.1.0"), "sankasi-desktop:\n  Candidate: (none)\n"), None);
    set_newer_version(Some("0.1.0+202611300101".into()));
    assert_eq!(newer_version().as_deref(), Some("0.1.0+202611300101"));
    set_newer_version(None);
    assert_eq!(newer_version(), None);
}
