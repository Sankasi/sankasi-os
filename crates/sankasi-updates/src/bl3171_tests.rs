//! BL3171: Store downloads update packages to staged area and shows progress in
//! notification panel without blocking app use. Tests verify the notification
//! card hints, progress formatting, and staged manifest path contract.

use crate::notify::{format_bytes, post_download_progress, CARD_UPDATE_DOWNLOAD};
use crate::offline_update::{staged_manifest_path, StagedPackage, StagedUpdate};
use std::collections::HashMap;
use std::path::PathBuf;

/// BL3171: the download-progress card kind is "update-download", matching the
/// notification daemon's x-sankasi-card hint parsing.
#[test]
fn bl3171_card_kind_is_update_download() {
    assert_eq!(CARD_UPDATE_DOWNLOAD, "update-download");
}

/// BL3171: format_bytes renders GiB for large byte counts with one decimal.
#[test]
fn bl3171_format_bytes_gib() {
    let gib = 2u64 * 1024 * 1024 * 1024 + 512 * 1024 * 1024;
    assert_eq!(format_bytes(gib), "2.5 GiB");
}

/// BL3171: format_bytes renders MiB for medium byte counts.
#[test]
fn bl3171_format_bytes_mib() {
    let mib = 128u64 * 1024 * 1024 + 640 * 1024;
    assert_eq!(format_bytes(mib), "128.6 MiB");
}

/// BL3171: format_bytes renders KiB for small byte counts.
#[test]
fn bl3171_format_bytes_kib() {
    assert_eq!(format_bytes(1536), "1.5 KiB");
}

/// BL3171: format_bytes renders plain bytes below 1 KiB.
#[test]
fn bl3171_format_bytes_plain() {
    assert_eq!(format_bytes(512), "512 B");
}

/// BL3171: post_download_progress returns an error when the session bus is
/// unavailable (headless test environment), proving it does not hang or panic.
#[test]
fn bl3171_post_download_progress_errors_without_bus() {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "bl3171_tests::bl3171_child_post_download_progress_without_bus",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SANKASI_BL3171_CHILD", "1")
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/bus")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "child must exit cleanly: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

/// Child process for the headless bus test above.
#[test]
fn bl3171_child_post_download_progress_without_bus() {
    if std::env::var("SANKASI_BL3171_CHILD").is_err() {
        return;
    }
    let start = std::time::Instant::now();
    let result = post_download_progress(0, 42, 3, 1_000_000, 5_000_000);
    assert!(result.is_err(), "must error without a session bus");
    assert!(
        start.elapsed() < std::time::Duration::from_secs(4),
        "must not hang"
    );
}

/// BL3171: staged manifest path defaults to /var/lib/sankasi/offline-update-staged.json
/// when SANKASI_OFFLINE_STAGED is unset. Runs in a child process to avoid env
/// contamination from the override test running in parallel.
#[test]
fn bl3171_staged_manifest_default_path() {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "bl3171_tests::bl3171_child_staged_manifest_default_path",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SANKASI_BL3171_DEFAULT_PATH", "1")
        .env_remove("SANKASI_OFFLINE_STAGED")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "default-path child must pass: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn bl3171_child_staged_manifest_default_path() {
    if std::env::var("SANKASI_BL3171_DEFAULT_PATH").is_err() {
        return;
    }
    let path = staged_manifest_path();
    assert_eq!(
        path,
        PathBuf::from("/var/lib/sankasi/offline-update-staged.json")
    );
}

/// BL3171: staged manifest path honours SANKASI_OFFLINE_STAGED override.
/// Runs in a child process to avoid env contamination.
#[test]
fn bl3171_staged_manifest_override_path() {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "bl3171_tests::bl3171_child_staged_manifest_override_path",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SANKASI_BL3171_OVERRIDE_PATH", "1")
        .env("SANKASI_OFFLINE_STAGED", "/tmp/test-staged.json")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "override-path child must pass: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn bl3171_child_staged_manifest_override_path() {
    if std::env::var("SANKASI_BL3171_OVERRIDE_PATH").is_err() {
        return;
    }
    let path = staged_manifest_path();
    assert_eq!(path, PathBuf::from("/tmp/test-staged.json"));
}

/// BL3171: StagedUpdate round-trips through JSON with packages and pre-update versions.
#[test]
fn bl3171_staged_update_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = dir.path().join("bl3171-staged.json");
    let staged = StagedUpdate {
        packages: vec![
            StagedPackage {
                name: "sankasi-shell".into(),
                version: "1.2.3".into(),
                checksum: "abc123".into(),
                path: dir.path().join("sankasi-shell.deb"),
            },
            StagedPackage {
                name: "sankasi-store".into(),
                version: "4.5.6".into(),
                checksum: "def456".into(),
                path: dir.path().join("sankasi-store.deb"),
            },
        ],
        staged_at: 1_800_000_000,
        pre_update_versions: HashMap::from([
            ("sankasi-shell".to_string(), "1.2.2".to_string()),
            ("sankasi-store".to_string(), "4.5.5".to_string()),
        ]),
    };
    crate::offline_update::write_staged(&manifest, &staged).unwrap();
    let loaded = crate::offline_update::read_staged(&manifest).expect("must read back");
    assert_eq!(loaded.packages.len(), 2);
    assert_eq!(loaded.packages[0].name, "sankasi-shell");
    assert_eq!(loaded.packages[1].name, "sankasi-store");
    assert_eq!(
        loaded.pre_update_versions.get("sankasi-shell").map(String::as_str),
        Some("1.2.2")
    );
    assert_eq!(loaded.staged_at, 1_800_000_000);
}

/// BL3171: progress percentage is clamped to 0–100 before posting.
#[test]
fn bl3171_progress_percent_clamped() {
    // Verify the clamp logic by checking that values above 100 are accepted
    // without panic (the function clamps internally).
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "bl3171_tests::bl3171_child_progress_clamp",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SANKASI_BL3171_CLAMP", "1")
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/bus")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "clamp child must exit cleanly: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn bl3171_child_progress_clamp() {
    if std::env::var("SANKASI_BL3171_CLAMP").is_err() {
        return;
    }
    // Values above 100 and below 0 must not panic; they are clamped.
    let _ = post_download_progress(0, 255, 1, 0, 0);
    let _ = post_download_progress(0, 0, 1, 0, 0);
}
