//! BL2273: a real session start launches the enabled autostart entries and skips the disabled one and the OnlyShowIn mismatch. The
//! files are the ones Settings writes (apps/settings/tests/fixtures/autostart, checked against Settings in its own test): three system
//! entries and the user copy that switches one of them off.
use std::time::{Duration, Instant};

#[test]
fn bl2273_session_start_runs_only_the_enabled_matching_entries() {
    let dir = std::env::temp_dir().join(format!("bl2273-comp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../apps/settings/tests/fixtures/autostart");
    let (user, system) = (dir.join("config/autostart"), dir.join("etc/autostart"));
    for (from, to) in [("system", &system), ("user", &user)] {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(fixtures.join(from)).unwrap().flatten() {
            std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
    let log = std::path::Path::new("/tmp/sk-bl2273-autostart.log");
    let _ = std::fs::remove_file(log);
    std::env::set_var("XDG_CONFIG_HOME", dir.join("config"));
    std::env::set_var("XDG_CONFIG_DIRS", dir.join("etc"));
    std::env::set_var("XDG_CURRENT_DESKTOP", "Sankasi");
    let launched = sankasi_compositor::autostart::launch_autostart_entries();
    let t0 = Instant::now();
    let mut ran: Vec<String> = Vec::new();
    while t0.elapsed() < Duration::from_secs(5) {
        ran = std::fs::read_to_string(log).unwrap_or_default().lines().map(str::to_string).collect();
        if ran.len() >= 1 && t0.elapsed() > Duration::from_millis(700) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    ran.sort();
    assert_eq!(ran, ["A"], "only the enabled, matching entry ran (B is hidden by its user copy, C is for KDE)");
    assert_eq!(launched, 1);
    let _ = std::fs::remove_file(log);
    let _ = std::fs::remove_dir_all(&dir);
}
