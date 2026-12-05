//! BL489 tests: Open a local .deb in the App Store — show name, version, size
//! and a clear warning when it is not from a configured repo; install via
//! PackageKit with progress.
//!
//! Uses FakePackageKit to verify:
//! - install_local_deb returns correct LocalDebInfo metadata
//! - from_configured_repo flag distinguishes sideloaded vs repo packages
//! - install_local_deb fires progress callbacks reaching 100%
//! - installed version is recorded after successful local install
//! - missing/unregistered .deb path returns NotFound
//! - error injection (fail_next) propagates before installation

use sankasi_store::store_core::packagekit::{
    FakePackageKit, InstallProgress, LocalDebInfo, PackageKitBackend, PkError,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Metadata extraction
// ---------------------------------------------------------------------------

#[tokio::test]
async fn bl489_install_local_deb_returns_name_version_size() {
    let pk = FakePackageKit::new();
    pk.add_local_deb(
        "/tmp/example-app_1.2.3_amd64.deb",
        LocalDebInfo {
            name: "example-app".into(),
            version: "1.2.3".into(),
            size_bytes: 4_500_000,
            from_configured_repo: true,
        },
    );

    let info = pk
        .install_local_deb("/tmp/example-app_1.2.3_amd64.deb", |_| {})
        .await
        .expect("local deb install should succeed");

    assert_eq!(info.name, "example-app");
    assert_eq!(info.version, "1.2.3");
    assert_eq!(info.size_bytes, 4_500_000);
}

#[tokio::test]
async fn bl489_local_deb_from_configured_repo_flag_true() {
    let pk = FakePackageKit::new();
    pk.add_local_deb(
        "/tmp/repo-pkg_2.0.deb",
        LocalDebInfo {
            name: "repo-pkg".into(),
            version: "2.0".into(),
            size_bytes: 1_000_000,
            from_configured_repo: true,
        },
    );

    let info = pk
        .install_local_deb("/tmp/repo-pkg_2.0.deb", |_| {})
        .await
        .unwrap();

    assert!(
        info.from_configured_repo,
        "packages from configured repos must report from_configured_repo=true"
    );
}

#[tokio::test]
async fn bl489_sideloaded_deb_reports_not_from_configured_repo() {
    let pk = FakePackageKit::new();
    pk.add_local_deb(
        "/home/user/Downloads/custom-tool_0.9.deb",
        LocalDebInfo {
            name: "custom-tool".into(),
            version: "0.9".into(),
            size_bytes: 512_000,
            from_configured_repo: false,
        },
    );

    let info = pk
        .install_local_deb("/home/user/Downloads/custom-tool_0.9.deb", |_| {})
        .await
        .unwrap();

    assert!(
        !info.from_configured_repo,
        "sideloaded .debs must report from_configured_repo=false so the UI can show a warning"
    );
}

// ---------------------------------------------------------------------------
// Installation side effects
// ---------------------------------------------------------------------------

#[tokio::test]
async fn bl489_install_local_deb_records_installed_version() {
    let pk = FakePackageKit::new();
    pk.add_local_deb(
        "/tmp/myapp_3.1.deb",
        LocalDebInfo {
            name: "myapp".into(),
            version: "3.1".into(),
            size_bytes: 2_000_000,
            from_configured_repo: true,
        },
    );

    pk.install_local_deb("/tmp/myapp_3.1.deb", |_| {})
        .await
        .unwrap();

    assert_eq!(
        pk.installed_version("myapp").await.unwrap().as_deref(),
        Some("3.1"),
        "installed version must match the .deb metadata after install"
    );
}

#[tokio::test]
async fn bl489_install_local_deb_fires_progress_to_100() {
    let pk = FakePackageKit::new();
    pk.add_local_deb(
        "/tmp/prog_1.0.deb",
        LocalDebInfo {
            name: "prog".into(),
            version: "1.0".into(),
            size_bytes: 800_000,
            from_configured_repo: true,
        },
    );

    let last_percent = Arc::new(std::sync::Mutex::new(0u8));
    let lp = last_percent.clone();

    pk.install_local_deb("/tmp/prog_1.0.deb", move |p| {
        if let Some(pct) = p.percent {
            *lp.lock().unwrap() = pct;
        }
    })
    .await
    .unwrap();

    assert_eq!(
        *last_percent.lock().unwrap(),
        100,
        "final progress must be 100%"
    );
}

#[tokio::test]
async fn bl489_install_local_deb_fires_multiple_progress_callbacks() {
    let pk = FakePackageKit::new();
    pk.add_local_deb(
        "/tmp/multi_1.0.deb",
        LocalDebInfo {
            name: "multi".into(),
            version: "1.0".into(),
            size_bytes: 500_000,
            from_configured_repo: true,
        },
    );

    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();

    pk.install_local_deb("/tmp/multi_1.0.deb", move |_| {
        c.fetch_add(1, Ordering::Relaxed);
    })
    .await
    .unwrap();

    assert!(
        count.load(Ordering::Relaxed) >= 2,
        "install_local_deb must fire at least start and finish progress callbacks"
    );
}

#[tokio::test]
async fn bl489_install_local_deb_records_operation() {
    let pk = FakePackageKit::new();
    pk.add_local_deb(
        "/tmp/audit_1.0.deb",
        LocalDebInfo {
            name: "audit".into(),
            version: "1.0".into(),
            size_bytes: 100_000,
            from_configured_repo: true,
        },
    );

    pk.install_local_deb("/tmp/audit_1.0.deb", |_| {})
        .await
        .unwrap();

    let ops = pk.operations();
    assert!(
        ops.iter()
            .any(|op| matches!(op, sankasi_store::store_core::packagekit::FakeOp::InstallLocalDeb(p) if p == "/tmp/audit_1.0.deb")),
        "install_local_deb must record an InstallLocalDeb operation with the path"
    );
}

// ---------------------------------------------------------------------------
// Error handling
// ---------------------------------------------------------------------------

#[tokio::test]
async fn bl489_install_local_deb_unknown_path_returns_not_found() {
    let pk = FakePackageKit::new();

    let result = pk
        .install_local_deb("/nonexistent/path.deb", |_| {})
        .await;

    assert!(
        matches!(result, Err(PkError::NotFound(_))),
        "unregistered .deb path must return NotFound, got {:?}",
        result
    );
}

#[tokio::test]
async fn bl489_install_local_deb_respects_fail_next() {
    let pk = FakePackageKit::new();
    pk.add_local_deb(
        "/tmp/fail_1.0.deb",
        LocalDebInfo {
            name: "fail".into(),
            version: "1.0".into(),
            size_bytes: 200_000,
            from_configured_repo: true,
        },
    );
    pk.fail_next(PkError::AuthCancelled);

    let result = pk
        .install_local_deb("/tmp/fail_1.0.deb", |_| {})
        .await;

    assert_eq!(
        result,
        Err(PkError::AuthCancelled),
        "fail_next error must propagate before installation"
    );

    // Package must NOT be installed after a failed attempt
    assert!(
        !pk.is_installed("fail").await.unwrap(),
        "package must not be installed after auth-cancelled local deb install"
    );
}

#[tokio::test]
async fn bl489_install_local_deb_zero_size_is_valid() {
    let pk = FakePackageKit::new();
    pk.add_local_deb(
        "/tmp/tiny_0.1.deb",
        LocalDebInfo {
            name: "tiny".into(),
            version: "0.1".into(),
            size_bytes: 0,
            from_configured_repo: false,
        },
    );

    let info = pk
        .install_local_deb("/tmp/tiny_0.1.deb", |_| {})
        .await
        .unwrap();

    assert_eq!(info.size_bytes, 0, "zero size is valid when Installed-Size is absent");
    assert!(pk.is_installed("tiny").await.unwrap());
}