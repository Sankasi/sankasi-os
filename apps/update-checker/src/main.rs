//! sankasi-update-checker — daily PackageKit update checker.
//!
//! Connects to org.freedesktop.PackageKit via D-Bus, checks for available
//! updates, and posts a notification via the sankasi-notifications Unix socket
//! if updates are found. Designed to run as a systemd user timer/service.
//!
//! Usage: sankasi-update-checker [--force | --refresh-cache]
//!   --force  Check immediately instead of respecting the daily interval.
//!   --refresh-cache  Hourly metadata refresh and badge publication, without notifications.

use sankasi_update_checker::{packagekit, refresh};
mod notifier;

use std::env;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const LAST_CHECK_FILE: &str = ".local/share/sankasi/update-checker-last-run";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    {
        // zbus logs every message it reads and writes at INFO: the top bar's reached 29.9 GB on the test machine (26 Nov). zbus and tracing stay at warn
        // unless RUST_LOG names zbus itself.
        let mut b = env_logger::Builder::from_default_env();
        if !std::env::var("RUST_LOG").is_ok_and(|v| v.contains("zbus")) {
            b.parse_filters("zbus=warn,tracing=warn");
        }
        b.init();
    }

    // BL3468: `--await-action ID`: wait for the update notification's buttons and do what they say (started by the checker itself)
    if let Some(i) = env::args().position(|a| a == "--await-action") {
        if let Some(id) = env::args().nth(i + 1).and_then(|n| n.parse::<u32>().ok()) {
            let outcome = sankasi_updates::notification_action::handle(&sankasi_update_checker::actions::DbusSource, &sankasi_update_checker::actions::CommandRunner, id);
            log::info!("update notification {id}: {outcome:?}");
        }
        return Ok(());
    }
    let force = env::args().any(|a| a == "--force");
    // BL2848: with the battery saver on, background sync waits (--force is the person asking)
    if battery_saver_pauses(force) {
        log::info!("battery saver is on: no background update check");
        return Ok(());
    }
    // BL2328: allow tests to inject a clock via SANKASI_NOW_EPOCH.
    let now = std::env::var("SANKASI_NOW_EPOCH")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs());
    // BL1856: the boot that applied an offline update: say what changed (once), and drop the restart dot once the machine has restarted
    after_restart(now);

    if env::args().any(|arg| arg == "--refresh-cache") {
        let status = sankasi_updates::status_path();
        // Check before connecting: repeated starts within an hour need no bus traffic.
        if refresh::due(&status, now) {
            let conn = zbus::Connection::system().await?;
            refresh::run(&conn, &status, now).await?;
        }
        return Ok(());
    }

    // the Store's "Check for updates" setting decides whether and how often this runs by itself
    let schedule = sankasi_updates::preferences::load_schedule(&config_path());
    // BL2328: respect the metered-connection preference; tests inject via env var.
    let metered = std::env::var("SANKASI_METERED_CONNECTION").is_ok_and(|v| v == "1");
    let metered_allowed = sankasi_updates::preferences::load_metered_allowed(&config_path());
    // BL3466: only on AC power; tests inject SANKASI_ON_AC=0/1
    let on_ac = match std::env::var("SANKASI_ON_AC").ok().as_deref() {
        Some("0") => false,
        Some(_) => true,
        None => sankasi_updates::restart::on_ac_power(),
    };
    if !sankasi_updates::check_allowed_on(schedule, last_check_epoch(), now, metered, metered_allowed, on_ac, force) {
        log::info!("Update check skipped (schedule {:?}, metered={}, on_ac={}, last check too recent or manual)", schedule, metered, on_ac);
        return Ok(());
    }

    log::info!("Checking for updates...");

    // apt is the source of truth (the same list the Store's Updates tab shows); PackageKit is the fallback when apt cannot be run
    let items = match sankasi_updates::read_upgradable() {
        Some(items) => items,
        None => match packagekit::get_updates().await {
            Ok(pkgs) => pkgs
                .into_iter()
                .map(|u| sankasi_updates::UpdateItem {
                    package: u.name,
                    old_version: String::new(),
                    new_version: u.version,
                    group: sankasi_updates::UpdateGroup::Apps,
                    download_bytes: 0,
                    installed_bytes: 0,
                })
                .collect(),
            Err(e) => {
                log::warn!("PackageKit query failed: {}", e);
                return Err(e);
            }
        },
    };
    let summary = sankasi_updates::Summary::of(&items, sankasi_updates::reboot_required().is_some());
    log::info!("{} update(s) available ({} security)", summary.total, summary.security);

    // BL2329: tell the person when the update *set* changed (a new package appeared or one disappeared) or on --force; the status file keeps the count and the package list.
    let status_path = sankasi_updates::status_path();
    let status_text = std::fs::read_to_string(&status_path).unwrap_or_default();
    let previous = sankasi_updates::notified_total_in(&status_text);
    let prev_packages = sankasi_updates::notified_packages_in(&status_text);
    let mut current_packages: Vec<String> = items.iter().map(|i| i.package.clone()).collect();
    current_packages.sort();
    let set_changed = current_packages != prev_packages;
    let mut notified = previous.min(summary.total);
if let Some((title, body)) = sankasi_updates::notification_text_with_packages(&summary, &items) {
        // BL2328: --force bypasses the schedule gate but not notification dedup.
        if summary.total > previous || set_changed {
            match notifier::post_update_notification(&title, &body, summary.total) {
                Ok(()) => notified = summary.total,
                Err(e) => log::warn!("could not post the notification: {}", e),
            }
        }
    }
    // the status file the bar's badge reads
    if let Err(e) = sankasi_updates::write_status(&status_path, &sankasi_updates::status_json(&summary, &items, now, notified)) {
        log::warn!("could not write {}: {}", status_path.display(), e);
    }

    record_check()?;
    Ok(())
}

/// What the desktop does at login after an update: the "What changed" note for an applied offline update (once) and clearing the
/// restart-pending dot when the machine has restarted since Settings set it.
fn after_restart(now: u64) {
    let uptime = std::fs::read_to_string("/proc/uptime").ok().and_then(|t| t.split_whitespace().next()?.split('.').next()?.parse::<u64>().ok()).unwrap_or(u64::MAX);
    if uptime != u64::MAX && sankasi_updates::clear_restart_if_rebooted(&sankasi_updates::restart_pending_path(), now, uptime) {
        log::info!("restart finished: the update dot is cleared");
    }
    // BL3428: an update that was interrupted or failed and was rolled back: say so once, and keep the note until it is dealt with
    sankasi_updates::transaction::show_unseen(&sankasi_updates::transaction::state_dir(), &sankasi_updates::transaction::shown_marker_path(), |summary, body| {
        sankasi_updates::notify::post_with_timeout("Sankasi Updates", "dialog-warning", summary, body, &[("open-store-updates", "Open Updates")], -1).map(|_| ()).map_err(|e| e.to_string())
    });
    let marker = sankasi_updates::status_path().with_file_name("offline-result-shown");
    if let Some(result) = sankasi_updates::new_offline_result(&sankasi_updates::offline_result_path(), &marker) {
        let (summary, body) = sankasi_updates::what_changed_note(&result);
        // BL2488: a successful update is a brief toast (5 s); one that did not finish stays until it is dealt with
        let expire_ms = if result.success { sankasi_updates::APPLIED_TOAST_MS } else { -1 };
        if let Err(e) = sankasi_updates::notify::post_with_timeout("Sankasi Updates", "system-software-update", &summary, &body, &[("open-store-updates", "What changed")], expire_ms) {
            log::warn!("could not post the What changed note: {e}");
        }
    }
}

/// `~/.config/sankasi/auto-updates.json`, where the Store keeps the check schedule.
/// BL2848: the battery saver pauses the periodic and the cache-refresh checks; a check the person asked for (`--force`) runs.
fn battery_saver_pauses(force: bool) -> bool {
    !force && sankasi_energy::background_sync_paused()
}

fn config_path() -> PathBuf {
    sankasi_updates::preferences::config_path()
}

/// Latest successful package check, including checks initiated from the Store.
/// Keep the legacy last-run file for sessions upgraded from older checkers.
fn last_check_epoch() -> Option<u64> {
    let shared = sankasi_updates::preferences::checked_at(&sankasi_updates::status_path());
    shared.into_iter().chain(legacy_last_check_epoch()).max()
}

/// The number the legacy last-run file holds, else its modification time.
fn legacy_last_check_epoch() -> Option<u64> {
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let path = PathBuf::from(home).join(LAST_CHECK_FILE);
    if let Some(n) = std::fs::read_to_string(&path).ok().and_then(|t| t.trim().parse::<u64>().ok()) {
        return Some(n);
    }
    std::fs::metadata(&path).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs())
}

/// Whether the daily interval has passed since the last check (kept for the tests of the last-run file).
#[allow(dead_code)]
fn should_check() -> bool {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    sankasi_updates::check_due(sankasi_updates::Schedule::Daily, last_check_epoch(), now)
}

/// Record the current time as the last successful update check.
fn record_check() -> anyhow::Result<()> {
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let path = PathBuf::from(home).join(LAST_CHECK_FILE);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    std::fs::write(&path, now.to_string())?;
    Ok(())
}

#[cfg(test)]
mod bl2329_tests;
#[cfg(test)]
mod bl5172_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// BL2848: the periodic check waits while the battery saver is on; --force does not.
    #[test]
    fn bl2848_the_battery_saver_pauses_the_periodic_check_and_not_a_forced_one() {
        let d = std::env::temp_dir().join(format!("sk-uc-saver-{}", std::process::id()));
        sankasi_energy::set_dir_override(Some(d.clone()));
        assert!(!battery_saver_pauses(false), "saver off: the check runs");
        sankasi_energy::write_state(Some(sankasi_energy::ActivationReason::Automatic)).unwrap();
        assert!(battery_saver_pauses(false), "saver on: the periodic check waits");
        assert!(!battery_saver_pauses(true), "--force is the person asking");
        sankasi_energy::set_dir_override(None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn record_and_should_check_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        std::env::set_var("HOME", tmp.path());

        // First check should be allowed (no prior record).
        assert!(should_check());

        // Record a check.
        record_check().unwrap();

        // Should not check again immediately.
        assert!(!should_check());

        // With --force semantics (not tested here), it would check anyway.
    }
}
