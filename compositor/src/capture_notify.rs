//! BL1821 and BL1824: what the compositor tells the person after a capture, over `org.freedesktop.Notifications` (the apps/notifications
//! daemon implements it), and the two things a recording does around itself: Do Not Disturb and the free-space guard.
//!
//! * [`Notifier`] sends a "Screenshot saved" or "Recording saved" notification with the actions Open, Show in Files and (screenshots)
//!   Delete, remembers which file each notification id is about, and runs the action the person picks: Open and Show in Files
//!   through an [`Opener`], Delete by moving the file to the Trash (`capture::trash_screenshot`).
//! * [`Bus`] is the notification server as the compositor sees it. [`DbusBus`] is the real one (zbus, on a thread of its own so no
//!   frame ever waits for the session bus); tests give a fake.
//! * [`dnd`] reads and writes Do Not Disturb in `~/.config/sankasi/desktop.json`, which the notification daemon honours.
//! * [`Disk`] answers how much space is free (statvfs); tests give a fake.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// What a notification is about, so its actions know what they may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Screenshot,
    Recording,
    /// no file (the free-space warning): no actions
    Warning,
}

/// One notification to send.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub summary: String,
    pub body: String,
    pub icon: String,
    /// (key, label) pairs, in order
    pub actions: Vec<(&'static str, &'static str)>,
    pub critical: bool,
    /// ms the notification stays (the `Notify` expire_timeout): -1 is the service's default
    pub timeout_ms: i32,
}

/// The notification server, as far as the compositor needs it. `notify` never blocks: when the server has taken the notification it
/// tells the sink the id it gave (`Sink::sent`), and each action the person picks arrives as `Sink::action`.
pub trait Bus: Send + Sync {
    fn notify(&self, notice: Notice, token: u64);
    /// Where `sent` and `action` go; called once, before the first `notify`.
    fn connect(&self, sink: Arc<Notifier>);
}

/// Opens things for the person. Real: xdg-open and the file manager's ShowItems; tests record.
pub trait Opener: Send + Sync {
    fn open(&self, path: &Path);
    fn show_in_files(&self, path: &Path);
}

/// What an action did, for tests and the log.
#[derive(Debug, PartialEq, Eq)]
pub enum Did {
    Opened(PathBuf),
    Shown(PathBuf),
    Trashed(PathBuf),
    Refused(String),
    Unknown,
}

/// The notifications sent, by id, and what to do with each action.
pub struct Notifier {
    home: PathBuf,
    bus: Arc<dyn Bus>,
    opener: Arc<dyn Opener>,
    pending: Mutex<HashMap<u64, (PathBuf, Kind)>>,
    sent: Mutex<HashMap<u32, (PathBuf, Kind)>>,
    next: Mutex<u64>,
}

impl Notifier {
    pub fn new(home: PathBuf, bus: Arc<dyn Bus>, opener: Arc<dyn Opener>) -> Arc<Notifier> {
        let n = Arc::new(Notifier { home, bus: bus.clone(), opener, pending: Mutex::new(HashMap::new()), sent: Mutex::new(HashMap::new()), next: Mutex::new(1) });
        bus.connect(n.clone());
        n
    }

    fn send(&self, notice: Notice, path: PathBuf, kind: Kind) {
        let token = {
            let mut n = self.next.lock().unwrap();
            *n += 1;
            *n
        };
        self.pending.lock().unwrap().insert(token, (path, kind));
        self.bus.notify(notice, token);
    }

    /// "Screenshot saved", with Open, Show in Files and Delete.
    pub fn announce_screenshot(&self, path: &Path) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.send(
            Notice {
                summary: "Screenshot saved".into(),
                body: name,
                icon: path.to_string_lossy().into_owned(),
                actions: vec![("open", "Open"), ("show", "Show in Files"), ("delete", "Delete")],
                critical: false,
                timeout_ms: -1,
            },
            path.to_path_buf(),
            Kind::Screenshot,
        );
    }

    /// BL2685: a recording that ended as asked is "Screencast saved" with its file name and Open Folder (Files at the folder with the file
    /// selected), gone after 5 seconds; one that ended for another reason says why and keeps Open and Show in Files.
    pub fn announce_recording(&self, path: &Path, why: Option<&str>) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let notice = match why {
            Some(w) => Notice { summary: "Recording stopped".into(), body: format!("{w}. Saved {name}"), icon: "media-record".into(), actions: vec![("open", "Open"), ("show", "Show in Files")], critical: false, timeout_ms: -1 },
            None => Notice { summary: "Screencast saved".into(), body: name, icon: "media-record".into(), actions: vec![("open", "Open"), ("show", "Open Folder")], critical: false, timeout_ms: 5000 },
        };
        self.send(notice, path.to_path_buf(), Kind::Recording);
    }

    /// A warning with no file and no actions (the recording ended for lack of space).
    pub fn announce_warning(&self, summary: &str, body: &str) {
        self.send(
            Notice { summary: summary.into(), body: body.into(), icon: "dialog-warning".into(), actions: vec![], critical: true, timeout_ms: -1 },
            PathBuf::new(),
            Kind::Warning,
        );
    }

    /// The bus took notification `token` and gave it `id`.
    pub fn sent(&self, token: u64, id: u32) {
        if let Some(v) = self.pending.lock().unwrap().remove(&token) {
            self.sent.lock().unwrap().insert(id, v);
        }
    }

    /// The person picked `key` on notification `id`.
    pub fn action(&self, id: u32, key: &str) -> Did {
        let Some((path, kind)) = self.sent.lock().unwrap().get(&id).cloned() else { return Did::Unknown };
        match (key, kind) {
            ("open", Kind::Screenshot | Kind::Recording) => {
                self.opener.open(&path);
                Did::Opened(path)
            }
            ("show", Kind::Screenshot | Kind::Recording) => {
                self.opener.show_in_files(&path);
                Did::Shown(path)
            }
            ("delete", Kind::Screenshot) => match crate::capture::trash_screenshot(&self.home, &path) {
                Ok(()) => Did::Trashed(path),
                Err(e) => {
                    tracing::warn!("capture notification: could not trash {}: {e}", path.display());
                    Did::Refused(e)
                }
            },
            _ => Did::Unknown,
        }
    }
}

// ---- the real bus --------------------------------------------------------------------------------------------------------

/// The real notification server over the session bus, on a thread of its own.
pub struct DbusBus {
    tx: Mutex<Option<tokio::sync::mpsc::UnboundedSender<(Notice, u64)>>>,
    sink: Mutex<Option<Arc<Notifier>>>,
}

impl DbusBus {
    pub fn new() -> Arc<DbusBus> {
        Arc::new(DbusBus { tx: Mutex::new(None), sink: Mutex::new(None) })
    }
}

impl Bus for DbusBus {
    fn connect(&self, sink: Arc<Notifier>) {
        *self.sink.lock().unwrap() = Some(sink.clone());
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(Notice, u64)>();
        *self.tx.lock().unwrap() = Some(tx);
        std::thread::Builder::new()
            .name("capture-notify".into())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
                rt.block_on(async move {
                    use futures_util::StreamExt;
                    let Ok(conn) = zbus::Connection::session().await else {
                        tracing::warn!("capture notification: no session bus");
                        return;
                    };
                    let Ok(proxy) = zbus::Proxy::new(&conn, "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications").await else {
                        return;
                    };
                    let mut actions = proxy.receive_signal("ActionInvoked").await.ok();
                    loop {
                        tokio::select! {
                            req = rx.recv() => {
                                let Some((n, token)) = req else { break };
                                let mut flat: Vec<&str> = Vec::new();
                                for (k, l) in &n.actions {
                                    flat.push(k);
                                    flat.push(l);
                                }
                                let mut hints: HashMap<&str, zbus::zvariant::Value<'_>> = HashMap::new();
                                hints.insert("urgency", zbus::zvariant::Value::U8(if n.critical { 2 } else { 1 }));
                                hints.insert("desktop-entry", zbus::zvariant::Value::from("sankasi-screenshot"));
                                let id: zbus::Result<u32> = proxy.call("Notify", &("Sankasi Screenshot", 0u32, n.icon.as_str(), n.summary.as_str(), n.body.as_str(), flat, hints, n.timeout_ms)).await;
                                match id {
                                    Ok(id) => sink.sent(token, id),
                                    Err(e) => tracing::warn!("capture notification: Notify failed: {e}"),
                                }
                            }
                            sig = async { match actions.as_mut() { Some(s) => s.next().await, None => std::future::pending().await } } => {
                                let Some(msg) = sig else { actions = None; continue };
                                if let Ok((id, key)) = msg.body().deserialize::<(u32, String)>() {
                                    sink.action(id, &key);
                                }
                            }
                        }
                    }
                });
            })
            .ok();
    }

    fn notify(&self, notice: Notice, token: u64) {
        if let Some(tx) = self.tx.lock().unwrap().as_ref() {
            let _ = tx.send((notice, token));
        }
    }
}

/// xdg-open and the file manager's ShowItems.
pub struct SystemOpener;

impl Opener for SystemOpener {
    fn open(&self, path: &Path) {
        let _ = std::process::Command::new("xdg-open").arg(path).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
    }

    fn show_in_files(&self, path: &Path) {
        let uri = crate::capture::file_uri(path);
        let shown = std::process::Command::new("gdbus")
            .args(["call", "--session", "--dest", "org.freedesktop.FileManager1", "--object-path", "/org/freedesktop/FileManager1", "--method", "org.freedesktop.FileManager1.ShowItems"])
            .arg(format!("['{uri}']"))
            .arg("")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !shown {
            if let Some(dir) = path.parent() {
                self.open(dir);
            }
        }
    }
}

/// No notification server (headless runs, tests that are not about notifications).
pub struct NullBus;

impl Bus for NullBus {
    fn notify(&self, _notice: Notice, _token: u64) {}
    fn connect(&self, _sink: Arc<Notifier>) {}
}

pub struct NullOpener;

impl Opener for NullOpener {
    fn open(&self, _path: &Path) {}
    fn show_in_files(&self, _path: &Path) {}
}

// ---- Do Not Disturb -------------------------------------------------------------------------------------------------------

/// Do Not Disturb as Settings and the notification daemon share it: `do_not_disturb` in `~/.config/sankasi/desktop.json`.
pub mod dnd {
    use std::path::{Path, PathBuf};

    fn file(home: &Path) -> PathBuf {
        home.join(".config").join("sankasi").join("desktop.json")
    }

    /// The setting now: None when the file or the key is not there.
    pub fn get(home: &Path) -> Option<bool> {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file(home)).ok()?).ok()?;
        v.get("do_not_disturb")?.as_bool()
    }

    /// Set it (`None` removes the key), keeping every other key of the file.
    pub fn set(home: &Path, value: Option<bool>) -> std::io::Result<()> {
        let path = file(home);
        let mut v: serde_json::Value = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| serde_json::json!({}));
        let Some(o) = v.as_object_mut() else { return Ok(()) };
        match value {
            Some(b) => {
                o.insert("do_not_disturb".into(), serde_json::Value::Bool(b));
            }
            None => {
                o.remove("do_not_disturb");
            }
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap_or_default())
    }
}

// ---- free space -----------------------------------------------------------------------------------------------------------

/// A recording stops itself when less than this is free where it writes.
pub const LOW_DISK_BYTES: u64 = 500 * 1024 * 1024;

/// How much space is free on the volume of `dir`.
pub trait Disk: Send + Sync {
    fn free_bytes(&self, dir: &Path) -> Option<u64>;
}

/// statvfs.
pub struct Statvfs;

impl Disk for Statvfs {
    fn free_bytes(&self, dir: &Path) -> Option<u64> {
        use std::os::unix::ffi::OsStrExt;
        let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: `c` is a NUL-terminated path and `s` a zeroed statvfs struct the call fills
        if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
            return None;
        }
        Some((s.f_bavail as u64).saturating_mul(s.f_frsize as u64))
    }
}

#[cfg(test)]
pub mod fakes {
    use super::*;

    /// A notification server that records what it was sent and can have an action invoked on it.
    #[derive(Default)]
    pub struct FakeBus {
        pub notices: Mutex<Vec<(u32, Notice)>>,
        sink: Mutex<Option<Arc<Notifier>>>,
    }

    impl Bus for FakeBus {
        fn connect(&self, sink: Arc<Notifier>) {
            *self.sink.lock().unwrap() = Some(sink);
        }
        fn notify(&self, notice: Notice, token: u64) {
            let id = 100 + self.notices.lock().unwrap().len() as u32;
            self.notices.lock().unwrap().push((id, notice));
            if let Some(s) = self.sink.lock().unwrap().as_ref() {
                s.sent(token, id);
            }
        }
    }

    impl FakeBus {
        /// The person picks `key` on the notification `id`.
        pub fn invoke(&self, id: u32, key: &str) -> Did {
            self.sink.lock().unwrap().as_ref().unwrap().action(id, key)
        }
    }

    #[derive(Default)]
    pub struct FakeOpener {
        pub opened: Mutex<Vec<PathBuf>>,
        pub shown: Mutex<Vec<PathBuf>>,
    }

    impl Opener for FakeOpener {
        fn open(&self, path: &Path) {
            self.opened.lock().unwrap().push(path.to_path_buf());
        }
        fn show_in_files(&self, path: &Path) {
            self.shown.lock().unwrap().push(path.to_path_buf());
        }
    }

    /// Free space the test sets.
    pub struct FakeDisk(pub Mutex<u64>);

    impl Disk for FakeDisk {
        fn free_bytes(&self, _dir: &Path) -> Option<u64> {
            Some(*self.0.lock().unwrap())
        }
    }
}
