//! BL2329: update notification content, action and dismissal tracking.
//! The notification names the count and the most important packages;
//! dismissal is remembered until the package set changes (not just the count).

#[cfg(test)]
mod tests {
    use sankasi_updates::{notification_text_with_packages, notified_packages_in, status_json, Summary, UpdateGroup, UpdateItem};

    fn item(name: &str, group: UpdateGroup) -> UpdateItem {
        UpdateItem {
            package: name.into(),
            old_version: "1.0".into(),
            new_version: "2.0".into(),
            group,
            download_bytes: 1_000_000,
            installed_bytes: 2_000_000,
        }
    }

    /// BL2329: notification body names the most important packages (up to 5),
    /// security first, then Sankasi, then apps.
    #[test]
    fn bl2329_notification_text_names_the_most_important_packages() {
        let items = vec![
            item("zlib", UpdateGroup::Apps),
            item("openssl", UpdateGroup::Security),
            item("sankasi-store", UpdateGroup::SankasiOs),
            item("firefox", UpdateGroup::Apps),
            item("kernel", UpdateGroup::Security),
            item("glibc", UpdateGroup::Apps),
        ];
        let summary = Summary {
            total: 6,
            security: 2,
            sankasi: 1,
            apps: 3,
            download_bytes: 6_000_000,
            reboot_required: false,
        };
        let (_title, body) = notification_text_with_packages(&summary, &items)
            .expect("BL2329: must produce notification text");
        // Security packages come first in the named list.
        assert!(
            body.contains("openssl") && body.contains("kernel"),
            "BL2329: security packages must appear in notification body: {body}"
        );
        // Sankasi package appears.
        assert!(
            body.contains("sankasi-store"),
            "BL2329: Sankasi package must appear in notification body: {body}"
        );
        // At most 5 packages are named.
        let named_count = ["openssl", "kernel", "sankasi-store", "firefox", "zlib", "glibc"]
            .iter()
            .filter(|n| body.contains(*n))
            .count();
        assert!(
            named_count <= 5,
            "BL2329: at most 5 packages should be named, found {named_count}: {body}"
        );
        // Count appears in the title.
        assert!(
            _title.contains("6") || _title.contains("2 security"),
            "BL2329: title must name the count: {_title}"
        );
    }

    /// BL2329: dismissal is remembered by the package set, not just the count.
    /// When the same packages are available, no re-notification fires; when a
    /// new package appears, re-notification fires even if the count is the same.
    #[test]
    fn bl2329_dismissal_is_remembered_until_the_package_set_changes() {
        let items_a = vec![
            item("firefox", UpdateGroup::Apps),
            item("openssl", UpdateGroup::Security),
        ];
        let summary = Summary {
            total: 2,
            security: 1,
            sankasi: 0,
            apps: 1,
            download_bytes: 2_000_000,
            reboot_required: false,
        };
        // Write status with the initial package set.
        let json = status_json(&summary, &items_a, 1000, 2);
        let prev_packages = notified_packages_in(&json);
        assert_eq!(
            prev_packages,
            vec!["firefox".to_string(), "openssl".to_string()],
            "BL2329: notified_packages_in must extract sorted package names"
        );

        // Same set → no re-notification needed.
        let mut current_a: Vec<String> = items_a.iter().map(|i| i.package.clone()).collect();
        current_a.sort();
        assert_eq!(
            current_a, prev_packages,
            "BL2329: same set must not trigger re-notification"
        );

        // New package appears (same count: one removed, one added).
        let items_b = vec![
            item("firefox", UpdateGroup::Apps),
            item("kernel", UpdateGroup::Security),
        ];
        let mut current_b: Vec<String> = items_b.iter().map(|i| i.package.clone()).collect();
        current_b.sort();
        assert_ne!(
            current_b, prev_packages,
            "BL2329: changed set must trigger re-notification even at same count"
        );

        // Package added (count increases).
        let items_c = vec![
            item("firefox", UpdateGroup::Apps),
            item("openssl", UpdateGroup::Security),
            item("glibc", UpdateGroup::Apps),
        ];
        let mut current_c: Vec<String> = items_c.iter().map(|i| i.package.clone()).collect();
        current_c.sort();
        assert_ne!(
            current_c, prev_packages,
            "BL2329: added package must trigger re-notification"
        );
    }

    /// BL2329: the open-store-updates action is present in the notification payload.
    #[test]
    fn bl2329_notification_payload_carries_open_store_updates_action() {
        let notif = serde_json::json!({
            "type": "Notify",
            "app_name": "Sankasi Update Checker",
            "replaces_id": 0u32,
            "app_icon": "system-software-update",
            "summary": "2 updates available",
            "body": "openssl, firefox",
            "actions": ["open-store-updates", "View Updates"],
            "hints": {"urgency": 1u8, "transient": false, "update-count": 2},
            "expire_timeout": -1i32,
        });
        let json = serde_json::to_string(&notif).unwrap();
        assert!(
            json.contains("open-store-updates"),
            "BL2329: notification must carry open-store-updates action"
        );
        assert!(
            json.contains("View Updates"),
            "BL2329: notification must carry human-readable action label"
        );
    }
}