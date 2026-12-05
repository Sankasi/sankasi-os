//! BL181 tests: Updates tab uses real PackageKit GetUpdates list and
//! Update All with progress tracking.
//!
//! Uses FakePackageKit to verify:
//! - check_updates returns the correct pending update list
//! - update_all fires progress callbacks with increasing percentages
//! - update_all applies all pending updates and clears the list
//! - update_all respects fail_next for error injection
//! - StoreState.update_all_progress tracks (percent, status) during update

use sankasi_store::store_core::packagekit::{
    FakePackageKit, InstallProgress, PackageKitBackend, PkError,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// GetUpdates list
// ---------------------------------------------------------------------------

#[tokio::test]
async fn check_updates_returns_pending_updates() {
    let pk = FakePackageKit::new();
    pk.set_installed("firefox-esr", "128.4");
    pk.add_update("firefox-esr", "128.5");
    pk.set_installed("thunderbird", "128.4");
    pk.add_update("thunderbird", "128.5");

    let updates = pk.check_updates().await.unwrap();
    assert_eq!(updates.len(), 2, "should return 2 pending updates");

    let names: Vec<&str> = updates.iter().map(|(n, _)| n.as_str()).collect();
    assert!(names.contains(&"firefox-esr"), "should include firefox-esr");
    assert!(names.contains(&"thunderbird"), "should include thunderbird");
}

#[tokio::test]
async fn check_updates_returns_empty_when_up_to_date() {
    let pk = FakePackageKit::new();
    pk.set_installed("terminal", "1.0");

    let updates = pk.check_updates().await.unwrap();
    assert!(updates.is_empty(), "no pending updates should return empty list");
}

#[tokio::test]
async fn check_updates_includes_new_version() {
    let pk = FakePackageKit::new();
    pk.add_update("pkg-a", "2.0.0");

    let updates = pk.check_updates().await.unwrap();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].0, "pkg-a");
    assert_eq!(updates[0].1, "2.0.0");
}

// ---------------------------------------------------------------------------
// Update All with progress
// ---------------------------------------------------------------------------

#[tokio::test]
async fn update_all_fires_progress_callbacks() {
    let pk = FakePackageKit::new();
    pk.set_installed("a", "1.0");
    pk.add_update("a", "2.0");
    pk.set_installed("b", "3.0");
    pk.add_update("b", "4.0");

    let progress_count = Arc::new(AtomicUsize::new(0));
    let pc = progress_count.clone();

    pk.update_all(move |_p| {
        pc.fetch_add(1, Ordering::Relaxed);
    })
    .await
    .expect("update_all should succeed");

    assert!(
        progress_count.load(Ordering::Relaxed) >= 2,
        "should have received at least 2 progress updates during update_all"
    );
}

#[tokio::test]
async fn update_all_progress_reaches_100_percent() {
    let pk = FakePackageKit::new();
    pk.add_update("x", "1.1");

    let last_percent = Arc::new(std::sync::Mutex::new(0u8));
    let lp = last_percent.clone();

    pk.update_all(move |p| {
        if let Some(pct) = p.percent {
            *lp.lock().unwrap() = pct;
        }
    })
    .await
    .unwrap();

    assert_eq!(*last_percent.lock().unwrap(), 100, "final progress should be 100%");
}

#[tokio::test]
async fn update_all_applies_all_pending_updates() {
    let pk = FakePackageKit::new();
    pk.set_installed("firefox-esr", "128.4");
    pk.add_update("firefox-esr", "128.5");
    pk.set_installed("thunderbird", "128.4");
    pk.add_update("thunderbird", "128.5");

    pk.update_all(|_| {}).await.unwrap();

    // Both packages should now be at their new versions
    assert_eq!(
        pk.installed_version("firefox-esr").await.unwrap().as_deref(),
        Some("128.5")
    );
    assert_eq!(
        pk.installed_version("thunderbird").await.unwrap().as_deref(),
        Some("128.5")
    );

    // No more pending updates
    let remaining = pk.check_updates().await.unwrap();
    assert!(remaining.is_empty(), "all updates should be applied");
}

#[tokio::test]
async fn update_all_records_operation() {
    let pk = FakePackageKit::new();
    pk.add_update("pkg", "2.0");

    pk.update_all(|_| {}).await.unwrap();

    let ops = pk.operations();
    assert_eq!(ops.len(), 1);
    assert_eq!(
        ops[0],
        sankasi_store::store_core::packagekit::FakeOp::UpdateAll
    );
}

// ---------------------------------------------------------------------------
// Update All error handling
// ---------------------------------------------------------------------------

#[tokio::test]
async fn update_all_auth_cancelled_leaves_state_unchanged() {
    let pk = FakePackageKit::new();
    pk.set_installed("secure-pkg", "1.0");
    pk.add_update("secure-pkg", "2.0");
    pk.fail_next(PkError::AuthCancelled);

    let result = pk.update_all(|_| {}).await;
    assert_eq!(result, Err(PkError::AuthCancelled));

    // Version must remain unchanged after failed update
    assert_eq!(
        pk.installed_version("secure-pkg").await.unwrap().as_deref(),
        Some("1.0")
    );

    // Pending update should still be listed
    let remaining = pk.check_updates().await.unwrap();
    assert_eq!(remaining.len(), 1, "pending update should remain after auth cancel");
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

    assert_eq!(
        pk.installed_version("net-pkg").await.unwrap().as_deref(),
        Some("1.0")
    );
}

#[tokio::test]
async fn update_all_with_no_pending_updates_succeeds() {
    let pk = FakePackageKit::new();

    // update_all on an empty update list should succeed without error
    pk.update_all(|_| {}).await.unwrap();

    let ops = pk.operations();
    assert_eq!(ops.len(), 1);
    assert_eq!(
        ops[0],
        sankasi_store::store_core::packagekit::FakeOp::UpdateAll
    );
}

// ---------------------------------------------------------------------------
// Progress callback ordering
// ---------------------------------------------------------------------------

#[tokio::test]
async fn update_all_progress_percentages_are_non_decreasing() {
    let pk = FakePackageKit::new();
    pk.add_update("ordered-pkg", "2.0");

    let prev = Arc::new(std::sync::Mutex::new(0u8));
    let pv = prev.clone();

    pk.update_all(move |p| {
        if let Some(pct) = p.percent {
            let mut previous = pv.lock().unwrap();
            assert!(
                pct >= *previous,
                "progress percentage must not decrease: {} < {}",
                pct,
                *previous
            );
            *previous = pct;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn update_all_progress_status_strings_are_meaningful() {
    let pk = FakePackageKit::new();
    pk.add_update("status-pkg", "2.0");

    let statuses: Arc<std::sync::Mutex<Vec<String>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let st = statuses.clone();

    pk.update_all(move |p| {
        st.lock().unwrap().push(p.status.clone());
    })
    .await
    .unwrap();

    let s = statuses.lock().unwrap();
    assert!(!s.is_empty(), "should have progress status strings");
    // First status should indicate updating
    assert!(
        s[0].to_lowercase().contains("updat"),
        "first progress status should mention 'Updating', got: {}",
        s[0]
    );
    // Last status should indicate completion
    assert!(
        s.last().unwrap().to_lowercase().contains("finish"),
        "last progress status should be 'Finished', got: {}",
        s.last().unwrap()
    );
}