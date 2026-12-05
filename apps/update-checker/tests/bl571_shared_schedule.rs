//! Exercise the installed checker entry point, not a duplicate timer policy.
//! Package discovery is a private executable fixture; no host package service
//! or user configuration is touched.
use sankasi_updates::{preferences, Schedule};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

struct Checker {
    _dir: tempfile::TempDir,
    home: PathBuf,
    config: PathBuf,
    state: PathBuf,
    bin: PathBuf,
    calls: PathBuf,
    now: u64,
}
impl Checker {
    fn new(schedule: Schedule) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let config = dir.path().join("config");
        let state = dir.path().join("state");
        let bin = dir.path().join("bin");
        let calls = dir.path().join("calls");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bin).unwrap();
        // A successful empty package list avoids any real notification socket.
        let apt = bin.join("apt");
        fs::write(&apt, "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$CHECKER_CALLS\"\nprintf 'Listing...\\n'\nexit \"${CHECKER_EXIT:-0}\"\n").unwrap();
        fs::set_permissions(&apt, fs::Permissions::from_mode(0o755)).unwrap();
        preferences::save_schedule(&config.join("sankasi/auto-updates.json"), schedule).unwrap();
        Self {
            _dir: dir,
            home,
            config,
            state,
            bin,
            calls,
            now: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        }
    }
    fn status(&self, text: &str) {
        fs::create_dir_all(self.state.join("sankasi")).unwrap();
        fs::write(self.state.join("sankasi/updates.json"), text).unwrap();
    }
    fn checked(&self, time: u64) {
        let summary = sankasi_updates::Summary::of(&[], false);
        self.status(&sankasi_updates::status_json(&summary, &[], time, 0));
    }
    fn legacy(&self, time: u64) {
        let file = self
            .home
            .join(".local/share/sankasi/update-checker-last-run");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, time.to_string()).unwrap();
    }
    fn run(&self, force: bool, fail: bool) -> std::process::Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sankasi-update-checker"));
        cmd.env_clear()
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", &self.config)
            .env("XDG_STATE_HOME", &self.state)
            .env("PATH", &self.bin)
            .env("CHECKER_CALLS", &self.calls)
            .env("CHECKER_EXIT", if fail { "1" } else { "0" })
            // If the fixture fails, PackageKit must fail on this private absent bus.
            .env(
                "DBUS_SYSTEM_BUS_ADDRESS",
                format!("unix:path={}/absent-bus", self.home.display()),
            )
            .env(
                "SANKASI_NOTIFICATIONS_SOCKET",
                self.home.join("absent-notifications"),
            );
        if force {
            cmd.arg("--force");
        }
        cmd.output().unwrap()
    }
    fn calls(&self) -> usize {
        fs::read_to_string(&self.calls)
            .unwrap_or_default()
            .lines()
            .count()
    }
    fn success(&self, force: bool) {
        let output = self.run(force, false);
        assert!(
            output.status.success(),
            "checker failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn bl571_recent_shared_check_suppresses_real_daily_and_weekly_queries() {
    for schedule in [Schedule::Daily, Schedule::Weekly] {
        for legacy in [None, Some(8 * 86400)] {
            let checker = Checker::new(schedule);
            if let Some(age) = legacy {
                checker.legacy(checker.now - age);
            }
            checker.checked(checker.now - 3600);
            let before = fs::read(checker.state.join("sankasi/updates.json")).unwrap();
            checker.success(false);
            assert_eq!(checker.calls(), 0, "{schedule:?}, legacy age {legacy:?}: recent successful Store/checker status must postpone package discovery");
            assert_eq!(
                fs::read(checker.state.join("sankasi/updates.json")).unwrap(),
                before
            );
        }
    }
}

#[test]
fn bl571_latest_success_wins_and_invalid_shared_status_keeps_legacy_support() {
    for status in [
        "{bad".to_owned(),
        "{}".into(),
        format!("{{\"checked_at\":{}}}", 1),
    ] {
        let checker = Checker::new(Schedule::Weekly);
        checker.status(&status);
        checker.legacy(checker.now - 3600);
        checker.success(false);
        assert_eq!(
            checker.calls(),
            0,
            "recent legacy success must still suppress queries"
        );
    }
}

#[test]
fn bl571_due_check_records_success_and_manual_only_runs_when_forced() {
    for schedule in [Schedule::Daily, Schedule::Weekly, Schedule::Manual] {
        let checker = Checker::new(schedule);
        checker.checked(checker.now - 8 * 86400);
        checker.success(false);
        let expected = usize::from(schedule != Schedule::Manual);
        assert_eq!(checker.calls(), expected);
        if expected == 1 {
            assert!(
                preferences::checked_at(&checker.state.join("sankasi/updates.json")).unwrap()
                    >= checker.now
            );
            checker.success(false);
            assert_eq!(
                checker.calls(),
                1,
                "successful checks must postpone the next timer wake-up"
            );
        }
        checker.success(true);
        assert_eq!(
            checker.calls(),
            expected + 1,
            "explicit checks work in every schedule"
        );
    }
}

#[test]
fn bl571_failed_package_query_does_not_advance_last_success() {
    let checker = Checker::new(Schedule::Daily);
    checker.checked(checker.now - 8 * 86400);
    let before = fs::read(checker.state.join("sankasi/updates.json")).unwrap();
    let output = checker.run(false, true);
    assert!(
        !output.status.success(),
        "failed apt and private absent PackageKit must fail"
    );
    assert_eq!(checker.calls(), 1);
    assert_eq!(
        fs::read(checker.state.join("sankasi/updates.json")).unwrap(),
        before
    );
    assert!(!checker
        .home
        .join(".local/share/sankasi/update-checker-last-run")
        .exists());
}
