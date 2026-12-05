//! BL1986, BL1987, BL1988, BL1989, BL2041: pluggable planner backends. A backend is a program described by a manifest in
//! `/usr/lib/sankasi/assistant/backends.d`; the service starts it per request, writes one JSON request to its stdin and reads one
//! JSON reply (an [`OperationPlan`]) from its stdout. The built-in rule planner is the default. A backend runs with no network
//! (an empty network namespace) unless the person allowed network backends in Settings and its manifest declares it; it stops
//! within a second of the Ask Sankasi switch turning off; it has a time, memory, reply and process limit; and every run is
//! audited without the request text or any file snippet.

use crate::{Backend, BackendError, BackendInput, OperationPlan, Settings};
use serde::Deserialize;
use std::io::{Read, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const PROTOCOL: u32 = 1;
pub const DEFAULT_DIR: &str = "/usr/lib/sankasi/assistant/backends.d";
pub const DEFAULT_BACKEND: &str = "rule";
pub const KEY_BACKEND: &str = "ask_sankasi_backend";
pub const KEY_ALLOW_NETWORK: &str = "ask_sankasi_allow_network";

// ---- manifests (BL1986) -------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub name: String,
    pub executable: PathBuf,
    pub protocol: u32,
    /// The backend asks for the network (granted only when Settings allows network backends).
    pub network: bool,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestError {
    Unreadable(String),
    Invalid(String),
    UnknownProtocol(u32),
    MissingExecutable(PathBuf),
}

impl ManifestError {
    pub fn name(&self) -> &'static str {
        match self {
            ManifestError::Unreadable(_) => "ManifestUnreadable",
            ManifestError::Invalid(_) => "ManifestInvalid",
            ManifestError::UnknownProtocol(_) => "UnknownProtocol",
            ManifestError::MissingExecutable(_) => "MissingExecutable",
        }
    }
    pub fn message(&self) -> String {
        match self {
            ManifestError::Unreadable(e) => format!("the manifest cannot be read: {e}"),
            ManifestError::Invalid(e) => format!("the manifest is not valid: {e}"),
            ManifestError::UnknownProtocol(v) => format!("the backend speaks protocol {v}; this service speaks {PROTOCOL}"),
            ManifestError::MissingExecutable(p) => format!("the backend's executable {} is not there", p.display()),
        }
    }
}

#[derive(Deserialize)]
struct RawManifest {
    name: String,
    executable: String,
    protocol: u32,
    #[serde(default)]
    network: bool,
    #[serde(default)]
    description: String,
}

pub fn parse_manifest(file: &Path) -> Result<Manifest, ManifestError> {
    let text = std::fs::read_to_string(file).map_err(|e| ManifestError::Unreadable(e.to_string()))?;
    let raw: RawManifest = serde_json::from_str(&text).map_err(|e| ManifestError::Invalid(e.to_string()))?;
    if raw.name.is_empty() || raw.name == DEFAULT_BACKEND {
        return Err(ManifestError::Invalid("the name is empty or taken by the built-in planner".into()));
    }
    if raw.protocol != PROTOCOL {
        return Err(ManifestError::UnknownProtocol(raw.protocol));
    }
    let exe = PathBuf::from(&raw.executable);
    let exe = if exe.is_absolute() { exe } else { file.parent().unwrap_or(Path::new("/")).join(exe) };
    if !exe.is_file() {
        return Err(ManifestError::MissingExecutable(exe));
    }
    Ok(Manifest { name: raw.name, executable: exe, protocol: raw.protocol, network: raw.network, description: raw.description })
}

/// Every manifest in `dir` that loads, and the ones that do not with the named reason (they never stop the others).
pub fn discover(dir: &Path) -> (Vec<Manifest>, Vec<(PathBuf, ManifestError)>) {
    let mut ok = Vec::new();
    let mut bad = Vec::new();
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "json")).collect()).unwrap_or_default();
    files.sort();
    for f in files {
        match parse_manifest(&f) {
            Ok(m) if ok.iter().any(|o: &Manifest| o.name == m.name) => bad.push((f, ManifestError::Invalid(format!("another backend is already called {}", m.name)))),
            Ok(m) => ok.push(m),
            Err(e) => bad.push((f, e)),
        }
    }
    (ok, bad)
}

// ---- the clock ------------------------------------------------------------------------------------------------------------

pub trait Clock: Send + Sync {
    fn now_ms(&self) -> u64;
    fn sleep_ms(&self, ms: u64);
}

pub struct RealClock {
    start: std::time::Instant,
}

impl Default for RealClock {
    fn default() -> Self { RealClock { start: std::time::Instant::now() } }
}

impl Clock for RealClock {
    fn now_ms(&self) -> u64 { self.start.elapsed().as_millis() as u64 }
    fn sleep_ms(&self, ms: u64) { std::thread::sleep(std::time::Duration::from_millis(ms)) }
}

/// A clock a test moves: sleeping advances it (and yields briefly so the backend process can run).
#[derive(Default)]
pub struct ManualClock(AtomicU64);

impl ManualClock {
    pub fn advance(&self, ms: u64) { self.0.fetch_add(ms, Ordering::SeqCst); }
}

impl Clock for ManualClock {
    fn now_ms(&self) -> u64 { self.0.load(Ordering::SeqCst) }
    fn sleep_ms(&self, ms: u64) {
        self.advance(ms);
        std::thread::sleep(std::time::Duration::from_micros(150));
    }
}

// ---- running a backend (BL1987, BL1988, BL1989, BL2041) -------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub timeout_ms: u64,
    pub memory_bytes: u64,
    pub reply_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { timeout_ms: 10_000, memory_bytes: 256 * 1024 * 1024, reply_bytes: 1024 * 1024 }
    }
}

pub struct ProcessBackend {
    pub manifest: Manifest,
    pub settings: Arc<dyn Settings>,
    /// Whether the person allowed network backends (read at every call).
    pub allow_network: Arc<dyn Fn() -> bool + Send + Sync>,
    pub clock: Arc<dyn Clock>,
    pub limits: Limits,
    /// Where each run is audited.
    pub audit: Option<PathBuf>,
    next: AtomicU64,
    spawned: AtomicU64,
    pid: Mutex<Option<i32>>,
}

impl ProcessBackend {
    pub fn new(manifest: Manifest, settings: Arc<dyn Settings>, allow_network: Arc<dyn Fn() -> bool + Send + Sync>) -> ProcessBackend {
        ProcessBackend { manifest, settings, allow_network, clock: Arc::new(RealClock::default()), limits: Limits::default(), audit: Some(audit_path()), next: AtomicU64::new(1), spawned: AtomicU64::new(0), pid: Mutex::new(None) }
    }

    /// How many backend processes this object has started.
    pub fn spawn_count(&self) -> u64 { self.spawned.load(Ordering::SeqCst) }
    /// The pid of the most recent run.
    pub fn last_pid(&self) -> Option<i32> { *self.pid.lock().unwrap() }

    fn kill_group(pid: i32) {
        unsafe { libc::killpg(pid, libc::SIGKILL) };
        unsafe { libc::kill(pid, libc::SIGKILL) };
    }

    fn record(&self, id: &str, duration_ms: u64, status: &str, reply_bytes: usize) {
        let Some(path) = &self.audit else { return };
        let line = serde_json::json!({"time": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0), "backend": self.manifest.name, "request_id": id, "duration_ms": duration_ms, "exit_status": status, "reply_bytes": reply_bytes});
        if let Some(d) = path.parent() { let _ = std::fs::create_dir_all(d); }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{line}");
        }
    }
}

/// `~/.local/state/sankasi/assistant-backend-audit.jsonl`
pub fn audit_path() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state"))).unwrap_or_else(|| PathBuf::from("/tmp")).join("sankasi/assistant-backend-audit.jsonl")
}

fn describe_status(s: std::process::ExitStatus) -> String {
    match (s.code(), s.signal()) {
        (Some(c), _) => format!("exit {c}"),
        (None, Some(sig)) => format!("signal {sig}"),
        _ => "unknown".into(),
    }
}

impl Backend for ProcessBackend {
    fn propose(&self, input: &BackendInput) -> Result<String, BackendError> {
        let name = self.manifest.name.clone();
        let id = format!("req-{}", self.next.fetch_add(1, Ordering::SeqCst));
        if !self.settings.enabled() {
            return Err(BackendError::new("Disabled", "Ask Sankasi is turned off. Turn it on in Settings to use it."));
        }
        // the manifest asks; only the person's setting grants
        let network = self.manifest.network && (self.allow_network)();
        let mut cmd = Command::new(&self.manifest.executable);
        cmd.env_clear().env("PATH", "/usr/bin:/bin").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mem = self.limits.memory_bytes;
        unsafe {
            cmd.pre_exec(move || {
                libc::setpgid(0, 0);
                if !network && libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNET) != 0 {
                    // no empty network namespace to run in: refuse to run at all rather than run with a network
                    return Err(std::io::Error::last_os_error());
                }
                let lim = |res, v: u64| { let r = libc::rlimit { rlim_cur: v, rlim_max: v }; libc::setrlimit(res, &r); };
                lim(libc::RLIMIT_AS, mem);
                lim(libc::RLIMIT_NPROC, 1);
                lim(libc::RLIMIT_CORE, 0);
                Ok(())
            });
        }
        let start = self.clock.now_ms();
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                self.record(&id, 0, "not started", 0);
                return Err(BackendError::new("SandboxUnavailable", &format!("{name} was not started: {e}")));
            }
        };
        self.spawned.fetch_add(1, Ordering::SeqCst);
        let pid = child.id() as i32;
        *self.pid.lock().unwrap() = Some(pid);
        // the request: no more than the service was given (the request, location, selection and approved snippets)
        let request = serde_json::json!({
            "protocol": PROTOCOL, "request_id": id, "request": input.request, "location": input.location, "selection": input.selection,
            "snippets": input.snippets.iter().map(|s| serde_json::json!({"path": s.path, "text": s.text})).collect::<Vec<_>>(),
        });
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(request.to_string().as_bytes());
        }
        let out = Arc::new(Mutex::new(Vec::<u8>::new()));
        let err = Arc::new(Mutex::new(Vec::<u8>::new()));
        let cap = self.limits.reply_bytes;
        let readers: Vec<_> = [(child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>), out.clone(), cap + 1), (child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>), err.clone(), 8192)]
            .into_iter()
            .filter_map(|(r, buf, max)| r.map(|mut r| std::thread::spawn(move || {
                let mut chunk = [0u8; 8192];
                loop {
                    match r.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let mut b = buf.lock().unwrap();
                            if b.len() < max { let room = max - b.len(); b.extend_from_slice(&chunk[..n.min(room)]); }
                        }
                    }
                }
            })))
            .collect();
        let finish = |clock: &Arc<dyn Clock>| clock.now_ms().saturating_sub(start);
        let mut verdict: Option<(&str, String)> = None;
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break Some(s),
                Ok(None) => {}
                Err(e) => { verdict = Some(("BackendFailed", e.to_string())); break None; }
            }
            // the off switch is read at every turn of the loop: the backend does not outlive it
            if !self.settings.enabled() {
                verdict = Some(("Disabled", "Ask Sankasi was turned off.".into()));
                break None;
            }
            if self.clock.now_ms().saturating_sub(start) >= self.limits.timeout_ms {
                verdict = Some(("Timeout", format!("{name} did not answer within {} seconds", self.limits.timeout_ms / 1000)));
                break None;
            }
            if out.lock().unwrap().len() > cap {
                verdict = Some(("ReplyTooLarge", format!("{name}'s reply is larger than {} bytes", cap)));
                break None;
            }
            self.clock.sleep_ms(10);
        };
        if status.is_none() {
            Self::kill_group(pid);
        }
        let status = status.or_else(|| child.wait().ok());
        for r in readers { let _ = r.join(); }
        let reply = out.lock().unwrap().clone();
        let stderr = String::from_utf8_lossy(&err.lock().unwrap()).into_owned();
        let status_text = status.map(describe_status).unwrap_or_else(|| "unknown".into());
        let label = match &verdict { Some((n, _)) => format!("{} ({})", n.to_lowercase(), status_text), None => status_text.clone() };
        self.record(&id, finish(&self.clock), &label, reply.len().min(cap + 1));
        if let Some((n, m)) = verdict {
            return Err(BackendError::new(n, &m));
        }
        if reply.len() > cap {
            return Err(BackendError::new("ReplyTooLarge", &format!("{name}'s reply is larger than {cap} bytes")));
        }
        let ok = status.map(|s| s.success()).unwrap_or(false);
        if !ok {
            let low = stderr.to_lowercase();
            let (n, m) = if low.contains("memoryerror") || low.contains("cannot allocate memory") || low.contains("out of memory") {
                ("OutOfMemory", format!("{name} used more than {} MB of memory", self.limits.memory_bytes / (1024 * 1024)))
            } else if !network && (low.contains("network") || low.contains("unreachable") || low.contains("connection refused") || low.contains("connect failed")) {
                ("NetworkDenied", format!("{name} needs the network, which it does not have: {}", stderr.lines().next().unwrap_or("").trim()))
            } else if status.and_then(|s| s.signal()).is_some() {
                ("BackendCrashed", format!("{name} was stopped by the system ({status_text})"))
            } else {
                ("BackendFailed", format!("{name} failed ({status_text}): {}", stderr.lines().next().unwrap_or("").trim()))
            };
            return Err(BackendError::new(n, &m));
        }
        let text = String::from_utf8_lossy(&reply).into_owned();
        serde_json::from_str::<OperationPlan>(&text).map_err(|e| BackendError::new("InvalidReply", &format!("{name}'s reply is not an operation plan: {e}")))?;
        Ok(text)
    }

    fn cancel(&self, _id: &str) {
        if let Some(pid) = *self.pid.lock().unwrap() {
            // a finished run's pid may be reused: only kill a process still in our group
            if unsafe { libc::getpgid(pid) } == pid { Self::kill_group(pid); }
        }
    }
}

// ---- the choice (BL1990 persists it; the service applies it on each request) -------------------------------------------------

/// The settings file's keys the planner choice needs.
pub fn read_setting(file: &Path, key: &str) -> Option<serde_json::Value> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
    v.get(key).cloned()
}

pub fn chosen_backend(file: &Path) -> String {
    read_setting(file, KEY_BACKEND).or_else(|| read_setting(file, crate::legacy_key(KEY_BACKEND))).and_then(|v| v.as_str().map(String::from)).filter(|s| !s.is_empty()).unwrap_or_else(|| DEFAULT_BACKEND.to_string())
}

pub fn network_allowed(file: &Path) -> bool {
    read_setting(file, KEY_ALLOW_NETWORK).or_else(|| read_setting(file, crate::legacy_key(KEY_ALLOW_NETWORK))).and_then(|v| v.as_bool()).unwrap_or(false)
}

/// The backend behind the service: on every request it reads the person's choice and runs it (the built-in rule planner by
/// default). A network backend chosen while network backends are not allowed is refused by name.
pub struct SelectedBackend {
    pub dir: PathBuf,
    pub settings_file: PathBuf,
    pub settings: Arc<dyn Settings>,
    pub audit: Option<PathBuf>,
    pub clock: Arc<dyn Clock>,
    pub limits: Limits,
    current: Mutex<Option<Arc<ProcessBackend>>>,
}

impl SelectedBackend {
    pub fn new(dir: PathBuf, settings_file: PathBuf, settings: Arc<dyn Settings>) -> SelectedBackend {
        SelectedBackend { dir, settings_file, settings, audit: Some(audit_path()), clock: Arc::new(RealClock::default()), limits: Limits::default(), current: Mutex::new(None) }
    }
}

impl Backend for SelectedBackend {
    fn propose(&self, input: &BackendInput) -> Result<String, BackendError> {
        let chosen = chosen_backend(&self.settings_file);
        if chosen == DEFAULT_BACKEND {
            return crate::planner::RulePlanner::from_env().propose(input);
        }
        let (found, _) = discover(&self.dir);
        let Some(m) = found.into_iter().find(|m| m.name == chosen) else {
            return Err(BackendError::new("UnknownBackend", &format!("the chosen planner \"{chosen}\" is not installed")));
        };
        if m.network && !network_allowed(&self.settings_file) {
            return Err(BackendError::new("NetworkNotAllowed", &format!("{chosen} needs the network; turn on Allow network backends in Settings to use it")));
        }
        let file = self.settings_file.clone();
        let mut pb = ProcessBackend::new(m, self.settings.clone(), Arc::new(move || network_allowed(&file)));
        pb.audit = self.audit.clone();
        pb.clock = self.clock.clone();
        pb.limits = self.limits;
        let pb = Arc::new(pb);
        *self.current.lock().unwrap() = Some(pb.clone());
        pb.propose(input)
    }

    fn cancel(&self, id: &str) {
        if let Some(b) = self.current.lock().unwrap().clone() { b.cancel(id); }
    }
}
