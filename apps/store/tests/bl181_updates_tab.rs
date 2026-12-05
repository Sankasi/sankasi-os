//! BL181 tests: Updates tab — PackageKit GetUpdates list and Update All with progress.
//!
//! Uses FakePackageKit to verify:
//! - check_updates() returns the correct list of pending updates
//! - update_all() fires progress callbacks with increasing percentages
//! - update_all() applies all pending updates (installed versions updated)
//! - update_all() clears the pending updates list
//! - update_all() records an UpdateAll operation
//! - check_updates() on an empty queue returns an empty list
//! - update_all() with no pending updates succeeds without error
//! - fail_next() causes update_all() to return an error and leave state unchanged

use sankasi_store::store_core::packagekit::{
    FakePackageKit, InstallProgress, PackageKitBackend, PkError,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// GetUpdates list: check_updates returns pending updates
// ---------------------------------------------------------------------------

#[tokio::test]
async fn check_updates_returns_queued_updates() {
    let pk = FakePackageKit::new();
    pk.set_installed("firefox", "132.0");
    pk.set_installed("thunderbird", "128.4");
    pk.add_update("firefox", "133.0");
    pk.add_update("thunderbird", "128.5");

    let updates = pk.check_updates().await.expect("check_updates should succeed");
    assert_eq!(updates.len(), 2, "should return 2 pending updates");

    // Verify each entry has non-empty name and version
    for (name, version) in &updates {
        assert!(!name.is_empty(), "update entry must have a package name");
        assert!(!version.is_empty(), "update entry must have a version");
    }

    // Verify specific entries are present
    let firefox = updates.iter().find(|(n, _)| n == "firefox");
    assert!(firefox.is_some(), "firefox should be in updates list");
    assert_eq!(firefox.unwrap().1, "133.0");

    let thunderbird = updates.iter().find(|(n, _)| n == "thunderbird");
    assert!(thunderbird.is_some(), "thunderbird should be in updates list");
    assert_eq!(thunderbird.unwrap().1, "128.5");
}

#[tokio::test]
async fn check_updates_returns_empty_when_no_updates_pending() {
    let pk = FakePackageKit::new();
    pk.set_installed("firefox", "133.0");

    let updates = pk.check_updates().await.expect("check_updates should succeed");
    assert!(updates.is_empty(), "should return empty list when no updates pending");
}

#[tokio::test]
async fn check_updates_preserves_order_of_queued_updates() {
    let pk = FakePackageKit::new();
    pk.add_update("alpha", "2.0");
    pk.add_update("beta", "3.0");
    pk.add_update("gamma", "4.0");

    let updates = pk.check_updates().await.expect("check_updates should succeed");
    assert_eq!(updates.len(), 3);
    assert_eq!(updates[0].0, "alpha");
    assert_eq!(updates[1].0, "beta");
    assert_eq!(updates[2].0, "gamma");
}

// ---------------------------------------------------------------------------
// Update All: applies all pending updates with progress
// ---------------------------------------------------------------------------

#[tokio::test]
async fn update_all_fires_progress_callbacks_with_increasing_percentages() {
    let pk = FakePackageKit::new();
    pk.set_installed("pkg-a", "1.0");
    pk.add_update("pkg-a", "2.0");

    let progress_count = Arc::new(AtomicUsize::new(0));
    let last_percent = Arc::new(std::sync::Mutex::new(0u8));
    let pc = progress_count.clone();
    let lp = last_percent.clone();

    pk.update_all(move |p| {
        pc.fetch_add(1, Ordering::Relaxed);
        if let Some(pct) = p.percent {
            let mut prev = lp.lock().unwrap();
            assert!(
                pct >= *prev,
                "progress percentage must not decrease: {} < {}",
                pct,
                *prev
            );
            *prev = pct;
        }
    })
    .await
    .expect("update_all should succeed");

    assert!(
        progress_count.load(Ordering::Relaxed) >= 2,
        "should have received at least 2 progress updates during update_all"
    );
    assert_eq!(
        *last_percent.lock().unwrap(),
        100,
        "final progress should be 100%"
    );
}

#[tokio::test]
async fn update_all_applies_all_pending_updates_to_installed_versions() {
    let pk = FakePackageKit::new();
    pk.set_installed("firefox", "132.0");
    pk.set_installed("thunderbird", "128.4");
    pk.add_update("firefox", "133.0");
    pk.add_update("thunderbird", "128.5");

    pk.update_all(|_| {}).await.expect("update_all should succeed");

    // Both packages should now be at their new versions
    assert_eq!(
        pk.installed_version("firefox")
            .await
            .unwrap()
            .as_deref(),
        Some("133.0"),
        "firefox should be updated to 133.0"
    );
    assert_eq!(
        pk.installed_version("thunderbird")
            .await
            .unwrap()
            .as_deref(),
        Some("128.5"),
        "thunderbird should be updated to 128.5"
    );
}

#[tokio::test]
async fn update_all_clears_pending_updates_list() {
    let pk = FakePackageKit::new();
    pk.set_installed("pkg-x", "1.0");
    pk.add_update("pkg-x", "2.0");

    // Before update_all, there should be 1 pending update
    let before = pk.check_updates().await.unwrap();
    assert_eq!(before.len(), 1);

    pk.update_all(|_| {}).await.expect("update_all should succeed");

    // After update_all, there should be 0 pending updates
    let after = pk.check_updates().await.unwrap();
    assert!(
        after.is_empty(),
        "pending updates list should be empty after update_all"
    );
}

#[tokio::test]
async fn update_all_records_operation() {
    let pk = FakePackageKit::new();
    pk.set_installed("pkg-y", "1.0");
    pk.add_update("pkg-y", "2.0");

    pk.update_all(|_| {}).await.expect("update_all should succeed");

    let ops = pk.operations();
    assert_eq!(ops.len(), 1);
    assert_eq!(
        ops[0],
        sankasi_store::store_core::packagekit::FakeOp::UpdateAll
    );
}

#[tokio::test]
async fn update_all_with_no_pending_updates_succeeds() {
    let pk = FakePackageKit::new();

    // No updates queued — update_all should still succeed
    pk.update_all(|_| {})
        .await
        .expect("update_all with no pending updates should succeed");

    let ops = pk.operations();
    assert_eq!(ops.len(), 1);
    assert_eq!(
        ops[0],
        sankasi_store::store_core::packagekit::FakeOp::UpdateAll
    );
}

// ---------------------------------------------------------------------------
// Error handling: fail_next causes update_all to error without changing state
// ---------------------------------------------------------------------------

#[tokio::test]
async fn update_all_respects_fail_next_and_leaves_state_unchanged() {
    let pk = FakePackageKit::new();
    pk.set_installed("fragile-pkg", "1.0");
    pk.add_update("fragile-pkg", "2.0");
    pk.fail_next(PkError::AuthCancelled);

    let result = pk.update_all(|_| {}).await;
    assert_eq!(result, Err(PkError::AuthCancelled));

    // The package should NOT have been updated
    assert_eq!(
        pk.installed_version("fragile-pkg")
            .await
            .unwrap()
            .as_deref(),
        Some("1.0"),
        "package version must remain unchanged after failed update_all"
    );

    // The pending update should still be present (state unchanged)
    let updates = pk.check_updates().await.unwrap();
    assert_eq!(
        updates.len(),
        1,
        "pending update should still be present after failed update_all"
    );
}

#[tokio::test]
async fn update_all_network_error_leaves_state_unchanged() {
    let pk = FakePackageKit::new();
    pk.set_installed("net-pkg", "1.0");
    pk.add_update("net-pkg", "2.0");
    pk.fail_next(PkError::NetworkDown("DNS resolution failed".into()));

    let result = pk.update_all(|_| {}).await;
    assert_eq!(
        result,
        Err(PkError::NetworkDown("DNS resolution failed".into()))
    );

    // Version unchanged
    assert_eq!(
        pk.installed_version("net-pkg")
            .await
            .unwrap()
            .as_deref(),
        Some("1.0")
    );
}

// ---------------------------------------------------------------------------
// Progress status strings during update_all
// ---------------------------------------------------------------------------

#[tokio::test]
async fn update_all_progress_status_strings_are_meaningful() {
    let pk = FakePackageKit::new();
    pk.set_installed("status-pkg", "1.0");
    pk.add_update("status-pkg", "2.0");

    let statuses: Arc<std::sync::Mutex<Vec<String>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let st = statuses.clone();

    pk.update_all(move |p| {
        st.lock().unwrap().push(p.status.clone());
    })
    .await
    .expect("update_all should succeed");

    let recorded = statuses.lock().unwrap();
    assert!(
        !recorded.is_empty(),
        "should have recorded at least one progress status"
    );
    // First status should indicate updating
    assert!(
        recorded[0].to_lowercase().contains("updat"),
        "first status should mention 'updating': got '{}'",
        recorded[0]
    );
    // Last status should indicate finished
    let last = recorded.last().unwrap();
    assert!(
        last.to_lowercase().contains("finish"),
        "last status should mention 'finished': got '{}'",
        last
    );
}

// ---------------------------------------------------------------------------
// Multiple updates: verify all are applied correctly
// ---------------------------------------------------------------------------

#[tokio::test]
async fn update_all_applies_multiple_updates_correctly() {
    let pk = FakePackageKit::new();
    pk.set_installed("a", "1.0");
    pk.set_installed("b", "2.0");
    pk.set_installed("c", "3.0");
    pk.add_update("a", "1.1");
    pk.add_update("b", "2.1");
    pk.add_update("c", "3.1");

    pk.update_all(|_| {}).await.expect("update_all should succeed");

    assert_eq!(
        pk.installed_version("a").await.unwrap().as_deref(),
        Some("1.1")
    );
    assert_eq!(
        pk.installed_version("b").await.unwrap().as_deref(),
        Some("2.1")
    );
    assert_eq!(
        pk.installed_version("c").await.unwrap().as_deref(),
        Some("3.1")
    );

    // All updates cleared
    assert!(pk.check_updates().await.unwrap().is_empty());
}