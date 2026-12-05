//! The application menu protocol (BL2965). An app publishes its menu as a model file, the top bar shows it for the focused app, and
//! a chosen command goes back through a named pipe the app listens on:
//!
//! - model: `$XDG_RUNTIME_DIR/sankasi/app-menus/<app-id>.json` (`publish`, `load`); the top bar re-reads it when the focus changes and
//!   when the file's modification time changes;
//! - commands: `$XDG_RUNTIME_DIR/sankasi/app-commands/<app-id>`, a FIFO, one command id per line. The app creates it and holds it open
//!   (`Inbox`, read through its `fd` in the window's wait); the top bar opens it without blocking, writes a line and closes it
//!   (`send`). With no reader the open fails and the command is dropped silently.

use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    pub command: String,
    pub shortcut: Option<String>,
    /// a separator line (label and command empty)
    pub separator: bool,
    /// false: shown in the muted ink and ignoring activation
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub title: String,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Model {
    pub groups: Vec<Group>,
}

pub fn model_path(runtime_dir: &Path, app_id: &str) -> PathBuf {
    runtime_dir.join("sankasi/app-menus").join(format!("{}.json", normalise(app_id)))
}

pub fn inbox_path(runtime_dir: &Path, app_id: &str) -> PathBuf {
    runtime_dir.join("sankasi/app-commands").join(normalise(app_id))
}

/// "sankasi-files.desktop" and "sankasi-files" are the same app.
pub fn normalise(app_id: &str) -> String {
    app_id.trim_end_matches(".desktop").to_string()
}

impl Model {
    /// The model of the JSON the apps publish: `{"app": "...", "menu": [{"title": "File", "items": [{"label", "command", "shortcut"}]}]}`.
    pub fn parse(text: &str) -> Option<Model> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        let groups = v.get("menu")?.as_array()?;
        let mut out = Vec::new();
        for g in groups {
            let title = g.get("title")?.as_str()?.to_string();
            let mut items = Vec::new();
            for i in g.get("items")?.as_array()? {
                if i.get("separator").and_then(|s| s.as_bool()).unwrap_or(false) {
                    items.push(Item { label: String::new(), command: String::new(), shortcut: None, separator: true, enabled: false });
                    continue;
                }
                let label = i.get("label")?.as_str()?.to_string();
                let command = i.get("command")?.as_str()?.to_string();
                let shortcut = i.get("shortcut").and_then(|s| s.as_str()).filter(|s| !s.is_empty()).map(String::from);
                let enabled = i.get("enabled").and_then(|e| e.as_bool()).unwrap_or(true);
                items.push(Item { label, command, shortcut, separator: false, enabled });
            }
            if !items.is_empty() {
                out.push(Group { title, items });
            }
        }
        (!out.is_empty()).then_some(Model { groups: out })
    }

    pub fn to_json(&self, app_id: &str) -> String {
        let menu: Vec<serde_json::Value> = self
            .groups
            .iter()
            .map(|g| {
                serde_json::json!({
                    "title": g.title,
                    "items": g.items.iter().map(|i| if i.separator { serde_json::json!({"separator": true}) } else { serde_json::json!({"label": i.label, "command": i.command, "shortcut": i.shortcut, "enabled": i.enabled}) }).collect::<Vec<_>>(),
                })
            })
            .collect();
        serde_json::to_string_pretty(&serde_json::json!({"app": normalise(app_id), "menu": menu})).unwrap_or_default()
    }
}

/// Write the model where the top bar looks for it (atomically).
pub fn publish(runtime_dir: &Path, app_id: &str, model: &Model) -> std::io::Result<PathBuf> {
    let file = model_path(runtime_dir, app_id);
    std::fs::create_dir_all(file.parent().unwrap())?;
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, model.to_json(app_id))?;
    std::fs::rename(&tmp, &file)?;
    Ok(file)
}

/// The published model of an app (None: none published, or it does not parse).
pub fn load(runtime_dir: &Path, app_id: &str) -> Option<Model> {
    Model::parse(&std::fs::read_to_string(model_path(runtime_dir, app_id)).ok()?)
}

/// The app's end of the command pipe: created if missing, opened for reading and writing without blocking (so the pipe stays open
/// between the top bar's short writes), the lines read by `drain` when `fd` is ready.
pub struct Inbox {
    file: std::fs::File,
    path: PathBuf,
    partial: String,
}

impl Inbox {
    pub fn create(runtime_dir: &Path, app_id: &str) -> std::io::Result<Inbox> {
        let path = inbox_path(runtime_dir, app_id);
        std::fs::create_dir_all(path.parent().unwrap())?;
        let c = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
        // SAFETY: a plain mkfifo on a NUL-terminated path
        let r = unsafe { libc::mkfifo(c.as_ptr(), 0o600) };
        if r != 0 {
            let e = std::io::Error::last_os_error();
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(e);
            }
        }
        // SAFETY: open of the path made above; the descriptor is owned by the File
        let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Inbox { file: unsafe { std::fs::File::from_raw_fd(fd) }, path, partial: String::new() })
    }

    pub fn fd(&self) -> RawFd {
        self.file.as_raw_fd()
    }

    /// The command ids written since the last call, in order (a line cut short waits for its newline).
    pub fn drain(&mut self) -> Vec<String> {
        let mut buf = [0u8; 4096];
        let mut out = Vec::new();
        loop {
            match self.file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => self.partial.push_str(&String::from_utf8_lossy(&buf[..n])),
                Err(_) => break,
            }
        }
        while let Some(i) = self.partial.find('\n') {
            let line: String = self.partial.drain(..=i).collect();
            let line = line.trim();
            if !line.is_empty() {
                out.push(line.to_string());
            }
        }
        out
    }
}

impl Drop for Inbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// The top bar's end: write one command id to the app's pipe. False when nobody listens (the command is dropped).
pub fn send(runtime_dir: &Path, app_id: &str, command: &str) -> bool {
    let path = inbox_path(runtime_dir, app_id);
    let Ok(c) = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()) else { return false };
    // SAFETY: open with O_NONBLOCK: for a FIFO with no reader this fails with ENXIO at once instead of waiting
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_WRONLY | libc::O_NONBLOCK | libc::O_CLOEXEC) };
    if fd < 0 {
        return false;
    }
    let mut f = unsafe { std::fs::File::from_raw_fd(fd) };
    f.write_all(format!("{}\n", command.replace('\n', " ")).as_bytes()).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Model {
        Model {
            groups: vec![
                Group { title: "File".into(), items: vec![Item { label: "New Event".into(), command: "calendar.new-event".into(), shortcut: Some("Ctrl+N".into()), separator: false, enabled: true }, Item { label: String::new(), command: String::new(), shortcut: None, separator: true, enabled: false }, Item { label: "Import\u{2026}".into(), command: "calendar.import".into(), shortcut: None, separator: false, enabled: false }] },
                Group { title: "View".into(), items: vec![Item { label: "Month".into(), command: "calendar.view-month".into(), shortcut: None, separator: false, enabled: true }] },
            ],
        }
    }

    #[test]
    fn the_model_round_trips_through_its_file() {
        let d = tempfile::tempdir().unwrap();
        let f = publish(d.path(), "sankasi-calendar.desktop", &model()).unwrap();
        assert!(f.ends_with("sankasi/app-menus/sankasi-calendar.json"), "{f:?}");
        assert_eq!(load(d.path(), "sankasi-calendar"), Some(model()));
        assert_eq!(load(d.path(), "other"), None);
    }

    #[test]
    fn a_disabled_item_is_read_and_an_item_without_the_key_is_enabled() {
        let m = Model::parse(r#"{"menu":[{"title":"File","items":[{"label":"A","command":"a"},{"label":"B","command":"b","enabled":false}]}]}"#).unwrap();
        assert_eq!((m.groups[0].items[0].enabled, m.groups[0].items[1].enabled), (true, false));
    }

    #[test]
    fn files_published_form_is_read() {
        let text = r#"{"app":"sankasi-files","menu":[{"title":"File","items":[{"label":"New Folder","command":"new-folder","shortcut":"Ctrl+Shift+N"},{"label":"Open","command":"open","shortcut":null}]},{"title":"Empty","items":[]}]}"#;
        let m = Model::parse(text).unwrap();
        assert_eq!(m.groups.len(), 1, "a group with no items is left out");
        assert_eq!(m.groups[0].items[1].shortcut, None);
        assert_eq!(Model::parse("not json"), None);
        assert_eq!(Model::parse("{}"), None);
    }

    #[test]
    fn a_command_sent_to_the_pipe_reaches_the_app_in_order_and_with_no_reader_is_dropped() {
        let d = tempfile::tempdir().unwrap();
        assert!(!send(d.path(), "app", "x"), "no pipe, no reader: dropped");
        let mut inbox = Inbox::create(d.path(), "app").unwrap();
        assert!(inbox.drain().is_empty());
        assert!(send(d.path(), "app", "calendar.import"));
        assert!(send(d.path(), "app", "calendar.today"));
        assert_eq!(inbox.drain(), ["calendar.import", "calendar.today"]);
        assert!(inbox.drain().is_empty(), "read once");
        // a reader that went away: dropped again
        let path = inbox_path(d.path(), "app");
        drop(inbox);
        assert!(!path.exists(), "the pipe is removed when the app stops listening");
        assert!(!send(d.path(), "app", "x"));
    }

    #[test]
    fn the_pipe_wakes_a_poll_on_its_fd() {
        let d = tempfile::tempdir().unwrap();
        let mut inbox = Inbox::create(d.path(), "app").unwrap();
        let mut p = libc::pollfd { fd: inbox.fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: one valid pollfd
        assert_eq!(unsafe { libc::poll(&mut p, 1, 0) }, 0, "quiet while nothing is written");
        send(d.path(), "app", "go");
        let mut p = libc::pollfd { fd: inbox.fd(), events: libc::POLLIN, revents: 0 };
        assert_eq!(unsafe { libc::poll(&mut p, 1, 1000) }, 1, "ready once a command is written");
        assert_eq!(inbox.drain(), ["go"]);
    }
}
