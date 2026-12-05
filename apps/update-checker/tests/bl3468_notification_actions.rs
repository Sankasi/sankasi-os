//! BL3468: the real update-checker's notification carries Update All and View and expires after 10 seconds.
#[path = "support/fake_bus.rs"]
mod fake_bus;
use std::{fs, os::unix::fs::PermissionsExt, process::Command, time::{SystemTime, UNIX_EPOCH}};

#[test]
fn bl3468_the_posted_notification_has_the_two_buttons_and_a_10_second_timeout() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let bin = home.join("bin");
    fs::create_dir(&bin).unwrap();
    let apt = bin.join("apt");
    fs::write(&apt, "#!/bin/sh\nprintf 'Listing...\\ntest-pkg/stable 2.0 amd64 [upgradable from: 1.0]\\n'\n").unwrap();
    fs::set_permissions(&apt, fs::Permissions::from_mode(0o700)).unwrap();
    for d in ["run", "config/sankasi", ".local/share/sankasi", ".local/state/sankasi"] {
        fs::create_dir_all(home.join(d)).unwrap();
    }
    let notes = home.join("notes.jsonl");
    let bus = fake_bus::FakeBus::start(&notes);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let out = Command::new(env!("CARGO_BIN_EXE_sankasi-update-checker"))
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("PATH", &bin)
        .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
        .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
        .env("SANKASI_NOW_EPOCH", now.to_string())
        .env("SANKASI_ACTIONS", "0")
        .arg("--force")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let line = fs::read_to_string(&notes).unwrap();
    let first: serde_json::Value = serde_json::from_str(line.lines().next().expect("a notification")).unwrap();
    assert_eq!(first["actions"], serde_json::json!(["update-all", "Update All", "open-store-updates", "View"]));
    assert_eq!(first["expire_timeout"], 10_000, "auto-dismisses at 10 s");
}
