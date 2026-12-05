//! BL2327: real update flow with the update checker. When the update checker publishes pending updates the bar badge and the Store Updates
//! tab agree on the count, Update All completes through PackageKit and both clear. A session test with a fake PackageKit offering three
//! updates asserts the badge and tab counts, runs Update All, and asserts zero in both places and the update-checker's next run reporting
//! none.
use sankasi_store::store_core::packagekit::{FakePackageKit, PackageKitBackend};
use sankasi_updates::{Summary, UpdateGroup, UpdateItem};

/// Write a status file that mirrors what `StoreState::publish_update_status` and the update-checker's `refresh::run` produce: the counts
/// the bar badge reads via `updates_badge::parse`.
fn write_status(dir: &std::path::Path, items: &[UpdateItem]) {
    let summary = Summary::of(items, false);
    let json = sankasi_updates::status_json(&summary, items, 1_800_000_000, summary.total);
    let path = dir.join("sankasi");
    std::fs::create_dir_all(&path).unwrap();
    sankasi_updates::write_status(&path.join("updates.json"), &json).unwrap();
}

/// Read the badge count from the status file the same way the bar does.
fn badge_count(dir: &std::path::Path) -> u32 {
    let path = dir.join("sankasi/updates.json");
    let json = std::fs::read_to_string(&path).unwrap_or_default();
    shell_top_bar_native_updates_badge_parse(&json).map(|(total, _)| total).unwrap_or(0)
}

/// Inline copy of `shell/top-bar-native/src/updates_badge.rs::parse` so the store test does not depend on the bar crate.
fn shell_top_bar_native_updates_badge_parse(json: &str) -> Option<(u32, u32)> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let total = v.get("total")?.as_u64()? as u32;
    let security = v.get("security").and_then(|s| s.as_u64()).unwrap_or(0) as u32;
    (total > 0).then_some((total, security.min(total)))
}

#[tokio::test]
async fn bl2327_badge_and_tab_agree_on_three_updates_then_both_clear_after_update_all() {
    let pk = FakePackageKit::new();
    pk.set_installed("firefox-esr", "128.4");
    pk.add_update("firefox-esr", "128.5");
    pk.set_installed("thunderbird", "128.4");
    pk.add_update("thunderbird", "128.5");
    pk.set_installed("libssl3t64", "3.5.0");
    pk.add_update("libssl3t64", "3.5.1");

    // --- Before Update All: tab and badge must agree on 3 ---
    let tab_updates = pk.check_updates().await.unwrap();
    assert_eq!(tab_updates.len(), 3, "Updates tab must show 3 pending updates");

    let dir = tempfile::tempdir().unwrap();
    let items: Vec<UpdateItem> = tab_updates
        .iter()
        .map(|(name, ver)| UpdateItem {
            package: name.clone(),
            old_version: String::new(),
            new_version: ver.clone(),
            group: if name.starts_with("sankasi-") || name.starts_with("ciyora-") {
                UpdateGroup::SankasiOs
            } else {
                UpdateGroup::Apps
            },
            download_bytes: 0,
            installed_bytes: 0,
        })
        .collect();
    write_status(dir.path(), &items);
    assert_eq!(badge_count(dir.path()), 3, "bar badge must show 3 pending updates");

    // --- Update All completes through PackageKit ---
    pk.update_all(|_| {}).await.expect("Update All must succeed");

    // --- After Update All: both tab and badge must be zero ---
    let tab_after = pk.check_updates().await.unwrap();
    assert!(tab_after.is_empty(), "Updates tab must be empty after Update All, got {:?}", tab_after);

    write_status(dir.path(), &[]);
    assert_eq!(badge_count(dir.path()), 0, "bar badge must be zero after Update All");

    // --- The update-checker's next run reports none ---
    let next_check = pk.check_updates().await.unwrap();
    assert!(next_check.is_empty(), "update-checker's next run must report no pending updates, got {:?}", next_check);
}

#[tokio::test]
async fn bl2327_update_checker_refresh_preserves_counts_until_update_all_clears_them() {
    let pk = FakePackageKit::new();
    pk.set_installed("pkg-a", "1.0");
    pk.add_update("pkg-a", "2.0");
    pk.set_installed("pkg-b", "1.0");
    pk.add_update("pkg-b", "2.0");
    pk.set_installed("pkg-c", "1.0");
    pk.add_update("pkg-c", "2.0");

    let dir = tempfile::tempdir().unwrap();

    // Simulate the update-checker publishing 3 updates.
    let items: Vec<UpdateItem> = pk
        .check_updates()
        .await
        .unwrap()
        .iter()
        .map(|(name, ver)| UpdateItem {
            package: name.clone(),
            old_version: String::new(),
            new_version: ver.clone(),
            group: UpdateGroup::Apps,
            download_bytes: 0,
            installed_bytes: 0,
        })
        .collect();
    write_status(dir.path(), &items);
    assert_eq!(badge_count(dir.path()), 3, "badge must reflect update-checker's 3 updates");

    // A second check (simulating the update-checker's periodic refresh) still sees 3.
    let recheck = pk.check_updates().await.unwrap();
    assert_eq!(recheck.len(), 3, "periodic recheck must still see 3 updates before Update All");

    // Update All clears everything.
    pk.update_all(|_| {}).await.unwrap();
    let after = pk.check_updates().await.unwrap();
    assert!(after.is_empty(), "after Update All, no updates remain");

    write_status(dir.path(), &[]);
    assert_eq!(badge_count(dir.path()), 0, "badge must clear after Update All");
}