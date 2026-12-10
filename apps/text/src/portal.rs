//! BL3059: XDG desktop portal file chooser for Open (Ctrl+O). The portal dialog
//! enter uses system-default motion (not shell-controlled). The chooser runs on a
//! worker thread so the window stays free; the window polls with [`poll`] and
//! opens the chosen file. A cancelled or failed chooser answers nothing.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

// BL4845: this module is not yet wired into the shipped binary; keep it warning-clean without dead-code noise (its tests still run).
#![cfg_attr(not(test), allow(dead_code))]
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc;

/// What the chooser answered: a file path, or `None` when cancelled or failed.
pub type Answer = Option<PathBuf>;

thread_local! {
    static PENDING: RefCell<Option<mpsc::Receiver<Answer>>> = const { RefCell::new(None) };
    /// Tests: stands in for the portal (its answer for the next request).
    static FAKE: RefCell<Option<Answer>> = const { RefCell::new(None) };
}

/// Test hook: the next `request_open` is answered by this fake portal
/// (`Some(Some(path))` a choice, `Some(None)` a cancel).
pub fn install_fake(answer: Option<Answer>) {
    FAKE.with(|f| *f.borrow_mut() = answer);
}

/// Whether a test fake is installed (for tests to verify portal launch path).
pub fn has_fake() -> bool {
    FAKE.with(|f| f.borrow().is_some())
}

/// BL3413: ask the XDG Print portal to print the given document content.
/// Non-blocking: spawns a worker thread that calls org.freedesktop.portal.Print.
/// The dialog dimensions (560×480 min, xl radius, e4 elevation) and material
/// are controlled by the print-dialog app per print-dialog.md §1; this function
/// only invokes the portal with the document payload.
pub fn request_print(document_content: &str, document_name: &str) {
    let content = document_content.to_string();
    let name = document_name.to_string();
    std::thread::spawn(move || {
        if let Err(e) = portal_print(&content, &name) {
            eprintln!("sankasi-text: print portal failed: {e}");
        }
    });
}

fn portal_print(content: &str, name: &str) -> Result<(), String> {
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
    let conn = Connection::session().map_err(|e| e.to_string())?;
    let token = format!("sankasi_text_print_{}", std::process::id());
    let sender = conn
        .unique_name()
        .map(|n| n.as_str().trim_start_matches(':').replace('.', "_"))
        .ok_or("no bus name")?;
    let request_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    // Listen for the answer before asking, so it cannot be missed.
    let request = Proxy::new(
        &conn,
        "org.freedesktop.portal.Desktop",
        request_path.as_str(),
        "org.freedesktop.portal.Request",
    )
    .map_err(|e| e.to_string())?;
    let mut responses = request.receive_signal("Response").map_err(|e| e.to_string())?;
    let printer = Proxy::new(
        &conn,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Print",
    )
    .map_err(|e| e.to_string())?;
    // Write document content to a temporary file for the portal to read.
    let tmp_dir = std::env::var("TMPDIR").unwrap_or_else(|_| "/tmp".into());
    let tmp_path = std::path::PathBuf::from(&tmp_dir).join(format!("sankasi-print-{}.txt", std::process::id()));
    std::fs::write(&tmp_path, content).map_err(|e| e.to_string())?;
    let fd = std::fs::File::open(&tmp_path).map_err(|e| e.to_string())?;
    use std::os::unix::io::AsRawFd;
    let raw_fd = fd.as_raw_fd();
    let mut options: std::collections::HashMap<&str, Value> = std::collections::HashMap::new();
    options.insert("handle_token", Value::from(token.as_str()));
    let _: OwnedObjectPath = printer
        .call("Print", &("", name, raw_fd, options))
        .map_err(|e| e.to_string())?;
    // Wait for the portal response.
    let message = responses.next().ok_or("the portal closed the print request")?;
    let (code, _results): (u32, std::collections::HashMap<String, OwnedValue>) =
        message.body().deserialize().map_err(|e| e.to_string())?;
    // Clean up temp file regardless of outcome.
    let _ = std::fs::remove_file(&tmp_path);
    if code != 0 {
        return Err(format!("print portal returned code {code}"));
    }
    Ok(())
}

/// Ask the portal for a text file to open (non-blocking).
pub fn request_open() {
    let (tx, rx) = mpsc::channel();
    if let Some(answer) = FAKE.with(|f| f.borrow_mut().take()) {
        let _ = tx.send(answer);
    } else {
        std::thread::spawn(move || {
            let _ = tx.send(portal_open_file().ok().flatten());
        });
    }
    PENDING.with(|p| *p.borrow_mut() = Some(rx));
}

/// Whether a chooser is open (the window polls often while it is).
pub fn pending() -> bool {
    PENDING.with(|p| p.borrow().is_some())
}

/// The portal's answer, once there is one: `Some(Some(file))` to open,
/// `Some(None)` cancelled, `None` still waiting.
pub fn poll() -> Option<Answer> {
    PENDING.with(|p| {
        let mut p = p.borrow_mut();
        let got = p.as_ref()?.try_recv();
        match got {
            Ok(answer) => {
                *p = None;
                Some(answer)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                *p = None;
                Some(None)
            }
        }
    })
}

fn portal_open_file() -> Result<Answer, String> {
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
    let conn = Connection::session().map_err(|e| e.to_string())?;
    let token = format!("sankasi_text_{}", std::process::id());
    let sender = conn
        .unique_name()
        .map(|n| n.as_str().trim_start_matches(':').replace('.', "_"))
        .ok_or("no bus name")?;
    let request_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    // Listen for the answer before asking, so it cannot be missed.
    let request = Proxy::new(
        &conn,
        "org.freedesktop.portal.Desktop",
        request_path.as_str(),
        "org.freedesktop.portal.Request",
    )
    .map_err(|e| e.to_string())?;
    let mut responses = request.receive_signal("Response").map_err(|e| e.to_string())?;
    let chooser = Proxy::new(
        &conn,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.FileChooser",
    )
    .map_err(|e| e.to_string())?;
    let mut options: std::collections::HashMap<&str, Value> = std::collections::HashMap::new();
    options.insert("handle_token", Value::from(token.as_str()));
    options.insert("multiple", Value::from(false));
    // Filter to text files by MIME type and common extensions.
    let filters: Vec<(&str, Vec<(u32, &str)>)> = vec![
        ("Text files", vec![(0, "*.txt"), (0, "*.md"), (0, "*.rs"), (0, "*.json"), (0, "*.toml"), (0, "*.yaml"), (0, "*.yml"), (0, "*.cfg"), (0, "*.conf"), (0, "*.csv"), (0, "*.log"), (1, "text/plain")]),
        ("All files", vec![(0, "*")]),
    ];
    options.insert("filters", Value::from(filters));
    let _: OwnedObjectPath = chooser
        .call("OpenFile", &("", "Open a file", options))
        .map_err(|e| e.to_string())?;
    let message = responses.next().ok_or("the portal closed the request")?;
    let (code, results): (u32, std::collections::HashMap<String, OwnedValue>) =
        message.body().deserialize().map_err(|e| e.to_string())?;
    if code != 0 {
        return Ok(None); // 1: cancelled, 2: ended otherwise
    }
    let uris: Vec<String> = results
        .get("uris")
        .and_then(|v| <Vec<String>>::try_from(v.try_clone().ok()?).ok())
        .unwrap_or_default();
    Ok(uris
        .first()
        .and_then(|u| u.strip_prefix("file://"))
        .map(|p| PathBuf::from(percent_decode(p))))
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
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

/// Format a SystemTime as a human-readable date-time string for the recent files list.
pub fn format_mtime(t: std::time::SystemTime) -> String {
    let duration = t.duration_since(std::time::SystemTime::UNIX_EPOCH).unwrap_or_default();
    let secs = duration.as_secs();
    let days = secs / 86400;
    let time_secs = secs % 86400;
    let hours = time_secs / 3600;
    let minutes = (time_secs % 3600) / 60;
    let (y, m, d) = days_to_ymd(days);
    format!("{:04}-{:02}-{:02} {:02}:{:02}", y, m, d, hours, minutes)
}

fn days_to_ymd(days: u64) -> (i64, u32, u32) {
    let z = days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}