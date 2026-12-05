//! The privileged files helper (BL1992 to BL1997, BL2040): `org.sankasi.FilesHelper1` on the system bus with exactly one
//! method, `ListDir(path, offset, limit)`, which lists a directory (names, kinds, sizes, modes and owners, never contents)
//! for the Files application after polkit said yes for `org.sankasi.files.browse-root`. There is no method that writes,
//! renames or deletes. Every request is resolved with openat2 from `/` under RESOLVE_BENEATH | NO_SYMLINKS, the answer is
//! paged (5000 entries at most), authorisation is kept five minutes, every call is audited without file names, and the
//! helper exits after sixty idle seconds (the bus starts it again on the next call).
use sankasi_caller_identity::{start_time_of, CallerKey, Holder};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::CString;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const BUS_NAME: &str = "org.sankasi.FilesHelper1";
pub const OBJECT_PATH: &str = "/org/sankasi/FilesHelper1";
pub const ACTION: &str = "org.sankasi.files.browse-root";
/// The most entries one call returns.
pub const PAGE_MAX: u32 = 5000;
/// polkit's auth_admin_keep retention, and so the banner's timer.
pub const AUTH_RETENTION_SECS: u64 = 300;
/// Idle time after which the helper exits.
pub const IDLE_EXIT_SECS: u64 = 60;

// ---- clock -------------------------------------------------------------------------------------------------------------

pub trait Clock: Send + Sync {
    fn now(&self) -> u64;
}

pub struct SystemClock;
impl Clock for SystemClock {
    fn now(&self) -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
    }
}

// ---- path safety (BL1993) ------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    NotAbsolute,
    DotDot,
    Pseudo(&'static str),
    Symlink,
    NotADirectory,
    NotFound,
    Io(String),
}

impl Refusal {
    pub fn name(&self) -> &'static str {
        match self {
            Refusal::NotAbsolute => "PathNotAbsolute",
            Refusal::DotDot => "DotDotRefused",
            Refusal::Pseudo(_) => "PseudoFilesystemRefused",
            Refusal::Symlink => "SymlinkRefused",
            Refusal::NotADirectory => "NotADirectory",
            Refusal::NotFound => "NotFound",
            Refusal::Io(_) => "Failed",
        }
    }
    pub fn message(&self) -> String {
        match self {
            Refusal::NotAbsolute => "the path must be absolute".into(),
            Refusal::DotDot => "the path may not contain .. or .".into(),
            Refusal::Pseudo(p) => format!("{p} is a pseudo filesystem and is not listed"),
            Refusal::Symlink => "the path goes through a symbolic link, which is not followed".into(),
            Refusal::NotADirectory => "that is not a directory".into(),
            Refusal::NotFound => "that folder does not exist".into(),
            Refusal::Io(e) => e.clone(),
        }
    }
}

#[repr(C)]
struct OpenHow {
    flags: u64,
    mode: u64,
    resolve: u64,
}
const RESOLVE_NO_MAGICLINKS: u64 = 0x02;
const RESOLVE_NO_SYMLINKS: u64 = 0x04;
const RESOLVE_BENEATH: u64 = 0x08;

fn openat2(dirfd: i32, rel: &Path, flags: i32) -> std::io::Result<OwnedFd> {
    let c = CString::new(rel.as_os_str().as_bytes()).map_err(|_| std::io::Error::from_raw_os_error(libc::EINVAL))?;
    let how = OpenHow { flags: (flags | libc::O_CLOEXEC) as u64, mode: 0, resolve: RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS };
    // SAFETY: plain syscall with a valid NUL-terminated path and a correctly sized open_how
    let r = unsafe { libc::syscall(libc::SYS_openat2, dirfd, c.as_ptr(), &how as *const OpenHow, std::mem::size_of::<OpenHow>()) };
    if r < 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(unsafe { OwnedFd::from_raw_fd(r as i32) })
    }
}

const PSEUDO_TOP: [(&str, &str); 3] = [("proc", "/proc"), ("sys", "/sys"), ("dev", "/dev")];
const PSEUDO_FS: [(i64, &str); 6] = [(0x9fa0, "procfs"), (0x62656572, "sysfs"), (0x64626720, "debugfs"), (0x73636673, "securityfs"), (0x63677270, "cgroup2"), (0x27e0eb, "cgroup")];

/// Validate a requested path and open the directory it names without ever leaving the tree below `/`.
pub fn open_dir_beneath(path: &Path) -> Result<OwnedFd, Refusal> {
    if !path.is_absolute() || path.as_os_str().as_bytes().contains(&0) {
        return Err(Refusal::NotAbsolute);
    }
    // Path::components() quietly drops an interior ".": the raw segments are looked at first
    if path.as_os_str().as_bytes().split(|b| *b == b'/').any(|seg| seg == b"." || seg == b"..") {
        return Err(Refusal::DotDot);
    }
    let mut rel = PathBuf::new();
    for c in path.components() {
        match c {
            Component::RootDir => {}
            Component::Normal(n) => rel.push(n),
            _ => return Err(Refusal::DotDot),
        }
    }
    if let Some(Component::Normal(first)) = rel.components().next() {
        if let Some((_, shown)) = PSEUDO_TOP.iter().find(|(n, _)| first.as_bytes() == n.as_bytes()) {
            return Err(Refusal::Pseudo(shown));
        }
    }
    let root = std::ffi::CString::new("/").unwrap();
    // SAFETY: open("/") with constant arguments
    let rootfd = unsafe { libc::open(root.as_ptr(), libc::O_PATH | libc::O_DIRECTORY | libc::O_CLOEXEC) };
    if rootfd < 0 {
        return Err(Refusal::Io(std::io::Error::last_os_error().to_string()));
    }
    let root = unsafe { OwnedFd::from_raw_fd(rootfd) };
    let target: &Path = if rel.as_os_str().is_empty() { Path::new(".") } else { &rel };
    let fd = openat2(root.as_raw_fd(), target, libc::O_RDONLY | libc::O_DIRECTORY).map_err(|e| match e.raw_os_error() {
        Some(libc::ELOOP) | Some(libc::EXDEV) => Refusal::Symlink,
        Some(libc::ENOENT) => Refusal::NotFound,
        Some(libc::ENOTDIR) => Refusal::NotADirectory,
        _ => Refusal::Io(e.to_string()),
    })?;
    // what was opened is checked too, not only what was asked for
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstatfs(fd.as_raw_fd(), &mut st) } == 0 {
        if let Some((_, name)) = PSEUDO_FS.iter().find(|(m, _)| *m == st.f_type as i64) {
            return Err(Refusal::Pseudo(name));
        }
    }
    Ok(fd)
}

// ---- listing and paging (BL1992, BL1996) ---------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryInfo {
    pub name: String,
    /// "file", "dir", "link" or "other".
    pub kind: String,
    pub size: u64,
    pub mode: u32,
    pub uid: u32,
    pub owner: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    pub entries: Vec<EntryInfo>,
    /// All entries of the directory.
    pub total: u64,
    /// Where the next call starts, or none at the end.
    pub next: Option<u64>,
    /// How long the authorisation lasts from this call, in seconds (the banner's timer).
    pub auth_valid_secs: u64,
}

fn owner_name(uid: u32) -> String {
    let mut buf = vec![0u8; 4096];
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut out: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: getpwuid_r with a buffer we own
    let r = unsafe { libc::getpwuid_r(uid, &mut pw, buf.as_mut_ptr().cast(), buf.len(), &mut out) };
    if r == 0 && !out.is_null() {
        unsafe { std::ffi::CStr::from_ptr(pw.pw_name) }.to_string_lossy().into_owned()
    } else {
        uid.to_string()
    }
}

/// One page of `path`, sorted by name: names first (cheap), then the attributes of just the page.
pub fn list_dir(path: &Path, offset: u64, limit: u32) -> Result<Page, Refusal> {
    let fd = open_dir_beneath(path)?;
    // SAFETY: fdopendir takes ownership of the descriptor on success
    let dup = unsafe { libc::dup(fd.as_raw_fd()) };
    let dir = unsafe { libc::fdopendir(dup) };
    if dir.is_null() {
        unsafe { libc::close(dup) };
        return Err(Refusal::Io(std::io::Error::last_os_error().to_string()));
    }
    let mut names: Vec<Vec<u8>> = Vec::new();
    loop {
        let e = unsafe { libc::readdir(dir) };
        if e.is_null() {
            break;
        }
        let n = unsafe { std::ffi::CStr::from_ptr((*e).d_name.as_ptr()) }.to_bytes();
        if n != b"." && n != b".." {
            names.push(n.to_vec());
        }
    }
    unsafe { libc::closedir(dir) };
    names.sort();
    let total = names.len() as u64;
    let limit = if limit == 0 { PAGE_MAX } else { limit.min(PAGE_MAX) } as u64;
    let start = offset.min(total);
    let end = (start + limit).min(total);
    let mut entries = Vec::with_capacity((end - start) as usize);
    for n in &names[start as usize..end as usize] {
        let c = CString::new(n.clone()).unwrap();
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: fstatat on the directory descriptor we opened beneath the tree, never following the entry
        if unsafe { libc::fstatat(fd.as_raw_fd(), c.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) } != 0 {
            continue; // gone since it was listed
        }
        let kind = match st.st_mode & libc::S_IFMT {
            libc::S_IFREG => "file",
            libc::S_IFDIR => "dir",
            libc::S_IFLNK => "link",
            _ => "other",
        };
        entries.push(EntryInfo { name: String::from_utf8_lossy(n).into_owned(), kind: kind.into(), size: st.st_size as u64, mode: st.st_mode & 0o7777, uid: st.st_uid, owner: owner_name(st.st_uid) });
    }
    Ok(Page { entries, total, next: (end < total).then_some(end), auth_valid_secs: AUTH_RETENTION_SECS })
}

// ---- who may call (BL2040) ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub key: CallerKey,
    pub uid: u32,
    pub exe: PathBuf,
}

pub trait Callers: Send + Sync {
    fn identify(&self, bus_name: &str) -> Result<Caller, String>;
}

/// Run `f` on a plain thread: a blocking bus call must not run inside the service's own executor.
fn off_runtime<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| s.spawn(f).join().expect("the worker thread panicked"))
}

/// The bus daemon says which process owns a connection; the pid is then pinned through the caller-identity crate (a pidfd
/// and the process start time), so a pid that is reused by another process is refused.
pub struct DbusCallers {
    address: Option<String>,
}

impl DbusCallers {
    pub fn system() -> Self {
        Self { address: None }
    }
    pub fn at(address: &str) -> Self {
        Self { address: Some(address.to_string()) }
    }
}

impl Callers for DbusCallers {
    fn identify(&self, bus_name: &str) -> Result<Caller, String> {
        let address = self.address.clone();
        let name = bus_name.to_string();
        let (pid, uid) = off_runtime(move || -> Result<(u32, u32), String> {
            let conn = match &address {
                Some(a) => zbus::blocking::connection::Builder::address(a.as_str()).and_then(|b| b.build()),
                None => zbus::blocking::Connection::system(),
            }
            .map_err(|e| e.to_string())?;
            let proxy = zbus::blocking::fdo::DBusProxy::new(&conn).map_err(|e| e.to_string())?;
            let bn = zbus::names::BusName::try_from(name.as_str()).map_err(|e| e.to_string())?;
            let creds = proxy.get_connection_credentials(bn).map_err(|e| e.to_string())?;
            Ok((creds.process_id().ok_or("the bus gave no process id")?, creds.unix_user_id().ok_or("the bus gave no user id")?))
        })?;
        identify_pid(pid as i32, uid)
    }
}

/// Pin `pid` to one process instance and read what it runs.
pub fn identify_pid(pid: i32, uid: u32) -> Result<Caller, String> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).map_err(|_| "the caller has gone".to_string())?;
    let start = start_time_of(&stat).ok_or("the caller's start time is unreadable")?;
    let first = Holder::vouched(pid, start).map_err(|_| "the caller has gone".to_string())?;
    let exe = std::fs::read_link(format!("/proc/{pid}/exe")).map_err(|e| e.to_string())?;
    // the same process, still: the pid was not reused while its executable was read
    Holder::vouched(pid, start).map_err(|_| "the caller changed while it was identified".to_string())?;
    Ok(Caller { key: first.key(), uid, exe })
}

// ---- polkit (BL1992) ---------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allowed,
    Denied,
    /// The person dismissed the authentication prompt.
    Cancelled,
}

pub trait Authority: Send + Sync {
    fn check(&self, bus_name: &str, action: &str) -> Decision;
}

pub struct PolkitAuthority {
    address: Option<String>,
}

impl PolkitAuthority {
    pub fn system() -> Self {
        Self { address: None }
    }
    pub fn at(address: &str) -> Self {
        Self { address: Some(address.to_string()) }
    }
}

impl Authority for PolkitAuthority {
    fn check(&self, bus_name: &str, action: &str) -> Decision {
        let (address, name, action) = (self.address.clone(), bus_name.to_string(), action.to_string());
        off_runtime(move || {
            let Ok(conn) = (match &address {
                Some(a) => zbus::blocking::connection::Builder::address(a.as_str()).and_then(|b| b.build()),
                None => zbus::blocking::Connection::system(),
            }) else {
                return Decision::Denied;
            };
            let Ok(proxy) = zbus::blocking::Proxy::new(&conn, "org.freedesktop.PolicyKit1", "/org/freedesktop/PolicyKit1/Authority", "org.freedesktop.PolicyKit1.Authority") else { return Decision::Denied };
            let mut subject: HashMap<&str, zbus::zvariant::Value<'_>> = HashMap::new();
            subject.insert("name", zbus::zvariant::Value::from(name.as_str()));
            let details: HashMap<&str, &str> = HashMap::new();
            // flags 1: the person may be asked to authenticate
            let r: Result<(bool, bool, HashMap<String, String>), _> = proxy.call("CheckAuthorization", &(("system-bus-name", subject), action.as_str(), details, 1u32, ""));
            match r {
                Ok((true, _, _)) => Decision::Allowed,
                Ok((false, _, d)) if d.contains_key("polkit.dismissed") => Decision::Cancelled,
                _ => Decision::Denied,
            }
        })
    }
}

// ---- the helper -------------------------------------------------------------------------------------------------------

pub struct Config {
    /// The only executables that may call (the Files application).
    pub allowed_exes: Vec<PathBuf>,
    pub audit_file: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
pub enum HelperFailure {
    CallerRefused(String),
    NotAuthorized(String),
    AuthCancelled(String),
    Path(Refusal),
}

pub struct Helper {
    authority: Arc<dyn Authority>,
    callers: Arc<dyn Callers>,
    config: Config,
    clock: Arc<dyn Clock>,
    /// When each caller was last authorised: polkit's keep window, mirrored so a second call does not ask again.
    granted: Mutex<HashMap<CallerKey, u64>>,
    last_request: Mutex<u64>,
}

impl Helper {
    pub fn new(authority: Arc<dyn Authority>, callers: Arc<dyn Callers>, config: Config, clock: Arc<dyn Clock>) -> Helper {
        let now = clock.now();
        Helper { authority, callers, config, clock, granted: Mutex::new(HashMap::new()), last_request: Mutex::new(now) }
    }

    fn audit(&self, uid: Option<u32>, path: &Path, decision: &str, count: Option<usize>) {
        // no file names: the path asked for, who asked, what was decided and how many entries went out
        let line = serde_json::json!({ "time": self.clock.now(), "uid": uid, "path": path.display().to_string(), "decision": decision, "count": count });
        if let Some(d) = self.config.audit_file.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&self.config.audit_file) {
            use std::io::Write;
            let _ = writeln!(f, "{line}");
        }
    }

    /// The whole of ListDir for the caller `sender` (a unique bus name).
    pub fn list(&self, sender: &str, path: &Path, offset: u64, limit: u32) -> Result<Page, HelperFailure> {
        let now = self.clock.now();
        *self.last_request.lock().unwrap() = now;
        // 1. who is calling: before any prompt
        let caller = match self.callers.identify(sender) {
            Ok(c) if self.config.allowed_exes.iter().any(|e| *e == c.exe) => c,
            Ok(c) => {
                self.audit(Some(c.uid), path, "refused_caller", None);
                return Err(HelperFailure::CallerRefused(format!("{} may not use the administrator browsing helper", c.exe.display())));
            }
            Err(e) => {
                self.audit(None, path, "refused_caller", None);
                return Err(HelperFailure::CallerRefused(e));
            }
        };
        // 2. is the caller allowed to look as an administrator
        let kept = self.granted.lock().unwrap().get(&caller.key).is_some_and(|t| now.saturating_sub(*t) < AUTH_RETENTION_SECS);
        if !kept {
            match self.authority.check(sender, ACTION) {
                Decision::Allowed => {
                    self.granted.lock().unwrap().insert(caller.key, now);
                }
                Decision::Denied => {
                    self.audit(Some(caller.uid), path, "denied", None);
                    return Err(HelperFailure::NotAuthorized("administrator access was not authorised".into()));
                }
                Decision::Cancelled => {
                    self.audit(Some(caller.uid), path, "cancelled", None);
                    return Err(HelperFailure::AuthCancelled("the authentication was cancelled".into()));
                }
            }
        }
        // 3. the listing, from a safely opened directory
        let granted_at = self.granted.lock().unwrap().get(&caller.key).copied().unwrap_or(now);
        match list_dir(path, offset, limit) {
            Ok(mut page) => {
                page.auth_valid_secs = AUTH_RETENTION_SECS.saturating_sub(now.saturating_sub(granted_at));
                self.audit(Some(caller.uid), path, "allowed", Some(page.entries.len()));
                Ok(page)
            }
            Err(r) => {
                self.audit(Some(caller.uid), path, "refused_path", None);
                Err(HelperFailure::Path(r))
            }
        }
    }

    /// Whether sixty seconds went by without a request.
    pub fn idle_expired(&self) -> bool {
        self.clock.now().saturating_sub(*self.last_request.lock().unwrap()) >= IDLE_EXIT_SECS
    }
}

/// Return once the helper has been idle for sixty seconds (the process then exits; the bus starts it on the next call).
pub fn wait_until_idle(helper: &Helper, clock: &dyn Clock, poll: Duration) {
    let _ = clock;
    while !helper.idle_expired() {
        std::thread::sleep(poll);
    }
}

// ---- the D-Bus face ---------------------------------------------------------------------------------------------------

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.sankasi.FilesHelper1.Error")]
pub enum HelperError {
    #[zbus(error)]
    ZBus(zbus::Error),
    CallerRefused(String),
    NotAuthorized(String),
    AuthCancelled(String),
    PathNotAbsolute(String),
    DotDotRefused(String),
    PseudoFilesystemRefused(String),
    SymlinkRefused(String),
    NotADirectory(String),
    NotFound(String),
    Failed(String),
}

impl From<HelperFailure> for HelperError {
    fn from(f: HelperFailure) -> Self {
        match f {
            HelperFailure::CallerRefused(m) => HelperError::CallerRefused(m),
            HelperFailure::NotAuthorized(m) => HelperError::NotAuthorized(m),
            HelperFailure::AuthCancelled(m) => HelperError::AuthCancelled(m),
            HelperFailure::Path(r) => {
                let m = r.message();
                match r {
                    Refusal::NotAbsolute => HelperError::PathNotAbsolute(m),
                    Refusal::DotDot => HelperError::DotDotRefused(m),
                    Refusal::Pseudo(_) => HelperError::PseudoFilesystemRefused(m),
                    Refusal::Symlink => HelperError::SymlinkRefused(m),
                    Refusal::NotADirectory => HelperError::NotADirectory(m),
                    Refusal::NotFound => HelperError::NotFound(m),
                    Refusal::Io(_) => HelperError::Failed(m),
                }
            }
        }
    }
}

pub struct Service(pub Arc<Helper>);

#[zbus::interface(name = "org.sankasi.FilesHelper1")]
impl Service {
    /// ListDir(path, offset, limit) -> a JSON page. The only method; it reads names and attributes and nothing else. The work
    /// (identifying the caller, polkit, reading the directory) runs on its own thread so the bus is never held up by it.
    async fn list_dir(&self, #[zbus(header)] hdr: zbus::message::Header<'_>, path: String, offset: u64, limit: u32) -> Result<String, HelperError> {
        let sender = hdr.sender().map(|s| s.to_string()).unwrap_or_default();
        let helper = self.0.clone();
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(helper.list(&sender, Path::new(&path), offset, limit));
        });
        let page = rx.await.map_err(|_| HelperError::Failed("the listing stopped unexpectedly".into()))??;
        serde_json::to_string(&page).map_err(|e| HelperError::Failed(e.to_string()))
    }
}

// ---- the client (Files uses this) ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientError {
    /// No helper on the bus (not installed).
    Unavailable,
    /// The person dismissed the authentication prompt.
    Cancelled,
    Service { name: String, message: String },
    Transport(String),
    /// The caller stopped the listing.
    Stopped,
}

pub struct Client {
    conn: zbus::blocking::Connection,
}

impl Client {
    pub fn connect(address: Option<&str>) -> Result<Client, ClientError> {
        let conn = match address {
            Some(a) => zbus::blocking::connection::Builder::address(a).and_then(|b| b.build()),
            None => zbus::blocking::Connection::system(),
        }
        .map_err(|e| ClientError::Transport(e.to_string()))?;
        Ok(Client { conn })
    }

    pub fn list_dir(&self, path: &Path, offset: u64, limit: u32) -> Result<Page, ClientError> {
        let reply = self.conn.call_method(Some(BUS_NAME), OBJECT_PATH, Some(BUS_NAME), "ListDir", &(path.to_string_lossy().as_ref(), offset, limit)).map_err(|e| match e {
            zbus::Error::MethodError(name, msg, _) => {
                let n = name.to_string();
                if n == "org.freedesktop.DBus.Error.ServiceUnknown" || n == "org.freedesktop.DBus.Error.NameHasNoOwner" {
                    ClientError::Unavailable
                } else if let Some(short) = n.strip_prefix("org.sankasi.FilesHelper1.Error.") {
                    if short == "AuthCancelled" {
                        ClientError::Cancelled
                    } else {
                        ClientError::Service { name: short.to_string(), message: msg.unwrap_or_default() }
                    }
                } else {
                    ClientError::Transport(format!("{n}: {}", msg.unwrap_or_default()))
                }
            }
            other => ClientError::Transport(other.to_string()),
        })?;
        let text: String = reply.body().deserialize().map_err(|e| ClientError::Transport(e.to_string()))?;
        serde_json::from_str(&text).map_err(|e| ClientError::Transport(e.to_string()))
    }

    /// Every page of a directory, one call at a time; `stop` ends the listing before the next page is asked for.
    pub fn list_all(&self, path: &Path, stop: &std::sync::atomic::AtomicBool, mut on_page: impl FnMut(&Page)) -> Result<u64, ClientError> {
        let mut offset = 0;
        let mut total = 0;
        loop {
            if stop.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(ClientError::Stopped);
            }
            let page = self.list_dir(path, offset, PAGE_MAX)?;
            total = page.total;
            on_page(&page);
            match page.next {
                Some(n) => offset = n,
                None => return Ok(total),
            }
        }
    }
}
