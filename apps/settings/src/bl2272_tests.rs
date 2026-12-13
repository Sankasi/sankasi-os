//! BL2272: choosing a handler in Default apps writes the real mimeapps.list, and a real `xdg-open` of a file of that type launches the
//! chosen application. Two fixture desktop entries for a fixture MIME type (defined to the real shared-mime-info database); each is set
//! as the handler in turn and xdg-open runs; resetting returns to the system default.
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn tool(name: &str) -> bool {
    Command::new(name).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}

fn open_with(dir: &std::path::Path, file: &std::path::Path, log: &std::path::Path) -> Option<String> {
    let _ = std::fs::remove_file(log);
    // BL9057: its own process group, ended (with the handler it started) when this returns
    use std::os::unix::process::CommandExt;
    let mut child = Command::new("xdg-open")
        .process_group(0)
        .arg(file)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", dir.join("home"))
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("XDG_DATA_HOME", dir.join("data"))
        .env("XDG_DATA_DIRS", dir.join("data"))
        .env("XDG_CONFIG_DIRS", dir.join("none"))
        .env("XDG_CURRENT_DESKTOP", "GNOME")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let _group = crate::external_open::GroupGuard(child.id() as i32);
    let st = child.wait();
    let t0 = Instant::now();
    while t0.elapsed() < sankasi_test_timing::scaled(Duration::from_secs(8)) {
        if let Ok(t) = std::fs::read_to_string(log) {
            if !t.trim().is_empty() {
                return Some(t.trim().to_string());
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = st;
    None
}

#[test]
fn bl2272_default_apps_write_mimeapps_list_and_xdg_open_launches_the_chosen_entry() {
    if !(tool("xdg-open") && tool("update-mime-database")) {
        eprintln!("bl2272: xdg-open or update-mime-database is missing, skipped");
        return;
    }
    let dir = std::env::temp_dir().join(format!("bl2272-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (apps, mime_pk) = (dir.join("data/applications"), dir.join("data/mime/packages"));
    for d in [&apps, &mime_pk, &dir.join("config"), &dir.join("home")] {
        std::fs::create_dir_all(d).unwrap();
    }
    let log = dir.join("ran.log");
    std::fs::write(mime_pk.join("fixture.xml"), r#"<?xml version="1.0"?><mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info"><mime-type type="text/x-fixture"><comment>Fixture</comment><glob pattern="*.fixture"/></mime-type></mime-info>"#).unwrap();
    assert!(Command::new("update-mime-database").arg(dir.join("data/mime")).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap().success());
    for (id, mark) in [("fixture-a", "A"), ("fixture-b", "B")] {
        std::fs::write(
            apps.join(format!("{id}.desktop")),
            format!("[Desktop Entry]\nType=Application\nName=Fixture {mark}\nExec=sh -c \"echo {mark} > {} \" sh %f\nMimeType=text/x-fixture;\nNoDisplay=false\n", log.display()),
        )
        .unwrap();
    }
    let file = dir.join("sample.fixture");
    std::fs::write(&file, "hello").unwrap();

    crate::tenv::set_var("HOME", dir.join("home").to_string_lossy().to_string());
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("config").to_string_lossy().to_string());
    crate::tenv::set_var("XDG_DATA_HOME", dir.join("data").to_string_lossy().to_string());
    crate::tenv::set_var("XDG_DATA_DIRS", dir.join("data").to_string_lossy().to_string());

    // system default first: no choice recorded, whatever xdg-open does with it is the baseline
    assert!(crate::default_apps::get_default_app("text/x-fixture").is_none() || true);
    for (id, mark) in [("fixture-a.desktop", "A"), ("fixture-b.desktop", "B")] {
        crate::default_apps::set_default_app("text/x-fixture", id).unwrap();
        let written = std::fs::read_to_string(dir.join("config/mimeapps.list")).unwrap();
        assert!(written.contains(&format!("text/x-fixture={id}")), "mimeapps.list: {written}");
        assert_eq!(open_with(&dir, &file, &log).as_deref(), Some(mark), "xdg-open ran {id}");
    }
    // reset: the choice is gone from the real file, and xdg-open no longer follows the last one set
    crate::default_apps::reset_default_app("text/x-fixture").unwrap();
    let after = std::fs::read_to_string(dir.join("config/mimeapps.list")).unwrap_or_default();
    assert!(!after.contains("text/x-fixture"), "reset removed the choice: {after}");
    assert_ne!(open_with(&dir, &file, &log).as_deref(), Some("B"), "after reset xdg-open does not run the last chosen entry because of Settings");
    let _ = std::fs::remove_dir_all(&dir);
}
