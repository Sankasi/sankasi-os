//! BL2334: real file chooser portal behaviours. Open, save and folder dialogs from a portal client honour filters, current folder and
//! multiple selection, return URIs, and a cancelled dialog returns the cancel response. A session test with a fake client drives each mode
//! with filters and a preset folder, asserts the returned URIs, and cancellation response codes.
use futures_util::StreamExt;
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

/// Build filter options: [(name, [(kind, pattern)])] where kind 0=glob, 1=mime.
fn filter_options(filters: &[(&str, &[(u32, &str)])]) -> HashMap<String, Value<'static>> {
    let mut o = HashMap::new();
    let fs: Vec<(String, Vec<(u32, String)>)> = filters
        .iter()
        .map(|(name, pats)| (name.to_string(), pats.iter().map(|(k, p)| (*k, p.to_string())).collect()))
        .collect();
    o.insert("filters".to_string(), Value::from(fs));
    o
}

#[tokio::test(flavor = "multi_thread")]
async fn bl2334_open_file_with_filters_and_multiple_returns_uris() {
    let Some(bus) = start_bus() else { return };
    let dir = tempfile::tempdir().unwrap();
    // Dialog script that reads the request JSON, honours current_folder and filters, returns two files.
    let dialog = script(
        dir.path(),
        "dialog.sh",
        r#"out=""; req=""; while [ $# -gt 0 ]; do
  case "$1" in --result) out="$2"; shift;; --request) req="$2"; shift;; *) shift;; esac
done
# Assert the request carries our filter and folder by echoing them back in the result.
folder=$(echo "$req" | grep -o '"current_folder":"[^"]*"' | cut -d'"' -f4)
filter_name=$(echo "$req" | grep -o '"filters":\[.*\]' | head -1 | grep -o '\["Text Files"' | head -1 || true)
if [ -n "$folder" ] && echo "$req" | grep -q '"multiple":true'; then
  echo "{\"uris\":[\"file://${folder}/doc.txt\",\"file://${folder}/notes.md\"],\"current_filter\":0}" > "$out"
else
  exit 1
fi"#,
    );

    let server = connect(&bus.address).await;
    let mut c = cfg(dir.path());
    c.picker = Some(dialog);
    serve(&server, c).await.unwrap();
    let client = connect(&bus.address).await;

    let mut opts = filter_options(&[("Text Files", &[(0, "*.txt"), (0, "*.md")])]);
    opts.insert("multiple".to_string(), Value::from(true));
    opts.insert("current_folder".to_string(), Value::from(dir.path().as_os_str().as_encoded_bytes()));

    let r = client
        .call_method(
            Some(BACKEND_NAME),
            OBJECT_PATH,
            Some("org.freedesktop.impl.portal.FileChooser"),
            "OpenFile",
            &(ObjectPath::try_from("/org/freedesktop/portal/desktop/request/_1_9/open1").unwrap(), "org.example.App", "", "Open documents", opts),
        )
        .await
        .unwrap();
    let (resp, res) = r.body().deserialize::<(u32, Results)>().unwrap();
    assert_eq!(resp, 0, "OpenFile must succeed");
    let uris: Vec<String> = res["uris"].try_clone().unwrap().try_into().unwrap();
    assert_eq!(uris.len(), 2, "must return two URIs for multiple selection");
    assert!(uris[0].ends_with("/doc.txt"), "first URI must be doc.txt: {:?}", uris);
    assert!(uris[1].ends_with("/notes.md"), "second URI must be notes.md: {:?}", uris);
    // current_filter is returned as a structure (name, [(kind, pattern)]), not a plain index.
    let cf: (String, Vec<(u32, String)>) = res["current_filter"].try_clone().unwrap().try_into().unwrap();
    assert_eq!(cf.0, "Text Files", "current_filter name must match the selected filter");
}

#[tokio::test(flavor = "multi_thread")]
async fn bl2334_save_file_with_current_name_and_folder_returns_uri() {
    let Some(bus) = start_bus() else { return };
    let dir = tempfile::tempdir().unwrap();
    // Dialog script that echoes back the current_name and current_folder as the saved URI.
    let dialog = script(
        dir.path(),
        "dialog.sh",
        r#"out=""; req=""; while [ $# -gt 0 ]; do
  case "$1" in --result) out="$2"; shift;; --request) req="$2"; shift;; *) shift;; esac
done
name=$(echo "$req" | grep -o '"current_name":"[^"]*"' | cut -d'"' -f4)
folder=$(echo "$req" | grep -o '"current_folder":"[^"]*"' | cut -d'"' -f4)
mode=$(echo "$req" | grep -o '"mode":"[^"]*"' | cut -d'"' -f4)
if [ "$mode" = "save" ] && [ -n "$name" ] && [ -n "$folder" ]; then
  echo "{\"uris\":[\"file://${folder}/${name}\"]}" > "$out"
else
  exit 1
fi"#,
    );

    let server = connect(&bus.address).await;
    let mut c = cfg(dir.path());
    c.picker = Some(dialog);
    serve(&server, c).await.unwrap();
    let client = connect(&bus.address).await;

    let mut opts = HashMap::new();
    opts.insert("current_name".to_string(), Value::from("report.pdf"));
    opts.insert("current_folder".to_string(), Value::from(dir.path().as_os_str().as_encoded_bytes()));

    let r = client
        .call_method(
            Some(BACKEND_NAME),
            OBJECT_PATH,
            Some("org.freedesktop.impl.portal.FileChooser"),
            "SaveFile",
            &(ObjectPath::try_from("/org/freedesktop/portal/desktop/request/_1_9/save1").unwrap(), "org.example.App", "", "Save report", opts),
        )
        .await
        .unwrap();
    let (resp, res) = r.body().deserialize::<(u32, Results)>().unwrap();
    assert_eq!(resp, 0, "SaveFile must succeed");
    let uris: Vec<String> = res["uris"].try_clone().unwrap().try_into().unwrap();
    assert_eq!(uris.len(), 1, "SaveFile must return exactly one URI");
    assert!(uris[0].ends_with("/report.pdf"), "URI must use current_name in current_folder: {:?}", uris);
}

#[tokio::test(flavor = "multi_thread")]
async fn bl2334_open_folder_returns_directory_uri() {
    let Some(bus) = start_bus() else { return };
    let dir = tempfile::tempdir().unwrap();
    // Dialog script that checks directory:true and returns the folder URI.
    let dialog = script(
        dir.path(),
        "dialog.sh",
        r#"out=""; req=""; while [ $# -gt 0 ]; do
  case "$1" in --result) out="$2"; shift;; --request) req="$2"; shift;; *) shift;; esac
done
folder=$(echo "$req" | grep -o '"current_folder":"[^"]*"' | cut -d'"' -f4)
is_dir=$(echo "$req" | grep -o '"directory":true' || true)
mode=$(echo "$req" | grep -o '"mode":"[^"]*"' | cut -d'"' -f4)
if [ "$mode" = "open-folder" ] && [ -n "$is_dir" ] && [ -n "$folder" ]; then
  echo "{\"uris\":[\"file://${folder}\"]}" > "$out"
else
  exit 1
fi"#,
    );

    let server = connect(&bus.address).await;
    let mut c = cfg(dir.path());
    c.picker = Some(dialog);
    serve(&server, c).await.unwrap();
    let client = connect(&bus.address).await;

    let mut opts = HashMap::new();
    opts.insert("directory".to_string(), Value::from(true));
    opts.insert("current_folder".to_string(), Value::from(dir.path().as_os_str().as_encoded_bytes()));

    let r = client
        .call_method(
            Some(BACKEND_NAME),
            OBJECT_PATH,
            Some("org.freedesktop.impl.portal.FileChooser"),
            "OpenFile",
            &(ObjectPath::try_from("/org/freedesktop/portal/desktop/request/_1_9/folder1").unwrap(), "org.example.App", "", "Choose folder", opts),
        )
        .await
        .unwrap();
    let (resp, res) = r.body().deserialize::<(u32, Results)>().unwrap();
    assert_eq!(resp, 0, "OpenFile with directory:true must succeed");
    let uris: Vec<String> = res["uris"].try_clone().unwrap().try_into().unwrap();
    assert_eq!(uris.len(), 1, "folder dialog must return exactly one URI");
    assert!(uris[0].starts_with("file://"), "folder URI must be a file:// URI: {:?}", uris);
}

#[tokio::test(flavor = "multi_thread")]
async fn bl2334_cancelled_dialog_returns_cancel_response() {
    let Some(bus) = start_bus() else { return };
    let dir = tempfile::tempdir().unwrap();
    // Dialog script that always exits 1 (cancel).
    let dialog = script(dir.path(), "dialog.sh", "exit 1");

    let server = connect(&bus.address).await;
    let mut c = cfg(dir.path());
    c.picker = Some(dialog);
    serve(&server, c).await.unwrap();
    let client = connect(&bus.address).await;

    // Cancel on OpenFile.
    let r = client
        .call_method(
            Some(BACKEND_NAME),
            OBJECT_PATH,
            Some("org.freedesktop.impl.portal.FileChooser"),
            "OpenFile",
            &(ObjectPath::try_from("/org/freedesktop/portal/desktop/request/_1_9/cancel1").unwrap(), "org.example.App", "", "Open", HashMap::<String, Value<'static>>::new()),
        )
        .await
        .unwrap();
    let (resp, res) = r.body().deserialize::<(u32, Results)>().unwrap();
    assert_eq!(resp, 1, "cancelled OpenFile must return RESPONSE_CANCELLED (1)");
    assert!(res.is_empty(), "cancelled response must have no results");

    // Cancel on SaveFile.
    let r = client
        .call_method(
            Some(BACKEND_NAME),
            OBJECT_PATH,
            Some("org.freedesktop.impl.portal.FileChooser"),
            "SaveFile",
            &(ObjectPath::try_from("/org/freedesktop/portal/desktop/request/_1_9/cancel2").unwrap(), "org.example.App", "", "Save", HashMap::<String, Value<'static>>::new()),
        )
        .await
        .unwrap();
    let (resp, res) = r.body().deserialize::<(u32, Results)>().unwrap();
    assert_eq!(resp, 1, "cancelled SaveFile must return RESPONSE_CANCELLED (1)");
    assert!(res.is_empty(), "cancelled SaveFile response must have no results");
}

#[tokio::test(flavor = "multi_thread")]
async fn bl2334_closing_request_while_dialog_waits_returns_other_response() {
    let Some(bus) = start_bus() else { return };
    let dir = tempfile::tempdir().unwrap();
    let hangs = dir.path().join("hang-pid");
    // Dialog script that waits forever, writing its PID so we can verify it gets killed.
    let dialog = script(
        dir.path(),
        "dialog.sh",
        &format!("echo $$ > {}; exec sleep 600", hangs.display()),
    );

    let server = connect(&bus.address).await;
    let mut c = cfg(dir.path());
    c.picker = Some(dialog);
    serve(&server, c).await.unwrap();
    let client = connect(&bus.address).await;

    let handle = "/org/freedesktop/portal/desktop/request/_1_9/close1";
    let pending = {
        let c2 = client.clone();
        tokio::spawn(async move {
            c2.call_method(
                Some(BACKEND_NAME),
                OBJECT_PATH,
                Some("org.freedesktop.impl.portal.FileChooser"),
                "OpenFile",
                &(ObjectPath::try_from(handle).unwrap(), "org.example.App", "", "Open", HashMap::<String, Value<'static>>::new()),
            )
            .await
            .unwrap()
            .body()
            .deserialize::<(u32, Results)>()
            .unwrap()
        })
    };

    // Wait for the dialog to start.
    for _ in 0..100 {
        if hangs.exists() { break; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(hangs.exists(), "the dialog must have started");
    let pid: i32 = std::fs::read_to_string(&hangs).unwrap().trim().parse().unwrap();

    // Close the request: the backend must return RESPONSE_OTHER (2) and kill the dialog.
    client
        .call_method(Some(BACKEND_NAME), handle, Some("org.freedesktop.impl.portal.Request"), "Close", &())
        .await
        .unwrap();
    let (resp, _) = tokio::time::timeout(Duration::from_secs(5), pending).await.unwrap().unwrap();
    assert_eq!(resp, 2, "closing the request must return RESPONSE_OTHER (2)");

    // The dialog process must be gone.
    let mut gone = false;
    for _ in 0..40 {
        if !Path::new(&format!("/proc/{pid}")).exists() { gone = true; break; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(gone, "closing the request must kill the dialog process");
}