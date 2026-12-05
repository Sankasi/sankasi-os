//! The Files share service and policy service (BL2002, BL2003, BL2004, BL2042, BL2043). Files only reads `shares.json` and
//! `managed.json`; these services write them: atomically (temp file, fsync, rename), mode 0600, under a lock.
use serde_json::{json, Value};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub use sankasi_files_helper::{Authority, Decision};

pub const SHARE_BUS_NAME: &str = "org.sankasi.FilesShare1";
pub const SHARE_OBJECT_PATH: &str = "/org/sankasi/FilesShare1";
pub const POLICY_BUS_NAME: &str = "org.sankasi.FilesPolicy1";
pub const POLICY_OBJECT_PATH: &str = "/org/sankasi/FilesPolicy1";
/// The polkit action behind SetPolicy and RequestWipe: administrators only.
pub const POLICY_ACTION: &str = "org.sankasi.files.manage-policy";
/// The managed.json schema version this build writes and understands.
pub const MANAGED_VERSION: u64 = 1;

pub trait Clock: Send + Sync {
    fn now(&self) -> u64;
}
pub struct SystemClock;
impl Clock for SystemClock {
    fn now(&self) -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
    }
}

/// Who a unique bus name belongs to.
pub trait Identity: Send + Sync {
    fn uid_of(&self, sender: &str) -> Result<u32, String>;
}

pub struct DbusIdentity {
    address: Option<String>,
}
impl DbusIdentity {
    pub fn session() -> Self {
        Self { address: None }
    }
    pub fn at(address: &str) -> Self {
        Self { address: Some(address.to_string()) }
    }
}
impl Identity for DbusIdentity {
    fn uid_of(&self, sender: &str) -> Result<u32, String> {
        let (address, name) = (self.address.clone(), sender.to_string());
        std::thread::scope(|s| {
            s.spawn(move || -> Result<u32, String> {
                let conn = match &address {
                    Some(a) => zbus::blocking::connection::Builder::address(a.as_str()).and_then(|b| b.build()),
                    None => zbus::blocking::Connection::session(),
                }
                .map_err(|e| e.to_string())?;
                let proxy = zbus::blocking::fdo::DBusProxy::new(&conn).map_err(|e| e.to_string())?;
                let bn = zbus::names::BusName::try_from(name.as_str()).map_err(|e| e.to_string())?;
                proxy.get_connection_unix_user(bn).map_err(|e| e.to_string())
            })
            .join()
            .map_err(|_| "the identity lookup panicked".to_string())?
        })
    }
}

// ---- polkit for a session-bus caller ----------------------------------------------------------------------------------

/// The policy service lives on the session bus, so polkit is asked about the caller's *process* (pid and start time, read
/// from the bus daemon and /proc), not about a system bus name.
pub struct SessionPolkit {
    address: Option<String>,
}

impl SessionPolkit {
    pub fn session() -> Self {
        Self { address: None }
    }
}

impl Authority for SessionPolkit {
    fn check(&self, bus_name: &str, action: &str) -> Decision {
        let (address, name, action) = (self.address.clone(), bus_name.to_string(), action.to_string());
        std::thread::scope(|s| {
            s.spawn(move || -> Decision {
                let session = match &address {
                    Some(a) => zbus::blocking::connection::Builder::address(a.as_str()).and_then(|b| b.build()),
                    None => zbus::blocking::Connection::session(),
                };
                let Ok(session) = session else { return Decision::Denied };
                let Ok(dbus) = zbus::blocking::fdo::DBusProxy::new(&session) else { return Decision::Denied };
                let Ok(bn) = zbus::names::BusName::try_from(name.as_str()) else { return Decision::Denied };
                let Ok(pid) = dbus.get_connection_unix_process_id(bn) else { return Decision::Denied };
                let start = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok().and_then(|t| sankasi_caller_identity::start_time_of(&t)).unwrap_or(0);
                let Ok(sys) = zbus::blocking::Connection::system() else { return Decision::Denied };
                let Ok(proxy) = zbus::blocking::Proxy::new(&sys, "org.freedesktop.PolicyKit1", "/org/freedesktop/PolicyKit1/Authority", "org.freedesktop.PolicyKit1.Authority") else { return Decision::Denied };
                let mut subject: std::collections::HashMap<&str, zbus::zvariant::Value<'_>> = std::collections::HashMap::new();
                subject.insert("pid", zbus::zvariant::Value::from(pid));
                subject.insert("start-time", zbus::zvariant::Value::from(start));
                let details: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
                let r: Result<(bool, bool, std::collections::HashMap<String, String>), _> = proxy.call("CheckAuthorization", &(("unix-process", subject), action.as_str(), details, 1u32, ""));
                match r {
                    Ok((true, _, _)) => Decision::Allowed,
                    Ok((false, _, d)) if d.contains_key("polkit.dismissed") => Decision::Cancelled,
                    _ => Decision::Denied,
                }
            })
            .join()
            .unwrap_or(Decision::Denied)
        })
    }
}

// ---- the atomic, locked JSON file ----------------------------------------------------------------------------------------

#[derive(Debug)]
pub enum StoreError {
    Io(String),
    /// A test stopped the write before the rename.
    Crashed,
    /// The caller's change was refused.
    Refused(String),
}

impl From<std::io::Error> for StoreError {
    fn from(e: std::io::Error) -> Self {
        StoreError::Io(e.to_string())
    }
}

/// A JSON document on disk that is changed only as: lock, read, change, write a temp file, fsync it, rename it over the
/// file, fsync the folder. The file has mode 0600.
pub struct Store {
    path: PathBuf,
    /// Tests: stop after the temp file is written and before it replaces the file.
    pub crash_before_rename: AtomicBool,
}

impl Store {
    pub fn new(path: impl Into<PathBuf>) -> Store {
        Store { path: path.into(), crash_before_rename: AtomicBool::new(false) }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn read(&self) -> Option<Value> {
        std::fs::read_to_string(&self.path).ok().and_then(|t| serde_json::from_str(&t).ok())
    }

    fn lock(&self) -> std::io::Result<std::fs::File> {
        if let Some(d) = self.path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let lock = std::fs::OpenOptions::new().create(true).write(true).truncate(false).mode(0o600).open(self.path.with_extension("lock"))?;
        // SAFETY: flock on a descriptor we own
        if unsafe { libc::flock(std::os::fd::AsRawFd::as_raw_fd(&lock), libc::LOCK_EX) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(lock)
    }

    /// Change the document under the lock. `f` gets the current document (`default` when there is none) and returns what to
    /// hand back; the document it left is written.
    pub fn mutate<R>(&self, default: impl FnOnce() -> Value, f: impl FnOnce(&mut Value) -> Result<R, StoreError>) -> Result<R, StoreError> {
        let _lock = self.lock()?;
        let mut doc = self.read().unwrap_or_else(default);
        let before = doc.clone();
        let out = f(&mut doc)?;
        if doc != before || !self.path.exists() {
            self.write(&doc)?;
        }
        Ok(out)
    }

    fn write(&self, doc: &Value) -> Result<(), StoreError> {
        use std::io::Write;
        let dir = self.path.parent().unwrap_or(Path::new("."));
        let tmp = self.path.with_extension("json.tmp");
        let mut f = std::fs::OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(serde_json::to_string_pretty(doc).unwrap_or_default().as_bytes())?;
        f.sync_all()?;
        if self.crash_before_rename.load(Ordering::SeqCst) {
            return Err(StoreError::Crashed); // the temp file stays behind, as after a real crash
        }
        std::fs::rename(&tmp, &self.path)?;
        if let Ok(d) = std::fs::File::open(dir) {
            let _ = d.sync_all();
        }
        Ok(())
    }
}

// ---- share service (BL2002, BL2003, BL2043) ---------------------------------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
pub enum ShareError {
    NotFound,
    /// The link belongs to someone else.
    NotOwner,
    BadRequest(String),
    Failed(String),
}

fn random_id() -> Result<String, String> {
    let mut b = [0u8; 16];
    // SAFETY: getrandom fills our 16-byte buffer
    let n = unsafe { libc::getrandom(b.as_mut_ptr().cast(), b.len(), 0) };
    if n != 16 {
        return Err("no random numbers".into());
    }
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

pub struct ShareService {
    pub store: Store,
    clock: Arc<dyn Clock>,
}

fn share_default() -> Value {
    json!({ "links": [] })
}

impl ShareService {
    pub fn new(path: impl Into<PathBuf>, clock: Arc<dyn Clock>) -> ShareService {
        ShareService { store: Store::new(path), clock }
    }

    /// Mark every link past its expiry as expired; links are never deleted. Returns how many changed.
    fn sweep_in(doc: &mut Value, now: u64) -> usize {
        let mut n = 0;
        for l in doc["links"].as_array_mut().into_iter().flatten() {
            let past = l["expires"].as_u64().is_some_and(|e| e <= now);
            if past && l["expired"] != Value::Bool(true) && l["revoked"] != Value::Bool(true) {
                l["expired"] = Value::Bool(true);
                n += 1;
            }
        }
        n
    }

    pub fn sweep(&self) -> Result<usize, ShareError> {
        let now = self.clock.now();
        self.store.mutate(share_default, |d| Ok(Self::sweep_in(d, now))).map_err(|e| ShareError::Failed(format!("{e:?}")))
    }

    /// Create(path, scope, expiry): `expiry_secs` of 0 never expires. Returns the new link's 128-bit id.
    pub fn create(&self, uid: u32, path: &str, scope: &str, expiry_secs: u64) -> Result<String, ShareError> {
        if !matches!(scope, "view" | "edit") {
            return Err(ShareError::BadRequest("the scope is view or edit".into()));
        }
        if !Path::new(path).is_absolute() {
            return Err(ShareError::BadRequest("the path must be absolute".into()));
        }
        let (now, id) = (self.clock.now(), random_id().map_err(ShareError::Failed)?);
        let name = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string());
        let entry = json!({
            "id": id, "name": name, "path": path, "scope": scope, "owner": uid, "created": now,
            "expires": if expiry_secs == 0 { Value::Null } else { json!(now + expiry_secs) },
            "receiver": "anyone with the link", "revoked": false, "expired": false,
        });
        self.store.mutate(share_default, |d| {
            if !d["links"].is_array() {
                d["links"] = json!([]);
            }
            d["links"].as_array_mut().unwrap().push(entry);
            Ok(())
        }).map_err(|e| ShareError::Failed(format!("{e:?}")))?;
        Ok(id)
    }

    pub fn revoke(&self, uid: u32, id: &str) -> Result<(), ShareError> {
        let res = self.store.mutate(share_default, |d| {
            let Some(l) = d["links"].as_array_mut().and_then(|a| a.iter_mut().find(|l| l["id"].as_str() == Some(id))) else { return Ok(Err(ShareError::NotFound)) };
            if l["owner"].as_u64() != Some(uid as u64) {
                return Ok(Err(ShareError::NotOwner)); // nothing is changed, so nothing is written
            }
            l["revoked"] = Value::Bool(true);
            Ok(Ok(()))
        }).map_err(|e| ShareError::Failed(format!("{e:?}")))?;
        res
    }

    /// The caller's own links only, after an expiry sweep.
    pub fn list(&self, uid: u32) -> Result<Vec<Value>, ShareError> {
        let _ = self.sweep()?;
        Ok(self.store.read().unwrap_or_else(share_default)["links"].as_array().map(|a| a.iter().filter(|l| l["owner"].as_u64() == Some(uid as u64)).cloned().collect()).unwrap_or_default())
    }
}

// ---- policy service (BL2004, BL2042) ----------------------------------------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
pub enum PolicyError {
    NotAuthorized,
    Cancelled,
    /// A rule that changes what the person can do was refused because it could not be recorded where they can see it.
    NotAudited(String),
    /// managed.json was written by a newer version: left untouched.
    UnsupportedVersion(u64),
    BadRequest(String),
    Failed(String),
}

/// The record a policy change that alters what a person can do must leave where the person can see it (Files shows it).
pub trait AuditSink: Send + Sync {
    fn record(&self, entry: &Value) -> Result<(), String>;
}

/// A JSON-lines file in the user's state folder.
pub struct FileAudit(pub PathBuf);
impl AuditSink for FileAudit {
    fn record(&self, entry: &Value) -> Result<(), String> {
        use std::io::Write;
        if let Some(d) = self.0.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.0).map_err(|e| e.to_string())?;
        writeln!(f, "{entry}").map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())
    }
}

pub struct PolicyService {
    pub store: Store,
    authority: Arc<dyn Authority>,
    audit: Option<Arc<dyn AuditSink>>,
}

fn managed_default() -> Value {
    json!({ "version": MANAGED_VERSION, "policies": [], "wipe_requested": false })
}

impl PolicyService {
    pub fn new(path: impl Into<PathBuf>, authority: Arc<dyn Authority>) -> PolicyService {
        PolicyService { store: Store::new(path), authority, audit: None }
    }

    /// Changes that alter what a person can do are recorded here first; no record, no change.
    pub fn with_audit(mut self, sink: Arc<dyn AuditSink>) -> PolicyService {
        self.audit = Some(sink);
        self
    }

    /// Bring the document to the current version: a version-less file is migrated once (the version is added, nothing else
    /// changes); a newer version is refused and the file is not touched.
    fn current(doc: &mut Value) -> Result<(), StoreError> {
        match doc.get("version").and_then(|v| v.as_u64()) {
            Some(v) if v > MANAGED_VERSION => Err(StoreError::Refused(format!("{v}"))),
            Some(_) => Ok(()),
            None => {
                if let Some(o) = doc.as_object_mut() {
                    o.insert("version".into(), json!(MANAGED_VERSION));
                }
                Ok(())
            }
        }
    }

    fn map(e: StoreError) -> PolicyError {
        match e {
            StoreError::Refused(v) => PolicyError::UnsupportedVersion(v.parse().unwrap_or(0)),
            other => PolicyError::Failed(format!("{other:?}")),
        }
    }

    fn admin(&self, sender: &str) -> Result<(), PolicyError> {
        match self.authority.check(sender, POLICY_ACTION) {
            Decision::Allowed => Ok(()),
            Decision::Denied => Err(PolicyError::NotAuthorized),
            Decision::Cancelled => Err(PolicyError::Cancelled),
        }
    }

    /// Migrate a version-less file now (at service start). Returns whether it was rewritten.
    pub fn migrate(&self) -> Result<bool, PolicyError> {
        if self.store.read().is_none() {
            return Ok(false);
        }
        let mut changed = false;
        self.store.mutate(managed_default, |d| {
            let had = d.get("version").is_some();
            Self::current(d)?;
            changed = !had;
            Ok(())
        }).map_err(Self::map)?;
        Ok(changed)
    }

    pub fn set_policy(&self, sender: &str, name: &str, files: &[String]) -> Result<(), PolicyError> {
        self.admin(sender)?;
        if name.trim().is_empty() {
            return Err(PolicyError::BadRequest("a policy needs a name".into()));
        }
        self.store.mutate(managed_default, |d| {
            Self::current(d)?;
            if !d["policies"].is_array() {
                d["policies"] = json!([]);
            }
            let ps = d["policies"].as_array_mut().unwrap();
            ps.retain(|p| p["name"].as_str() != Some(name));
            ps.push(json!({ "name": name, "files": files }));
            Ok(())
        }).map_err(Self::map)
    }

    /// SetRule(policy, forbid, reason): the policy forbids an action ("copy-to-removable", "move-to-removable"), with the
    /// reason Files will show. It changes what people can do, so it is never silent: the audit hook must record it first, and
    /// a change the hook cannot record is refused.
    pub fn set_rule(&self, sender: &str, policy: &str, forbid: &str, reason: &str) -> Result<(), PolicyError> {
        self.admin(sender)?;
        if !matches!(forbid, "copy-to-removable" | "move-to-removable") {
            return Err(PolicyError::BadRequest("that action cannot be forbidden".into()));
        }
        if reason.trim().is_empty() {
            return Err(PolicyError::BadRequest("a rule needs a reason the person can read".into()));
        }
        let Some(sink) = self.audit.as_ref() else { return Err(PolicyError::NotAudited("there is no audit record to write to".into())) };
        sink.record(&json!({ "policy": policy, "forbid": forbid, "reason": reason, "change": "rule set" })).map_err(PolicyError::NotAudited)?;
        self.store.mutate(managed_default, |d| {
            Self::current(d)?;
            if !d["policies"].is_array() {
                d["policies"] = json!([]);
            }
            let ps = d["policies"].as_array_mut().unwrap();
            if !ps.iter().any(|p| p["name"].as_str() == Some(policy)) {
                ps.push(json!({ "name": policy, "files": [] }));
            }
            let p = ps.iter_mut().find(|p| p["name"].as_str() == Some(policy)).unwrap();
            if !p["rules"].is_array() {
                p["rules"] = json!([]);
            }
            let rules = p["rules"].as_array_mut().unwrap();
            rules.retain(|r| r["forbid"].as_str() != Some(forbid));
            rules.push(json!({ "forbid": forbid, "reason": reason }));
            Ok(())
        }).map_err(Self::map)
    }

    pub fn request_wipe(&self, sender: &str) -> Result<(), PolicyError> {
        self.admin(sender)?;
        self.store.mutate(managed_default, |d| {
            Self::current(d)?;
            d["wipe_requested"] = Value::Bool(true);
            Ok(())
        }).map_err(Self::map)
    }

    /// Files did the wipe: the request is cleared. Anyone may acknowledge (it can only clear the flag).
    pub fn ack_wipe(&self) -> Result<(), PolicyError> {
        self.store.mutate(managed_default, |d| {
            Self::current(d)?;
            d["wipe_requested"] = Value::Bool(false);
            Ok(())
        }).map_err(Self::map)
    }
}

// ---- the D-Bus faces --------------------------------------------------------------------------------------------------

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.sankasi.FilesShare1.Error")]
pub enum ShareBusError {
    #[zbus(error)]
    ZBus(zbus::Error),
    NotOwner(String),
    NotFound(String),
    BadRequest(String),
    Failed(String),
}

impl From<ShareError> for ShareBusError {
    fn from(e: ShareError) -> Self {
        match e {
            ShareError::NotOwner => ShareBusError::NotOwner("that link belongs to someone else".into()),
            ShareError::NotFound => ShareBusError::NotFound("there is no such link".into()),
            ShareError::BadRequest(m) => ShareBusError::BadRequest(m),
            ShareError::Failed(m) => ShareBusError::Failed(m),
        }
    }
}

pub struct ShareBus {
    pub service: Arc<ShareService>,
    pub identity: Arc<dyn Identity>,
}

#[zbus::interface(name = "org.sankasi.FilesShare1")]
impl ShareBus {
    async fn create(&self, #[zbus(header)] hdr: zbus::message::Header<'_>, path: String, scope: String, expiry_secs: u64) -> Result<String, ShareBusError> {
        let sender = hdr.sender().map(|s| s.to_string()).unwrap_or_default();
        let (svc, ident) = (self.service.clone(), self.identity.clone());
        run(move || {
            let uid = ident.uid_of(&sender).map_err(ShareError::Failed)?;
            svc.create(uid, &path, &scope, expiry_secs)
        })
        .await
    }

    async fn revoke(&self, #[zbus(header)] hdr: zbus::message::Header<'_>, id: String) -> Result<(), ShareBusError> {
        let sender = hdr.sender().map(|s| s.to_string()).unwrap_or_default();
        let (svc, ident) = (self.service.clone(), self.identity.clone());
        run(move || {
            let uid = ident.uid_of(&sender).map_err(ShareError::Failed)?;
            svc.revoke(uid, &id)
        })
        .await
    }

    async fn list(&self, #[zbus(header)] hdr: zbus::message::Header<'_>) -> Result<String, ShareBusError> {
        let sender = hdr.sender().map(|s| s.to_string()).unwrap_or_default();
        let (svc, ident) = (self.service.clone(), self.identity.clone());
        run(move || {
            let uid = ident.uid_of(&sender).map_err(ShareError::Failed)?;
            svc.list(uid).map(|v| serde_json::to_string(&v).unwrap_or_default())
        })
        .await
    }
}

async fn run<T: Send + 'static>(f: impl FnOnce() -> Result<T, ShareError> + Send + 'static) -> Result<T, ShareBusError> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.await.map_err(|_| ShareBusError::Failed("the service stopped unexpectedly".into()))?.map_err(ShareBusError::from)
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.sankasi.FilesPolicy1.Error")]
pub enum PolicyBusError {
    #[zbus(error)]
    ZBus(zbus::Error),
    NotAuthorized(String),
    AuthCancelled(String),
    NotAudited(String),
    UnsupportedVersion(String),
    BadRequest(String),
    Failed(String),
}

impl From<PolicyError> for PolicyBusError {
    fn from(e: PolicyError) -> Self {
        match e {
            PolicyError::NotAuthorized => PolicyBusError::NotAuthorized("only administrators may change the managed policy".into()),
            PolicyError::NotAudited(m) => PolicyBusError::NotAudited(m),
            PolicyError::Cancelled => PolicyBusError::AuthCancelled("the authentication was cancelled".into()),
            PolicyError::UnsupportedVersion(v) => PolicyBusError::UnsupportedVersion(format!("managed.json is version {v}, newer than this service understands")),
            PolicyError::BadRequest(m) => PolicyBusError::BadRequest(m),
            PolicyError::Failed(m) => PolicyBusError::Failed(m),
        }
    }
}

pub struct PolicyBus(pub Arc<PolicyService>);

async fn run_policy(f: impl FnOnce() -> Result<(), PolicyError> + Send + 'static) -> Result<(), PolicyBusError> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.await.map_err(|_| PolicyBusError::Failed("the service stopped unexpectedly".into()))?.map_err(PolicyBusError::from)
}

#[zbus::interface(name = "org.sankasi.FilesPolicy1")]
impl PolicyBus {
    async fn set_policy(&self, #[zbus(header)] hdr: zbus::message::Header<'_>, name: String, files: Vec<String>) -> Result<(), PolicyBusError> {
        let sender = hdr.sender().map(|s| s.to_string()).unwrap_or_default();
        let svc = self.0.clone();
        run_policy(move || svc.set_policy(&sender, &name, &files)).await
    }

    async fn set_rule(&self, #[zbus(header)] hdr: zbus::message::Header<'_>, policy: String, forbid: String, reason: String) -> Result<(), PolicyBusError> {
        let sender = hdr.sender().map(|s| s.to_string()).unwrap_or_default();
        let svc = self.0.clone();
        run_policy(move || svc.set_rule(&sender, &policy, &forbid, &reason)).await
    }

    async fn request_wipe(&self, #[zbus(header)] hdr: zbus::message::Header<'_>) -> Result<(), PolicyBusError> {
        let sender = hdr.sender().map(|s| s.to_string()).unwrap_or_default();
        let svc = self.0.clone();
        run_policy(move || svc.request_wipe(&sender)).await
    }

    async fn ack_wipe(&self) -> Result<(), PolicyBusError> {
        let svc = self.0.clone();
        run_policy(move || svc.ack_wipe()).await
    }
}

/// `$XDG_CONFIG_HOME/sankasi/files/<name>` (the folder Files reads).
pub fn config_file(name: &str) -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))).unwrap_or_else(|| PathBuf::from("/tmp/.config"));
    base.join("sankasi/files").join(name)
}

// ---- the client (Files and tests) -----------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientError {
    Unavailable,
    Service { name: String, message: String },
    Transport(String),
}

pub struct Client {
    conn: zbus::blocking::Connection,
    bus: &'static str,
    path: &'static str,
    prefix: &'static str,
}

impl Client {
    fn open(address: Option<&str>, bus: &'static str, path: &'static str, prefix: &'static str) -> Result<Client, ClientError> {
        let conn = match address {
            Some(a) => zbus::blocking::connection::Builder::address(a).and_then(|b| b.build()),
            None => zbus::blocking::Connection::session(),
        }
        .map_err(|e| ClientError::Transport(e.to_string()))?;
        Ok(Client { conn, bus, path, prefix })
    }

    pub fn share(address: Option<&str>) -> Result<Client, ClientError> {
        Client::open(address, SHARE_BUS_NAME, SHARE_OBJECT_PATH, "org.sankasi.FilesShare1.Error.")
    }

    pub fn policy(address: Option<&str>) -> Result<Client, ClientError> {
        Client::open(address, POLICY_BUS_NAME, POLICY_OBJECT_PATH, "org.sankasi.FilesPolicy1.Error.")
    }

    /// This connection's unique bus name (tests map it to a user).
    pub fn unique_name(&self) -> String {
        self.conn.unique_name().map(|n| n.to_string()).unwrap_or_default()
    }

    fn call<B: serde::Serialize + zbus::zvariant::DynamicType>(&self, method: &str, body: &B) -> Result<zbus::Message, ClientError> {
        self.conn.call_method(Some(self.bus), self.path, Some(self.bus), method, body).map_err(|e| match e {
            zbus::Error::MethodError(name, msg, _) => {
                let n = name.to_string();
                if n == "org.freedesktop.DBus.Error.ServiceUnknown" || n == "org.freedesktop.DBus.Error.NameHasNoOwner" {
                    ClientError::Unavailable
                } else if let Some(short) = n.strip_prefix(self.prefix) {
                    ClientError::Service { name: short.to_string(), message: msg.unwrap_or_default() }
                } else {
                    ClientError::Transport(format!("{n}: {}", msg.unwrap_or_default()))
                }
            }
            other => ClientError::Transport(other.to_string()),
        })
    }

    pub fn create(&self, path: &str, scope: &str, expiry_secs: u64) -> Result<String, ClientError> {
        self.call("Create", &(path, scope, expiry_secs))?.body().deserialize().map_err(|e| ClientError::Transport(e.to_string()))
    }
    pub fn revoke(&self, id: &str) -> Result<(), ClientError> {
        self.call("Revoke", &(id,)).map(|_| ())
    }
    pub fn list(&self) -> Result<Vec<Value>, ClientError> {
        let text: String = self.call("List", &())?.body().deserialize().map_err(|e| ClientError::Transport(e.to_string()))?;
        serde_json::from_str(&text).map_err(|e| ClientError::Transport(e.to_string()))
    }
    pub fn set_policy(&self, name: &str, files: &[String]) -> Result<(), ClientError> {
        self.call("SetPolicy", &(name, files.to_vec())).map(|_| ())
    }
    pub fn request_wipe(&self) -> Result<(), ClientError> {
        self.call("RequestWipe", &()).map(|_| ())
    }
    pub fn ack_wipe(&self) -> Result<(), ClientError> {
        self.call("AckWipe", &()).map(|_| ())
    }
}
