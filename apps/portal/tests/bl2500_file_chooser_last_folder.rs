//! BL2500 (portals/file-chooser, P1): the file chooser portal remembers the last folder per calling app-id in
//! `$XDG_STATE_HOME/sankasi-portals/file-chooser.json` (a key per app, never global). Reopening from the same app restores that folder; another
//! app does not see it. Test: over a private session bus, OpenFile from two app-ids with a fake dialog; each gets its own folder the second time.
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


type Results = HashMap<String, OwnedValue>;

/// The fake dialog: records the folder it was started in (`seen-<app>-<n>`) and answers with a file in `<root>/<app>-dir`.
fn dialog(dir: &Path) -> PathBuf {
    script(
        dir,
        "dialog.sh",
        &format!(
            r#"out=""; req=""; while [ $# -gt 0 ]; do
  case "$1" in --result) out="$2"; shift;; --request) req="$2"; shift;; *) shift;; esac
done
app=$(echo "$req" | grep -o '"app_id":"[^"]*"' | cut -d'"' -f4)
folder=$(echo "$req" | grep -o '"current_folder":"[^"]*"' | cut -d'"' -f4)
n=1; while [ -e "{root}/seen-$app-$n" ]; do n=$((n+1)); done
echo "$folder" > "{root}/seen-$app-$n"
mkdir -p "{root}/$app-dir"
echo "{{\"uris\":[\"file://{root}/$app-dir/f.txt\"]}}" > "$out""#,
            root = dir.display()
        ),
    )
}

async fn open(client: &zbus::Connection, app: &str, n: u32, folder: Option<&Path>) -> u32 {
    let mut opts: HashMap<String, Value<'static>> = HashMap::new();
    if let Some(f) = folder {
        opts.insert("current_folder".to_string(), Value::from(f.as_os_str().as_encoded_bytes().to_vec()));
    }
    let r = client
        .call_method(
            Some(BACKEND_NAME),
            OBJECT_PATH,
            Some("org.freedesktop.impl.portal.FileChooser"),
            "OpenFile",
            &(ObjectPath::try_from(format!("/org/freedesktop/portal/desktop/request/_1_9/{}{n}", app.replace('.', "_"))).unwrap(), app, "", "Open", opts),
        )
        .await
        .unwrap();
    r.body().deserialize::<(u32, Results)>().unwrap().0
}

fn seen(root: &Path, app: &str, n: u32) -> String {
    std::fs::read_to_string(root.join(format!("seen-{app}-{n}"))).unwrap().trim().to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn bl2500_each_app_reopens_in_its_own_last_folder_and_never_sees_anothers() {
    let Some(bus) = start_bus() else { return };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let state = root.join("state/sankasi-portals");
    let server = connect(&bus.address).await;
    let mut c = cfg(root);
    c.picker = Some(dialog(root));
    c.state_dir = Some(state.clone());
    serve(&server, c).await.unwrap();
    let client = connect(&bus.address).await;
    // first opens: nothing remembered, the dialog is told no folder
    assert_eq!(open(&client, "org.a.App", 1, None).await, 0);
    assert_eq!(open(&client, "org.b.App", 1, None).await, 0);
    assert_eq!(seen(root, "org.a.App", 1), "", "first time: no folder");
    assert_eq!(seen(root, "org.b.App", 1), "");
    // second opens: each gets the folder its own first answer was in
    assert_eq!(open(&client, "org.a.App", 2, None).await, 0);
    assert_eq!(open(&client, "org.b.App", 2, None).await, 0);
    assert_eq!(seen(root, "org.a.App", 2), format!("{}/org.a.App-dir", root.display()));
    assert_eq!(seen(root, "org.b.App", 2), format!("{}/org.b.App-dir", root.display()));
    // a third app that never opened anything gets nothing of the others
    assert_eq!(open(&client, "org.c.App", 1, None).await, 0);
    assert_eq!(seen(root, "org.c.App", 1), "", "never leaks to another app");
    // an app that names its own folder keeps it
    assert_eq!(open(&client, "org.a.App", 3, Some(root)).await, 0);
    assert_eq!(seen(root, "org.a.App", 3), root.display().to_string());
    // the store is one key per app, in the state directory
    let text = std::fs::read_to_string(state.join("file-chooser.json")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(v.get("org.a.App").is_some() && v.get("org.b.App").is_some() && v.get("org.c.App").is_some(), "{text}");
}
