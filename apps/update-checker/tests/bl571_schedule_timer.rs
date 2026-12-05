//! Exercise the actual timer executable with an isolated package-query command.
//! No system PackageKit daemon, package database or user configuration is changed.
use std::{fs, os::unix::fs::PermissionsExt, process::Command, time::{SystemTime, UNIX_EPOCH}};

#[test]
fn bl571_timer_process_obeys_settings_policy_and_records_successful_checks() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let bin = home.join("bin");
    fs::create_dir(&bin).unwrap();
    let apt = bin.join("apt");
    fs::write(&apt, "#!/bin/sh\nprintf 'query\\n' >> \"$HOME/queries\"\nprintf 'Listing...\\n'\n").unwrap();
    fs::set_permissions(&apt, fs::Permissions::from_mode(0o700)).unwrap();
    let config = home.join("config/sankasi/auto-updates.json");
    let status = home.join("state/sankasi/updates.json");
    let last = home.join(".local/share/sankasi/update-checker-last-run");
    fs::create_dir_all(last.parent().unwrap()).unwrap();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let run = |force| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sankasi-update-checker"));
        cmd.env("HOME", home).env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_STATE_HOME", home.join("state")).env("PATH", &bin);
        if force { cmd.arg("--force"); }
        let output = cmd.output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    };
    for schedule in [sankasi_updates::Schedule::Weekly, sankasi_updates::Schedule::Manual] {
        sankasi_updates::preferences::save_schedule(&config, schedule).unwrap();
        fs::write(&last, (now - 2 * 86_400).to_string()).unwrap();
        run(false);
        assert!(!home.join("queries").exists(), "{schedule:?} must not query packages yet");
        assert!(!status.exists());
    }
    sankasi_updates::preferences::save_schedule(&config, sankasi_updates::Schedule::Daily).unwrap();
    run(false);
    assert_eq!(fs::read_to_string(home.join("queries")).unwrap(), "query\n");
    assert!(sankasi_updates::preferences::checked_at(&status).unwrap() >= now);
    run(false);
    assert_eq!(fs::read_to_string(home.join("queries")).unwrap(), "query\n", "fresh timestamp suppresses another daily check");
    sankasi_updates::preferences::save_schedule(&config, sankasi_updates::Schedule::Manual).unwrap();
    run(true);
    assert_eq!(fs::read_to_string(home.join("queries")).unwrap(), "query\nquery\n");
    sankasi_updates::preferences::save_schedule(&config, sankasi_updates::Schedule::Weekly).unwrap();
    fs::write(&last, (now - 8 * 86_400).to_string()).unwrap();
    run(false);
    assert_eq!(fs::read_to_string(home.join("queries")).unwrap(), "query\nquery\n", "a recent shared success takes precedence over an old legacy record");
    // Advance both successful-check records to model a genuinely elapsed week.
    let mut saved: serde_json::Value = serde_json::from_slice(&fs::read(&status).unwrap()).unwrap();
    saved["checked_at"] = (now - 8 * 86_400).into();
    fs::write(&status, serde_json::to_vec(&saved).unwrap()).unwrap();
    run(false);
    assert_eq!(fs::read_to_string(home.join("queries")).unwrap(), "query\nquery\nquery\n", "weekly runs after its interval");
}

#[test]
fn bl571_empty_state_home_keeps_status_independent_of_timer_working_directory() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let bin = home.join("bin");
    fs::create_dir(&bin).unwrap();
    let apt = bin.join("apt");
    fs::write(
        &apt,
        "#!/bin/sh\nprintf 'query\\n' >> \"$HOME/queries\"\nprintf 'Listing...\\n'\n",
    )
    .unwrap();
    fs::set_permissions(&apt, fs::Permissions::from_mode(0o700)).unwrap();
    let config = home.join("config/sankasi/auto-updates.json");
    sankasi_updates::preferences::save_schedule(&config, sankasi_updates::Schedule::Daily).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let status = home.join(".local/state/sankasi/updates.json");
    let mut checked_at = None;
    for working_directory in ["timer", "different-cwd"] {
        let cwd = home.join(working_directory);
        fs::create_dir(&cwd).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_sankasi-update-checker"))
            .env("HOME", home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_STATE_HOME", "")
            .env("PATH", &bin)
            .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
            .current_dir(&cwd)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let timestamp = sankasi_updates::preferences::checked_at(&status).expect(
            "a successful timer check must publish under HOME when the state override is empty",
        );
        assert!(timestamp >= now);
        if let Some(previous) = checked_at {
            assert_eq!(timestamp, previous);
        }
        checked_at = Some(timestamp);
        assert!(
            !cwd.join("sankasi/updates.json").exists(),
            "the checker must not leave a status file relative to its launch directory"
        );
    }
    assert_eq!(
        fs::read_to_string(home.join("queries")).unwrap(),
        "query\n",
        "a fresh successful check suppresses the next daily query from another directory"
    );
}
