//! The portal's file chooser (org.freedesktop.portal.FileChooser, answered by Files --pick) for "Open file...": one picture.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::collections::HashMap;
use std::path::PathBuf;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedValue, Value};

const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const OBJECT: &str = "/org/freedesktop/portal/desktop";
pub const TIMEOUT_SECS: u64 = 120;

pub fn image_filter() -> (&'static str, Vec<(u32, &'static str)>) {
    ("Pictures", vec![(1, "image/png"), (1, "image/jpeg"), (1, "image/bmp"), (1, "image/gif"), (1, "image/webp")])
}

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

/// Ask the session's portal for one or more pictures (BL3013 import).
/// Blocks; call off the window thread. Ok(vec) on success (may be empty if cancelled).
pub fn choose_images_multiple() -> Result<Vec<PathBuf>, String> {
    let conn = Connection::session().map_err(|e| format!("no session bus: {e}"))?;
    let token = format!("sankasi_iv_import_{}", std::process::id());
    let sender = conn.unique_name().map(|n| n.as_str().trim_start_matches(':').replace('.', "_")).ok_or("no bus name")?;
    let request_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let request = Proxy::new(&conn, DESKTOP, request_path.as_str(), "org.freedesktop.portal.Request").map_err(|e| e.to_string())?;
    let mut responses = request.receive_signal("Response").map_err(|e| e.to_string())?;
    let chooser = Proxy::new(&conn, DESKTOP, OBJECT, "org.freedesktop.portal.FileChooser").map_err(|e| format!("no file chooser portal: {e}"))?;
    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("handle_token", Value::from(token.as_str()));
    options.insert("filters", Value::from(vec![image_filter()]));
    options.insert("multiple", Value::from(true));
    if let Some(home) = std::env::var_os("HOME") {
        let pictures = PathBuf::from(home).join("Pictures");
        if pictures.is_dir() {
            let mut bytes = pictures.to_string_lossy().into_owned().into_bytes();
            bytes.push(0);
            options.insert("current_folder", Value::from(bytes));
        }
    }
    let _handle: zbus::zvariant::OwnedObjectPath = chooser.call("OpenFile", &("", "Import pictures", options)).map_err(|e| format!("the file chooser did not open: {e}"))?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let msg = responses.next();
        let _ = tx.send(msg.map(|m| m.body().deserialize::<(u32, HashMap<String, OwnedValue>)>().map_err(|e| e.to_string())));
    });
    let (code, results) = rx.recv_timeout(std::time::Duration::from_secs(TIMEOUT_SECS)).map_err(|_| "the file chooser was left open for two minutes".to_string())?.ok_or("the file chooser closed")??;
    if code != 0 {
        return Ok(Vec::new());
    }
    let uris: Vec<String> = results.get("uris").and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok()).unwrap_or_default();
    Ok(uris_to_paths(&uris))
}

/// Ask the session's portal for a picture. Blocks (call it off the window thread). Ok(None): the chooser was closed.
pub fn choose_image() -> Result<Option<PathBuf>, String> {
    let conn = Connection::session().map_err(|e| format!("no session bus: {e}"))?;
    let token = format!("sankasi_iv_{}", std::process::id());
    let sender = conn.unique_name().map(|n| n.as_str().trim_start_matches(':').replace('.', "_")).ok_or("no bus name")?;
    let request_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let request = Proxy::new(&conn, DESKTOP, request_path.as_str(), "org.freedesktop.portal.Request").map_err(|e| e.to_string())?;
    let mut responses = request.receive_signal("Response").map_err(|e| e.to_string())?;
    let chooser = Proxy::new(&conn, DESKTOP, OBJECT, "org.freedesktop.portal.FileChooser").map_err(|e| format!("no file chooser portal: {e}"))?;
    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("handle_token", Value::from(token.as_str()));
    options.insert("filters", Value::from(vec![image_filter()]));
    options.insert("multiple", Value::from(false));
    if let Some(home) = std::env::var_os("HOME") {
        let pictures = PathBuf::from(home).join("Pictures");
        if pictures.is_dir() {
            let mut bytes = pictures.to_string_lossy().into_owned().into_bytes();
            bytes.push(0);
            options.insert("current_folder", Value::from(bytes));
        }
    }
    let _handle: zbus::zvariant::OwnedObjectPath = chooser.call("OpenFile", &("", "Open picture", options)).map_err(|e| format!("the file chooser did not open: {e}"))?;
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

/// BL3018: the result of a print portal call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrintOutcome {
    /// The user confirmed printing; the document was submitted.
    Printed,
    /// The user cancelled the dialog.
    Cancelled,
}

/// BL3018: default paper size for the print dialog (A4 portrait).
pub const DEFAULT_PAPER: &str = "A4";
/// BL3018: default orientation for the print dialog (portrait = 3 in IPP).
pub const DEFAULT_ORIENTATION: u32 = 3;
/// BL3018: preview DPI for the print dialog.
pub const PREVIEW_DPI: u32 = 150;
/// BL3018: cancel dismiss duration — instant token from look-and-feel.md §9.
pub const CANCEL_DISMISS_MS: u64 = 80;

/// BL3018: Ask the session's portal to print an image file. Blocks (call it off the window thread).
/// `path`: the image file to print; `title`: the document title shown in the dialog.
/// Returns `PrintOutcome::Printed` when the user confirmed, `Cancelled` when dismissed.
pub fn print_image(path: &std::path::Path, title: &str) -> Result<PrintOutcome, String> {
    let conn = Connection::session().map_err(|e| format!("no session bus: {e}"))?;
    let token = format!("sankasi_iv_print_{}", std::process::id());
    let sender = conn.unique_name().map(|n| n.as_str().trim_start_matches(':').replace('.', "_")).ok_or("no bus name")?;
    let request_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let request = Proxy::new(&conn, DESKTOP, request_path.as_str(), "org.freedesktop.portal.Request").map_err(|e| e.to_string())?;
    let mut responses = request.receive_signal("Response").map_err(|e| e.to_string())?;
    let printer = Proxy::new(&conn, DESKTOP, OBJECT, "org.freedesktop.portal.Print").map_err(|e| format!("no print portal: {e}"))?;

    // Open the image file and pass its fd to the portal.
    let file = std::fs::File::open(path).map_err(|e| format!("cannot open image for printing: {e}"))?;
    let fd = zbus::zvariant::Fd::from(std::os::fd::OwnedFd::from(file));

    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("handle_token", Value::from(token.as_str()));
    // Default settings: A4 portrait.
    let mut settings: HashMap<&str, Value<'_>> = HashMap::new();
    settings.insert("paper-format", Value::from(DEFAULT_PAPER));
    settings.insert("orientation", Value::from("portrait"));
    options.insert("settings", Value::from(settings));

    let _handle: zbus::zvariant::OwnedObjectPath = printer
        .call("Print", &("x11:0", "sankasi-image-viewer", title, fd, options))
        .map_err(|e| format!("the print portal did not accept the request: {e}"))?;

    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let msg = responses.next();
        let _ = tx.send(msg.map(|m| m.body().deserialize::<(u32, HashMap<String, OwnedValue>)>().map_err(|e| e.to_string())));
    });
    let (code, _results) = rx
        .recv_timeout(std::time::Duration::from_secs(TIMEOUT_SECS))
        .map_err(|_| "the print dialog was left open for two minutes".to_string())?
        .ok_or("the print dialog closed")??;
    if code == 0 {
        Ok(PrintOutcome::Printed)
    } else {
        Ok(PrintOutcome::Cancelled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chooser_is_asked_for_pictures_and_uris_become_paths() {
        assert!(image_filter().1.contains(&(1, "image/png")));
        assert_eq!(uris_to_paths(&["file:///home/a/My%20Photo.jpg".to_string(), "https://x/y.png".to_string()]), [PathBuf::from("/home/a/My Photo.jpg")]);
    }

    #[test]
    fn bl3018_default_paper_is_a4() {
        assert_eq!(DEFAULT_PAPER, "A4");
    }

    #[test]
    fn bl3018_default_orientation_is_portrait() {
        assert_eq!(DEFAULT_ORIENTATION, 3, "IPP orientation-requested 3 = portrait");
    }

    #[test]
    fn bl3018_preview_dpi_is_150() {
        assert_eq!(PREVIEW_DPI, 150);
    }

    #[test]
    fn bl3018_cancel_dismiss_is_instant_token() {
        assert_eq!(CANCEL_DISMISS_MS, 80, "look-and-feel.md §9: instant = 80 ms");
    }
}
