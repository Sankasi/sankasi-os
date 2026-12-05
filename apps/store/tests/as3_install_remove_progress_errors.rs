//! AS3 tests: install/remove with progress bar, polkit prompt simulation,
//! and clear error messages for network down, package conflict, and auth cancelled.
//!
//! Uses FakePackageKit's fail_next() to inject each error type at specific
//! transaction stages, verifying that:
//! - Progress callbacks fire with correct percentages and status strings
//! - Each PkError variant produces a distinct, user-friendly message
//! - Failed operations leave the system state unchanged
//! - The error classifier correctly categorises pkcon output strings

use sankasi_store::store_core::packagekit::{
 FakePackageKit, InstallProgress, PackageKitBackend, PkError,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Progress bar: verify progress callbacks fire during install/remove
// ---------------------------------------------------------------------------

#[tokio::test]
async fn install_fires_progress_callbacks_with_increasing_percentages() {
 let pk = FakePackageKit::new();
 pk.add_available("test-pkg", "1.0");

 let progress_count = Arc::new(AtomicUsize::new(0));
 let last_percent = Arc::new(std::sync::Mutex::new(0u8));
 let pc = progress_count.clone();
 let lp = last_percent.clone();

 pk.install("test-pkg", move |p| {
 pc.fetch_add(1, Ordering::Relaxed);
 if let Some(pct) = p.percent {
 let mut prev = lp.lock().unwrap();
 assert!(pct >= *prev, "progress percentage must not decrease: {} < {}", pct, *prev);
 *prev = pct;
 }
 })
 .await
 .expect("install should succeed");

 assert!(
 progress_count.load(Ordering::Relaxed) >= 2,
 "should have received at least 2 progress updates during install"
 );
 assert_eq!(*last_percent.lock().unwrap(), 100, "final progress should be 100%");
}

#[tokio::test]
async fn remove_fires_progress_callbacks() {
 let pk = FakePackageKit::new();
 pk.add_available("rm-pkg", "2.0");
 pk.set_installed("rm-pkg", "1.0");

 let progress_count = Arc::new(AtomicUsize::new(0));
 let pc = progress_count.clone();

 pk.remove("rm-pkg", move |_p| {
 pc.fetch_add(1, Ordering::Relaxed);
 })
 .await
 .expect("remove should succeed");

 assert!(
 progress_count.load(Ordering::Relaxed) >= 1,
 "should have received at least 1 progress update during remove"
 );
}

#[tokio::test]
async fn install_progress_status_strings_are_meaningful() {
 let pk = FakePackageKit::new();
 pk.add_available("status-pkg", "1.0");

 let statuses: Arc<std::sync::Mutex<Vec<String>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
 let st = statuses.clone();

 pk.install("status-pkg", move |p| {
 st.lock().unwrap().push(p.status.clone());
 })
 .await
 .unwrap();

 let s = statuses.lock().unwrap();
 assert!(!s.is_empty(), "should have progress status strings");
 // First status should indicate downloading or similar early stage
 assert!(
 s[0].to_lowercase().contains("download") || s[0].to_lowercase().contains("resolv"),
 "first progress status should be 'Downloading' or 'Resolving', got: {}",
 s[0]
 );
 // Last status should indicate completion
 assert!(
 s.last().unwrap().to_lowercase().contains("finish"),
 "last progress status should be 'Finished', got: {}",
 s.last().unwrap()
 );
}

// ---------------------------------------------------------------------------
// Auth cancelled (polkit prompt denied)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn auth_cancelled_error_on_install() {
 let pk = FakePackageKit::new();
 pk.add_available("auth-pkg", "1.0");
 pk.fail_next(PkError::AuthCancelled);

 let result = pk.install("auth-pkg", |_| {}).await;
 assert_eq!(result, Err(PkError::AuthCancelled));
 assert!(!pk.is_installed("auth-pkg").await.unwrap(), "package must NOT be installed after auth cancel");
}

#[tokio::test]
async fn auth_cancelled_error_on_remove() {
 let pk = FakePackageKit::new();
 pk.set_installed("auth-rm", "1.0");
 pk.fail_next(PkError::AuthCancelled);

 let result = pk.remove("auth-rm", |_| {}).await;
 assert_eq!(result, Err(PkError::AuthCancelled));
 assert!(pk.is_installed("auth-rm").await.unwrap(), "package must still be installed after auth cancel on remove");
}

#[tokio::test]
async fn auth_cancelled_user_message_mentions_privileges() {
 let msg = PkError::AuthCancelled.user_message();
 assert!(
 msg.to_lowercase().contains("authentication") || msg.to_lowercase().contains("privilege"),
 "auth cancelled message should mention authentication/privileges: {}",
 msg
 );
}

// ---------------------------------------------------------------------------
// Network down
// ---------------------------------------------------------------------------

#[tokio::test]
async fn network_down_error_on_install() {
 let pk = FakePackageKit::new();
 pk.add_available("net-pkg", "1.0");
 pk.fail_next(PkError::NetworkDown("temporary failure resolving apt.sankasi.org".into()));

 let result = pk.install("net-pkg", |_| {}).await;
 match &result {
 Err(PkError::NetworkDown(detail)) => {
 assert!(detail.contains("resolving"), "network error detail should mention DNS: {}", detail);
 }
 other => panic!("expected NetworkDown error, got: {:?}", other),
 }
 assert!(!pk.is_installed("net-pkg").await.unwrap());
}

#[tokio::test]
async fn network_down_user_message_mentions_connection() {
 let err = PkError::NetworkDown("connection refused".into());
 let msg = err.user_message();
 assert!(
 msg.to_lowercase().contains("network") || msg.to_lowercase().contains("connection"),
 "network error message should mention network/connection: {}",
 msg
 );
}

// ---------------------------------------------------------------------------
// Package conflict
// ---------------------------------------------------------------------------

#[tokio::test]
async fn package_conflict_error_on_install() {
 let pk = FakePackageKit::new();
 pk.add_available("conflict-pkg", "2.0");
 pk.fail_next(PkError::PackageConflict("conflict-pkg breaks existing-lib (>= 3.0)".into()));

 let result = pk.install("conflict-pkg", |_| {}).await;
 match &result {
 Err(PkError::PackageConflict(detail)) => {
 assert!(detail.contains("breaks"), "conflict detail should mention what it breaks: {}", detail);
 }
 other => panic!("expected PackageConflict error, got: {:?}", other),
 }
 assert!(!pk.is_installed("conflict-pkg").await.unwrap());
}

#[tokio::test]
async fn package_conflict_user_message_suggests_update() {
 let err = PkError::PackageConflict("some conflict".into());
 let msg = err.user_message();
 assert!(
 msg.to_lowercase().contains("conflict") || msg.to_lowercase().contains("update"),
 "conflict message should suggest updating: {}",
 msg
 );
}

// ---------------------------------------------------------------------------
// Error classifier: verify classify_pkcon_output maps strings correctly
// ---------------------------------------------------------------------------

#[test]
fn classify_auth_cancelled_from_stderr() {
 let err = PkError::classify_pkcon_output("Authentication cancelled by user", "");
 assert_eq!(err, PkError::AuthCancelled);
}

#[test]
fn classify_not_authorized_as_auth_cancelled() {
 let err = PkError::classify_pkcon_output("Not authorized to perform this action", "");
 assert_eq!(err, PkError::AuthCancelled);
}

#[test]
fn classify_network_error() {
 let err = PkError::classify_pkcon_output("Could not resolve host: apt.sankasi.org", "");
 match err {
 PkError::NetworkDown(_) => {}
 other => panic!("expected NetworkDown, got: {:?}", other),
 }
}

#[test]
fn classify_temporary_failure_as_network() {
 let err = PkError::classify_pkcon_output("Temporary failure in name resolution", "");
 match err {
 PkError::NetworkDown(_) => {}
 other => panic!("expected NetworkDown, got: {:?}", other),
 }
}

#[test]
fn classify_dependency_conflict() {
 let err = PkError::classify_pkcon_output("pkg-a depends on libfoo (>= 2.0) but it is not going to be installed", "");
 match err {
 PkError::PackageConflict(_) => {}
 other => panic!("expected PackageConflict, got: {:?}", other),
 }
}

#[test]
fn classify_breaks_as_conflict() {
 let err = PkError::classify_pkcon_output("Installing pkg-b breaks existing-pkg", "");
 match err {
 PkError::PackageConflict(_) => {}
 other => panic!("expected PackageConflict, got: {:?}", other),
 }
}

#[test]
fn classify_generic_failure_as_transaction_failed() {
 let err = PkError::classify_pkcon_output("dpkg returned error code 1", "");
 match err {
 PkError::TransactionFailed(_) => {}
 other => panic!("expected TransactionFailed, got: {:?}", other),
 }
}

#[test]
fn classify_connection_refused_as_network() {
 let err = PkError::classify_pkcon_output("Connection refused", "");
 match err {
 PkError::NetworkDown(_) => {}
 other => panic!("expected NetworkDown, got: {:?}", other),
 }
}

// ---------------------------------------------------------------------------
// State integrity: failed operations must not mutate state
// ---------------------------------------------------------------------------

#[tokio::test]
async fn failed_install_does_not_modify_installed_state() {
 let pk = FakePackageKit::new();
 pk.add_available("fail-pkg", "1.0");
 pk.set_installed("existing", "5.0");

 pk.fail_next(PkError::NetworkDown("timeout".into()));
 let _ = pk.install("fail-pkg", |_| {}).await;

 assert!(!pk.is_installed("fail-pkg").await.unwrap(), "failed install must not add package");
 assert!(pk.is_installed("existing").await.unwrap(), "existing packages must be unaffected");
}

#[tokio::test]
async fn failed_remove_does_not_modify_installed_state() {
 let pk = FakePackageKit::new();
 pk.set_installed("keep-pkg", "1.0");

 pk.fail_next(PkError::PackageConflict("cannot remove".into()));
 let _ = pk.remove("keep-pkg", |_| {}).await;

 assert!(pk.is_installed("keep-pkg").await.unwrap(), "failed remove must not uninstall package");
}

// ---------------------------------------------------------------------------
// All error variants produce non-empty user messages
// ---------------------------------------------------------------------------

#[test]
fn all_error_variants_have_non_empty_user_messages() {
 let errors = vec![
 PkError::NotFound("test".into()),
 PkError::AuthCancelled,
 PkError::NetworkDown("dns fail".into()),
 PkError::PackageConflict("dep issue".into()),
 PkError::TransactionFailed("generic".into()),
 PkError::ConnectionError("bus gone".into()),
 ];
 for err in &errors {
 let msg = err.user_message();
 assert!(!msg.is_empty(), "{:?} should have a non-empty user message", err);
 assert!(msg.len() > 5, "{:?} user message too short: '{}'", err, msg);
 }
}
// ---------------------------------------------------------------------------
// BL180: cancel in-progress transactions
// ---------------------------------------------------------------------------

#[tokio::test]
async fn cancel_during_install_returns_transaction_failed() {
    let pk = FakePackageKit::new();
    pk.add_available("cancel-pkg", "1.0");

    // Cancel before install starts — the first progress callback checks the flag.
    pk.cancel().await.unwrap();

    let result = pk.install("cancel-pkg", |_| {}).await;
    match &result {
        Err(PkError::TransactionFailed(msg)) => {
            assert!(
                msg.to_lowercase().contains("cancel"),
                "cancel error message should mention cancellation: {}",
                msg
            );
        }
        other => panic!("expected TransactionFailed from cancel, got: {:?}", other),
    }
    // Package must NOT be installed after cancellation.
    assert!(
        !pk.is_installed("cancel-pkg").await.unwrap(),
        "cancelled install must not leave package installed"
    );
}

#[tokio::test]
async fn cancel_during_remove_keeps_package_installed() {
    let pk = FakePackageKit::new();
    pk.set_installed("cancel-rm", "2.0");

    pk.cancel().await.unwrap();

    let result = pk.remove("cancel-rm", |_| {}).await;
    assert!(result.is_err(), "cancelled remove should return an error");
    assert!(
        pk.is_installed("cancel-rm").await.unwrap(),
        "cancelled remove must keep the package installed"
    );
}

#[tokio::test]
async fn cancel_resets_after_failed_transaction() {
    let pk = FakePackageKit::new();
    pk.add_available("post-cancel", "1.0");

    // First: cancel and fail.
    pk.cancel().await.unwrap();
    assert!(pk.install("post-cancel", |_| {}).await.is_err());

    // Second: install without cancel should succeed (flag was reset).
    pk.install("post-cancel", |_| {}).await.expect(
        "install after cancelled install should succeed (cancel flag resets)"
    );
    assert!(pk.is_installed("post-cancel").await.unwrap());
}

#[tokio::test]
async fn cancel_during_update_all_returns_error() {
    let pk = FakePackageKit::new();
    pk.set_installed("upd-pkg", "1.0");
    pk.add_update("upd-pkg", "2.0");

    pk.cancel().await.unwrap();

    let result = pk.update_all(|_| {}).await;
    assert!(result.is_err(), "cancelled update_all should return an error");
    // Version should remain unchanged.
    assert_eq!(
        pk.installed_version("upd-pkg").await.unwrap().as_deref(),
        Some("1.0"),
        "cancelled update must not change package version"
    );
}
// ---------------------------------------------------------------------------
