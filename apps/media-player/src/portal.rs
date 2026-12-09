//! BL4992: XDG desktop portal file chooser for Open (Ctrl+O) in the media player.//! The chooser runs on a worker thread so the window stays free; the window polls//! [`poll`] and adds the chosen file to the playlist. A cancelled or failed chooser//! answers nothing.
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

/// Test hook: the next `request_open` is answered by this fake portal.
pub fn install_fake(answer: Option<Answer>) {
    FAKE.with(|f| *f.borrow_mut() = answer);
}

/// Ask the portal for a media file to open (non-blocking).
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

/// The portal's answer, once there is one.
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
    let token = format!("sankasi_media_player_{}", std::process::id());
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
    let filters: Vec<(&str, Vec<(u32, &str)>)> = vec![
        ("Media files", vec![(0, "*.mp4"), (0, "*.mkv"), (0, "*.webm"), (0, "*.avi"), (0, "*.mov"), (0, "*.mp3"), (0, "*.flac"), (0, "*.ogg"), (0, "*.wav"), (1, "video/*"), (1, "audio/*")]),
        ("All files", vec![(0, "*")]),
    ];
    options.insert("filters", Value::from(filters));
    let _: OwnedObjectPath = chooser
        .call("OpenFile", &("", "Open a media file", options))
        .map_err(|e| e.to_string())?;
    let message = responses.next().ok_or("the portal closed the request")?;
    let (code, results): (u32, std::collections::HashMap<String, OwnedValue>) =
        message.body().deserialize().map_err(|e| e.to_string())?;
    if code != 0 {
        return Ok(None); // 1: cancelled, 2: ended otherwise
    }
    let uris: Vec<String> = results
        .get("uris")
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| Value::from(v).downcast().ok())
        .ok_or("no uris in the portal answer")?;
    let first = uris.first().ok_or("no uri in the portal answer")?;
    Ok(Some(PathBuf::from(first.trim_start_matches("file://"))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl4992_fake_portal_answer_reaches_poll() {
        install_fake(Some(Some(PathBuf::from("/tmp/a.mkv"))));
        request_open();
        assert!(pending());
        assert_eq!(poll(), Some(Some(PathBuf::from("/tmp/a.mkv"))));
        assert!(!pending());
        assert_eq!(poll(), None, "nothing more after the answer is taken");
    }

    #[test]
    fn bl4992_cancelled_portal_answers_none() {
        install_fake(Some(None));
        request_open();
        assert_eq!(poll(), Some(None));
    }
}
