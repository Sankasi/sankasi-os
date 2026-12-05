//! BL525: hourly metadata refresh, independent of the notification preference.
use sankasi_updates::{Summary, UpdateGroup, UpdateItem};
use std::path::Path;

pub const INTERVAL: u64 = 3600;

fn saved(path: &Path) -> serde_json::Value {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_else(|| serde_json::json!({}))
}

pub fn due(path: &Path, now: u64) -> bool {
    saved(path)
        .get("cache_refreshed_at")
        .and_then(|v| v.as_u64())
        .and_then(|last| now.checked_sub(last))
        .is_none_or(|age| age >= INTERVAL)
}

/// Publish only a complete successful refresh and query. A failed/offline query
/// leaves the previous badge and retry timestamp intact.
pub async fn run(conn: &zbus::Connection, path: &Path, now: u64) -> anyhow::Result<bool> {
    if !due(path, now) {
        return Ok(false);
    }
    super::packagekit::refresh_cache(conn).await?;
    let packages = super::packagekit::get_updates_on(conn).await?;
    let items: Vec<_> = packages
        .into_iter()
        .map(|pkg| UpdateItem {
            group: if pkg.name.starts_with("sankasi-") || pkg.name.starts_with(sankasi_env::legacy::NAME_PREFIX) {
                UpdateGroup::SankasiOs
            } else {
                UpdateGroup::Apps
            },
            package: pkg.name,
            old_version: String::new(),
            new_version: pkg.version,
            download_bytes: 0,
            installed_bytes: 0,
        })
        .collect();
    let summary = Summary::of(&items, sankasi_updates::reboot_required().is_some());
    // Re-read after the transaction so concurrent Store checks are preserved.
    // An hourly cache refresh must not postpone daily/weekly notification checks.
    let previous = saved(path);
    let checked_at = previous
        .get("checked_at")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let notified = previous
        .get("notified_total")
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
        .min(summary.total as u64) as usize;
    let mut status: serde_json::Value = serde_json::from_str(&sankasi_updates::status_json(
        &summary, &items, checked_at, notified,
    ))?;
    status["cache_refreshed_at"] = now.into();
    sankasi_updates::write_status(path, &serde_json::to_string(&status)?)?;
    Ok(true)
}
