//! BL2016: the folder chooser of Overview's "Choose a folder": the desktop's file chooser portal (org.freedesktop.portal.FileChooser,
//! directory mode), asked on a worker thread so the window stays free, whose answer the window picks up with [`poll`] and navigates to.
//! A cancelled chooser answers nothing and changes nothing. [`user_dir`] reads the XDG user directories (user-dirs.dirs) the Documents
//! and Downloads actions open.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

/// What the chooser answered: a folder, or `None` when it was cancelled or failed.
pub type Answer = Option<PathBuf>;

thread_local! {
    static PENDING: RefCell<Option<mpsc::Receiver<Answer>>> = const { RefCell::new(None) };
    /// Tests: stands in for the portal (its answer for the next request).
    static FAKE: RefCell<Option<Answer>> = const { RefCell::new(None) };
}

/// Test hook: the next `request` is answered by this fake portal (`Some(Some(path))` a choice, `Some(None)` a cancel).
pub fn install_fake(answer: Option<Answer>) {
    FAKE.with(|f| *f.borrow_mut() = answer);
}

/// Ask the portal for a folder (non-blocking).
pub fn request() {
    let (tx, rx) = mpsc::channel();
    if let Some(answer) = FAKE.with(|f| f.borrow_mut().take()) {
        let _ = tx.send(answer);
    } else {
        std::thread::spawn(move || {
            let _ = tx.send(portal_choose_folder().ok().flatten());
        });
    }
    PENDING.with(|p| *p.borrow_mut() = Some(rx));
}

/// Whether a chooser is open (the window polls often while it is).
pub fn pending() -> bool {
    PENDING.with(|p| p.borrow().is_some())
}

/// The portal's answer, once there is one: `Some(Some(folder))` to go to, `Some(None)` cancelled, `None` still open.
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

fn portal_choose_folder() -> Result<Answer, String> {
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
    let conn = Connection::session().map_err(|e| e.to_string())?;
    let token = format!("sankasi_files_{}", std::process::id());
    let sender = conn.unique_name().map(|n| n.as_str().trim_start_matches(':').replace('.', "_")).ok_or("no bus name")?;
    let request_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    // listen for the answer before asking, so it cannot be missed
    let request = Proxy::new(&conn, "org.freedesktop.portal.Desktop", request_path.as_str(), "org.freedesktop.portal.Request").map_err(|e| e.to_string())?;
    let mut responses = request.receive_signal("Response").map_err(|e| e.to_string())?;
    let chooser = Proxy::new(&conn, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.FileChooser").map_err(|e| e.to_string())?;
    let mut options: std::collections::HashMap<&str, Value> = std::collections::HashMap::new();
    options.insert("directory", Value::from(true));
    options.insert("handle_token", Value::from(token.as_str()));
    let _: OwnedObjectPath = chooser.call("OpenFile", &("", "Choose a folder", options)).map_err(|e| e.to_string())?;
    let message = responses.next().ok_or("the portal closed the request")?;
    let (code, results): (u32, std::collections::HashMap<String, OwnedValue>) = message.body().deserialize().map_err(|e| e.to_string())?;
    if code != 0 {
        return Ok(None); // 1: cancelled by the person, 2: ended otherwise
    }
    let uris: Vec<String> = results.get("uris").and_then(|v| <Vec<String>>::try_from(v.try_clone().ok()?).ok()).unwrap_or_default();
    Ok(uris.first().and_then(|u| u.strip_prefix("file://")).map(|p| PathBuf::from(percent_decode(p))))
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

/// The XDG user directory `name` (`DOCUMENTS`, `DOWNLOAD`) from `user-dirs.dirs` (in `$XDG_CONFIG_HOME`, else `~/.config`), honouring
/// `$HOME` in its values; the conventional folder under `home` when the file does not say.
pub fn user_dir(name: &str, home: &Path) -> PathBuf {
    let cfg = crate::tenv::var("XDG_CONFIG_HOME").ok().map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".config"));
    let key = format!("XDG_{name}_DIR=");
    if let Ok(text) = std::fs::read_to_string(cfg.join("user-dirs.dirs")) {
        for line in text.lines() {
            if let Some(v) = line.trim().strip_prefix(&key) {
                let v = v.trim().trim_matches('"').replace("$HOME", &home.to_string_lossy());
                if !v.is_empty() && Path::new(&v).is_absolute() {
                    return PathBuf::from(v);
                }
            }
        }
    }
    home.join(match name {
        "DOCUMENTS" => "Documents",
        "DOWNLOAD" => "Downloads",
        other => other,
    })
}
