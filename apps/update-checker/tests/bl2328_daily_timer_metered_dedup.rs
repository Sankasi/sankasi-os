//! BL2328: Real daily timer behaviour with metered-connection gating and
//! notification deduplication.
//!
//! Exercises the actual update-checker binary with an injected clock
//! (via SANKASI_NOW_EPOCH env var), a fake apt command, and a fake
//! notification service on a private session bus. Asserts:
//! 1. One run per 24 hours (second run within the interval is skipped).
//! 2. Catch-up run after a simulated long sleep (>24 h gap).
//! 3. No run on a metered link unless --force or metered_allowed=true.
//! 4. A single notification for an unchanged update set (notified_total
//!    prevents re-notification when the count hasn't increased).
#[path = "support/fake_bus.rs"]
mod fake_bus;
use std::{fs, os::unix::fs::PermissionsExt, process::Command, time::{SystemTime, UNIX_EPOCH}};

/// Create an isolated environment with a fake apt that records queries and
/// returns a fixed update list, plus a fake notification socket that counts
/// posted notifications. Returns (tempdir, query_log_path, notif_count_path).
/// The caller must keep the TempDir alive for the duration of the test.
fn setup_env() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf, fake_bus::FakeBus) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();

    // Fake apt that records each invocation and returns one upgradable package.
    let bin = home.join("bin");
    fs::create_dir(&bin).unwrap();
    let apt = bin.join("apt");
    fs::write(
        &apt,
        "#!/bin/sh\nprintf 'query\\n' >> \"$HOME/queries\"\nprintf 'Listing...\\ntest-pkg/stable 2.0 amd64 [upgradable from: 1.0]\\n'\n",
    )
    .unwrap();
    fs::set_permissions(&apt, fs::Permissions::from_mode(0o700)).unwrap();

    // Stand-in notification service: each post is one line of notes.jsonl.
    let runtime = home.join("run");
    fs::create_dir(&runtime).unwrap();
    let bus = fake_bus::FakeBus::start(&home.join("notes.jsonl"));
    fs::write(home.join("bus-address"), &bus.address).unwrap();

    // Ensure config and state directories exist.
    fs::create_dir_all(home.join("config/sankasi")).unwrap();
    fs::create_dir_all(home.join(".local/share/sankasi")).unwrap();
    fs::create_dir_all(home.join(".local/state/sankasi")).unwrap();

    let queries = home.join("queries");
    let nc_path = home.join("notes.jsonl");
    (dir, queries, nc_path, bus)
}

/// Run the update-checker binary with the given environment overrides.
fn run_checker(home: &std::path::Path, force: bool, now_epoch: Option<u64>, metered: bool) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sankasi-update-checker"));
    cmd.env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("PATH", home.join("bin"))
        .env("DBUS_SESSION_BUS_ADDRESS", fs::read_to_string(home.join("bus-address")).unwrap())
        .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent");
    if let Some(epoch) = now_epoch {
        cmd.env("SANKASI_NOW_EPOCH", epoch.to_string());
    }
    if metered {
        cmd.env("SANKASI_METERED_CONNECTION", "1");
    }
    if force {
        cmd.arg("--force");
    }
    let output = cmd.output().expect("failed to execute update-checker");
    assert!(
        output.status.success(),
        "checker failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn query_count(path: &std::path::Path) -> usize {
    fs::read_to_string(path)
        .map(|s| s.lines().filter(|l| !l.is_empty()).count())
        .unwrap_or(0)
}

fn notif_count(path: &std::path::Path) -> u32 {
    fs::read_to_string(path).map(|s| s.lines().count() as u32).unwrap_or(0)
}

#[test]
fn bl2328_one_run_per_24h_and_catchup_after_missed_run() {
    let (_dir, queries, _nc, _bus) = setup_env();
    let home = _dir.path().to_path_buf();
    let config = home.join("config/sankasi/auto-updates.json");
    sankasi_updates::preferences::save_schedule(&config, sankasi_updates::Schedule::Daily).unwrap();

    let t0 = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();

    // First run at t0: should query.
    run_checker(&home, false, Some(t0), false);
    assert_eq!(query_count(&queries), 1, "first daily run must query");

    // Second run 3 hours later: should NOT query (within 24h interval).
    run_checker(&home, false, Some(t0 + 3 * 3600), false);
    assert_eq!(query_count(&queries), 1, "second run within 24h must be skipped");

    // Third run 25 hours later: catch-up after missed run, should query.
    run_checker(&home, false, Some(t0 + 25 * 3600), false);
    assert_eq!(query_count(&queries), 2, "catch-up after >24h gap must run");
}

#[test]
fn bl2328_no_run_on_metered_unless_forced_or_allowed() {
    let (_dir, queries, _nc, _bus) = setup_env();
    let home = _dir.path().to_path_buf();
    let config = home.join("config/sankasi/auto-updates.json");
    sankasi_updates::preferences::save_schedule(&config, sankasi_updates::Schedule::Daily).unwrap();

    let t0 = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();

    // Metered connection, not allowed, not forced: must skip.
    run_checker(&home, false, Some(t0), true);
    assert_eq!(query_count(&queries), 0, "metered+not-allowed must skip");

    // Metered but --force: must run.
    run_checker(&home, true, Some(t0), true);
    assert_eq!(query_count(&queries), 1, "--force overrides metered gate");

    // Metered but user opted in: must run.
    sankasi_updates::preferences::save_metered_allowed(&config, true).unwrap();
    // Advance time past the last check so schedule allows it.
    run_checker(&home, false, Some(t0 + 25 * 3600), true);
    assert_eq!(query_count(&queries), 2, "metered+allowed must run");
}

#[test]
fn bl2328_single_notification_for_unchanged_update_set() {
    let (_dir, queries, nc, _bus) = setup_env();
    let home = _dir.path().to_path_buf();
    let config = home.join("config/sankasi/auto-updates.json");
    sankasi_updates::preferences::save_schedule(&config, sankasi_updates::Schedule::Daily).unwrap();

    let t0 = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();

    // First run: one update found, notification posted.
    run_checker(&home, false, Some(t0), false);
    assert_eq!(query_count(&queries), 1);
    assert_eq!(notif_count(&nc), 1, "first run must post one notification");

    // Second run 25h later with same update set: no new notification.
    run_checker(&home, false, Some(t0 + 25 * 3600), false);
    assert_eq!(query_count(&queries), 2, "second run must query again");
    assert_eq!(
        notif_count(&nc),
        1,
        "unchanged update set must not re-notify"
    );

    // --force with same set: still no re-notification (total hasn't increased).
    run_checker(&home, true, Some(t0 + 26 * 3600), false);
    assert_eq!(notif_count(&nc), 1, "--force does not bypass dedup for unchanged set");
}