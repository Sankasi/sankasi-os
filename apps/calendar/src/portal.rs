//! The portal's file chooser (org.freedesktop.portal.FileChooser, answered by Files --pick) for File > Import: an .ics file.

use std::collections::HashMap;
use std::path::PathBuf;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedValue, Value};

const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const OBJECT: &str = "/org/freedesktop/portal/desktop";
/// How long the chooser may stay open before the request is dropped.
pub const TIMEOUT_SECS: u64 = 120;

/// The filter the chooser gets: calendar files by glob and by type.
pub fn ics_filter() -> (&'static str, Vec<(u32, &'static str)>) {
    ("Calendar files", vec![(0, "*.ics"), (0, "*.ICS"), (1, "text/calendar")])
}

/// `file:///home/a%20b/x.ics` -> `/home/a b/x.ics`; other schemes are not files.
pub fn uris_to_paths(uris: &[String]) -> Vec<PathBuf> {
    uris.iter().filter_map(|u| u.strip_prefix("file://").map(percent_decode).or_else(|| u.starts_with('/').then(|| u.clone()))).map(PathBuf::from).collect()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The folder the chooser opens in: `~/Downloads` when it exists, else the home folder.
pub fn start_dir() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let d = home.join("Downloads");
    Some(if d.is_dir() { d } else { home })
}

/// Ask the session's portal for an .ics file. Blocks (call it off the window thread). Ok(None): the person closed the chooser.
pub fn choose_ics() -> Result<Option<PathBuf>, String> {
    let conn = Connection::session().map_err(|e| format!("no session bus: {e}"))?;
    let token = format!("sankasi_cal_{}", std::process::id());
    let sender = conn.unique_name().map(|n| n.as_str().trim_start_matches(':').replace('.', "_")).ok_or("no bus name")?;
    let request_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    // listen before asking, so the answer cannot be missed
    let request = Proxy::new(&conn, DESKTOP, request_path.as_str(), "org.freedesktop.portal.Request").map_err(|e| e.to_string())?;
    let mut responses = request.receive_signal("Response").map_err(|e| e.to_string())?;
    let chooser = Proxy::new(&conn, DESKTOP, OBJECT, "org.freedesktop.portal.FileChooser").map_err(|e| format!("no file chooser portal: {e}"))?;
    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("handle_token", Value::from(token.as_str()));
    options.insert("filters", Value::from(vec![ics_filter()]));
    options.insert("multiple", Value::from(false));
    if let Some(dir) = start_dir() {
        let mut bytes = dir.to_string_lossy().into_owned().into_bytes();
        bytes.push(0);
        options.insert("current_folder", Value::from(bytes));
    }
    let _handle: zbus::zvariant::OwnedObjectPath = chooser.call("OpenFile", &("", "Import events", options)).map_err(|e| format!("the file chooser did not open: {e}"))?;
    // the signal iterator blocks: wait for it on a thread so the request can time out
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let msg = responses.next();
        let _ = tx.send(msg.map(|m| m.body().deserialize::<(u32, HashMap<String, OwnedValue>)>().map_err(|e| e.to_string())));
    });
    let answer = rx.recv_timeout(std::time::Duration::from_secs(TIMEOUT_SECS)).map_err(|_| "the file chooser was left open for two minutes".to_string())?.ok_or("the file chooser closed")??;
    let (code, results) = answer;
    if code != 0 {
        return Ok(None);
    }
    let uris: Vec<String> = results.get("uris").and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok()).unwrap_or_default();
    Ok(uris_to_paths(&uris).into_iter().next())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chooser_is_asked_for_ics_files() {
        let (name, rules) = ics_filter();
        assert_eq!(name, "Calendar files");
        assert!(rules.contains(&(0, "*.ics")) && rules.contains(&(1, "text/calendar")));
    }

    /// A private session bus with a fake portal on it: the chooser returns one file, then is cancelled. This runs the real client code
    /// (`choose_ics`) against the portal's calling convention (OpenFile, the request object, the Response signal).
    struct FakePortal {
        answer: std::sync::Mutex<Option<String>>,
        conn: std::sync::Mutex<Option<Connection>>,
    }

    #[zbus::interface(name = "org.freedesktop.portal.FileChooser")]
    impl FakePortal {
        fn open_file(&self, _parent: String, title: String, options: HashMap<String, OwnedValue>, #[zbus(header)] hdr: zbus::message::Header<'_>) -> zbus::fdo::Result<zbus::zvariant::OwnedObjectPath> {
            assert_eq!(title, "Import events");
            let token: String = options.get("handle_token").and_then(|v| String::try_from(v.try_clone().ok()?).ok()).unwrap_or_default();
            let sender = hdr.sender().map(|s| s.as_str().trim_start_matches(':').replace('.', "_")).unwrap_or_default();
            let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
            let answer = self.answer.lock().unwrap().take();
            let p2 = path.clone();
            let conn = self.conn.lock().unwrap().clone().expect("the server connection");
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(300));
                let mut results: HashMap<&str, Value<'_>> = HashMap::new();
                let code = match &answer {
                    Some(uri) => {
                        results.insert("uris", Value::from(vec![uri.as_str()]));
                        0u32
                    }
                    None => 1u32,
                };
                conn.emit_signal(None::<&str>, p2.as_str(), "org.freedesktop.portal.Request", "Response", &(code, results)).unwrap();
            });
            Ok(zbus::zvariant::OwnedObjectPath::try_from(path).unwrap())
        }
    }

    #[test]
    fn choose_ics_against_a_fake_portal_on_a_private_bus() {
        use std::process::Command;
        if !std::path::Path::new("/usr/bin/dbus-daemon").exists() {
            eprintln!("no dbus-daemon: skipping");
            return;
        }
        let out = Command::new("/usr/bin/dbus-daemon").args(["--session", "--fork", "--print-address", "--print-pid"]).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let mut lines = text.lines();
        let addr = lines.next().unwrap().to_string();
        let pid = lines.next().unwrap_or("").trim().to_string();
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &addr);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let portal = FakePortal { answer: std::sync::Mutex::new(Some("file:///home/a/My%20Events.ics".into())), conn: std::sync::Mutex::new(None) };
            let _server = zbus::blocking::connection::Builder::session().unwrap().name("org.freedesktop.portal.Desktop").unwrap().serve_at("/org/freedesktop/portal/desktop", portal).unwrap().build().unwrap();
            {
                let h = _server.object_server().interface::<_, FakePortal>("/org/freedesktop/portal/desktop").unwrap();
                *h.get().conn.lock().unwrap() = Some(_server.clone());
            }
            let got = choose_ics().unwrap();
            assert_eq!(got, Some(PathBuf::from("/home/a/My Events.ics")), "the chosen file comes back as a path");
            // a second ask: the person closes the chooser
            let again = _server.object_server().interface::<_, FakePortal>("/org/freedesktop/portal/desktop").unwrap();
            *again.get().answer.lock().unwrap() = None;
            assert_eq!(choose_ics().unwrap(), None, "a closed chooser is not an error");
        }));
        let _ = Command::new("kill").arg(&pid).status();
        if let Err(e) = result {
            std::panic::resume_unwind(e);
        }
    }

    #[test]
    fn file_uris_become_paths() {
        let u = vec!["file:///home/a/My%20Events.ics".to_string(), "https://x/y.ics".to_string(), "/tmp/z.ics".to_string()];
        assert_eq!(uris_to_paths(&u), [PathBuf::from("/home/a/My Events.ics"), PathBuf::from("/tmp/z.ics")]);
        assert_eq!(percent_decode("a%2"), "a%2", "a cut escape stays");
        assert_eq!(percent_decode("%C3%BC"), "\u{fc}");
    }
}
