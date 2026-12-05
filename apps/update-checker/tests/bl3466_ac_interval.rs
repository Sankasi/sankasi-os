//! BL3466: the real update-checker binary on a 4 hour schedule: it runs at 4 h, is deferred on battery and resumes when plugged in, and
//! once the schedule is manual it does no automatic check for 24 hours. A fake apt counts the checks; the clock is injected.
use std::{fs, os::unix::fs::PermissionsExt, process::Command, time::{SystemTime, UNIX_EPOCH}};

fn setup() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let bin = home.join("bin");
    fs::create_dir(&bin).unwrap();
    let apt = bin.join("apt");
    fs::write(&apt, "#!/bin/sh\nprintf 'query\\n' >> \"$HOME/queries\"\nprintf 'Listing...\\ntest-pkg/stable 2.0 amd64 [upgradable from: 1.0]\\n'\n").unwrap();
    fs::set_permissions(&apt, fs::Permissions::from_mode(0o700)).unwrap();
    fs::create_dir_all(home.join("run")).unwrap();
    fs::create_dir_all(home.join("config/sankasi")).unwrap();
    fs::create_dir_all(home.join(".local/share/sankasi")).unwrap();
    fs::create_dir_all(home.join(".local/state/sankasi")).unwrap();
    dir
}

fn run(home: &std::path::Path, now: u64, on_ac: bool) {
    let out = Command::new(env!("CARGO_BIN_EXE_sankasi-update-checker"))
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("PATH", home.join("bin"))
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/bus")
        .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
        .env("SANKASI_NOW_EPOCH", now.to_string())
        .env("SANKASI_ON_AC", if on_ac { "1" } else { "0" })
        .output()
        .expect("run the checker");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

fn queries(home: &std::path::Path) -> usize {
    fs::read_to_string(home.join("queries")).map(|s| s.lines().filter(|l| !l.is_empty()).count()).unwrap_or(0)
}

#[test]
fn bl3466_four_hours_then_battery_defers_then_the_plug_resumes_then_manual_stays_quiet() {
    let dir = setup();
    let home = dir.path();
    let config = home.join("config/sankasi/auto-updates.json");
    sankasi_updates::preferences::save_schedule(&config, sankasi_updates::Schedule::Hours4).unwrap();
    let t0 = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let h = 3600;
    run(home, t0, true);
    assert_eq!(queries(home), 1, "the first check");
    run(home, t0 + 3 * h, true);
    assert_eq!(queries(home), 1, "3 h later: not yet");
    run(home, t0 + 4 * h, true);
    assert_eq!(queries(home), 2, "at T+4 h it runs");
    // unplugged: deferred, however many ticks go by
    run(home, t0 + 8 * h, false);
    run(home, t0 + 9 * h, false);
    assert_eq!(queries(home), 2, "on battery the check is deferred");
    // plugged back in: it resumes at the next tick
    run(home, t0 + 10 * h, true);
    assert_eq!(queries(home), 3, "on AC again it runs");
    // manual: nothing for 24 h
    sankasi_updates::preferences::save_schedule(&config, sankasi_updates::Schedule::Manual).unwrap();
    for i in 1..=24 {
        run(home, t0 + 10 * h + i * h, true);
    }
    assert_eq!(queries(home), 3, "manual: no automatic check in 24 hours");
}
