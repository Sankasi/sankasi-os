//! Container integration test: install, remove, list updates, and list installed packages
//! via real PackageKit D-Bus.
//!
//! Covers AS3 (install/remove), AS4 (check_updates / list upgradable), and AS6
//! (list installed apps with remove). Requires a running D-Bus system bus, PackageKit,
//! and root or polkit privileges. Skips gracefully when prerequisites are absent.

use sankasi_store::store_core::packagekit::PackageKitBackend;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Check if PackageKit is available on this system.
fn packagekit_available() -> bool {
    Command::new("busctl")
        .args([
            "call",
            "org.freedesktop.PackageKit",
            "/org/freedesktop/PackageKit",
            "org.freedesktop.DBus.Peer",
            "Ping",
        ])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Check if we have sufficient privileges for package operations.
fn has_privileges() -> bool {
    let is_root = unsafe { libc::geteuid() == 0 };
    if is_root {
        return true;
    }
    Command::new("pkcheck")
        .args([
            "--action-id",
            "org.freedesktop.packagekit.install-untrusted",
            "--allow-user-interaction",
        ])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[tokio::test]
async fn install_and_remove_real_package_via_packagekit() {
    if !packagekit_available() {
        eprintln!("SKIP: PackageKit not available (no system bus or service)");
        return;
    }
    if !has_privileges() {
        eprintln!("SKIP: insufficient privileges for package operations");
        return;
    }

    use sankasi_store::dbus::RealPackageKit;

    let pk = RealPackageKit::new().expect("pkcon available");

    // Use `sl` — a tiny package (~30KB) that's safe to install/remove in tests.
    let test_pkg = "sl";

    // Ensure clean state: remove if already installed
    let was_installed = pk.is_installed(test_pkg).await.unwrap_or(false);
    if was_installed {
        eprintln!(
            "cleaning up: {} was already installed, removing first",
            test_pkg
        );
        pk.remove(test_pkg, |p| eprintln!("cleanup progress: {:?}", p))
            .await
            .expect("cleanup remove");
    }

    // Verify not installed
    assert!(
        !pk.is_installed(test_pkg).await.unwrap_or(true),
        "{} should not be installed before test",
        test_pkg
    );

    // Install — use an atomic counter since the callback must be Fn (not FnMut)
    let install_count = Arc::new(AtomicUsize::new(0));
    let ic = install_count.clone();
    pk.install(test_pkg, move |p| {
        eprintln!("install progress: {:?}%", p.percent);
        ic.fetch_add(1, Ordering::Relaxed);
    })
    .await
    .expect("install sl via PackageKit");

    // Verify installed
    assert!(
        pk.is_installed(test_pkg).await.unwrap_or(false),
        "{} should be installed after install()",
        test_pkg
    );

    // Verify we received at least one progress update
    assert!(
        install_count.load(Ordering::Relaxed) > 0,
        "should have received install progress updates"
    );

    // --- AS6: list installed packages and find our test package ---
    let installed = sankasi_store::dbus::list_installed_packages(&pk)
        .await
        .expect("list installed packages");
    eprintln!("AS6: {} packages installed on system", installed.len());

    let found_sl = installed.iter().any(|(name, _ver, _id)| name == test_pkg);
    assert!(
        found_sl,
        "AS6: '{}' should appear in list_installed_packages after install",
        test_pkg
    );

    // Remove
    let remove_count = Arc::new(AtomicUsize::new(0));
    let rc = remove_count.clone();
    pk.remove(test_pkg, move |p| {
        eprintln!("remove progress: {:?}%", p.percent);
        rc.fetch_add(1, Ordering::Relaxed);
    })
    .await
    .expect("remove sl via PackageKit");

    // Verify removed
    assert!(
        !pk.is_installed(test_pkg).await.unwrap_or(true),
        "{} should not be installed after remove()",
        test_pkg
    );

    assert!(
        remove_count.load(Ordering::Relaxed) > 0,
        "should have received remove progress updates"
    );

    // Verify no longer in installed list
    let installed_after = sankasi_store::dbus::list_installed_packages(&pk)
        .await
        .expect("list installed packages after remove");
    let still_found = installed_after.iter().any(|(name, _ver, _id)| name == test_pkg);
    assert!(
        !still_found,
        "AS6: '{}' should NOT appear in list_installed_packages after remove",
        test_pkg
    );

    eprintln!(
        "PASS: install, list-installed, and remove of '{}' completed successfully",
        test_pkg
    );
}

#[tokio::test]
async fn check_updates_returns_real_upgradable_packages() {
    if !packagekit_available() {
        eprintln!("SKIP: PackageKit not available");
        return;
    }

    use sankasi_store::dbus::RealPackageKit;

    let pk = RealPackageKit::new().expect("pkcon available");

    // AS4: check_updates should return a list of (package_name, new_version) pairs.
    // On a freshly updated system this may be empty — that's valid.
    let updates = pk.check_updates().await.expect("check_updates via PackageKit");
    eprintln!("AS4: {} upgradable packages found", updates.len());

    // Verify data integrity: each entry has a non-empty name and version
    for (name, version) in &updates {
        assert!(!name.is_empty(), "update entry must have a package name");
        assert!(!version.is_empty(), "update entry must have a version");
        eprintln!("  upgradable: {} → {}", name, version);
    }

    // If there are updates, verify the first one can be resolved
    if let Some((pkg_name, _ver)) = updates.first() {
        let is_installed = pk.is_installed(pkg_name).await.unwrap_or(false);
        eprintln!(
            "AS4: first upgradable package '{}' is_installed={}",
            pkg_name, is_installed
        );
        // An upgradable package should currently be installed (old version)
        assert!(
            is_installed,
            "AS4: upgradable package '{}' should be currently installed",
            pkg_name
        );
    }
}

#[tokio::test]
async fn appstream_catalog_loads_from_system() {
    use sankasi_store::dbus::load_appstream_catalog;

    let apps = load_appstream_catalog();

    // On a system with apt/appstream installed, we expect at least some metadata.
    // In minimal containers this may be empty — that's OK, just log it.
    if apps.is_empty() {
        eprintln!("NOTE: no AppStream metadata found (expected in minimal containers)");
    } else {
        eprintln!("loaded {} apps from system AppStream metadata", apps.len());
        // Verify basic data integrity
        for app in &apps {
            assert!(!app.package_name.is_empty(), "app must have a package name");
        }
    }
}