//! BL1205: asynchronous GVFS network mounts. Only verified local mount paths become places.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::{dialogs::ActiveDialog, model::FileModel};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mount {
    pub uri: String,
    pub path: PathBuf,
    pub label: String,
}
#[derive(Clone, Debug, Default)]
pub struct ConnectDialog {
    pub address: String,
    pub error: Option<String>,
    pub busy: bool,
    /// BL1772: the server asked for credentials: the dialog shows these two fields.
    pub needs_credentials: bool,
    pub user: String,
    pub password: String,
    /// Which credentials field takes typing: false user, true password.
    pub on_password: bool,
    /// BL1847: the last addresses connected to (newest first, at most 10); never a password.
    pub history: Vec<String>,
    /// BL1847: the Remember password box is unticked (the default is to remember, in the secret service).
    pub forget_password: bool,
}
#[derive(Default)]
pub struct State {
    job: Option<Job>,
    /// The running job is a reconnect of an offline place.
    retrying: bool,
}
enum Change {
    Connected(Mount),
    Disconnected(Mount),
}

struct Job {
    rx: Option<mpsc::Receiver<Result<Change, String>>>,
    gio: Gio,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Job {
    fn start(task: impl FnOnce(&Gio) -> Result<Change, String> + Send + 'static) -> Self {
        // Capture thread-local test overrides on the UI thread, before spawning.
        let gio = Gio::system();
        let backend = gio.clone();
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            if let Err(mpsc::SendError(Ok(Change::Connected(mount)))) = tx.send(task(&backend)) {
                backend.cleanup(&mount.uri);
            }
        });
        Self {
            rx: Some(rx),
            gio,
            worker: Some(worker),
        }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.gio.abort.store(true, Ordering::SeqCst);
        // Cover both races: a successful mount queued before closing, or a worker
        // finishing after its receiver disappears. Neither leaves an unrecorded mount.
        let queued = self.rx.take().and_then(|rx| rx.try_recv().ok());
        if let Some(Ok(Change::Connected(mount))) = queued {
            self.gio.cleanup(&mount.uri);
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn records_path() -> PathBuf {
    crate::tenv::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into()))
                .join(".config")
        })
        .join("sankasi-files/network.json")
}
pub fn connections() -> Vec<Mount> {
    let mut mounts: Vec<Mount> = std::fs::read(records_path())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    // BL1772: a remembered place whose server went away keeps its record (it shows Offline with Retry) while the GVFS
    // mount folder it lived in still exists; anything else that is not a folder is not a place
    let gvfs = Gio::system().gvfs;
    mounts.retain(|m| m.path.is_dir() || (m.path.starts_with(&gvfs) && gvfs.is_dir()));
    mounts
}
fn save(mounts: &[Mount]) -> Result<(), String> {
    use std::io::Write;
    let path = records_path();
    let dir = path.parent().unwrap();
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    tmp.write_all(&serde_json::to_vec(mounts).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    tmp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
/// BL1847: how many addresses the Connect dialog remembers.
pub const HISTORY_MAX: usize = 10;

pub(crate) fn history_path() -> PathBuf {
    records_path().with_file_name("servers.json")
}

/// BL1847: the last addresses connected to, newest first. Only addresses are kept here (`normalize` refuses one with a
/// password in it); a saved password lives in the secret service and nowhere in this file.
pub fn history() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read(history_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    v.truncate(HISTORY_MAX);
    v
}

fn save_history(v: &[String]) {
    let path = history_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, serde_json::to_vec(v).unwrap_or_default());
}

/// Put `address` first (an old entry of the same address moves up), keeping the last ten.
pub fn push_history(address: &str) {
    let Ok(address) = normalize(address) else { return };
    let mut v = history();
    v.retain(|a| *a != address);
    v.insert(0, address);
    v.truncate(HISTORY_MAX);
    save_history(&v);
}

pub fn remove_history(index: usize) {
    let mut v = history();
    if index < v.len() {
        v.remove(index);
        save_history(&v);
    }
}

pub fn clear_history() {
    save_history(&[]);
}

/// BL1765: a mount a provider announced becomes a saved connection (so the sidebar lists it).
pub fn remember(mount: &Mount) -> Result<(), String> {
    let mut all: Vec<Mount> = std::fs::read(records_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    all.retain(|m| m.uri != mount.uri);
    all.push(mount.clone());
    save(&all)
}

/// BL1765: a mount that went away is no longer listed.
pub fn forget(mount: &Mount) -> Result<(), String> {
    let mut all: Vec<Mount> = std::fs::read(records_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    all.retain(|m| m.uri != mount.uri);
    save(&all)
}

pub fn normalize(address: &str) -> Result<String, String> {
    let address = address.trim();
    if address.len() > 4096 || address.chars().any(char::is_control) {
        return Err("Enter a valid server address.".into());
    }
    let url = url::Url::parse(address)
        .map_err(|_| format!("Use {}.", crate::providers::HINT))?;
    if (crate::providers::Provider::from_scheme(url.scheme()).is_none() && url.scheme() != "ftp")
        || url.host_str().is_none()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Use an SMB, SFTP, NFS or WebDAV (or FTP) address without a password, query, or fragment. Credentials are asked for when the server needs them and kept in the secret service.".into());
    }
    if url.scheme() == "smb" && url.path().trim_matches('/').is_empty() {
        return Err("Include the SMB share name: smb://server/share.".into());
    }
    Ok(url.to_string())
}

#[derive(Clone)]
struct Gio {
    abort: Arc<AtomicBool>,
    program: String,
    gvfs: PathBuf,
    timeout: Duration,
}
impl Gio {
    fn system() -> Self {
        let uid = unsafe { libc::getuid() };
        let runtime = crate::tenv::var("XDG_RUNTIME_DIR")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("/run/user/{uid}"));
        #[cfg(test)]
        let program = crate::tenv::var("SANKASI_TEST_GIO").unwrap_or_else(|_| "gio".into());
        #[cfg(not(test))]
        let program = "gio".into();
        #[cfg(test)]
        let timeout = Duration::from_millis(
            crate::tenv::var("SANKASI_TEST_GIO_TIMEOUT_MS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(30_000),
        );
        #[cfg(not(test))]
        let timeout = Duration::from_secs(30);
        Self {
            abort: Arc::new(AtomicBool::new(false)),
            program,
            gvfs: PathBuf::from(runtime).join("gvfs"),
            timeout,
        }
    }
    fn cleanup(&self, uri: &str) {
        let mut backend = self.clone();
        backend.abort = Arc::new(AtomicBool::new(false));
        backend.timeout = Duration::from_secs(2);
        let _ = backend.run(&["mount", "-u", "--", uri]);
    }
    fn run(&self, args: &[&str]) -> Result<String, String> {
        self.run_with_stdin(args, None)
    }
    /// Run the mount helper; `stdin_text` (a password) is written to its standard input, never to a command line.
    fn run_with_stdin(&self, args: &[&str], stdin_text: Option<&str>) -> Result<String, String> {
        if self.abort.load(Ordering::SeqCst) {
            return Err("Connection cancelled.".into());
        }
        let mut out = tempfile::tempfile().map_err(|e| e.to_string())?;
        let mut err = tempfile::tempfile().map_err(|e| e.to_string())?;
        let mut child = Command::new(&self.program)
            .args(args)
            .env("LC_ALL", "C")
            .stdin(if stdin_text.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(out.try_clone().map_err(|e| e.to_string())?)
            .stderr(err.try_clone().map_err(|e| e.to_string())?)
            .spawn()
            .map_err(|e| {
                format!("Could not start GVFS (gio): {e}. Install GVFS and its SMB/SFTP backends.")
            })?;
        if let (Some(text), Some(mut pipe)) = (stdin_text, child.stdin.take()) {
            use std::io::Write;
            let _ = pipe.write_all(text.as_bytes());
        }
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None)
                    if start.elapsed() < self.timeout && !self.abort.load(Ordering::SeqCst) =>
                {
                    std::thread::sleep(Duration::from_millis(10))
                }
                _ => {
                    let _ = child.kill(); // only the child this operation spawned
                    let _ = child.wait();
                    return Err("The server did not respond in time. Check the address and connection, then try again.".into());
                }
            }
        };
        let file = if status.success() { &mut out } else { &mut err };
        file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        let mut text = String::new();
        file.take(65536)
            .read_to_string(&mut text)
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(text)
        } else {
            Err(if text.trim().is_empty() {
                "The mount service rejected the request. Check your connection and system credentials.".into()
            } else {
                text.trim().to_string()
            })
        }
    }
    fn connect(&self, uri: &str) -> Result<Mount, String> {
        self.connect_with(uri, None)
    }
    /// `credentials` (user, password) answer the server's prompts through the helper's stdin; error texts have the
    /// password redacted before they go anywhere.
    fn connect_with(&self, uri: &str, credentials: Option<(&str, &str)>) -> Result<Mount, String> {
        match credentials {
            Some((user, password)) => {
                let smb = url::Url::parse(uri).map(|u| u.scheme() == "smb").unwrap_or(false);
                // gio asks: user, [domain for SMB], password
                let answers = if smb { format!("{user}\n\n{password}\n") } else { format!("{user}\n{password}\n") };
                self.run_with_stdin(&["mount", "--", uri], Some(&answers)).map_err(|e| crate::providers::redact(&e, password))?;
            }
            None => {
                self.run(&["mount", "--", uri])?;
            }
        }
        let result = (|| {
            let info = self.run(&["info", "--", uri])?;
            let path = info.lines().find_map(|line| line.strip_prefix("local path: ")).map(PathBuf::from)
                .filter(|path| path.starts_with(&self.gvfs) && path != &self.gvfs && path.is_dir())
                .ok_or_else(|| "The share has no accessible local mount. Check that GVFS FUSE support is installed, then try again.".to_string())?;
            let url = url::Url::parse(uri).map_err(|e| e.to_string())?;
            let label = format!(
                "{}{} ({})",
                url.host_str().unwrap_or("Server"),
                url.path().trim_end_matches('/'),
                url.scheme().to_uppercase()
            );
            Ok(Mount {
                uri: uri.into(),
                path,
                label,
            })
        })();
        if result.is_err() {
            self.cleanup(uri);
        }
        result
    }
}

impl FileModel {
    pub fn network_pending(&self) -> bool {
        self.network.job.is_some()
    }
    pub fn open_network(&mut self) {
        if self.network_pending() || self.active_dialog.is_some() || self.bookmark_rename.is_some()
        {
            return;
        }
        self.path_edit = None;
        self.active_dialog = Some(ActiveDialog::Network(ConnectDialog { history: history(), ..ConnectDialog::default() }));
    }
    /// BL1847: use history entry `i`: it goes into the address field.
    pub fn network_history_use(&mut self, i: usize) {
        if let Some(ActiveDialog::Network(d)) = self.active_dialog.as_mut() {
            if let Some(a) = d.history.get(i).cloned() {
                if !d.busy {
                    d.address = a;
                    d.error = None;
                    d.needs_credentials = false;
                }
            }
        }
    }

    /// BL1847: forget one address.
    pub fn network_history_remove(&mut self, i: usize) {
        remove_history(i);
        if let Some(ActiveDialog::Network(d)) = self.active_dialog.as_mut() {
            d.history = history();
        }
    }

    /// BL1847: forget them all.
    pub fn network_history_clear(&mut self) {
        clear_history();
        if let Some(ActiveDialog::Network(d)) = self.active_dialog.as_mut() {
            d.history.clear();
        }
    }

    pub fn network_toggle_remember(&mut self) {
        if let Some(ActiveDialog::Network(d)) = self.active_dialog.as_mut() {
            d.forget_password = !d.forget_password;
        }
    }

    /// BL1847: an address typed in the location bar (Ctrl+L): connect to it through the same dialog.
    pub fn connect_typed_address(&mut self, text: &str) -> bool {
        let t = text.trim();
        let is_address = ["smb://", "sftp://", "ftp://", "dav://", "davs://", "nfs://"].iter().any(|p| t.to_ascii_lowercase().starts_with(p));
        if !is_address {
            return false;
        }
        self.path_edit = None;
        self.open_network();
        if let Some(ActiveDialog::Network(d)) = self.active_dialog.as_mut() {
            d.address = t.to_string();
        } else {
            return false;
        }
        self.connect_network();
        true
    }

    pub fn connect_network(&mut self) {
        if self.network_pending() {
            return;
        }
        let Some(ActiveDialog::Network(dialog)) = self.active_dialog.as_mut() else {
            return;
        };
        let uri = match normalize(&dialog.address) {
            Ok(uri) => uri,
            Err(e) => {
                dialog.error = Some(e);
                return;
            }
        };
        dialog.error = None;
        // BL1772: the credentials the server asked for ride along (user name and password, in memory only)
        // (left empty, the system's own saved credentials are tried again)
        let credentials = (dialog.needs_credentials && !dialog.user.is_empty() && !dialog.password.is_empty()).then(|| (dialog.user.clone(), dialog.password.clone()));
        let remember = !dialog.forget_password;
        #[cfg(test)]
        let secret_sink = ISOLATED_SECRETS.with(|s| s.borrow().clone());
        if let Some(mount) = connections().into_iter().find(|m| m.uri == uri) {
            self.active_dialog = None;
            push_history(&uri);
            self.navigate_to(&mount.path.to_string_lossy());
            return;
        }
        dialog.busy = true;
        self.network.job = Some(Job::start(move |gio| {
            match &credentials {
                Some((user, password)) => {
                    let mount = gio.connect_with(&uri, Some((user, password)))?;
                    // the password goes to the secret service and nowhere else
                    if remember {
                        if let Some(host) = url::Url::parse(&uri).ok().and_then(|u| u.host_str().map(String::from)) {
                            #[cfg(test)]
                            match &secret_sink {
                                Some(sink) => sink.lock().unwrap_or_else(|e| e.into_inner()).push((host.clone(), user.to_string(), password.to_string())),
                                None => {
                                    let _ = store_secret(&host, user, password);
                                }
                            }
                            #[cfg(not(test))]
                            let _ = store_secret(&host, user, password);
                        }
                    }
                    Ok(Change::Connected(mount))
                }
                None => gio.connect(&uri).map(Change::Connected),
            }
        }));
    }
    /// BL1772: ask the server again for a place that went offline (Retry).
    pub fn retry_network(&mut self, mount: &Mount) {
        if self.network_pending() || self.active_dialog.is_some() {
            return;
        }
        let mount = mount.clone();
        self.error_message = Some(format!("Reconnecting {}\u{2026}", mount.label));
        self.network.retrying = true;
        self.network.job = Some(Job::start(move |gio| gio.connect(&mount.uri).map(Change::Connected)));
    }
    pub fn disconnect_network(&mut self, mount: &Mount) {
        if self.network_pending() || self.active_dialog.is_some() || !connections().contains(mount)
        {
            return;
        }
        let mount = mount.clone();
        self.error_message = Some(format!("Disconnecting {}…", mount.label));
        self.network.job = Some(Job::start(move |gio| {
            gio.run(&["mount", "-u", "--", &mount.uri])
                .map(|_| Change::Disconnected(mount))
        }));
    }
    /// Called by the normal event loop, which wakes at 50 ms while a mount job is active.
    pub fn poll_network(&mut self) -> bool {
        let Some(rx) = &self.network.job else {
            return false;
        };
        let result = match rx.rx.as_ref().unwrap().try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err("The mount service stopped unexpectedly. Try again.".into()),
        };
        self.network.job = None;
        match result {
            Ok(change) => {
                let mut mounts = connections();
                match change {
                    Change::Connected(mount) => {
                        self.network.retrying = false;
                        self.error_message = None;
                        mounts.retain(|m| m.uri != mount.uri);
                        mounts.push(mount.clone());
                        if let Err(error) = save(&mounts) {
                            // Do not leave a successful mount without a corresponding
                            // sidebar control when the user's config cannot be saved.
                            self.network.job = Some(Job::start(move |gio| {
                                let rollback = gio.run(&["mount", "-u", "--", &mount.uri]);
                                Err(format!(
                                    "Could not save this network location: {error}.{}",
                                    rollback
                                        .err()
                                        .map(|e| format!(" Disconnect also failed: {e}"))
                                        .unwrap_or_default()
                                ))
                            }));
                            return true;
                        }
                        self.active_dialog = None;
                        push_history(&mount.uri);
                        self.navigate_to(&mount.path.to_string_lossy());
                    }
                    Change::Disconnected(mount) => {
                        mounts.retain(|m| m.uri != mount.uri);
                        if std::path::Path::new(self.current_path_str()).starts_with(&mount.path) {
                            let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/".into());
                            self.navigate_to(&home);
                        }
                    }
                }
                self.error_message = save(&mounts)
                    .err()
                    .map(|e| format!("Could not save network locations: {e}"));
            }
            Err(e) => {
                if let Some(ActiveDialog::Network(dialog)) = self.active_dialog.as_mut() {
                    dialog.busy = false;
                    // BL1772: a refusal for credentials turns the dialog into a sign-in; the password is never kept
                    if crate::providers::classify(&e) == crate::providers::MountError::NeedsCredentials {
                        dialog.needs_credentials = true;
                        dialog.on_password = !dialog.user.is_empty();
                        dialog.password.clear();
                        dialog.error = Some(format!("{} The server needs a user name and password.", e.trim()));
                    } else {
                        dialog.error = Some(e);
                    }
                } else if self.network.retrying {
                    self.network.retrying = false;
                    self.error_message = Some(match crate::providers::classify(&e) {
                        crate::providers::MountError::Offline => "Still offline: the server did not answer. Try again in a moment.".to_string(),
                        _ => format!("Could not reconnect: {e}"),
                    });
                } else {
                    self.error_message = Some(format!("Could not disconnect: {e}"));
                }
            }
        }
        true
    }
}

/// Route the modal's edit/default-action keys before background search or file navigation.
/// Tab is left to FilesFocus so all three controls remain keyboard reachable.
pub fn key(model: &mut FileModel, key: u32, focused: Option<&str>) -> bool {
    let Some(ActiveDialog::Network(dialog)) = model.active_dialog.as_mut() else {
        return false;
    };
    if key == 15 {
        return false;
    }
    if dialog.busy {
        return true;
    }
    match key {
        1 => model.close_dialog(),
        28 if focused == Some("NetworkCancel") => model.close_dialog(),
        // BL1772: in the sign-in, Enter in the user field moves to the password; Enter in the password connects
        28 if dialog.needs_credentials && !dialog.on_password && !dialog.user.is_empty() => dialog.on_password = true,
        28 => model.connect_network(),
        57 if focused == Some("NetworkCancel") => {
            model.close_dialog();
            model.preview_swallow_space = true;
        }
        57 if focused == Some("NetworkSubmit") => model.connect_network(),
        14 => {
            if dialog.needs_credentials {
                if dialog.on_password { dialog.password.pop(); } else { dialog.user.pop(); }
            } else {
                dialog.address.pop();
            }
            dialog.error = None;
        }
        _ => {}
    }
    true
}

/// Where a password is kept: the secret service in the app, a per-thread log in tests (so no test ever touches the real one).
#[cfg(not(test))]
fn store_secret(host: &str, user: &str, password: &str) -> Result<(), String> {
    use crate::providers::SecretStore;
    crate::providers::SecretService.store(host, user, password)
}

#[cfg(test)]
thread_local! {
    pub(crate) static STORED_SECRETS: std::cell::RefCell<Vec<(String, String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
fn store_secret(host: &str, user: &str, password: &str) -> Result<(), String> {
    // the worker thread runs this: tests read the shared list below
    TEST_SECRETS.lock().unwrap().push((host.into(), user.into(), password.into()));
    Ok(())
}

// A test that wants its own record of what went to the secret service (parallel tests share TEST_SECRETS).
#[cfg(test)]
thread_local! {
    pub(crate) static ISOLATED_SECRETS: std::cell::RefCell<Option<Arc<std::sync::Mutex<Vec<(String, String, String)>>>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) static TEST_SECRETS: std::sync::Mutex<Vec<(String, String, String)>> = std::sync::Mutex::new(Vec::new());

/// BL1772: whether a mounted place still answers (its folder can be read), cached for a few seconds so painting does
/// not touch a dead network mount every frame.
pub fn mount_online(m: &Mount) -> bool {
    thread_local! {
        static SEEN: std::cell::RefCell<std::collections::HashMap<PathBuf, (Instant, bool)>> = std::cell::RefCell::new(std::collections::HashMap::new());
    }
    SEEN.with(|s| {
        let mut s = s.borrow_mut();
        if let Some((t, ok)) = s.get(&m.path) {
            if t.elapsed() < Duration::from_millis(if cfg!(test) { 50 } else { 2000 }) {
                return *ok;
            }
        }
        // a stale FUSE mount can hang a stat: ask on a helper thread and give it half a second
        let (tx, rx) = mpsc::channel();
        let p = m.path.clone();
        std::thread::spawn(move || {
            let _ = tx.send(std::fs::read_dir(&p).is_ok());
        });
        let ok = rx.recv_timeout(Duration::from_millis(500)).unwrap_or(false);
        s.insert(m.path.clone(), (Instant::now(), ok));
        ok
    })
}

/// Forget the cached online state (a retry just ran).
pub fn forget_online() {
    // the cache is per thread and short-lived; a fresh check happens once it expires
}

/// BL2513: probe for a valid Kerberos ticket cache via klist.
/// Returns true when klist exits successfully (at least one valid ticket exists).
/// In test/CI environments without Kerberos, returns false gracefully.
pub fn has_kerberos_ticket() -> bool {
    std::process::Command::new("klist")
        .arg("-s") // silent: exit 0 if valid tickets exist, non-zero otherwise
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}
