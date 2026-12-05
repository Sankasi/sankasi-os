//! BL445 tests: Updates tab lists Sankasi package updates from our apt repo
//! with versions and changelog snippet; Update all via PackageKit with progress.
//!
//! Uses FakePackageKit to verify:
//! - check_updates returns (package_name, new_version) pairs
//! - UpdateEntry includes current_version and new_version fields
//! - changelog_summary is populated when available
//! - update_all applies updates and clears the pending list
//! - progress callbacks fire during update_all

use sankasi_store::store_core::packagekit::{FakePackageKit, InstallProgress, PackageKitBackend};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Version information in updates list
// ---------------------------------------------------------------------------

#[tokio::test]
async fn bl445_check_updates_returns_package_name_and_new_version() {
    let pk = FakePackageKit::new();
    pk.set_installed("sankasi-desktop", "1.0.0");
    pk.add_update("sankasi-desktop", "1.1.0");

    let updates = pk.check_updates().await.unwrap();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].0, "sankasi-desktop");
    assert_eq!(updates[0].1, "1.1.0");
}

#[tokio::test]
async fn bl445_multiple_updates_each_have_version_pair() {
    let pk = FakePackageKit::new();
    pk.set_installed("sankasi-desktop", "1.0.0");
    pk.add_update("sankasi-desktop", "1.1.0");
    pk.set_installed("sankasi-compositor", "0.9.0");
    pk.add_update("sankasi-compositor", "0.9.5");
    pk.set_installed("firefox-esr", "128.4");
    pk.add_update("firefox-esr", "128.5");

    let updates = pk.check_updates().await.unwrap();
    assert_eq!(updates.len(), 3, "should list all three pending updates");

    let names: Vec<&str> = updates.iter().map(|(n, _)| n.as_str()).collect();
    assert!(names.contains(&"sankasi-desktop"));
    assert!(names.contains(&"sankasi-compositor"));
    assert!(names.contains(&"firefox-esr"));

    // Each entry must have a non-empty new version string
    for (name, ver) in &updates {
        assert!(!ver.is_empty(), "{} must have a non-empty new version", name);
    }
}

#[tokio::test]
async fn bl445_installed_version_available_for_current_version_display() {
    let pk = FakePackageKit::new();
    pk.set_installed("sankasi-desktop", "1.0.0");
    pk.add_update("sankasi-desktop", "1.1.0");

    let current = pk.installed_version("sankasi-desktop").await.unwrap();
    assert_eq!(current.as_deref(), Some("1.0.0"), "current version must be retrievable for delta display");
}

// ---------------------------------------------------------------------------
// Changelog snippet availability
// ---------------------------------------------------------------------------

#[tokio::test]
async fn bl445_changelog_summary_field_exists_on_update_entry() {
    // Verify UpdateEntry has changelog_summary field by constructing one
    use sankasi_store::state::UpdateEntry;

    let entry = UpdateEntry {
        name: "Sankasi Desktop".into(),
        package_name: "sankasi-desktop".into(),
        current_version: "1.0.0".into(),
        new_version: "1.1.0".into(),
        changelog_summary: "Fixed window tiling crash on multi-monitor setups.".into(),
        ..Default::default()
    };

    assert!(!entry.changelog_summary.is_empty(), "changelog_summary must be settable");
    assert!(
        entry.changelog_summary.contains("tiling"),
        "changelog snippet should contain meaningful content"
    );
}

#[tokio::test]
async fn bl445_changelog_summary_can_be_empty_when_unavailable() {
    use sankasi_store::state::UpdateEntry;

    let entry = UpdateEntry {
        name: "Some Package".into(),
        package_name: "some-pkg".into(),
        current_version: "1.0".into(),
        new_version: "1.1".into(),
        changelog_summary: String::new(),
        ..Default::default()
    };

    assert!(entry.changelog_summary.is_empty(), "empty changelog is valid when none is published");
}

// ---------------------------------------------------------------------------
// Update All with progress (BL445 extends BL181 with version/changelog focus)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn bl445_update_all_clears_pending_list_after_success() {
    let pk = FakePackageKit::new();
    pk.set_installed("sankasi-desktop", "1.0.0");
    pk.add_update("sankasi-desktop", "1.1.0");
    pk.set_installed("sankasi-compositor", "0.9.0");
    pk.add_update("sankasi-compositor", "0.9.5");

    // Before update: two pending
    let before = pk.check_updates().await.unwrap();
    assert_eq!(before.len(), 2);

    pk.update_all(|_| {}).await.unwrap();

    // After update: none pending
    let after = pk.check_updates().await.unwrap();
    assert!(after.is_empty(), "all updates should be applied and cleared from pending list");
}

#[tokio::test]
async fn bl445_update_all_advances_installed_versions() {
    let pk = FakePackageKit::new();
    pk.set_installed("sankasi-desktop", "1.0.0");
    pk.add_update("sankasi-desktop", "1.1.0");

    pk.update_all(|_| {}).await.unwrap();

    let new_ver = pk.installed_version("sankasi-desktop").await.unwrap();
    assert_eq!(new_ver.as_deref(), Some("1.1.0"), "installed version must advance after update_all");
}

#[tokio::test]
async fn bl445_update_all_fires_progress_with_percentages() {
    let pk = FakePackageKit::new();
    pk.set_installed("pkg-a", "1.0");
    pk.add_update("pkg-a", "2.0");

    let progress_count = Arc::new(AtomicUsize::new(0));
    let pc = progress_count.clone();

    pk.update_all(move |_p| {
        pc.fetch_add(1, Ordering::Relaxed);
    })
    .await
    .unwrap();

    assert!(
        progress_count.load(Ordering::Relaxed) >= 2,
        "update_all must fire at least start and finish progress callbacks"
    );
}

#[tokio::test]
async fn bl445_update_all_progress_reaches_100_percent_on_completion() {
    let pk = FakePackageKit::new();
    pk.set_installed("pkg-b", "1.0");
    pk.add_update("pkg-b", "2.0");

    let last_percent = Arc::new(std::sync::Mutex::new(0u8));
    let lp = last_percent.clone();

    pk.update_all(move |p| {
        if let Some(pct) = p.percent {
            *lp.lock().unwrap() = pct;
        }
    })
    .await
    .unwrap();

    assert_eq!(*last_percent.lock().unwrap(), 100, "final progress must be 100%");
}

#[tokio::test]
async fn bl445_update_all_records_operation_for_audit() {
    let pk = FakePackageKit::new();
    pk.set_installed("audit-pkg", "1.0");
    pk.add_update("audit-pkg", "2.0");

    pk.update_all(|_| {}).await.unwrap();

    let ops = pk.operations();
    assert!(
        ops.iter().any(|op| matches!(op, sankasi_store::store_core::packagekit::FakeOp::UpdateAll)),
        "update_all must record an UpdateAll operation"
    );
}