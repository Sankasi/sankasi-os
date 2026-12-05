//! The portal's file chooser (org.freedesktop.portal.FileChooser, answered by Files --pick) for the Save location row: one folder.

use std::collections::HashMap;
use std::path::PathBuf;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedValue, Value};

const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const OBJECT: &str = "/org/freedesktop/portal/desktop";
pub const TIMEOUT_SECS: u64 = 120;

/// `file://` URIs (percent-encoded) or plain paths as paths.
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

/// Ask the session's portal for a folder, opening at `start`. Blocks (call it off the window thread). Ok(None): the chooser was closed.
pub fn choose_folder(start: &std::path::Path) -> Result<Option<PathBuf>, String> {
    let conn = Connection::session().map_err(|e| format!("no session bus: {e}"))?;
    let token = format!("sankasi_cam_{}", std::process::id());
    let sender = conn.unique_name().map(|n| n.as_str().trim_start_matches(':').replace('.', "_")).ok_or("no bus name")?;
    let request_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let request = Proxy::new(&conn, DESKTOP, request_path.as_str(), "org.freedesktop.portal.Request").map_err(|e| e.to_string())?;
    let mut responses = request.receive_signal("Response").map_err(|e| e.to_string())?;
    let chooser = Proxy::new(&conn, DESKTOP, OBJECT, "org.freedesktop.portal.FileChooser").map_err(|e| format!("no file chooser portal: {e}"))?;
    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("handle_token", Value::from(token.as_str()));
    options.insert("directory", Value::from(true));
    if start.is_dir() {
        let mut bytes = start.to_string_lossy().into_owned().into_bytes();
        bytes.push(0);
        options.insert("current_folder", Value::from(bytes));
    }
    let _handle: zbus::zvariant::OwnedObjectPath = chooser.call("OpenFile", &("", "Save photos in", options)).map_err(|e| format!("the file chooser did not open: {e}"))?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let msg = responses.next();
        let _ = tx.send(msg.map(|m| m.body().deserialize::<(u32, HashMap<String, OwnedValue>)>().map_err(|e| e.to_string())));
    });
    let (code, results) = rx.recv_timeout(std::time::Duration::from_secs(TIMEOUT_SECS)).map_err(|_| "the file chooser was left open for two minutes".to_string())?.ok_or("the file chooser closed")??;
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
    fn the_chosen_folder_comes_back_from_its_uri() {
        assert_eq!(uris_to_paths(&["file:///home/a%20b/Photos".into(), "/tmp/x".into(), "https://x".into()]), vec![PathBuf::from("/home/a b/Photos"), PathBuf::from("/tmp/x")]);
    }
}
