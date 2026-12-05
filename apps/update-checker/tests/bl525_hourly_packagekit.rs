//! Exercise the installed executable with real D-Bus methods and mocked signals.
#[path = "../../../shell/top-bar-native/src/updates_badge.rs"]
mod badge;
#[path = "support/packagekit.rs"]
mod fixture;
use std::{
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bl525_hourly_refresh_process_publishes_and_clears_the_bars_real_status() {
    let bus = fixture::Fixture::start().await;
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let status = state.join("sankasi/updates.json");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_sankasi-update-checker"))
            .arg("--refresh-cache")
            .env("HOME", dir.path())
            .env("XDG_STATE_HOME", &state)
            .env("XDG_CONFIG_HOME", dir.path().join("config"))
            .env("DBUS_SYSTEM_BUS_ADDRESS", &bus.address)
            .env("PATH", dir.path())
            .output()
            .unwrap()
    };
    *bus.scenario.packages.lock().unwrap() = vec![
        "firefox;2;amd64;repo".into(),
        "sankasi-shell;3;amd64;repo".into(),
    ];
    // Preserve notification policy even when the user selected Manual.
    let prefs = dir.path().join("config/sankasi/auto-updates.json");
    sankasi_updates::preferences::save_schedule(&prefs, sankasi_updates::Schedule::Manual).unwrap();
    std::fs::create_dir_all(status.parent().unwrap()).unwrap();
    std::fs::write(&status, r#"{"checked_at":42,"notified_total":1,"total":1}"#).unwrap();
    let output = run();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        *bus.scenario.calls.lock().unwrap(),
        ["RefreshCache", "GetUpdates"]
    );
    let text = std::fs::read_to_string(&status).unwrap();
    assert_eq!(
        badge::parse(&text),
        Some((2, 0)),
        "the actual bar parser must see two unique updates, not transaction noise"
    );
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(json["cache_refreshed_at"].as_u64().unwrap() >= now);
    assert_eq!(
        json["checked_at"], 42,
        "hourly badges cannot postpone notification checks"
    );
    assert_eq!(json["notified_total"], 1);
    assert!(!dir
        .path()
        .join(".local/share/sankasi/update-checker-last-run")
        .exists());
    assert!(run().status.success());
    assert_eq!(
        bus.scenario.calls.lock().unwrap().len(),
        2,
        "repeated timer starts must not double-refresh"
    );
    let mut json = json;
    json["cache_refreshed_at"] = (now - 3600).into();
    std::fs::write(&status, serde_json::to_vec(&json).unwrap()).unwrap();
    bus.scenario.packages.lock().unwrap().clear();
    assert!(run().status.success());
    assert_eq!(
        badge::parse(&std::fs::read_to_string(&status).unwrap()),
        None,
        "a successful zero-update query clears the Store badge"
    );
    assert_eq!(bus.scenario.calls.lock().unwrap().len(), 4);
    // An offline refresh leaves a previously published badge intact.
    std::fs::write(&status, r#"{"total":9,"checked_at":42}"#).unwrap();
    *bus.scenario.mode.lock().unwrap() = fixture::Mode::RefreshError;
    assert!(!run().status.success());
    assert_eq!(
        std::fs::read_to_string(&status).unwrap(),
        r#"{"total":9,"checked_at":42}"#
    );
}

#[test]
fn bl525_both_packagers_install_and_enable_the_hourly_refresh_units() {
    let service = include_str!("../../../image/systemd/user/sankasi-update-refresh.service");
    let timer = include_str!("../../../image/systemd/user/sankasi-update-refresh.timer");
    assert!(service.contains("Type=oneshot\n"));
    assert!(service.contains("ExecStart=/usr/bin/sankasi-update-checker --refresh-cache\n"));
    assert!(timer.contains("OnUnitActiveSec=1h\n"));
    assert!(timer.contains("Unit=sankasi-update-refresh.service\n"));
    for script in [
        include_str!("../../../image/build-deb.sh"),
        include_str!("../../../image/build-unified-deb.sh"),
    ] {
        assert!(script
            .contains("install -m644 \"$IMAGE_DIR/systemd/user/sankasi-update-refresh.service\""));
        assert!(script
            .contains("install -m644 \"$IMAGE_DIR/systemd/user/sankasi-update-refresh.timer\""));
        assert!(script.contains("ln -sf ../sankasi-update-refresh.timer \"$STG/usr/lib/systemd/user/timers.target.wants/sankasi-update-refresh.timer\""));
    }
}
