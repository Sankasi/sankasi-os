//! BL2501 (portals/file-chooser, P1): an open request the person granted read-only comes back with `writable` false and the descriptor opened
//! for the grant is O_RDONLY (a granted-writable one is O_RDWR). Test: over a private session bus, OpenFile with a fake dialog answering both ways.
use sankasi_portal::{serve, Config, BACKEND_NAME, OBJECT_PATH};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

struct Bus {
    child: Child,
    address: String,
    _dir: tempfile::TempDir,
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start_bus() -> Option<Bus> {
    if !Path::new("/usr/bin/dbus-daemon").exists() {
        eprintln!("no dbus-daemon: skipping");
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    let conf = dir.path().join("bus.conf");
    std::fs::write(
        &conf,
        format!(
            "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN\" \
             \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n\
             <busconfig><type>session</type><listen>unix:path={}/bus</listen><auth>EXTERNAL</auth>\
             <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
             <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
            dir.path().display()
        ),
    )
    .unwrap();
    let mut child = Command::new("/usr/bin/dbus-daemon")
        .args(["--nofork", "--print-address=1", "--config-file"])
        .arg(&conf)
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).ok()?;
    Some(Bus { child, address: line.trim().to_string(), _dir: dir })
}

async fn connect(addr: &str) -> zbus::Connection {
    zbus::connection::Builder::address(addr).unwrap().build().await.unwrap()
}

fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    let mut f = std::fs::File::create(&p).unwrap();
    writeln!(f, "#!/bin/sh\n{body}").unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn cfg(dir: &Path) -> Config {
    Config { picker: None, door: None, app_chooser: None, desktop_json: dir.join("desktop.json"), poll: Duration::from_millis(50), ..Default::default() }
}


use sankasi_portal::grant::{access_mode, open_granted_uri};
use std::io::Write as _;

type Results = HashMap<String, OwnedValue>;

fn dialog(dir: &Path, read_only: bool) -> PathBuf {
    script(
        dir,
        "dialog.sh",
        &format!(
            r#"out=""; while [ $# -gt 0 ]; do
  case "$1" in --result) out="$2"; shift;; *) shift;; esac
done
echo "{{\"uris\":[\"file://{root}/saved.txt\"],\"read_only\":{ro}}}" > "$out""#,
            root = dir.display(),
            ro = read_only
        ),
    )
}

async fn save(dir: &Path, read_only: bool, bus: &Bus) -> (u32, Results) {
    let server = connect(&bus.address).await;
    let mut c = cfg(dir);
    c.picker = Some(dialog(dir, read_only));
    serve(&server, c).await.unwrap();
    let client = connect(&bus.address).await;
    let mut opts: HashMap<String, Value<'static>> = HashMap::new();
    opts.insert("open_mode".to_string(), Value::from("read-write"));
    let r = client
        .call_method(
            Some(BACKEND_NAME),
            OBJECT_PATH,
            Some("org.freedesktop.impl.portal.FileChooser"),
            "OpenFile",
            &(ObjectPath::try_from("/org/freedesktop/portal/desktop/request/_1_9/s1").unwrap(), "org.example.App", "", "Save", opts),
        )
        .await
        .unwrap();
    r.body().deserialize::<(u32, Results)>().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn bl2501_a_read_only_grant_is_not_writable_and_its_descriptor_is_o_rdonly() {
    let Some(bus) = start_bus() else { return };
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("saved.txt"), "x").unwrap();
    let (resp, res) = save(dir.path(), true, &bus).await;
    assert_eq!(resp, 0);
    let writable: bool = res["writable"].try_clone().unwrap().try_into().unwrap();
    assert!(!writable, "read-only grant: writable must be false");
    let uris: Vec<String> = res["uris"].try_clone().unwrap().try_into().unwrap();
    let mut f = open_granted_uri(&uris[0], writable).unwrap();
    assert_eq!(access_mode(&f), libc::O_RDONLY, "the descriptor is O_RDONLY");
    assert!(f.write_all(b"y").is_err(), "writing through a read-only grant fails");
}

#[tokio::test(flavor = "multi_thread")]
async fn bl2501_a_writable_grant_is_o_rdwr() {
    let Some(bus) = start_bus() else { return };
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("saved.txt"), "x").unwrap();
    let (resp, res) = save(dir.path(), false, &bus).await;
    assert_eq!(resp, 0);
    let writable: bool = res["writable"].try_clone().unwrap().try_into().unwrap();
    assert!(writable);
    let uris: Vec<String> = res["uris"].try_clone().unwrap().try_into().unwrap();
    let mut f = open_granted_uri(&uris[0], writable).unwrap();
    assert_eq!(access_mode(&f), libc::O_RDWR);
    f.write_all(b"y").unwrap();
}
