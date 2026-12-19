//! The consent service and its socket. Two doors:
//!
//! - `/run/sankasi/permissions.sock` for platform code outside any sandbox: `check`, `take`, `ask`, `deny`, `revoke`,
//!   `gesture`, `list`, `verify`, and B10's `refused` and `denials`. It can ask, and it can say no, but it cannot say yes for the person; a peer in a sandbox
//!   is turned away at the door. The person a request is about is the peer's own uid, from the kernel.
//! - `/run/sankasi/consent-surface.sock` for the trusted surface alone: `next`, `answer` and B10's `told`. This is the only way a yes
//!   gets in. The socket is 0660 in the service's group (`sankasi-surface`, the unit's `Group=`), and the peer's
//!   effective group at connect must be that group. S14's program gets it by being setgid `sankasi-surface`: it connects
//!   with that group, then sets its effective group back before anything else runs, so nothing it starts inherits it.
//!
//! The service holds no capability (S9). Identity is peer credentials, a pidfd and world-readable /proc data (`peer.rs`);
//! a peer that cannot be classified is refused. /run/sankasi is root's (tmpfiles), so root needs no capability to bind.
use crate::consent::{
    Answer, Book, Ed25519Key, HowLong, InstalledApps, Query, State, Who, NOT_INSTALLED,
    NOT_IN_MANIFEST,
};
use crate::peer::{Class, Peer};
use crate::portal::Consent;
use crate::{parse, Access, Grant};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const SOCKET: &str = "/run/sankasi/permissions.sock";
pub const SURFACE_SOCKET: &str = "/run/sankasi/consent-surface.sock";
pub const STATE_DIR: &str = "/var/lib/sankasi/permissions";
const ASK_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_CONNS: usize = 512;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub struct Config {
    pub socket: PathBuf,
    pub surface_socket: PathBuf,
    pub state_dir: PathBuf,
    pub packages_dir: PathBuf,
    pub apps_dir: PathBuf,
    /// The group a surface must connect with. By default the service's own (the unit's `Group=`).
    pub surface_gid: u32,
}

impl Config {
    pub fn from_args() -> Result<Config, String> {
        let mut c = Config {
            socket: SOCKET.into(),
            surface_socket: SURFACE_SOCKET.into(),
            state_dir: STATE_DIR.into(),
            packages_dir: sankasi_env::var("SANKASI_PACKAGES_DIR")
                .unwrap_or_else(|_| "/var/lib/sankasi/packages".into())
                .into(),
            apps_dir: sankasi_env::var("SANKASI_APPS_DIR")
                .unwrap_or_else(|_| "/usr/share/sankasi/apps".into())
                .into(),
            // SAFETY: getegid has no failure mode and touches no memory
            surface_gid: unsafe { libc::getegid() },
        };
        let mut a = std::env::args().skip(1);
        while let Some(k) = a.next() {
            let mut v = || a.next().ok_or(format!("{k} needs a value"));
            match k.as_str() {
                "--socket" => c.socket = v()?.into(),
                "--surface-socket" => c.surface_socket = v()?.into(),
                "--state-dir" => c.state_dir = v()?.into(),
                "--packages-dir" => c.packages_dir = v()?.into(),
                "--apps-dir" => c.apps_dir = v()?.into(),
                "--surface-gid" => {
                    c.surface_gid = v()?
                        .parse()
                        .map_err(|_| "--surface-gid takes a number".to_string())?
                }
                _ => return Err(format!("unknown argument {k}")),
            }
        }
        Ok(c)
    }
}

/// BL1902: the last time each grant was used, so the capability list can show granted apart from used. One row per
/// (person, app, grant) holds the latest use; rows older than 30 days are dropped. Kept beside the decisions as plain
/// JSON lines: it is a usage log, not a decision, and nothing consults it to allow or refuse.
struct UsageLog {
    path: PathBuf,
    /// (user, signer, app_id, what, unix seconds)
    rows: Vec<(u32, String, String, String, u64)>,
}

const USAGE_DAYS: u64 = 30;

impl UsageLog {
    fn open(path: PathBuf, now: u64) -> UsageLog {
        let rows = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter_map(|v| {
                Some((v["user"].as_u64()? as u32, v["signer"].as_str()?.to_string(), v["app_id"].as_str()?.to_string(), v["what"].as_str()?.to_string(), v["at"].as_u64()?))
            })
            .filter(|r| now.saturating_sub(r.4) <= USAGE_DAYS * 86_400)
            .collect();
        UsageLog { path, rows }
    }

    fn note(&mut self, user: u32, who: &crate::consent::Who, what: &str, at: u64) {
        let cutoff = at.saturating_sub(USAGE_DAYS * 86_400);
        self.rows.retain(|r| r.4 >= cutoff);
        match self.rows.iter_mut().find(|r| r.0 == user && r.1 == who.signer && r.2 == who.app_id && r.3 == what) {
            Some(r) => r.4 = at,
            None => self.rows.push((user, who.signer.clone(), who.app_id.clone(), what.to_string(), at)),
        }
        let body: String = self
            .rows
            .iter()
            .map(|r| format!("{}\n", json!({"user": r.0, "signer": r.1, "app_id": r.2, "what": r.3, "at": r.4})))
            .collect();
        let tmp = self.path.with_extension("tmp");
        if std::fs::write(&tmp, body).is_ok() {
            let _ = std::fs::rename(&tmp, &self.path);
        }
    }

    fn of(&self, user: u32) -> Vec<Value> {
        self.rows.iter().filter(|r| r.0 == user).map(|r| json!({"signer": r.1, "app_id": r.2, "what": r.3, "at": r.4})).collect()
    }
}

struct Shared {
    book: Mutex<Book>,
    usage: Mutex<UsageLog>,
    changed: Condvar,
    surfaces: AtomicUsize,
    conns: AtomicUsize,
    surface_gid: u32,
    shown: Mutex<Shown>,
    /// BL2844: what the person took back in Settings, for the trusted surface to carry to the compositor (a capture that
    /// is running ends at once). Numbered, so a surface asks for what is newer than what it has.
    revoked: Mutex<Revocations>,
    /// BL2840-BL2844: the first-use prompts waiting on the trusted surface, by the book's pending id: the request each stands for
    /// and the model the surface draws.
    first_use: Mutex<std::collections::HashMap<u64, (crate::first_use::Request, Value)>>,
}

/// The last revocations, newest last.
#[derive(Default)]
pub struct Revocations {
    seq: u64,
    list: std::collections::VecDeque<(u64, u32, Who, &'static str)>,
}

impl Revocations {
    fn note(&mut self, user: u32, who: &Who, kind: &'static str) {
        self.seq += 1;
        self.list.push_back((self.seq, user, who.clone(), kind));
        while self.list.len() > 64 {
            self.list.pop_front();
        }
    }

    fn after(&self, seq: u64, mine: impl Fn(u32) -> bool) -> Vec<Value> {
        self.list
            .iter()
            .filter(|(n, u, _, _)| *n > seq && mine(*u))
            .map(|(n, _, w, k)| json!({"seq": n, "signer": w.signer, "app_id": w.app_id, "kind": k}))
            .collect()
    }
}

/// The kinds a revoke of `what` (None: everything of the app) takes back.
fn kinds_revoked(what: Option<&Grant>) -> Vec<&'static str> {
    crate::first_use::Kind::ALL
        .iter()
        .filter(|k| what.is_none_or(|g| g.object == k.object() || g.object.starts_with(&format!("{}.", k.object())) || k.object().starts_with(&format!("{}.", g.object))))
        .map(|k| k.object())
        .collect()
}

/// S1: the references the service gives a surface (a question's id and nonce, a refusal's record) belong to the
/// process they were shown to. Another surface process of the same group, which learns the numbers, cannot answer a
/// question or mark a refusal as told, and the references of a surface that exits are revoked.
pub struct Shown {
    handles: sankasi_caller_identity::Handles<()>,
    by_ref: std::collections::HashMap<(Ref, u64), u64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ref {
    Question,
    Refusal,
}

impl Default for Shown {
    fn default() -> Self {
        Self::new()
    }
}

impl Shown {
    pub fn new() -> Shown {
        Shown {
            handles: sankasi_caller_identity::Handles::new(),
            by_ref: Default::default(),
        }
    }

    fn tidy(&mut self) {
        self.handles.sweep();
        let h = &self.handles;
        self.by_ref.retain(|_, hid| h.contains(*hid));
    }

    /// May `caller` be shown this? Not when another live process was.
    pub fn may_see(
        &mut self,
        caller: &sankasi_caller_identity::CallerIdentity,
        r: Ref,
        id: u64,
    ) -> bool {
        self.tidy();
        self.by_ref
            .get(&(r, id))
            .is_none_or(|hid| self.handles.visible_to(caller, *hid))
    }

    /// It is shown to `caller`: from now on it is theirs alone.
    pub fn show(&mut self, caller: &sankasi_caller_identity::CallerIdentity, r: Ref, id: u64) {
        if self.may_see(caller, r, id) && !self.by_ref.contains_key(&(r, id)) {
            let hid = self.handles.issue(caller, ());
            self.by_ref.insert((r, id), hid);
        }
    }

    /// Is this `caller`'s to act on? A reference never shown, shown to another process, or whose process has gone: no.
    pub fn held(
        &mut self,
        caller: &sankasi_caller_identity::CallerIdentity,
        r: Ref,
        id: u64,
    ) -> bool {
        self.tidy();
        self.by_ref
            .get(&(r, id))
            .is_some_and(|hid| self.handles.get(caller, *hid).is_ok())
    }

    /// The surface process `caller` has finished with its door (closed it, or exited): what it was shown goes back
    /// to being unshown, so the next surface is given it at once, not when the kernel gets round to the exit.
    pub fn release(&mut self, caller: &sankasi_caller_identity::CallerIdentity) {
        self.handles.release(caller);
        self.tidy();
    }

    pub fn done(&mut self, r: Ref, id: u64) {
        if let Some(hid) = self.by_ref.remove(&(r, id)) {
            self.handles.revoke(hid);
        }
    }
}

/// Open the book and answer for ever.
pub fn run(c: Config) -> Result<(), String> {
    let (a, b) = bind(&c)?;
    let shared = open_shared(&c)?;
    if let Some(why) = shared.book.lock().unwrap().broken() {
        eprintln!("sankasi-permissions: the consent records are closed, every answer is no: {why}");
    }
    let s2 = shared.clone();
    std::thread::spawn(move || accept(b, s2, true));
    accept(a, shared, false);
    Ok(())
}

/// For tests: bind and serve in the background, with an already chosen config.
pub fn spawn(c: Config) -> Result<(), String> {
    let (a, b) = bind(&c)?;
    let shared = open_shared(&c)?;
    let s2 = shared.clone();
    std::thread::spawn(move || accept(b, s2, true));
    std::thread::spawn(move || accept(a, shared, false));
    Ok(())
}

/// The signer of apps that reach the desktop through the portal (Firefox, a meeting app): they have no signed manifest here, so the
/// portal door's first-use prompts know them by their app id alone, with a ceiling of the portal's own capabilities. The person is
/// still asked; nothing is granted without the prompt. Only the host door speaks for them.
pub const PORTAL_SIGNER: &str = "portal";

struct WithPortalApps<R: crate::consent::Registry>(R);

impl<R: crate::consent::Registry> crate::consent::Registry for WithPortalApps<R> {
    fn facts(&self, user: u32, who: &Who) -> Option<crate::consent::AppFacts> {
        if who.signer == PORTAL_SIGNER {
            let last = who.app_id.rsplit('.').next().unwrap_or(&who.app_id);
            let mut name = last.to_string();
            if let Some(c) = name.get(0..1) {
                name = c.to_uppercase() + &name[1..];
            }
            let ceiling = ["screen.read", "camera.read", "microphone.read", "location.read"]
                .iter()
                .filter_map(|p| crate::parse(p).ok())
                .collect();
            return Some(crate::consent::AppFacts { name, publisher: "the desktop portal".into(), ceiling });
        }
        // The core desktop applications are installed from the OS .deb, not from the
        // signed app registry used for third-party packages.  Keep their identity
        // explicit and small: callers still need the platform signer and the normal
        // consent book decides whether access is allowed.  This prevents the shipped
        // Camera app from being treated as an untrusted, uninstalled caller merely
        // because its package has no META-INF/signature.json record.
        if who.signer == crate::consent::PLATFORM_SIGNER && who.app_id == "sankasi-camera" {
            let ceiling = ["camera.read", "microphone.read"]
                .iter()
                .filter_map(|p| crate::parse(p).ok())
                .collect();
            return Some(crate::consent::AppFacts {
                name: "Camera".into(),
                publisher: "Sankasi OS".into(),
                ceiling,
            });
        }
        self.0.facts(user, who)
    }
    fn installed(&self, user: u32) -> Vec<(Who, crate::consent::AppFacts)> {
        self.0.installed(user)
    }
}

fn open_shared(c: &Config) -> Result<Arc<Shared>, String> {
    std::fs::create_dir_all(&c.state_dir).map_err(|e| format!("{}: {e}", c.state_dir.display()))?;
    std::fs::set_permissions(&c.state_dir, std::fs::Permissions::from_mode(0o700))
        .map_err(|e| e.to_string())?;
    let key = Ed25519Key::load_or_create(&c.state_dir.join("decision.key"))?;
    let reg = WithPortalApps(InstalledApps {
        packages_dir: c.packages_dir.clone(),
        apps_dir: c.apps_dir.clone(),
    });
    let book = Book::open(
        c.state_dir.join("decisions.log"),
        Box::new(key),
        Box::new(reg),
    );
    Ok(Arc::new(Shared {
        book: Mutex::new(book),
        usage: Mutex::new(UsageLog::open(c.state_dir.join("usage.log"), now())),
        changed: Condvar::new(),
        surfaces: AtomicUsize::new(0),
        conns: AtomicUsize::new(0),
        surface_gid: c.surface_gid,
        shown: Mutex::new(Shown::new()),
        revoked: Mutex::new(Revocations::default()),
        first_use: Mutex::new(std::collections::HashMap::new()),
    }))
}

fn bind(c: &Config) -> Result<(UnixListener, UnixListener), String> {
    let one = |p: &Path, mode: u32| -> Result<UnixListener, String> {
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let _ = std::fs::remove_file(p);
        let l = UnixListener::bind(p).map_err(|e| format!("{}: {e}", p.display()))?;
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode))
            .map_err(|e| e.to_string())?;
        Ok(l)
    };
    // The platform door: the people on this machine (sankasi-permissions.socket makes it root:sankasi, as the service's own
    // group is the surface's and it holds no capability to change one), and who they are decides what they can do. Bound
    // here only outside systemd. The surface's: its group only.
    let (host, surface) = inherited();
    let host = host.unwrap_or_else(|| one(&c.socket, 0o660).unwrap());
    let surface = surface.unwrap_or_else(|| one(&c.surface_socket, 0o660).unwrap());
    Ok((host, surface))
}

/// Return the listeners systemd passed via socket activation, if any.
/// fd 3 = first ListenStream (permissions.sock), fd 4 = second (consent.sock).
/// Returns (None, None) when not running under systemd socket activation.
fn inherited() -> (Option<UnixListener>, Option<UnixListener>) {
    let ours = match std::env::var("LISTEN_PID") {
        Ok(v) => v.parse::<u32>().ok() == Some(std::process::id()),
        Err(_) => return (None, None),
    };
    if !ours {
        return (None, None);
    }
    let n: u32 = match std::env::var("LISTEN_FDS") {
        Ok(v) => v.parse().unwrap_or(0),
        Err(_) => return (None, None),
    };
    use std::os::fd::FromRawFd;
    // SAFETY: systemd passed these descriptors to this process (LISTEN_PID matches),
    // and nothing else in this process uses fd 3 or 4.
    let host = if n >= 1 {
        Some(unsafe { UnixListener::from_raw_fd(3) })
    } else {
        None
    };
    let surface = if n >= 2 {
        Some(unsafe { UnixListener::from_raw_fd(4) })
    } else {
        None
    };
    (host, surface)
}

fn accept(l: UnixListener, s: Arc<Shared>, surface: bool) {
    for conn in l.incoming().flatten() {
        if s.conns.fetch_add(1, Ordering::SeqCst) >= MAX_CONNS {
            s.conns.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let s = s.clone();
        std::thread::spawn(move || {
            if surface {
                serve_surface(&s, conn);
            } else {
                serve_host(&s, conn);
            }
            s.conns.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

fn lines(s: UnixStream, mut f: impl FnMut(Value) -> Value) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(600)));
    let Ok(mut w) = s.try_clone() else { return };
    let mut r = BufReader::new(s.take(u64::MAX));
    let mut line = String::new();
    loop {
        line.clear();
        r.get_mut().set_limit(1 << 16);
        match r.read_line(&mut line) {
            Ok(n) if n > 0 && line.ends_with('\n') => {}
            _ => return,
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(v) => f(v),
            Err(_) => json!({"ok": false, "error": "not valid JSON"}),
        };
        if writeln!(w, "{reply}").is_err() {
            return;
        }
    }
}

fn who_of(v: &Value) -> Result<Who, String> {
    match (v["signer"].as_str(), v["app_id"].as_str()) {
        (Some(s), Some(a))
            if !s.is_empty() && !a.is_empty() && s.len() <= 128 && a.len() <= 128 =>
        {
            Ok(Who {
                signer: s.into(),
                app_id: a.into(),
            })
        }
        _ => Err("a request names signer and app_id".into()),
    }
}

fn grant_of(v: &Value) -> Result<Grant, String> {
    parse(
        v["what"]
            .as_str()
            .ok_or("a request names what, as <object>.read or <object>.write")?,
    )
}

fn query_of(v: &Value, uid: u32) -> Result<Query, String> {
    let g = grant_of(v)?;
    Ok(Query {
        user: uid,
        who: who_of(v)?,
        object: g.object,
        access: g.access,
        session: v["session"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(128)
            .collect(),
    })
}

fn answer_json(a: &Answer) -> Value {
    let state = match a.state {
        State::Allowed => "allowed",
        State::Denied => "denied",
        State::Unset => "unset",
    };
    // ceiling: the refusal is about the app, and no decision of the person's
    let ceiling = a.reason == NOT_INSTALLED || a.reason == NOT_IN_MANIFEST;
    json!({"ok": true, "state": state, "reason": a.reason, "record": a.record, "ceiling": ceiling})
}

/// BL2844: tell the trusted surface what was taken back, so the compositor ends a capture that is running on it. The request was
/// authenticated at the host door (a host process of that person); nothing an app can reach sends this.
fn announce_revoked(s: &Shared, user: u32, who: &Who, what: Option<&Grant>) {
    let mut r = s.revoked.lock().unwrap();
    for kind in kinds_revoked(what) {
        r.note(user, who, kind);
    }
    drop(r);
    s.changed.notify_all();
}

/// What an allowed first use grants, for the caller.
fn granted_json(g: &crate::first_use::Granted) -> Value {
    use crate::first_use::{CaptureTarget, FileMode, Granted, Granularity};
    match g {
        Granted::Plain => json!({"kind": "plain"}),
        Granted::Location(Granularity::Precise) => json!({"kind": "location", "granularity": "precise"}),
        Granted::Location(Granularity::Approximate) => json!({"kind": "location", "granularity": "approximate"}),
        Granted::Files(FileMode::ReadOnly) => json!({"kind": "files", "mode": "read_only"}),
        Granted::Files(FileMode::ReadWrite) => json!({"kind": "files", "mode": "read_write"}),
        Granted::Screen(CaptureTarget::EntireScreen) => json!({"kind": "screen", "target": "entire"}),
        Granted::Screen(CaptureTarget::SingleWindow) => json!({"kind": "screen", "target": "window"}),
    }
}

fn first_use_call(s: &Shared, req: crate::first_use::Request) -> Result<Value, String> {
    use crate::first_use::{dismiss, first_use, Flow};
    let reply = |f: Flow| -> Value {
        match f {
            Flow::Allowed(g) => json!({"ok": true, "state": "allowed", "granted": granted_json(&g)}),
            Flow::Denied(why) => json!({"ok": true, "state": "denied", "reason": why}),
            Flow::Ask(_) => json!({"ok": true, "state": "denied", "reason": "no answer was given"}),
        }
    };
    let mut b = s.book.lock().unwrap();
    let t = now();
    let model = match first_use(&mut b, &req, t) {
        Flow::Ask(m) => m,
        other => return Ok(reply(other)),
    };
    // a surface gets a moment to connect, as for `ask`
    if s.surfaces.load(Ordering::SeqCst) == 0 {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || s.surfaces.load(Ordering::SeqCst) != 0 {
                break;
            }
            b = s.changed.wait_timeout(b, left.min(Duration::from_millis(100))).unwrap().0;
        }
    }
    if s.surfaces.load(Ordering::SeqCst) == 0 {
        dismiss(&mut b, &req);
        return Ok(json!({"ok": true, "state": "denied", "reason": "no trusted surface is running to ask you"}));
    }
    s.first_use.lock().unwrap().insert(model.pending, (req.clone(), model.to_json()));
    s.changed.notify_all();
    let id = model.pending;
    let until = Instant::now() + ASK_TIMEOUT;
    let out = loop {
        if !b.pending().iter().any(|x| x.id == id) {
            let f = first_use(&mut b, &req, now());
            if matches!(f, Flow::Ask(_)) {
                // answered, but not with what the app asked for (it asked to write and was given the read): the first use
                // re-registered the open question, which goes
                dismiss(&mut b, &req);
                break json!({"ok": true, "state": "denied", "reason": "not granted: the person gave less than the app asked for"});
            }
            break reply(f);
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || s.surfaces.load(Ordering::SeqCst) == 0 {
            dismiss(&mut b, &req);
            break json!({"ok": true, "state": "denied", "reason": "no answer was given"});
        }
        b = s.changed.wait_timeout(b, left.min(Duration::from_secs(1))).unwrap().0;
    };
    s.first_use.lock().unwrap().remove(&id);
    Ok(out)
}

fn done(r: Result<u64, String>) -> Value {
    match r {
        Ok(seq) => json!({"ok": true, "record": seq}),
        Err(e) => json!({"ok": false, "error": e}),
    }
}

/// B10: a refusal is kept and told, wherever it came from. A book that cannot keep it says so in the service's log, and
/// the caller's answer does not change: it is no either way.
fn note_refusal(
    s: &Shared,
    uid: u32,
    who: &Who,
    what: &str,
    reason: &str,
    boundary: &str,
    quiet: bool,
) {
    let mut b = s.book.lock().unwrap();
    let quiet = quiet || reason == crate::consent::YOU_SAID_NO;
    match b.refused_as(uid, who, what, reason, boundary, quiet, now()) {
        Ok(()) => s.changed.notify_all(),
        Err(e) => eprintln!(
            "sankasi-permissions: refused {what} for {}/{} at {boundary} ({reason}), and could not keep the record: {e}",
            who.signer, who.app_id
        ),
    }
}

/// `check`, `take` and `ask` answered no. `peek` is a screen showing what is set, not an attempt to reach anything.
/// BL1902: an allowed `check` or `take` is a use of that grant: remember when (a `peek` is only a look).
fn note_use(s: &Shared, q: &Query, v: &Value, a: &Value, at: u64) {
    if a["state"] == "allowed" && v["peek"] != true {
        let what = Grant { object: q.object.clone(), access: q.access }.to_string();
        s.usage.lock().unwrap().note(q.user, &q.who, &what, at);
    }
}

fn note_answer(s: &Shared, q: &Query, v: &Value, a: &Value) {
    if a["state"] == "denied" && v["peek"] != true {
        let what = Grant {
            object: q.object.clone(),
            access: q.access,
        }
        .to_string();
        let boundary = v["boundary"].as_str().unwrap_or("consent");
        let reason = a["reason"].as_str().unwrap_or("refused");
        note_refusal(s, q.user, &q.who, &what, reason, boundary, false);
    }
}

fn serve_host(s: &Shared, conn: UnixStream) {
    let Some(peer) = Peer::of(&conn) else { return };
    if peer.class() != Class::Host {
        let mut w = &conn;
        let _ = writeln!(
            w,
            "{}",
            json!({"ok": false, "error": "this door is not for apps"})
        );
        return;
    }
    // root may speak for a user (a system service acting for that person); anyone else only for themselves
    let user_of = |v: &Value| -> u32 {
        if peer.uid == 0 {
            v["user"].as_u64().map_or(0, |u| u as u32)
        } else {
            peer.uid
        }
    };
    lines(conn, |v| {
        let uid = user_of(&v);
        let t = now();
        let r: Result<Value, String> = (|| match v["method"].as_str() {
            Some("check") => {
                let q = query_of(&v, uid)?;
                let a = answer_json(&s.book.lock().unwrap().check(&q, t));
                note_answer(s, &q, &v, &a);
                note_use(s, &q, &v, &a, t);
                Ok(a)
            }
            Some("take") => {
                let q = query_of(&v, uid)?;
                let a = answer_json(&s.book.lock().unwrap().take(&q, t));
                note_answer(s, &q, &v, &a);
                note_use(s, &q, &v, &a, t);
                Ok(a)
            }
            Some("ask") => {
                let q = query_of(&v, uid)?;
                // First-party hardware clients are trusted like macOS system apps.  They
                // still cross this broker boundary, but do not need a redundant prompt
                // that cannot be answered by a surface-less session (for example the
                // standalone Camera app).  Keep this allowlist exact and scoped to the
                // live device capabilities exposed by the built-in identity above.
                if q.who.signer == crate::consent::PLATFORM_SIGNER
                    && q.who.app_id == "sankasi-camera"
                    && matches!(q.object.as_str(), "camera" | "microphone")
                    && q.access == crate::Access::Read
                {
                    let a = json!({"ok": true, "state": "allowed", "reason": "trusted first-party Sankasi app", "record": null, "ceiling": false});
                    note_answer(s, &q, &v, &a);
                    return Ok(a);
                }
                let a = ask(s, &q, &v)?;
                note_answer(s, &q, &v, &a);
                Ok(a)
            }
            // B10: another boundary (the portal, the compositor, a host) refused something of its own
            Some("refused") => {
                let who = who_of(&v)?;
                let field = |k: &str| {
                    v[k].as_str()
                        .filter(|x| !x.is_empty())
                        .ok_or(format!("a refusal names its {k}"))
                };
                let quiet = v["quiet"] == true;
                note_refusal(
                    s,
                    uid,
                    &who,
                    field("what")?,
                    field("reason")?,
                    field("boundary")?,
                    quiet,
                );
                Ok(json!({"ok": true}))
            }
            Some("denials") => {
                Ok(json!({"ok": true, "denials": s.book.lock().unwrap().denials(uid)}))
            }
            Some("deny") => {
                let how = HowLong::from_json(&v["how_long"]).unwrap_or(HowLong::UntilRevoked);
                let (who, g) = (who_of(&v)?, grant_of(&v)?);
                let r = s.book.lock().unwrap().deny(uid, &who, &g, how, "settings", t);
                if r.is_ok() {
                    announce_revoked(s, uid, &who, Some(&g));
                }
                Ok(done(r))
            }
            Some("revoke") => {
                let what = if v["what"].is_string() {
                    Some(grant_of(&v)?)
                } else {
                    None
                };
                let who = who_of(&v)?;
                let r = s.book.lock().unwrap().revoke(uid, &who, what.as_ref(), "settings", t);
                if r.is_ok() {
                    announce_revoked(s, uid, &who, what.as_ref());
                }
                Ok(done(r))
            }
            // BL2840-BL2844: Settings takes back everything decided for one kind (camera, microphone, location, files, screen) for one
            // app, so the next use asks again
            Some("revoke_kind") => {
                use crate::first_use::{revoke, Kind};
                let kind = match v["kind"].as_str() {
                    Some("camera") => Kind::Camera,
                    Some("microphone") => Kind::Microphone,
                    Some("location") => Kind::Location,
                    Some("files") => Kind::Files,
                    Some("screen") => Kind::ScreenCapture,
                    _ => return Err("kind is camera, microphone, location, files or screen".into()),
                };
                let who = who_of(&v)?;
                let r = revoke(&mut s.book.lock().unwrap(), uid, &who, kind, t);
                if r.is_ok() {
                    announce_revoked(s, uid, &who, Some(&Grant { object: kind.object().into(), access: Access::Read }));
                }
                Ok(done(r.map(|n| n as u64)))
            }
            // BL2840-BL2844: the first use of camera, microphone, location, files or screen capture by an app. Answers at once when it
            // is decided; otherwise the question goes to the trusted surface and this waits for the person (`first_use.rs`).
            Some("first_use") => {
                let req = crate::first_use::Request::from_json(uid, who_of(&v)?, &v)?;
                first_use_call(s, req)
            }
            Some("gesture") => {
                let g = grant_of(&v)?;
                if !g.object.starts_with("files.h") {
                    return Err("a gesture covers one chosen thing only".into());
                }
                let how = HowLong::from_json(&v["how_long"])?;
                let by = match v["by"].as_str() {
                    Some(b @ ("picker" | "drop" | "open-with" | "prompt")) => b,
                    _ => return Err("a gesture is picker, drop, open-with or prompt".into()),
                };
                Ok(done(s.book.lock().unwrap().allow_gesture(
                    uid,
                    &who_of(&v)?,
                    &g,
                    how,
                    by,
                    t,
                )))
            }
            Some("list") => Ok(json!({"ok": true, "decisions": s.book.lock().unwrap().list(uid)})),
            // BL1590: the capability list and the per-item overrides, for the Settings review panes
            Some("review") => {
                let r = s.book.lock().unwrap().review(uid);
                // BL1902: what was granted, and apart from it when each grant was last used (the last 30 days)
                let usage = s.usage.lock().unwrap().of(uid);
                Ok(json!({"ok": true, "grants": r["grants"], "overrides": r["overrides"], "usage": usage}))
            }
            // BL1833: the Privacy lists of camera, microphone, location and screen, and the person's toggles
            Some("permissions") => {
                let r = s.book.lock().unwrap().live_review(uid);
                Ok(json!({"ok": true, "devices": r["devices"]}))
            }
            Some("grant") => {
                let how = HowLong::from_json(&v["how_long"]).unwrap_or(HowLong::UntilRevoked);
                Ok(done(s.book.lock().unwrap().allow_setting(uid, &who_of(&v)?, &grant_of(&v)?, how, t)))
            }
            Some("verify") => {
                let b = s.book.lock().unwrap();
                Ok(
                    json!({"ok": b.broken().is_none(), "records": b.record_count(), "broken": b.broken()}),
                )
            }
            _ => Err("unknown method".into()),
        })();
        r.unwrap_or_else(|e| json!({"ok": false, "error": e}))
    });
}

/// Put the question on the surface, and wait for the person.
fn ask(s: &Shared, q: &Query, v: &Value) -> Result<Value, String> {
    let how = if v["how_long"].is_object() {
        HowLong::from_json(&v["how_long"])?
    } else {
        HowLong::Session(q.session.clone())
    };
    let mut b = s.book.lock().unwrap();
    let t = now();
    let p = match b.ask_with(q, how, t, v.get("detail").filter(|d| d.is_object())) {
        Ok(p) => p,
        Err(a) => return Ok(answer_json(&a)),
    };
    // Give the compositor a brief window to connect (or reconnect) its trusted surface.
    // A paired browser's Reach request can arrive just as the door is cycling; waiting
    // here lets the surface appear instead of refusing with "no trusted surface".
    if s.surfaces.load(Ordering::SeqCst) == 0 {
        let grace = Duration::from_secs(2);
        let deadline = Instant::now() + grace;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || s.surfaces.load(Ordering::SeqCst) != 0 {
                break;
            }
            b = s
                .changed
                .wait_timeout(b, left.min(Duration::from_millis(100)))
                .unwrap()
                .0;
        }
    }
    if s.surfaces.load(Ordering::SeqCst) == 0 {
        // no one can answer even after the grace period: not a decision of the person's, so no record
        b.withdraw(p.id);
        return Ok(answer_json(&Answer {
            state: State::Denied,
            reason: "no trusted surface is running to ask you".into(),
            record: None,
        }));
    }
    s.changed.notify_all();
    let until = Instant::now() + ASK_TIMEOUT;
    loop {
        if !b.pending().iter().any(|x| x.id == p.id) {
            return Ok(answer_json(&b.take(q, now())));
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || s.surfaces.load(Ordering::SeqCst) == 0 {
            b.withdraw(p.id);
            return Ok(answer_json(&Answer {
                state: State::Denied,
                reason: "no answer was given".into(),
                record: None,
            }));
        }
        b = s
            .changed
            .wait_timeout(b, left.min(Duration::from_secs(1)))
            .unwrap()
            .0;
    }
}

fn serve_surface(s: &Shared, conn: UnixStream) {
    let Some(peer) = Peer::of(&conn) else { return };
    if peer.class() != Class::Host || peer.gid != s.surface_gid {
        let mut w = &conn;
        let _ = writeln!(
            w,
            "{}",
            json!({"ok": false, "error": "only the trusted surface answers here"})
        );
        return;
    }
    s.surfaces.fetch_add(1, Ordering::SeqCst);
    let uid = peer.uid;
    let caller = peer.caller();
    let mine = move |user: u32| uid == 0 || user == uid;
    lines(conn, |v| {
        let r: Result<Value, String> = (|| match v["method"].as_str() {
            Some("next") => {
                let wait = Duration::from_millis(v["wait_ms"].as_u64().unwrap_or(0).min(30_000));
                let until = Instant::now() + wait;
                // B10: what it has already been given is not offered again; the surface says `told` once it is shown
                let after = v["notices_after"].as_u64().unwrap_or(0);
                // a surface that does not say what it has seen cannot be woken for it, and would spin
                let wake = v.get("notices_after").is_some();
                // BL2844: revocations the surface has not carried yet
                let revoked_after = v["revoked_after"].as_u64().unwrap_or(0);
                let mut b = s.book.lock().unwrap();
                loop {
                    let mut shown = s.shown.lock().unwrap();
                    let notices: Vec<Value> = b
                        .untold(mine, after)
                        .into_iter()
                        .filter(|n| {
                            n["record"]
                                .as_u64()
                                .is_some_and(|r| shown.may_see(caller, Ref::Refusal, r))
                        })
                        .collect();
                    for n in &notices {
                        shown.show(caller, Ref::Refusal, n["record"].as_u64().unwrap_or(0));
                    }
                    let revoked = s.revoked.lock().unwrap().after(revoked_after, mine);
                    if let Some(p) = b
                        .pending()
                        .iter()
                        .find(|p| mine(p.user) && shown.may_see(caller, Ref::Question, p.id))
                    {
                        shown.show(caller, Ref::Question, p.id);
                        let mut pj = p.to_json();
                        if let Some((_, model)) = s.first_use.lock().unwrap().get(&p.id) {
                            pj["model"] = model.clone();
                        }
                        return Ok(json!({"ok": true, "prompt": pj, "notices": notices, "revoked": revoked}));
                    }
                    drop(shown);
                    let left = until.saturating_duration_since(Instant::now());
                    if left.is_zero() || (wake && (!notices.is_empty() || !revoked.is_empty())) {
                        return Ok(json!({"ok": true, "prompt": null, "notices": notices, "revoked": revoked}));
                    }
                    b = s.changed.wait_timeout(b, left).unwrap().0;
                }
            }
            Some("answer") => {
                let id = v["id"].as_u64().ok_or("an answer names the question")?;
                let nonce = v["nonce"]
                    .as_str()
                    .ok_or("an answer carries the question's nonce")?;
                let first_use_req = s.first_use.lock().unwrap().get(&id).map(|(r, _)| r.clone());
                let allow = if first_use_req.is_some() {
                    v["decision"]["allow"].as_bool().ok_or("an answer carries the person's decision")?
                } else {
                    v["allow"]
                        .as_bool()
                        .ok_or("an answer is allow true or false")?
                };
                let mut b = s.book.lock().unwrap();
                if !b.pending().iter().any(|p| p.id == id && mine(p.user))
                    || !s.shown.lock().unwrap().held(caller, Ref::Question, id)
                {
                    return Err("no such question".into());
                }
                // BL2840-BL2844: a first-use prompt is answered with the person's whole decision (the option, Remember), recorded
                // by `first_use::complete`; the nonce is checked here as the book checks it for a plain question
                let r = if let Some(req) = first_use_req {
                    if !b.pending().iter().any(|p| p.id == id && p.nonce == nonce) {
                        return Err("no such question".into());
                    }
                    match crate::first_use::Decision::from_surface(&req, &v["decision"]) {
                        Ok(d) => crate::first_use::complete(&mut b, &req, &d, now()).map(|n| n as u64),
                        Err(e) => Err(e),
                    }
                } else {
                    b.answer(id, nonce, allow, now())
                };
                if r.is_ok() {
                    s.shown.lock().unwrap().done(Ref::Question, id);
                }
                s.changed.notify_all();
                Ok(done(r))
            }
            Some("told") => {
                let record = v["record"].as_u64().ok_or("told names the refusal")?;
                if !s.shown.lock().unwrap().held(caller, Ref::Refusal, record) {
                    return Err("no such refusal".into());
                }
                let r = s.book.lock().unwrap().told(mine, record, now());
                if r.is_ok() {
                    s.shown.lock().unwrap().done(Ref::Refusal, record);
                }
                Ok(done(r))
            }
            _ => Err("unknown method".into()),
        })();
        r.unwrap_or_else(|e| json!({"ok": false, "error": e}))
    });
    s.surfaces.fetch_sub(1, Ordering::SeqCst);
    // S1: a question or refusal this surface was holding is handed to the next surface now. The process may still be
    // alive for a moment after its door closes, so the exit is not what releases it.
    s.shown.lock().unwrap().release(caller);
    s.changed.notify_all();
}

/// A client of the consent service: what the file portal and other services use.
pub struct Client {
    path: PathBuf,
}

impl Client {
    pub fn new(path: impl Into<PathBuf>) -> Client {
        Client { path: path.into() }
    }

    pub fn call(&self, req: &Value) -> Result<Value, String> {
        let mut s = UnixStream::connect(&self.path)
            .map_err(|e| format!("the consent service is not reachable: {e}"))?;
        let _ = s.set_read_timeout(Some(ASK_TIMEOUT + Duration::from_secs(5)));
        writeln!(s, "{req}").map_err(|e| e.to_string())?;
        let mut line = String::new();
        BufReader::new(s)
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        serde_json::from_str(&line).map_err(|e| e.to_string())
    }
}

impl Consent for Client {
    /// B10. Best effort: the operation is refused whether or not this arrives.
    fn refused(&self, q: &Who, what: &str, reason: &str) {
        let _ = self.call(
            &json!({"method": "refused", "signer": q.signer, "app_id": q.app_id,
                                  "what": what, "reason": reason, "boundary": "files"}),
        );
    }

    /// Any failure to reach the service is a no.
    fn check(&self, q: &Query) -> Answer {
        let no = |r: String| Answer {
            state: State::Denied,
            reason: r,
            record: None,
        };
        let what = Grant {
            object: q.object.clone(),
            access: q.access,
        }
        .to_string();
        let req = json!({"method": "check", "signer": q.who.signer, "app_id": q.who.app_id, "what": what, "session": q.session, "user": q.user});
        match self.call(&req) {
            Ok(v) if v["ok"] == true => Answer {
                state: match v["state"].as_str() {
                    Some("allowed") => State::Allowed,
                    Some("unset") => State::Unset,
                    _ => State::Denied,
                },
                reason: v["reason"].as_str().unwrap_or("").into(),
                record: v["record"].as_u64(),
            },
            Ok(v) => no(v["error"].as_str().unwrap_or("refused").into()),
            Err(e) => no(e),
        }
    }

    fn allow_gesture(
        &self,
        who: &Who,
        what: &Grant,
        how_long: HowLong,
        by: &str,
    ) -> Result<u64, String> {
        let session = match &how_long {
            HowLong::Session(s) => s.clone(),
            _ => String::new(),
        };
        let v = self.call(&json!({"method": "gesture", "signer": who.signer, "app_id": who.app_id, "what": what.to_string(),
                                  "by": by, "how_long": {"kind": "session", "session": session}}))?;
        if v["ok"] == true {
            Ok(v["record"].as_u64().unwrap_or(0))
        } else {
            Err(v["error"].as_str().unwrap_or("refused").into())
        }
    }
}

/// A read or a write.
pub fn access_of(s: &str) -> Option<Access> {
    match s {
        "read" => Some(Access::Read),
        "write" => Some(Access::Write),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_of_maps_valid_strings() {
        assert_eq!(access_of("read"), Some(Access::Read));
        assert_eq!(access_of("write"), Some(Access::Write));
    }

    #[test]
    fn access_of_rejects_invalid_input() {
        assert!(access_of("execute").is_none());
        assert!(access_of("").is_none());
        assert!(access_of("READ").is_none());
        assert!(access_of("Read").is_none());
        assert!(access_of(" read").is_none());
    }
}
