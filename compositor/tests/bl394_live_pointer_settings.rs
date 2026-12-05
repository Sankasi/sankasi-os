//! BL394: the running compositor reloads the file Settings writes under XDG_CONFIG_HOME.
use std::fs;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn plain(text: &str) -> String {
    let mut escape = false;
    text.chars().filter(|&c| {
        if c == '\u{1b}' { escape = true; return false; }
        if escape {
            if c.is_ascii_alphabetic() { escape = false; }
            return false;
        }
        true
    }).collect()
}

fn wait_for(process: &mut Running, log: &Path, matches: impl Fn(&str) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        let text = plain(&fs::read_to_string(log).unwrap_or_default());
        if matches(&text) { return; }
        assert!(process.0.try_wait().unwrap().is_none(), "compositor exited: {text}");
        assert!(Instant::now() < deadline, "live pointer update was not applied: {text}");
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn applied(text: &str, speed: f64, tap: bool, natural: bool) -> bool {
    text.lines().any(|line| {
        let field = |name: &str| {
            let at = line.find(&format!("{name}="))? + name.len() + 1;
            line[at..].split_whitespace().next()
        };
        line.contains("SC7: pointer settings applied live")
            && field("speed").and_then(|s| s.parse::<f64>().ok()) == Some(speed)
            && field("tap") == Some(if tap { "true" } else { "false" })
            && field("natural_scroll") == Some(if natural { "true" } else { "false" })
    })
}

fn write_settings(path: &Path, speed: f64, tap: bool, natural: bool) {
    let config = serde_json::json!({
        "pointer_speed": speed, "tap_to_click": tap, "natural_scroll": natural,
        "sound_effects": false, "session_restore": false, "prewarm_apps": [],
    });
    let temporary = path.with_extension("json.new");
    fs::write(&temporary, serde_json::to_vec(&config).unwrap()).unwrap();
    fs::rename(temporary, path).unwrap();
}

#[test]
fn bl394_xdg_pointer_changes_reach_the_same_running_compositor() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    for name in ["home/.config/sankasi", "config/sankasi", "config/autostart", "run", "tmp", "state", "data"] {
        fs::create_dir_all(root.join(name)).unwrap();
    }
    // Shadow system autostarts so this isolated headless process starts no apps.
    if let Ok(entries) = fs::read_dir("/etc/xdg/autostart") {
        for entry in entries.flatten() {
            if entry.path().extension().is_some_and(|s| s == "desktop") {
                fs::write(root.join("config/autostart").join(entry.file_name()),
                    "[Desktop Entry]\nType=Application\nName=BL394 fixture\nExec=/bin/true\nHidden=true\n").unwrap();
            }
        }
    }
    fs::write(root.join("home/.config/sankasi/welcome-done"), b"done").unwrap();
    // A conflicting HOME file proves that the compositor follows Settings' XDG path.
    write_settings(&root.join("home/.config/sankasi/desktop.json"), -0.9, false, false);
    let settings = root.join("config/sankasi/desktop.json");
    write_settings(&settings, 0.1, true, false);
    let log = root.join("compositor.log");
    let child = Command::new(env!("CARGO_BIN_EXE_sankasi-compositor"))
        .env("HOME", root.join("home"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_STATE_HOME", root.join("state"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_RUNTIME_DIR", root.join("run"))
        .env("TMPDIR", root.join("tmp"))
        .env("SANKASI_TEST_OUTPUT", "640x480")
        .env("SANKASI_HEADLESS", "1")
        .env("SANKASI_NO_LIBSEAT", "1")
        .env("SANKASI_GPU", "0")
        .env("RUST_LOG", "info")
        .env("NO_COLOR", "1")
        .env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}/no-bus", root.display()))
        .stdout(Stdio::null())
        .stderr(fs::File::create(&log).unwrap())
        .spawn().unwrap();
    let mut process = Running(child);
    let pid = process.0.id();
    wait_for(&mut process, &log, |text| text.contains("fps_log"));
    write_settings(&settings, 0.7, false, true);
    wait_for(&mut process, &log, |text| applied(text, 0.7, false, true));
    write_settings(&settings, -0.2, true, false);
    wait_for(&mut process, &log, |text| applied(text, -0.2, true, false));
    fs::remove_file(&settings).unwrap();
    wait_for(&mut process, &log, |text| applied(text, 0.4, true, false));
    assert_eq!(process.0.id(), pid, "settings must apply without restarting the compositor");
}
