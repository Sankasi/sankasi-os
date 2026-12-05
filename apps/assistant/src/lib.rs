//! Ask Sankasi agent service (BL1923, BL1982, BL1932). `sankasi-assistant` owns `org.sankasi.Assistant1` on the session bus with two
//! methods: `Propose(request, context)` returns a typed [`OperationPlan`] as JSON and `Cancel(id)` drops one. It never
//! changes a file: the plan goes to the Files approval sheet. The planner behind it is a [`Backend`] (a deterministic fake
//! in tests; no model or network call is wired in). Before a plan leaves the service it must parse, stay inside the
//! caller's scope and away from protected system paths, and nothing is sent to a backend unless Ask Sankasi was enabled in
//! Settings; only the approved snippets in the request context ever reach it.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

pub mod backends;
pub mod corpus;
pub mod planner;
pub mod local_backend;
pub mod schema_backend;

pub const BUS_NAME: &str = "org.sankasi.Assistant1";
pub const OBJECT_PATH: &str = "/org/sankasi/Assistant1";
/// The most snippet text one request may carry.
pub const MAX_SNIPPET_BYTES: usize = 64 * 1024;

// ---- the plan ----------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Move,
    Copy,
    Delete,
    /// BL1985: a search (no files change): the typed query is in `query`.
    Find,
    /// BL1985: group the sources into folders (a move per folder): the folders are in `groups`.
    Group,
}

/// BL1985: what a Find plan looks for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchSpec {
    #[serde(default)]
    pub keyword: String,
    #[serde(default)]
    pub type_label: Option<String>,
    #[serde(default)]
    pub modified_days: Option<u32>,
    #[serde(default)]
    pub min_size: Option<u64>,
    #[serde(default)]
    pub max_size: Option<u64>,
}

/// BL1985: one destination folder of a Group plan and the files going to it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanGroup {
    pub target: PathBuf,
    pub sources: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Overwrite {
    Replace,
    KeepBoth,
    Skip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Read,
    Write,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequiredRight {
    pub path: PathBuf,
    pub access: Access,
}

/// What the agent proposes: kind, sources, target folder, overwrite policy, the rights the steps need, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationPlan {
    /// Assigned by the service.
    #[serde(default)]
    pub id: String,
    pub kind: Kind,
    pub sources: Vec<PathBuf>,
    /// The destination folder; none for a delete.
    #[serde(default)]
    pub target: Option<PathBuf>,
    pub overwrite: Overwrite,
    #[serde(default)]
    pub required_rights: Vec<RequiredRight>,
    pub explanation: String,
    #[serde(default)]
    pub query: Option<SearchSpec>,
    #[serde(default)]
    pub groups: Vec<PlanGroup>,
}

impl OperationPlan {
    /// A plan that parses must also be complete.
    pub fn check_shape(&self) -> Result<(), String> {
        match self.kind {
            Kind::Find => return if self.query.is_some() { Ok(()) } else { Err("a search names nothing to look for".into()) },
            Kind::Group => return if !self.groups.is_empty() && self.groups.iter().all(|g| !g.sources.is_empty()) { Ok(()) } else { Err("a grouping names no folders".into()) },
            _ => {}
        }
        if self.sources.is_empty() {
            return Err("the plan names no files".into());
        }
        match (self.kind, &self.target) {
            (Kind::Delete, Some(_)) => Err("a delete has no target".into()),
            (Kind::Move | Kind::Copy, None) => Err("a move or copy needs a target folder".into()),
            _ => Ok(()),
        }
    }

    /// The hash an approval is bound to: what is done to which files, where, under which overwrite policy. The id and the
    /// wording do not change what happens, so they are not part of it.
    pub fn hash(&self) -> String {
        let mut h = Sha256::new();
        h.update(format!("{:?}\n{:?}\n", self.kind, self.overwrite));
        for s in &self.sources {
            h.update(s.as_os_str().as_encoded_bytes());
            h.update([0]);
        }
        h.update(b"\ntarget\n");
        if let Some(t) = &self.target {
            h.update(t.as_os_str().as_encoded_bytes());
        }
        for g in &self.groups {
            h.update(b"\ngroup\n");
            h.update(g.target.as_os_str().as_encoded_bytes());
            for s in &g.sources {
                h.update([0]);
                h.update(s.as_os_str().as_encoded_bytes());
            }
        }
        if let Some(q) = &self.query {
            h.update(format!("\nquery {q:?}").as_bytes());
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// A piece of a file the person approved sending with the request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub path: PathBuf,
    pub text: String,
}

/// What Files tells the service about the request.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Context {
    pub location: PathBuf,
    pub selection: Vec<PathBuf>,
    #[serde(default)]
    pub snippets: Vec<Snippet>,
}

/// The data-boundary line shown before the first send: which files and how many bytes leave the process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disclosure {
    pub files: Vec<(String, usize)>,
    pub bytes: usize,
}

impl Disclosure {
    pub fn of(snippets: &[Snippet]) -> Disclosure {
        let files: Vec<(String, usize)> = snippets
            .iter()
            .map(|s| (s.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| s.path.display().to_string()), s.text.len()))
            .collect();
        Disclosure { bytes: files.iter().map(|f| f.1).sum(), files }
    }

    pub fn text(&self) -> String {
        if self.files.is_empty() {
            return "No file content will be sent: only your request and the names of the selected files.".into();
        }
        let list = self.files.iter().map(|(n, b)| format!("{n} ({b} bytes)")).collect::<Vec<_>>().join(", ");
        format!("{} file{} and {} bytes of text will be sent: {list}.", self.files.len(), if self.files.len() == 1 { "" } else { "s" }, self.bytes)
    }
}

// ---- the planner behind the service ------------------------------------------------------------------------------------

/// Everything a backend is given: the request, where the person is, what is selected, and only the approved snippets.
#[derive(Clone, Debug)]
pub struct BackendInput {
    pub request: String,
    pub location: PathBuf,
    pub selection: Vec<PathBuf>,
    pub snippets: Vec<Snippet>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackendError {
    pub name: String,
    pub message: String,
}

impl BackendError {
    pub fn new(name: &str, message: &str) -> Self {
        Self { name: name.into(), message: message.into() }
    }
}

pub trait Backend: Send + Sync {
    /// The plan as JSON text (the service checks that it parses).
    fn propose(&self, input: &BackendInput) -> Result<String, BackendError>;
    fn cancel(&self, id: &str);
}

// ---- Settings: is Ask Sankasi on -----------------------------------------------------------------------------------------

pub trait Settings: Send + Sync {
    fn enabled(&self) -> bool;
    /// Settings told the service the switch moved (it has already saved the key; this keeps the service in step).
    fn set_enabled(&self, on: bool) -> Result<(), String>;
}

/// The switch lives in Settings > Privacy & Security: the key `ask_sankasi_enabled` (a boolean) in
/// `~/.config/sankasi/desktop.json`. Off until the person turns it on. The service reads it on every request, so a toggle
/// in Settings takes effect at once even if the service never hears about it; `SetEnabled` writes the same key.
#[derive(Default)]
pub struct FileSettings {
    pub path: Option<PathBuf>,
}

pub const SETTING_KEY: &str = "ask_sankasi_enabled";

/// The key's name before the assistant was renamed (desktop.json files the compositor has not migrated yet).
pub fn legacy_key(key: &str) -> &'static str {
    sankasi_env::legacy::ASSISTANT_SETTING_KEYS.iter().find(|(_, new)| *new == key).map(|(old, _)| *old).unwrap_or("")
}

fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))).unwrap_or_else(|| PathBuf::from("/nonexistent")).join("sankasi")
}

pub fn config_path() -> PathBuf {
    config_dir().join("desktop.json")
}

impl FileSettings {
    fn file(&self) -> PathBuf {
        self.path.clone().unwrap_or_else(config_path)
    }

    fn legacy(&self) -> PathBuf {
        self.file().with_file_name(sankasi_env::legacy::ASSISTANT_FIRST_FILE)
    }

    fn read(&self) -> serde_json::Map<String, serde_json::Value> {
        std::fs::read_to_string(self.file()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
    }

    /// Write the key, keeping every other setting in the file, and replace the file in one step.
    pub fn write_enabled(&self, on: bool) -> std::io::Result<()> {
        let f = self.file();
        if let Some(d) = f.parent() {
            std::fs::create_dir_all(d)?;
        }
        let mut obj = self.read();
        obj.insert(SETTING_KEY.into(), serde_json::Value::Bool(on));
        obj.remove(legacy_key(SETTING_KEY));
        let tmp = f.with_extension("json.assistant-tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(&serde_json::Value::Object(obj)).unwrap_or_default())?;
        std::fs::rename(tmp, f)
    }

    /// The first ask-sankasi.json this service wrote (before Settings had the switch) is read once into desktop.json and removed.
    fn migrate_legacy(&self) {
        let legacy = self.legacy();
        if let Ok(text) = std::fs::read_to_string(&legacy) {
            if !self.read().contains_key(SETTING_KEY) {
                let on = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| v.get("enabled").and_then(|e| e.as_bool())).unwrap_or(false);
                let _ = self.write_enabled(on);
            }
            let _ = std::fs::remove_file(legacy);
        }
    }
}

impl Settings for FileSettings {
    fn enabled(&self) -> bool {
        self.migrate_legacy();
        let o = self.read();
        o.get(SETTING_KEY).or_else(|| o.get(legacy_key(SETTING_KEY))).and_then(|v| v.as_bool()).unwrap_or(false)
    }
    fn set_enabled(&self, on: bool) -> Result<(), String> {
        self.write_enabled(on).map_err(|e| e.to_string())
    }
}

/// Whether Ask Sankasi is on in this user's Settings (what the Files command checks before it asks anything).
pub fn enabled() -> bool {
    FileSettings::default().enabled()
}

// ---- scope validation (BL1982) -----------------------------------------------------------------------------------------

/// System locations no plan may touch.
pub const PROTECTED: [&str; 12] = ["/etc", "/usr", "/boot", "/bin", "/sbin", "/lib", "/lib64", "/sys", "/proc", "/dev", "/root", "/run/systemd"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScopeError {
    NotAbsolute(PathBuf),
    Protected(PathBuf),
    Outside(PathBuf),
    NotPermitted(PathBuf, &'static str),
}

impl ScopeError {
    pub fn name(&self) -> &'static str {
        match self {
            ScopeError::NotAbsolute(_) => "PathNotAbsolute",
            ScopeError::Protected(_) => "ProtectedPath",
            ScopeError::Outside(_) => "OutsideScope",
            ScopeError::NotPermitted(..) => "NotPermitted",
        }
    }
    pub fn message(&self) -> String {
        match self {
            ScopeError::NotAbsolute(p) => format!("{} is not a plain absolute path", p.display()),
            ScopeError::Protected(p) => format!("{} is a protected system path", p.display()),
            ScopeError::Outside(p) => format!("{} is outside the folders this user may read and write", p.display()),
            ScopeError::NotPermitted(p, what) => format!("this user cannot {what} {}", p.display()),
        }
    }
}

/// The places a plan may name: the requesting user's own folders.
#[derive(Clone, Debug)]
pub struct Scope {
    pub roots: Vec<PathBuf>,
}

impl Scope {
    pub fn new(roots: Vec<PathBuf>) -> Scope {
        Scope { roots }
    }

    /// The user's home, /tmp, and removable media mounted for the user.
    pub fn for_current_user() -> Scope {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/nonexistent"));
        let user = std::env::var("USER").unwrap_or_default();
        let mut roots = vec![home, PathBuf::from("/tmp")];
        if !user.is_empty() {
            roots.push(PathBuf::from("/run/media").join(&user));
            roots.push(PathBuf::from("/media").join(&user));
        }
        Scope { roots }
    }

    /// The path with links followed as far as it exists, so a link cannot lead out of scope.
    fn resolve(p: &Path) -> PathBuf {
        let mut tail = Vec::new();
        let mut cur = p.to_path_buf();
        loop {
            if let Ok(real) = std::fs::canonicalize(&cur) {
                return tail.iter().rev().fold(real, |acc, c: &std::ffi::OsString| acc.join(c));
            }
            match (cur.file_name().map(|n| n.to_os_string()), cur.parent().map(Path::to_path_buf)) {
                (Some(n), Some(parent)) => {
                    tail.push(n);
                    cur = parent;
                }
                _ => return p.to_path_buf(),
            }
        }
    }

    fn access(path: &Path, mode: i32) -> bool {
        use std::os::unix::ffi::OsStrExt;
        // the nearest folder that exists decides whether something can be created there
        let mut p = path;
        while !p.exists() {
            match p.parent() {
                Some(up) => p = up,
                None => return false,
            }
        }
        std::ffi::CString::new(p.as_os_str().as_bytes()).map(|c| unsafe { libc::access(c.as_ptr(), mode) } == 0).unwrap_or(false)
    }

    fn check_path(&self, p: &Path) -> Result<PathBuf, ScopeError> {
        if !p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
            return Err(ScopeError::NotAbsolute(p.to_path_buf()));
        }
        let real = Self::resolve(p);
        for bad in PROTECTED {
            if p.starts_with(bad) || real.starts_with(bad) {
                return Err(ScopeError::Protected(p.to_path_buf()));
            }
        }
        if !self.roots.iter().any(|r| real.starts_with(Self::resolve(r))) {
            return Err(ScopeError::Outside(p.to_path_buf()));
        }
        Ok(real)
    }

    /// Every path of the plan must be absolute, outside the protected places, inside this user's folders, readable where it
    /// is read and writable where it is written.
    pub fn check(&self, plan: &OperationPlan) -> Result<(), ScopeError> {
        for s in &plan.sources {
            self.check_path(s)?;
        }
        if let Some(t) = &plan.target {
            self.check_path(t)?;
        }
        for r in &plan.required_rights {
            self.check_path(&r.path)?;
        }
        for g in &plan.groups {
            self.check_path(&g.target)?;
            for s in &g.sources {
                self.check_path(s)?;
            }
        }
        if plan.kind == Kind::Find {
            return Ok(());
        }
        for s in &plan.sources {
            if !Self::access(s, libc::R_OK) {
                return Err(ScopeError::NotPermitted(s.clone(), "read"));
            }
            if matches!(plan.kind, Kind::Move | Kind::Delete | Kind::Group) {
                let parent = s.parent().unwrap_or(Path::new("/"));
                if !Self::access(parent, libc::W_OK) {
                    return Err(ScopeError::NotPermitted(parent.to_path_buf(), "change"));
                }
            }
        }
        if let Some(t) = &plan.target {
            if !Self::access(t, libc::W_OK) {
                return Err(ScopeError::NotPermitted(t.clone(), "write to"));
            }
        }
        Ok(())
    }
}

// ---- the D-Bus service -------------------------------------------------------------------------------------------------

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.sankasi.Assistant1.Error")]
pub enum AssistantError {
    #[zbus(error)]
    ZBus(zbus::Error),
    /// Ask Sankasi is switched off in Settings.
    Disabled(String),
    /// The request or its context did not parse.
    BadRequest(String),
    /// More snippet text than one request may carry.
    TooMuchData(String),
    /// The backend failed.
    BackendFailed(String),
    /// BL1985: the planner cannot map this request to a plan.
    NoPlan(String),
    /// BL1989: a backend ran out of time, memory or reply room, or answered with something that is not a plan.
    BackendLimit(String),
    /// The backend's reply is not an OperationPlan.
    InvalidPlan(String),
    PathNotAbsolute(String),
    ProtectedPath(String),
    OutsideScope(String),
    NotPermitted(String),
}

pub struct Service {
    backend: Arc<dyn Backend>,
    settings: Arc<dyn Settings>,
    scope: Scope,
    next: Mutex<u64>,
    live: Mutex<HashSet<String>>,
}

impl Service {
    pub fn new(backend: Arc<dyn Backend>, settings: Arc<dyn Settings>, scope: Scope) -> Service {
        Service { backend, settings, scope, next: Mutex::new(1), live: Mutex::new(HashSet::new()) }
    }

    /// The whole of Propose, without the bus.
    pub fn propose_plan(&self, request: &str, context_json: &str) -> Result<OperationPlan, AssistantError> {
        if !self.settings.enabled() {
            return Err(AssistantError::Disabled("Ask Sankasi is turned off. Turn it on in Settings to use it.".into()));
        }
        let ctx: Context = serde_json::from_str(context_json).map_err(|e| AssistantError::BadRequest(format!("the request context is not valid: {e}")))?;
        let bytes: usize = ctx.snippets.iter().map(|s| s.text.len()).sum();
        if bytes > MAX_SNIPPET_BYTES {
            return Err(AssistantError::TooMuchData(format!("{bytes} bytes of text is more than one request may carry ({MAX_SNIPPET_BYTES})")));
        }
        let input = BackendInput { request: request.to_string(), location: ctx.location, selection: ctx.selection, snippets: ctx.snippets };
        let raw = self.backend.propose(&input).map_err(|e| match e.name.as_str() {
            "Disabled" => AssistantError::Disabled(e.message),
            "NoPlan" => AssistantError::NoPlan(e.message),
            "InvalidReply" => AssistantError::InvalidPlan(e.message),
            "Timeout" | "OutOfMemory" | "ReplyTooLarge" | "BackendCrashed" => AssistantError::BackendLimit(format!("{}: {}", e.name, e.message)),
            _ => AssistantError::BackendFailed(format!("{}: {}", e.name, e.message)),
        })?;
        let mut plan: OperationPlan = serde_json::from_str(&raw).map_err(|e| AssistantError::InvalidPlan(format!("the planner's reply is not an operation plan: {e}")))?;
        plan.check_shape().map_err(|e| AssistantError::InvalidPlan(format!("the planner's plan is incomplete: {e}")))?;
        self.scope.check(&plan).map_err(|e| {
            let m = e.message();
            match e {
                ScopeError::NotAbsolute(_) => AssistantError::PathNotAbsolute(m),
                ScopeError::Protected(_) => AssistantError::ProtectedPath(m),
                ScopeError::Outside(_) => AssistantError::OutsideScope(m),
                ScopeError::NotPermitted(..) => AssistantError::NotPermitted(m),
            }
        })?;
        let mut n = self.next.lock().unwrap();
        plan.id = format!("plan-{}", *n);
        *n += 1;
        self.live.lock().unwrap().insert(plan.id.clone());
        Ok(plan)
    }

    pub fn cancel_plan(&self, id: &str) -> bool {
        let known = self.live.lock().unwrap().remove(id);
        self.backend.cancel(id);
        known
    }
}

#[zbus::interface(name = "org.sankasi.Assistant1")]
impl Service {
    /// Propose(request, context) -> plan. `context` and the returned plan are JSON.
    fn propose(&self, request: String, context: String) -> Result<String, AssistantError> {
        let plan = self.propose_plan(&request, &context)?;
        serde_json::to_string(&plan).map_err(|e| AssistantError::InvalidPlan(e.to_string()))
    }

    /// Cancel(id): the plan is dropped (the backend is told).
    fn cancel(&self, id: String) -> bool {
        self.cancel_plan(&id)
    }

    /// SetEnabled(on): Settings > Privacy & Security moved the Ask Sankasi switch.
    fn set_enabled(&self, on: bool) -> Result<(), AssistantError> {
        self.settings.set_enabled(on).map_err(AssistantError::BackendFailed)
    }
}

// ---- the client (Files uses this) ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientError {
    /// Nobody owns org.sankasi.Assistant1 on the bus.
    Unavailable,
    /// The service answered with a named error.
    Service { name: String, message: String },
    /// The bus or the service failed in another way (a crash mid-call, for one).
    Transport(String),
}

pub struct Client {
    conn: zbus::blocking::Connection,
}

impl Client {
    /// The user's session bus, or `address` (tests use a private bus).
    pub fn connect(address: Option<&str>) -> Result<Client, ClientError> {
        let conn = match address {
            Some(a) => zbus::blocking::connection::Builder::address(a).and_then(|b| b.build()),
            None => zbus::blocking::Connection::session(),
        }
        .map_err(|e| ClientError::Transport(e.to_string()))?;
        Ok(Client { conn })
    }

    fn call(&self, method: &str, body: &(impl serde::Serialize + zbus::zvariant::DynamicType)) -> Result<zbus::Message, ClientError> {
        self.conn.call_method(Some(BUS_NAME), OBJECT_PATH, Some(BUS_NAME), method, body).map_err(|e| match e {
            zbus::Error::MethodError(name, msg, _) => {
                let n = name.to_string();
                if n == "org.freedesktop.DBus.Error.ServiceUnknown" || n == "org.freedesktop.DBus.Error.NameHasNoOwner" {
                    ClientError::Unavailable
                } else if let Some(short) = n.strip_prefix("org.sankasi.Assistant1.Error.") {
                    ClientError::Service { name: short.to_string(), message: msg.unwrap_or_default() }
                } else {
                    ClientError::Transport(format!("{n}: {}", msg.unwrap_or_default()))
                }
            }
            other => ClientError::Transport(other.to_string()),
        })
    }

    pub fn propose(&self, request: &str, ctx: &Context) -> Result<OperationPlan, ClientError> {
        let json = serde_json::to_string(ctx).map_err(|e| ClientError::Transport(e.to_string()))?;
        let reply = self.call("Propose", &(request, json))?;
        let text: String = reply.body().deserialize().map_err(|e| ClientError::Transport(e.to_string()))?;
        serde_json::from_str(&text).map_err(|e| ClientError::Transport(format!("the service sent a plan that does not parse: {e}")))
    }

    pub fn cancel(&self, id: &str) -> Result<(), ClientError> {
        self.call("Cancel", &(id,)).map(|_| ())
    }

    pub fn set_enabled(&self, on: bool) -> Result<(), ClientError> {
        self.call("SetEnabled", &(on,)).map(|_| ())
    }
}
