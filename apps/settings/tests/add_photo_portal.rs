//! Settings > Wallpaper > Add photo, headless, through the REAL xdg-desktop-portal frontend and the sankasi portal backend (the
//! way apps/portal/tests/frontend.rs does it): `sankasi-settings --add-wallpaper-photo` asks FileChooser.OpenFile for a
//! picture; the backend's dialog is a stand-in script that answers with a file (or nothing); the picture must land in
//! ~/.local/share/backgrounds and be the wallpaper in desktop.json. Skipped where xdg-desktop-portal or dbus-daemon is missing.
use sankasi_portal::{serve, Config};
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn frontend() -> Option<PathBuf> {
    ["/usr/libexec/xdg-desktop-portal", "/usr/lib/xdg-desktop-portal"].iter().map(PathBuf::from).find(|p| p.exists())
}

/// A bus, the frontend and the backend (its dialog a script that writes `answer` as the result), then runs
/// `sankasi-settings --add-wallpaper-photo` against them. Returns (stdout, exit ok, home dir kept alive).
async fn run(answer: &str, setup: impl FnOnce(&Path)) -> Option<(String, bool, tempfile::TempDir)> {
    let front = frontend()?;
    if !Path::new("/usr/bin/dbus-daemon").exists() {
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../portal/data");
    let portals = dir.path().join("portals");
    std::fs::create_dir_all(&portals).unwrap();
    std::fs::copy(data.join("sankasi.portal"), portals.join("sankasi.portal")).unwrap();
    let cfgdir = dir.path().join("config/xdg-desktop-portal");
    std::fs::create_dir_all(&cfgdir).unwrap();
    std::fs::copy(data.join("sankasi-portals.conf"), cfgdir.join("sankasi-portals.conf")).unwrap();
    let conf = dir.path().join("bus.conf");
    std::fs::write(
        &conf,
        format!("<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN\" \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n<busconfig><type>session</type><listen>unix:path={}/bus</listen><auth>EXTERNAL</auth><policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>", dir.path().display()),
    )
    .unwrap();
    let mut bus = Command::new("/usr/bin/dbus-daemon").args(["--nofork", "--print-address=1", "--config-file"]).arg(&conf).stdout(Stdio::piped()).spawn().unwrap();
    let mut addr = String::new();
    BufReader::new(bus.stdout.take().unwrap()).read_line(&mut addr).unwrap();
    let addr = addr.trim().to_string();
    let _bus = Kill(bus);

    let home = tempfile::tempdir().unwrap();
    setup(home.path());
    let picker = dir.path().join("dialog.sh");
    let answer = answer.replace("@HOME@", &home.path().display().to_string());
    std::fs::write(&picker, format!("#!/bin/sh\nout=\"\"; while [ $# -gt 0 ]; do [ \"$1\" = \"--result\" ] && out=\"$2\"; shift; done\nprintf '%s' '{answer}' > \"$out\"\n")).unwrap();
    std::fs::set_permissions(&picker, std::fs::Permissions::from_mode(0o755)).unwrap();
    let desktop = dir.path().join("desktop.json");
    std::fs::write(&desktop, "{}").unwrap();
    let conn = zbus::connection::Builder::address(addr.as_str()).unwrap().build().await.unwrap();
    serve(&conn, Config { picker: Some(picker), desktop_json: desktop, poll: Duration::from_millis(50), ..Default::default() }).await.unwrap();
    let fe = Command::new(front)
        .env("DBUS_SESSION_BUS_ADDRESS", &addr)
        .env("XDG_DESKTOP_PORTAL_DIR", &portals)
        .env("XDG_CONFIG_HOME", dir.path().join("config"))
        .env("XDG_CURRENT_DESKTOP", "sankasi")
        .env("XDG_RUNTIME_DIR", dir.path())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let _fe = Kill(fe);
    let mut up = false;
    for _ in 0..100 {
        let o = Command::new("gdbus")
            .env("DBUS_SESSION_BUS_ADDRESS", &addr)
            .args(["call", "--session", "-d", "org.freedesktop.DBus", "-o", "/org/freedesktop/DBus", "-m", "org.freedesktop.DBus.NameHasOwner", "org.freedesktop.portal.Desktop"])
            .output();
        if o.map(|o| String::from_utf8_lossy(&o.stdout).contains("true")).unwrap_or(false) {
            up = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(up, "the frontend did not start");

    let out = tokio::task::spawn_blocking({
        let (addr, home, run_dir) = (addr.clone(), home.path().to_path_buf(), dir.path().to_path_buf());
        move || {
            Command::new(env!("CARGO_BIN_EXE_sankasi-settings"))
                .arg("--add-wallpaper-photo")
                .env("DBUS_SESSION_BUS_ADDRESS", addr)
                .env("HOME", &home)
                .env("XDG_DATA_HOME", home.join("data"))
                .env("XDG_CONFIG_HOME", home.join("config"))
                .env("XDG_RUNTIME_DIR", run_dir)
                .output()
                .unwrap()
        }
    })
    .await
    .unwrap();
    Some((String::from_utf8_lossy(&out.stdout).trim().to_string(), out.status.success(), home))
}

fn png(path: &Path) {
    image_png(path);
}

fn image_png(path: &Path) {
    // a valid 1x1 PNG
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0x90, 0x77, 0x53, 0xDE, 0, 0, 0, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0, 0, 0, 2, 0, 1, 0xE2, 0x21, 0xBC, 0x33, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    std::fs::write(path, PNG).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picture_chosen_in_the_real_file_chooser_becomes_the_wallpaper() {
    let Some((out, ok, home)) = run(r#"{"uris":["file://@HOME@/Holiday%20Snap.PNG"]}"#, |h| png(&h.join("Holiday Snap.PNG"))).await else {
        eprintln!("no xdg-desktop-portal / dbus-daemon: skipping");
        return;
    };
    assert!(ok, "{out}");
    assert_eq!(out, "added photo-holiday-snap.png");
    let added = home.path().join("data/backgrounds/photo-holiday-snap.png");
    assert!(added.is_file(), "copied into ~/.local/share/backgrounds");
    let cfg: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(home.path().join("config/sankasi/desktop.json")).unwrap()).unwrap();
    assert_eq!(cfg["wallpaper"], "photo-holiday-snap", "and it is the wallpaper");
}

#[tokio::test(flavor = "multi_thread")]
async fn closing_the_chooser_changes_nothing() {
    let Some((out, ok, home)) = run("", |_| {}).await else { return };
    assert!(ok && out == "cancelled", "{out}");
    assert!(!home.path().join("data/backgrounds").exists() || std::fs::read_dir(home.path().join("data/backgrounds")).unwrap().next().is_none());
    assert!(!home.path().join("config/sankasi/desktop.json").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_is_not_a_picture_is_refused_with_a_reason() {
    let Some((out, ok, home)) = run(r#"{"uris":["file://@HOME@/notes.txt"]}"#, |h| std::fs::write(h.join("notes.txt"), "just text, not a picture").unwrap()).await else { return };
    assert!(!ok && out.starts_with("error ") && out.contains("PNG and JPEG"), "{out}");
    assert!(!home.path().join("config/sankasi/desktop.json").exists(), "the wallpaper is untouched");
}
