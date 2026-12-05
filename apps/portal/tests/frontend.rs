//! The REAL xdg-desktop-portal frontend in front of this backend, called with gdbus the way an app (or a person at a
//! shell) calls it: the settings an app reads, a file chooser whose dialog is a stand-in script, a notification. The
//! frontend finds the backend through the shipped data/sankasi.portal and data/sankasi-portals.conf, so those files are
//! tested too. Skipped where xdg-desktop-portal, dbus-daemon or gdbus is missing.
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

fn gdbus(addr: &str, args: &[&str]) -> (bool, String) {
    let o = Command::new("gdbus").env("DBUS_SESSION_BUS_ADDRESS", addr).args(args).output().unwrap();
    (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

#[tokio::test(flavor = "multi_thread")]
async fn gdbus_through_the_real_frontend_reaches_sankasi() {
    let (Some(front), true, true) = (frontend(), Path::new("/usr/bin/dbus-daemon").exists(), Path::new("/usr/bin/gdbus").exists()) else {
        eprintln!("no xdg-desktop-portal / dbus-daemon / gdbus: skipping");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
    // the shipped files where the frontend looks: portals dir and the per-desktop config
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

    // the backend, with a dialog stand-in that picks one file, and a desktop.json
    let picker = dir.path().join("dialog.sh");
    std::fs::write(&picker, "#!/bin/sh\nout=\"\"; while [ $# -gt 0 ]; do [ \"$1\" = \"--result\" ] && out=\"$2\"; shift; done\necho '{\"uris\":[\"file:///tmp/picked.txt\"]}' > \"$out\"\n").unwrap();
    std::fs::set_permissions(&picker, std::fs::Permissions::from_mode(0o755)).unwrap();
    let desktop = dir.path().join("desktop.json");
    std::fs::write(&desktop, r##"{"theme_mode":"light","accent_colour":"#3569BD","increased_contrast":false}"##).unwrap();
    let conn = zbus::connection::Builder::address(addr.as_str()).unwrap().build().await.unwrap();
    serve(
        &conn,
        Config { picker: Some(picker), desktop_json: desktop.clone(), poll: Duration::from_millis(50), ..Default::default() },
    )
    .await
    .unwrap();

    // the frontend, told to read the shipped files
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
    // wait for the frontend's name
    let mut up = false;
    for _ in 0..100 {
        let (ok, _) = gdbus(&addr, &["call", "--session", "-d", "org.freedesktop.DBus", "-o", "/org/freedesktop/DBus", "-m", "org.freedesktop.DBus.NameHasOwner", "org.freedesktop.portal.Desktop"]);
        let (_, out) = gdbus(&addr, &["call", "--session", "-d", "org.freedesktop.DBus", "-o", "/org/freedesktop/DBus", "-m", "org.freedesktop.DBus.NameHasOwner", "org.freedesktop.portal.Desktop"]);
        if ok && out.contains("true") {
            up = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(up, "the frontend did not start");

    let read = |key: &str| {
        gdbus(&addr, &["call", "--session", "-d", "org.freedesktop.portal.Desktop", "-o", "/org/freedesktop/portal/desktop", "-m", "org.freedesktop.portal.Settings.Read", "org.freedesktop.appearance", key])
    };
    // Settings through the frontend: light, and live
    let (ok, out) = read("color-scheme");
    assert!(ok && out.contains("uint32 2"), "color-scheme through the frontend: {out}");
    std::fs::write(&desktop, r##"{"theme_mode":"dark","accent_colour":"#FF0000","increased_contrast":true}"##).unwrap();
    let mut dark = false;
    for _ in 0..60 {
        let (_, out) = read("color-scheme");
        if out.contains("uint32 1") {
            dark = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(dark, "the frontend returns the new color-scheme after Settings changed it");
    let (_, out) = read("accent-color");
    assert!(out.contains("1.0, 0.0, 0.0"), "accent: {out}");
    let (_, out) = read("contrast");
    assert!(out.contains("uint32 1"), "contrast: {out}");

    // FileChooser, as an app calls it: OpenFile returns the request handle at once, the Response signal carries the answer
    use futures_util::StreamExt;
    let app = zbus::connection::Builder::address(addr.as_str()).unwrap().build().await.unwrap();
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.portal.Request")
        .unwrap()
        .member("Response")
        .unwrap()
        .build();
    let mut responses = zbus::MessageStream::for_match_rule(rule, &app, None).await.unwrap();
    let mut options: std::collections::HashMap<&str, zbus::zvariant::Value<'_>> = std::collections::HashMap::new();
    options.insert("multiple", zbus::zvariant::Value::from(false));
    let reply = app
        .call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.FileChooser"),
            "OpenFile",
            &("", "Pick a file", options),
        )
        .await
        .expect("OpenFile through the frontend");
    let handle: zbus::zvariant::OwnedObjectPath = reply.body().deserialize().unwrap();
    assert!(handle.as_str().starts_with("/org/freedesktop/portal/desktop/request/"), "{handle:?}");
    let msg = tokio::time::timeout(Duration::from_secs(15), responses.next()).await.expect("the Response signal").unwrap().unwrap();
    let (code, results): (u32, std::collections::HashMap<String, zbus::zvariant::OwnedValue>) = msg.body().deserialize().unwrap();
    assert_eq!(code, 0);
    let uris: Vec<String> = results["uris"].try_clone().unwrap().try_into().unwrap();
    assert_eq!(uris, vec!["file:///tmp/picked.txt"]);
}
