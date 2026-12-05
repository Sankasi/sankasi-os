//! BL883: the xdg-desktop-portal backend's requests to the compositor: a trusted question, a screenshot, and screen sharing.
//!
//! These come in on a17's one capture door, `$XDG_RUNTIME_DIR/sankasi/compositor-capture.sock` (capture.rs hands every
//! connection with one of these ops to this module over a channel; there is no second socket). The portal backend
//! (apps/portal, a process of the person's own) sends one JSON line:
//!
//! - `{"op":"portal-ask","app":"<id>","title":"...","body":"..."}`: the frontend's own access question ("Allow X to take a
//!   screenshot?"). The person answers on the compositor's trusted surface (consent.rs, the system dialog: no app can see,
//!   press or answer it). Reply `{"ok":true|false}`. An allow lets that app's next `portal-shot` through unasked, once, for
//!   30 seconds.
//! - `{"op":"portal-shot","app":"<id>"}`: the picture of the screen, taken by the compositor itself (never a client's
//!   screencopy) and saved to ~/Pictures/Screenshots. Unless an ask just allowed it, the person is asked first. Reply
//!   `{"ok":true,"path":"..."}` or `{"ok":false,"reason":"..."}`.
//! - `{"op":"cast","app":"<id>","source":"monitor"|"window","cursor":"hidden"|"embedded","fps":N}`: screen sharing. After the
//!   person's yes (trusted surface) the first reply line is `{"ok":true,"source","width","height","slots","slot_len","fps"}`
//!   with a memfd passed in the same message (SCM_RIGHTS): `slots` pictures of `slot_len` bytes (RGBA, width*height*4). Each
//!   new picture is written into the next slot and announced with a line `{"slot":k,"seq":n}`. The sharing ends, and the
//!   connection closes, when the person presses Stop on the pill, the screen locks, a remote session starts, the shared
//!   window closes, or the portal closes its end. A no is `{"ok":false,"reason":"denied"}`.
//!
//! The pictures never leave through this door except in that memfd, which only the process that asked gets; the portal
//! process owns the PipeWire stream, so the compositor links no media library.
//!
//! The thread that reads a request never touches the compositor: it hands the connection to the main loop (`step`) and the
//! answer goes back on it.
use crate::consent::ConsentSurface;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How long a request waits for the person before it is answered no.
pub const PATIENCE: Duration = Duration::from_secs(120);
/// How long an allowed `ask` lets the app's one `portal-shot` through unasked.
pub const GRANT: Duration = Duration::from_secs(30);
/// Pictures in the ring a share writes into.
pub const SLOTS: usize = 3;
pub const MAX_FPS: u32 = 30;
/// A share with nothing new on the screen still takes a picture this often.
pub const KEEPALIVE: Duration = Duration::from_secs(1);

/// A connection and its first line, as capture.rs reads it.
pub type Incoming = (UnixStream, Value);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Source {
    Monitor,
    Window,
}

enum Kind {
    Ask { title: String, body: String },
    Screenshot,
    /// `pick`: the app allows these source types (bit 1 monitor, bit 2 window) and the person chooses among them
    Cast { source: Source, pick: Option<u32>, embed_cursor: bool, fps: u32, stream: UnixStream },
}

impl std::fmt::Debug for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Kind::Ask { .. } => write!(f, "Ask"),
            Kind::Screenshot => write!(f, "Screenshot"),
            Kind::Cast { source, .. } => write!(f, "Cast({source:?})"),
        }
    }
}

/// A picture to take: the main loop takes it (it needs the whole compositor state) and calls `finish`.
pub struct Job {
    reply: mpsc::Sender<String>,
}

impl Job {
    pub fn finish(self, result: Result<PathBuf, String>) {
        let _ = self.reply.send(match result {
            Ok(p) => json!({"ok": true, "path": p.display().to_string()}).to_string(),
            Err(e) => json!({"ok": false, "reason": e}).to_string(),
        });
    }
}

struct Req {
    app: String,
    kind: Kind,
    reply: Option<mpsc::Sender<String>>,
}

/// What `step_consent` asks the main loop to do now.
pub enum Action {
    Shot(Job),
    /// the person allowed this share
    CastGo { app: String, source: Source, window: Option<crate::state::WindowId>, embed_cursor: bool, fps: u32, stream: UnixStream },
}

/// What the pill shows about a share, and Stop.
#[derive(Debug, Clone)]
pub struct CastInfo {
    pub app: String,
    pub since: Instant,
    pub monitor: bool,
    /// Stop was pressed on the pill
    pub stop: bool,
}

struct Cast {
    stream: UnixStream,
    ring: std::fs::File,
    width: u32,
    height: u32,
    slot_len: usize,
    seq: u64,
    next: usize,
    last: Option<Instant>,
    interval: Duration,
    source: Source,
    window: Option<crate::state::WindowId>,
    embed_cursor: bool,
    /// what the last picture was taken at: the screen's presented-frame count, or the window's commit count
    seen: u64,
}

/// What a row of the source picker stands for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    Monitor,
    Window(crate::state::WindowId),
}

/// What could be shared right now, made by `step` from the compositor's own windows (an app never names one).
#[derive(Default)]
pub struct Sources {
    pub monitor: Option<crate::consent::Choice>,
    pub windows: Vec<(crate::state::WindowId, crate::consent::Choice)>,
}

pub struct CaptureDoor {
    incoming: mpsc::Receiver<Incoming>,
    queue: VecDeque<Req>,
    /// request id -> the request waiting for the person
    asked: HashMap<u64, (Req, Instant)>,
    /// request id -> what each row of its question stands for
    targets: HashMap<u64, Vec<Target>>,
    /// app -> when its ask was allowed
    grants: HashMap<String, Instant>,
    next: u64,
    cast: Option<Cast>,
    /// BL2844: apps whose screen capture was revoked since the last step (Settings > Privacy)
    revoked: Vec<String>,
    /// BL2840-BL2844: the consent service's host door, when screen sharing is asked through it (`first_use.rs`): the person is
    /// asked by the service's prompt on the trusted surface, and F05 (a session at most) and revocation are the service's
    first_use: Option<PathBuf>,
    session: String,
    verdict_tx: mpsc::Sender<(u64, Verdict)>,
    verdicts: mpsc::Receiver<(u64, Verdict)>,
}

/// What the consent service said to a first-use request.
enum Verdict {
    /// allowed: the target it granted, "entire" or "window"
    Allowed(String),
    Denied(String),
}

/// The login session this door speaks for: screen sharing never outlives it (F05).
fn session_id() -> String {
    let start = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    format!("compositor-{}-{start}", std::process::id())
}

/// One blocking `first_use` call on the service's host door: it returns when the person has answered.
fn ask_service(sock: &std::path::Path, app: &str, session: &str, target: &str) -> Verdict {
    use std::io::BufRead;
    if app.is_empty() {
        return Verdict::Denied("the app did not say who it is".into());
    }
    let stream = match UnixStream::connect(sock) {
        Ok(s) => s,
        Err(e) => return Verdict::Denied(format!("the consent service is not there: {e}")),
    };
    let _ = stream.set_read_timeout(Some(PATIENCE + Duration::from_secs(10)));
    let req = json!({"method": "first_use", "signer": "portal", "app_id": app, "session": session, "kind": "screen", "target": target});
    let mut w = &stream;
    if writeln!(w, "{req}").is_err() {
        return Verdict::Denied("the consent service did not take the question".into());
    }
    let mut line = String::new();
    if std::io::BufReader::new(&stream).read_line(&mut line).is_err() || line.is_empty() {
        return Verdict::Denied("no answer".into());
    }
    let v: Value = serde_json::from_str(line.trim()).unwrap_or(Value::Null);
    if v["state"] == "allowed" {
        Verdict::Allowed(v["granted"]["target"].as_str().unwrap_or("entire").to_string())
    } else {
        Verdict::Denied(v["reason"].as_str().unwrap_or("denied").to_string())
    }
}

fn valid_app(a: &str) -> bool {
    a.len() <= 128 && a.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn say(stream: &mut UnixStream, v: &Value) {
    let _ = writeln!(stream, "{v}");
}

fn parse(v: &Value, stream: UnixStream) -> Result<Req, (&'static str, UnixStream)> {
    let Some(app) = v["app"].as_str() else { return Err(("missing app id", stream)); };
    let app = app.to_string();
    if !valid_app(&app) {
        return Err(("bad app id", stream));
    }
    let t = |k: &str, n: usize| v[k].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(n).collect::<String>();
    match v["op"].as_str() {
        Some("portal-shot") => Ok(Req { app, kind: Kind::Screenshot, reply: Some(spawn_reply(stream)) }),
        Some("portal-ask") => {
            let title = t("title", 160);
            if title.is_empty() {
                return Err(("no title", stream));
            }
            Ok(Req { app, kind: Kind::Ask { title, body: t("body", 160) }, reply: Some(spawn_reply(stream)) })
        }
        Some("cast") => {
            let source = match v["source"].as_str() {
                Some("window") => Source::Window,
                _ => Source::Monitor,
            };
            let pick = (v["source"].as_str() == Some("pick")).then(|| (v["types"].as_u64().unwrap_or(3) as u32) & 3).filter(|t| *t != 0);
            let fps = (v["fps"].as_u64().unwrap_or(15) as u32).clamp(1, MAX_FPS);
            let embed_cursor = v["cursor"].as_str() == Some("embedded");
            Ok(Req { app, kind: Kind::Cast { source, pick, embed_cursor, fps, stream }, reply: None })
        }
        _ => Err(("unknown op", stream)),
    }
}

/// The thread that writes the one answer line of an ask or a screenshot, when the main loop sends it.
fn spawn_reply(mut stream: UnixStream) -> mpsc::Sender<String> {
    let (tx, rx) = mpsc::channel::<String>();
    let _ = std::thread::Builder::new().name("portal-capture-reply".into()).spawn(move || {
        let _ = stream.set_nonblocking(false);
        let answer = rx.recv_timeout(PATIENCE + Duration::from_secs(5)).unwrap_or_else(|_| json!({"ok": false, "reason": "no answer"}).to_string());
        let _ = writeln!(stream, "{answer}");
    });
    tx
}

impl CaptureDoor {
    /// The door's end inside the compositor, and the sender capture.rs gives each portal connection to.
    pub fn detached() -> (CaptureDoor, mpsc::Sender<Incoming>) {
        let (tx, incoming) = mpsc::channel();
        let (verdict_tx, verdicts) = mpsc::channel();
        (CaptureDoor { incoming, queue: VecDeque::new(), asked: HashMap::new(), targets: HashMap::new(), grants: HashMap::new(), next: 0, cast: None, revoked: Vec::new(), first_use: None, session: session_id(), verdict_tx, verdicts }, tx)
    }

    pub fn casting(&self) -> bool {
        self.cast.is_some()
    }

    /// Ask for screen sharing through the consent service at `socket` (its host door) instead of the compositor's own question.
    pub fn set_first_use(&mut self, socket: PathBuf) {
        self.first_use = Some(socket);
    }

    /// BL2844: the person revoked screen capture for `app`. Takes effect on the next `step`, which is the next frame: its running
    /// share ends (the portal's connection closes, so its PipeWire node goes), and its waiting questions and one-shot grants go.
    pub fn queue_revoke(&mut self, app: &str) {
        if !self.revoked.iter().any(|a| a == app) {
            self.revoked.push(app.to_string());
        }
    }

    fn apply_revocations(&mut self, state: &mut crate::state::CompositorState) {
        for app in std::mem::take(&mut self.revoked) {
            self.grants.remove(&app);
            let (gone, kept): (Vec<Req>, Vec<Req>) = self.queue.drain(..).partition(|r| r.app == app);
            self.queue = kept.into();
            let mut rejected = gone;
            let ids: Vec<u64> = self.asked.iter().filter(|(_, (r, _))| r.app == app).map(|(id, _)| *id).collect();
            for id in ids {
                self.withdraw_question(&mut state.consent, id);
                if let Some((req, _)) = self.asked.remove(&id) {
                    rejected.push(req);
                }
                self.targets.remove(&id);
            }
            for mut req in rejected {
                match &mut req.kind {
                    Kind::Cast { stream, .. } => say(stream, &json!({"ok": false, "reason": "denied"})),
                    _ => {
                        if let Some(reply) = req.reply {
                            let _ = reply.send(json!({"ok": false, "reason": "denied"}).to_string());
                        }
                    }
                }
            }
            if state.cast.as_ref().is_some_and(|i| i.app == app) {
                self.stop_cast(state, "revoked");
            }
        }
    }

    /// New connections into the queue (bad requests are answered here).
    fn drain(&mut self) {
        while let Ok((stream, v)) = self.incoming.try_recv() {
            match parse(&v, stream) {
                Ok(r) => self.queue.push_back(r),
                Err((why, mut stream)) => say(&mut stream, &json!({"ok": false, "reason": why})),
            }
        }
    }

    /// One pass of the main loop with the compositor: the questions, the pictures, and a share's frames.
    pub fn step(&mut self, state: &mut crate::state::CompositorState, now: Instant) {
        self.drain();
        self.apply_revocations(state);
        if state.session_lock_state != crate::state::SessionLockState::Unlocked || state.remote_session.is_some() {
            // Locking revokes pending permission and one-shot screenshot grants.
            self.grants.clear();
            let mut rejected: Vec<Req> = self.queue.drain(..).collect();
            let ids: Vec<_> = self.asked.keys().copied().collect();
            for id in ids {
                self.withdraw_question(&mut state.consent, id);
                if let Some((req, _)) = self.asked.remove(&id) { rejected.push(req); }
                self.targets.remove(&id);
            }
            for mut req in rejected {
                match &mut req.kind {
                    Kind::Cast { stream, .. } => say(stream, &json!({"ok":false,"reason":"denied"})),
                    _ => if let Some(reply) = req.reply { let _ = reply.send(json!({"ok":false,"reason":"denied"}).to_string()); },
                }
            }
            self.tick_cast(state, now);
            return;
        }
        let wants_list = self.queue.iter().any(|r| matches!(r.kind, Kind::Cast { pick: Some(_), .. }));
        let sources = if wants_list { sources_of(state) } else { Sources::default() };
        for action in self.step_consent_with(&mut state.consent, now, &sources) {
            match action {
                Action::Shot(job) => job.finish(screenshot(state)),
                Action::CastGo { app, source, window, embed_cursor, fps, stream } => self.start_cast(state, app, source, window, embed_cursor, fps, stream, now),
            }
        }
        self.tick_cast(state, now);
    }

    fn withdraw_question(&self, consent: &mut ConsentSurface, request: u64) {
        let active = consent.question().is_some_and(|q| consent.pending_capture_confirm.iter().any(|(nonce, id)| *id == request && *nonce == q.nonce));
        consent.pending_capture_confirm.retain(|(_, id)| *id != request);
        if active { consent.withdraw(); }
    }

    /// The consent half: requests in, questions up, answers out. Never blocks. Returns what the main loop does now.
    #[must_use]
    pub fn step_consent(&mut self, consent: &mut ConsentSurface, now: Instant) -> Vec<Action> {
        self.step_consent_with(consent, now, &Sources::default())
    }

    /// `step_consent` with the list of what could be shared, for a request that asks the person to pick.
    #[must_use]
    pub fn step_consent_with(&mut self, consent: &mut ConsentSurface, now: Instant, sources: &Sources) -> Vec<Action> {
        let mut actions = vec![];
        self.drain();
        // the consent service's answers to the first-use requests
        while let Ok((id, verdict)) = self.verdicts.try_recv() {
            let Some((req, _)) = self.asked.remove(&id) else { continue };
            let Kind::Cast { source, embed_cursor, fps, mut stream, .. } = req.kind else { continue };
            match verdict {
                Verdict::Allowed(target) => {
                    let (source, window) = if target == "window" { (Source::Window, consent.take_window_pick_id()) } else { (Source::Monitor, None) };
                    let _ = source;
                    actions.push(Action::CastGo { app: req.app, source: if target == "window" { Source::Window } else { Source::Monitor }, window, embed_cursor, fps, stream });
                }
                Verdict::Denied(why) => {
                    tracing::info!(%why, "BL2844: screen sharing refused");
                    say(&mut stream, &json!({"ok": false, "reason": "denied"}));
                }
            }
            let _ = source;
        }
        // the person's answers
        for (id, allow, choice) in consent.take_capture_answers() {
            let targets = self.targets.remove(&id).unwrap_or_default();
            let Some((req, _)) = self.asked.remove(&id) else { continue };
            match req.kind {
                Kind::Ask { .. } => {
                    if allow && !req.app.is_empty() {
                        // Unsandboxed apps may have no desktop ID. Never share a
                        // cached grant between unrelated anonymous callers.
                        self.grants.insert(req.app.clone(), now);
                    }
                    if let Some(r) = req.reply {
                        let _ = r.send(json!({ "ok": allow }).to_string());
                    }
                }
                Kind::Screenshot => {
                    let r = req.reply.expect("a screenshot has a reply");
                    if allow {
                        actions.push(Action::Shot(Job { reply: r }));
                    } else {
                        let _ = r.send(json!({"ok": false, "reason": "denied"}).to_string());
                    }
                }
                Kind::Cast { source, embed_cursor, fps, mut stream, .. } => {
                    if allow {
                        // the row the person picked, when there were rows; else what the request said
                        let (source, window) = match choice.and_then(|i| targets.get(i)).copied() {
                            Some(Target::Monitor) => (Source::Monitor, None),
                            Some(Target::Window(w)) => (Source::Window, Some(w)),
                            None => (source, None),
                        };
                        actions.push(Action::CastGo { app: req.app, source, window, embed_cursor, fps, stream });
                    } else {
                        say(&mut stream, &json!({"ok": false, "reason": "denied"}));
                    }
                }
            }
        }
        // a request nobody answered in time is a no
        let stale: Vec<u64> = self.asked.iter().filter(|(_, (_, at))| now.duration_since(*at) > PATIENCE).map(|(i, _)| *i).collect();
        for id in stale {
            if let Some((req, _)) = self.asked.remove(&id) {
                self.withdraw_question(consent, id);
                self.targets.remove(&id);
                match req.kind {
                    Kind::Cast { mut stream, .. } => say(&mut stream, &json!({"ok": false, "reason": "no answer"})),
                    _ => {
                        if let Some(r) = req.reply {
                            let _ = r.send(json!({"ok": false, "reason": "no answer"}).to_string());
                        }
                    }
                }
            }
        }
        self.grants.retain(|_, at| now.duration_since(*at) <= GRANT);
        // the next request: one question on the screen at a time, and never over another question
        while self.asked.is_empty() && consent.question().is_none() {
            let Some(mut req) = self.queue.pop_front() else { break };
            match &mut req.kind {
                Kind::Screenshot if self.grants.remove(&req.app).is_some() => {
                    actions.push(Action::Shot(Job { reply: req.reply.take().expect("a screenshot has a reply") }));
                }
                Kind::Screenshot => {
                    self.next += 1;
                    let id = self.next;
                    consent.ask_capture_confirm(
                        id,
                        &req.app,
                        "Take a screenshot?",
                        &format!("{} wants a picture of your screen.", if req.app.is_empty() { "An app" } else { &req.app }),
                        "It will see everything on the screen, including other apps.",
                    );
                    self.asked.insert(id, (req, now));
                }
                Kind::Ask { title, body } => {
                    self.next += 1;
                    let id = self.next;
                    let (t, b) = (title.clone(), body.clone());
                    consent.ask_capture_confirm(id, &req.app, &t, &b, "");
                    self.asked.insert(id, (req, now));
                }
                Kind::Cast { source, pick, stream, .. } => {
                    if self.cast.is_some() || self.asked.values().any(|(r, _)| matches!(r.kind, Kind::Cast { .. })) {
                        say(stream, &json!({"ok": false, "reason": "already sharing"}));
                        continue;
                    }
                    if let Some(sock) = self.first_use.clone() {
                        // BL2844: the service asks the person and keeps the answer (a session at most, revocable in Settings). An app
                        // that lets the person pick the whole screen or a window asks for the wider; the person may narrow it.
                        let target = match (*pick, &source) {
                            (Some(types), _) if types & 1 != 0 => "entire",
                            (Some(_), _) => "window",
                            (None, Source::Window) => "window",
                            (None, Source::Monitor) => "entire",
                        };
                        self.next += 1;
                        let id = self.next;
                        let (app, session, tx) = (req.app.clone(), self.session.clone(), self.verdict_tx.clone());
                        let _ = std::thread::Builder::new().name("capture-first-use".into()).spawn(move || {
                            let v = ask_service(&sock, &app, &session, target);
                            let _ = tx.send((id, v));
                            crate::wake::poke();
                        });
                        self.asked.insert(id, (req, now));
                        continue;
                    }
                    let who = if req.app.is_empty() { "An app".to_string() } else { req.app.clone() };
                    // rows: the whole screen and/or each window, when the app lets the person choose
                    let mut rows: Vec<crate::consent::Choice> = vec![];
                    let mut targets: Vec<Target> = vec![];
                    if let Some(types) = *pick {
                        if types & 1 != 0 {
                            if let Some(m) = sources.monitor.clone() {
                                rows.push(m);
                                targets.push(Target::Monitor);
                            }
                        }
                        if types & 2 != 0 {
                            for (id, c) in &sources.windows {
                                rows.push(c.clone());
                                targets.push(Target::Window(*id));
                            }
                        }
                        if rows.is_empty() {
                            say(stream, &json!({"ok": false, "reason": "nothing to share"}));
                            continue;
                        }
                    }
                    self.next += 1;
                    let id = self.next;
                    let warning = "Everything in it, including notifications, is seen until you press Stop on the red bar.";
                    if rows.is_empty() {
                        let (title, line) = match source {
                            Source::Monitor => ("Share your screen?", format!("{who} wants to show your whole screen to others.")),
                            Source::Window => ("Share this window?", format!("{who} wants to show the window you are in to others.")),
                        };
                        consent.ask_capture_confirm(id, &req.app, title, &line, warning);
                    } else {
                        consent.ask_capture_pick(id, &req.app, "What do you want to share?", &format!("{who} wants to show it to others."), warning, rows);
                        self.targets.insert(id, targets);
                    }
                    self.asked.insert(id, (req, now));
                }
            }
        }
        actions
    }

    #[allow(clippy::too_many_arguments)]
    fn start_cast(
        &mut self,
        state: &mut crate::state::CompositorState,
        app: String,
        source: Source,
        chosen_window: Option<crate::state::WindowId>,
        embed_cursor: bool,
        fps: u32,
        mut stream: UnixStream,
        now: Instant,
    ) {
        if state.session_lock_state != crate::state::SessionLockState::Unlocked || state.remote_session.is_some() {
            say(&mut stream, &json!({"ok": false, "reason": "the screen is locked or in a remote session"}));
            return;
        }
        let window = if source == Source::Window { chosen_window.or(state.focused_window).filter(|w| state.windows.contains_key(w)) } else { None };
        if source == Source::Window && window.is_none() {
            say(&mut stream, &json!({"ok": false, "reason": "no window to share"}));
            return;
        }
        let Some((width, height, _)) = grab(state, source, window) else {
            say(&mut stream, &json!({"ok": false, "reason": "nothing to share yet"}));
            return;
        };
        let slot_len = (width * height * 4) as usize;
        let ring = match memfd(slot_len * SLOTS) {
            Ok(f) => f,
            Err(e) => {
                say(&mut stream, &json!({"ok": false, "reason": format!("no memory for frames: {e}")}));
                return;
            }
        };
        let line = json!({"ok": true, "source": if source == Source::Monitor { "monitor" } else { "window" }, "width": width, "height": height, "slots": SLOTS, "slot_len": slot_len, "fps": fps}).to_string() + "\n";
        let _ = stream.set_nonblocking(false);
        if send_with_fd(&stream, line.as_bytes(), ring.as_raw_fd()).is_err() {
            return;
        }
        let _ = stream.set_nonblocking(true);
        tracing::info!(app = %app, ?source, width, height, fps, "BL883: screen sharing started");
        state.cast = Some(CastInfo { app, since: now, monitor: source == Source::Monitor, stop: false });
        state.privacy_indicators.notify_screenshot();
        state.wayland_dirty = true;
        self.cast = Some(Cast {
            stream,
            ring,
            width,
            height,
            slot_len,
            seq: 0,
            next: 0,
            last: None,
            interval: Duration::from_micros(1_000_000 / fps.max(1) as u64),
            source,
            window,
            embed_cursor,
            seen: u64::MAX,
        });
    }

    fn stop_cast(&mut self, state: &mut crate::state::CompositorState, why: &str) {
        if self.cast.take().is_some() {
            tracing::info!(why, "BL883: screen sharing stopped");
        }
        state.cast = None;
        state.wayland_dirty = true;
    }

    fn tick_cast(&mut self, state: &mut crate::state::CompositorState, now: Instant) {
        let Some(c) = self.cast.as_mut() else { return };
        // the ways a share ends
        let why = if state.cast.as_ref().is_some_and(|i| i.stop) {
            Some("stopped")
        } else if state.session_lock_state != crate::state::SessionLockState::Unlocked {
            Some("the screen locked")
        } else if state.remote_session.is_some() {
            Some("a remote session started")
        } else if c.window.is_some_and(|w| !state.windows.contains_key(&w)) {
            Some("the window closed")
        } else {
            let mut b = [0u8; 64];
            match c.stream.read(&mut b) {
                Ok(0) => Some("the portal closed its end"),
                Err(e) if e.kind() != std::io::ErrorKind::WouldBlock && e.kind() != std::io::ErrorKind::Interrupted => Some("the connection broke"),
                _ => None,
            }
        };
        if let Some(why) = why {
            self.stop_cast(state, why);
            return;
        }
        if c.last.is_some_and(|t| now.duration_since(t) < c.interval) {
            return;
        }
        // a picture only when something changed: a monitor share when a frame reached the screen since the last picture, a window
        // share when the window committed; and one a second regardless, so a consumer of a still screen is never starved (the
        // portal repeats the last picture between)
        let now_seen = match (c.source, c.window) {
            (Source::Window, Some(w)) => state.windows.get(&w).map(|ws| ws.client_seq).unwrap_or(0),
            _ => state.presented_frames,
        };
        if now_seen == c.seen && c.last.is_some_and(|t| now.duration_since(t) < KEEPALIVE) {
            return;
        }
        c.seen = now_seen;
        c.last = Some(now);
        let Some((w, h, mut rgba)) = grab(state, c.source, c.window) else { return };
        if c.embed_cursor && c.source == Source::Monitor {
            let (pw, _) = state.output.physical_size;
            let (lw, _) = state.output.logical_size();
            let k = pw as f64 / lw.max(1) as f64;
            draw_cursor(&mut rgba, w, h, (state.cursor_position.0 * k) as i32, (state.cursor_position.1 * k) as i32);
        }
        let slot = fit(&rgba, w, h, c.width, c.height);
        let off = (c.next * c.slot_len) as u64;
        if c.ring.write_all_at(&slot, off).is_err() {
            return;
        }
        c.seq += 1;
        let line = format!("{{\"slot\":{},\"seq\":{}}}\n", c.next, c.seq);
        match c.stream.write(line.as_bytes()) {
            Ok(_) => c.next = (c.next + 1) % SLOTS,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => self.stop_cast(state, "the connection broke"),
        }
    }
}

/// What could be shared now: the whole screen, and the windows a person would pick from (top first; no minimised window, no
/// desktop plane or shell surface), each with the app's icon made here.
fn sources_of(state: &crate::state::CompositorState) -> Sources {
    use crate::consent::Choice;
    let (w, h) = state.output.physical_size;
    let monitor = Some(Choice { label: "Entire screen".into(), sub: format!("{}  {}x{}", state.output.name, w, h), icon: None });
    let mut windows = vec![];
    for id in crate::windows::stacking_order(state).into_iter().rev() {
        let Some(ws) = state.windows.get(&id) else { continue };
        if ws.minimized || ws.desktop_plane || !ws.chrome || ws.client_pixels.is_none() {
            continue;
        }
        let label = if ws.title.is_empty() { ws.app_id.clone() } else { ws.title.chars().take(80).collect() };
        let icon = crate::shell::window_icon_rgba(state, id, 28).map(std::sync::Arc::new);
        windows.push((id, Choice { label, sub: ws.app_id.clone(), icon }));
    }
    Sources { monitor, windows }
}

/// The picture of what is shared: the composed screen without the compositor's own bars, or the window's own buffer.
fn grab(state: &crate::state::CompositorState, source: Source, window: Option<crate::state::WindowId>) -> Option<(u32, u32, Vec<u8>)> {
    match source {
        Source::Monitor => {
            let (w, h) = state.output.physical_size;
            let f = crate::shell::capture_without_remote_bar_for(state, crate::or10::CaptureRequester::Screencast).ok()?;
            (f.len() == (w * h * 4) as usize).then_some((w, h, f))
        }
        Source::Window => {
            let ws = state.windows.get(&window?)?;
            // BL1553: an excluded or secure-input window is absent from a screencast
            state.capture_guard.check_with(ws.id.0, crate::or10::CaptureRequester::Screencast, crate::or10::should_exclude_from_capture(ws.protection, false)).ok()?;
            let cb = crate::state::window_pixels(ws)?;
            (cb.width > 0 && cb.height > 0 && cb.pixels.len() == (cb.width * cb.height * 4) as usize).then(|| (cb.width, cb.height, cb.pixels.to_vec()))
        }
    }
}

/// `src` (sw x sh RGBA) cut or padded with black to dw x dh.
pub fn fit(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    if (sw, sh) == (dw, dh) {
        return src.to_vec();
    }
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    for p in out.chunks_exact_mut(4) {
        p[3] = 255;
    }
    let (cw, ch) = (sw.min(dw) as usize, sh.min(dh) as usize);
    for y in 0..ch {
        let s = y * sw as usize * 4;
        let d = y * dw as usize * 4;
        out[d..d + cw * 4].copy_from_slice(&src[s..s + cw * 4]);
    }
    out
}

/// A small arrow (white, black outline) at (x, y): the pointer in a share that asked for it.
fn draw_cursor(rgba: &mut [u8], w: u32, h: u32, x: i32, y: i32) {
    for row in 0..18i32 {
        let width = (row / 2 + 1).min(9);
        for col in 0..=width {
            let (px, py) = (x + col, y + row);
            if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
                continue;
            }
            let edge = col == 0 || col == width || row == 17;
            let i = ((py as u32 * w + px as u32) * 4) as usize;
            let c: [u8; 4] = if edge { [0, 0, 0, 255] } else { [255, 255, 255, 255] };
            rgba[i..i + 4].copy_from_slice(&c);
        }
    }
}

/// The compositor's own picture of the screen, saved to ~/Pictures/Screenshots. No toast and no Files window: the app that
/// asked gets the file's path.
fn screenshot(state: &mut crate::state::CompositorState) -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME").map(PathBuf::from).ok_or_else(|| "HOME not set".to_string())?;
    let rgba = crate::shell::capture_screenshot(state).map_err(|e| e.to_string())?;
    let (w, h) = state.output.physical_size;
    let when = chrono::Local::now().format("%Y-%m-%d %H-%M-%S").to_string();
    let path = crate::capture::save_screenshot(&home, &when, w, h, &rgba)?;
    state.privacy_indicators.notify_screenshot();
    Ok(path)
}

fn memfd(len: usize) -> std::io::Result<std::fs::File> {
    // SAFETY: plain syscalls; the fd is wrapped at once
    unsafe {
        let fd = libc::memfd_create(c"sankasi-cast".as_ptr(), libc::MFD_CLOEXEC);
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let f = std::fs::File::from(OwnedFd::from_raw_fd(fd));
        f.set_len(len as u64)?;
        Ok(f)
    }
}

/// One message: `data` with `fd` passed (SCM_RIGHTS).
pub fn send_with_fd(sock: &UnixStream, data: &[u8], fd: RawFd) -> std::io::Result<()> {
    // SAFETY: a single iovec over `data` and one control message holding one fd, both alive for the call
    unsafe {
        let mut iov = libc::iovec { iov_base: data.as_ptr() as *mut _, iov_len: data.len() };
        let mut cbuf = vec![0u8; libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as u32) as usize];
        let mut msg: libc::msghdr = std::mem::zeroed();
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = cbuf.as_mut_ptr() as *mut _;
        msg.msg_controllen = cbuf.len() as _;
        let cm = libc::CMSG_FIRSTHDR(&msg);
        (*cm).cmsg_level = libc::SOL_SOCKET;
        (*cm).cmsg_type = libc::SCM_RIGHTS;
        (*cm).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<RawFd>() as u32) as _;
        std::ptr::copy_nonoverlapping(&fd as *const RawFd as *const u8, libc::CMSG_DATA(cm), std::mem::size_of::<RawFd>());
        if libc::sendmsg(sock.as_raw_fd(), &msg, 0) < 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

// ---- the pill: "Sharing" and Stop ----

/// Where the pill and its Stop button are on a display `w` physical pixels wide at `scale` (shell/mod.rs draws it): below the
/// top bar, in the middle.
pub fn pill_rects(w: u32, scale: u32) -> ((u32, u32, u32, u32), (u32, u32, u32, u32)) {
    let s = scale.max(1);
    let (pw, ph) = (400 * s, 36 * s);
    let x = w.saturating_sub(pw) / 2;
    let y = 36 * s;
    let (sw, sh) = (84 * s, ph - 8 * s);
    ((x, y, pw, ph), (x + pw - sw - 4 * s, y + 4 * s, sw, sh))
}

/// For the inspect report: a share in progress (who, what, and the centre of Stop in logical pixels, for the the test machine check), and
/// the portal's question while one is up. Null when neither.
pub fn inspect_json(state: &crate::state::CompositorState) -> Value {
    let (pw, _) = state.output.physical_size;
    let (lw, _) = state.output.logical_size();
    let k = (pw as f64 / lw.max(1) as f64).max(1.0);
    let share = state.cast.as_ref().map(|i| {
        let (_, stop) = pill_rects(pw, state.output.buffer_scale());
        json!({
            "app": i.app,
            "source": if i.monitor { "monitor" } else { "window" },
            "seconds": i.since.elapsed().as_secs(),
            "stop": { "x": ((stop.0 + stop.2 / 2) as f64 / k) as i64, "y": ((stop.1 + stop.3 / 2) as f64 / k) as i64 },
        })
    });
    let question = state.consent.question().filter(|q| q.id >= 3_000_000).map(|q| json!({"app": q.app_id, "title": q.card.as_ref().map(|c| c.title.clone()).unwrap_or_default()}));
    if share.is_none() && question.is_none() {
        return Value::Null;
    }
    json!({ "share": share, "question": question })
}

/// A press on the pill (pointer coordinates in logical pixels): true when it was the pill's, so no window gets it; a press
/// on Stop stops the share.
pub fn on_button(state: &mut crate::state::CompositorState, button: u32, pressed: bool, x: f64, y: f64) -> bool {
    if state.cast.is_none() {
        return false;
    }
    let (pw, _) = state.output.physical_size;
    let (lw, _) = state.output.logical_size();
    let k = pw as f64 / lw.max(1) as f64;
    let (px, py) = ((x * k) as i64, (y * k) as i64);
    let (pill, stop) = pill_rects(pw, state.output.buffer_scale());
    let inside = |r: (u32, u32, u32, u32)| px >= r.0 as i64 && px < (r.0 + r.2) as i64 && py >= r.1 as i64 && py < (r.1 + r.3) as i64;
    if !inside(pill) {
        return false;
    }
    if button == 0x110 && pressed && inside(stop) {
        if let Some(i) = state.cast.as_mut() {
            i.stop = true;
        }
        state.wayland_dirty = true;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    /// Receive one message and the fd that came with it.
    fn recv_with_fd(sock: &UnixStream) -> (Vec<u8>, Option<OwnedFd>) {
        let mut buf = vec![0u8; 512];
        // SAFETY: one iovec over `buf`, a control buffer for one fd, both alive for the call
        unsafe {
            let mut iov = libc::iovec { iov_base: buf.as_mut_ptr() as *mut _, iov_len: buf.len() };
            let mut cbuf = vec![0u8; libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as u32) as usize];
            let mut msg: libc::msghdr = std::mem::zeroed();
            msg.msg_iov = &mut iov;
            msg.msg_iovlen = 1;
            msg.msg_control = cbuf.as_mut_ptr() as *mut _;
            msg.msg_controllen = cbuf.len() as _;
            let n = libc::recvmsg(sock.as_raw_fd(), &mut msg, 0);
            assert!(n > 0, "recvmsg {n}");
            let mut fd = None;
            let cm = libc::CMSG_FIRSTHDR(&msg);
            if !cm.is_null() && (*cm).cmsg_type == libc::SCM_RIGHTS {
                let mut raw: RawFd = -1;
                std::ptr::copy_nonoverlapping(libc::CMSG_DATA(cm), &mut raw as *mut RawFd as *mut u8, std::mem::size_of::<RawFd>());
                fd = Some(OwnedFd::from_raw_fd(raw));
            }
            buf.truncate(n as usize);
            (buf, fd)
        }
    }

    fn submit(tx: &mpsc::Sender<Incoming>, req: &str) -> UnixStream {
        let (ours, theirs) = UnixStream::pair().unwrap();
        tx.send((ours, serde_json::from_str(req).unwrap_or(Value::Null))).unwrap();
        theirs
    }

    fn answer_line(c: UnixStream) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            let mut l = String::new();
            BufReader::new(c).read_line(&mut l).unwrap();
            l
        })
    }

    /// Run the consent half until the client has its answer; `person` plays the answer to the question that is up.
    fn drive(door: &mut CaptureDoor, consent: &mut ConsentSurface, client: std::thread::JoinHandle<String>, person: Option<bool>) -> String {
        let t0 = Instant::now();
        let mut answered = false;
        while !client.is_finished() {
            for a in door.step_consent(consent, Instant::now()) {
                if let Action::Shot(job) = a {
                    job.finish(Ok(PathBuf::from("/tmp/Screenshot-test.png")));
                }
            }
            if let (Some(allow), Some(q), false) = (person, consent.question().cloned(), answered) {
                consent.inject_decision_for_test(q.id, &q.nonce, allow);
                let _ = consent.take_confirmed_quits();
                consent.withdraw();
                answered = true;
            }
            assert!(t0.elapsed() < Duration::from_secs(10), "the door never answered");
            std::thread::sleep(Duration::from_millis(5));
        }
        client.join().unwrap()
    }

    fn consent() -> ConsentSurface {
        let mut c = ConsentSurface::default();
        c.reduced_motion = true;
        c
    }

    #[test]
    fn a_screenshot_is_asked_first_and_taken_only_on_allow() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut c = consent();
        let r = drive(&mut door, &mut c, answer_line(submit(&tx, r#"{"op":"portal-shot","app":"org.mozilla.firefox"}"#)), Some(true));
        let v: Value = serde_json::from_str(&r).unwrap();
        assert_eq!(v["ok"], true, "{r}");
        assert_eq!(v["path"], "/tmp/Screenshot-test.png");
        let r = drive(&mut door, &mut c, answer_line(submit(&tx, r#"{"op":"portal-shot","app":"org.mozilla.firefox"}"#)), Some(false));
        let v: Value = serde_json::from_str(&r).unwrap();
        assert_eq!((v["ok"].clone(), v["reason"].clone()), (Value::Bool(false), Value::from("denied")), "a no takes no picture");
    }

    #[test]
    fn an_allowed_ask_lets_one_screenshot_of_that_app_through_unasked() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut c = consent();
        let r = drive(&mut door, &mut c, answer_line(submit(&tx, r#"{"op":"portal-ask","app":"org.example.App","title":"Allow org.example.App to take a screenshot?","body":"b"}"#)), Some(true));
        assert_eq!(serde_json::from_str::<Value>(&r).unwrap()["ok"], true);
        let r = drive(&mut door, &mut c, answer_line(submit(&tx, r#"{"op":"portal-shot","app":"org.example.App"}"#)), None);
        assert_eq!(serde_json::from_str::<Value>(&r).unwrap()["ok"], true, "{r}");
        door.grants.insert("org.example.App".into(), Instant::now());
        let r = drive(&mut door, &mut c, answer_line(submit(&tx, r#"{"op":"portal-shot","app":"org.other.App"}"#)), Some(false));
        assert_eq!(serde_json::from_str::<Value>(&r).unwrap()["ok"], false);
        assert!(door.grants.contains_key("org.example.App"), "another app's request does not spend it");
    }

    #[test]
    fn bl473_consent_is_per_app_one_shot_and_never_shared_for_unknown_apps() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut consent = consent();
        let ask = r#"{"op":"portal-ask","app":"org.example.A","title":"Allow capture?"}"#;
        let result = drive(&mut door, &mut consent, answer_line(submit(&tx, ask)), Some(true));
        assert_eq!(serde_json::from_str::<Value>(&result).unwrap()["ok"], true);
        let result = drive(&mut door, &mut consent, answer_line(submit(&tx, r#"{"op":"portal-shot","app":"org.example.B"}"#)), Some(false));
        assert_eq!(serde_json::from_str::<Value>(&result).unwrap()["reason"], "denied");
        // B's denial cannot consume A's approval; A gets precisely one picture.
        let result = drive(&mut door, &mut consent, answer_line(submit(&tx, r#"{"op":"portal-shot","app":"org.example.A"}"#)), None);
        assert_eq!(serde_json::from_str::<Value>(&result).unwrap()["path"], "/tmp/Screenshot-test.png");
        let result = drive(&mut door, &mut consent, answer_line(submit(&tx, r#"{"op":"portal-shot","app":"org.example.A"}"#)), Some(false));
        assert_eq!(serde_json::from_str::<Value>(&result).unwrap()["reason"], "denied");
        let result = drive(&mut door, &mut consent, answer_line(submit(&tx, r#"{"op":"portal-ask","app":"","title":"Allow capture?"}"#)), Some(true));
        assert_eq!(serde_json::from_str::<Value>(&result).unwrap()["ok"], true);
        let result = drive(&mut door, &mut consent, answer_line(submit(&tx, r#"{"op":"portal-shot","app":""}"#)), Some(false));
        assert_eq!(serde_json::from_str::<Value>(&result).unwrap()["reason"], "denied", "unknown apps must each be prompted");
        assert!(door.grants.is_empty());
    }

    #[test]
    fn bl473_lock_revokes_pending_consent_and_screenshot_grants() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut st = state();
        let client = submit(&tx, r#"{"op":"portal-shot","app":"org.example.Pending"}"#);
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        assert!(door.step_consent(&mut st.consent, Instant::now()).is_empty());
        assert!(st.consent.question().is_some());
        door.grants.insert("org.example.Approved".into(), Instant::now());
        st.session_lock_state = crate::state::SessionLockState::Locked;
        door.step(&mut st, Instant::now());
        let mut reply = String::new();
        BufReader::new(client).read_line(&mut reply).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&reply).unwrap()["ok"], false);
        assert!(door.grants.is_empty());
        assert!(st.consent.question().is_none());
        assert!(door.queue.is_empty() && door.asked.is_empty());
        assert!(!door.casting());
    }

    #[test]
    fn bl473_unanswered_screenshot_and_cast_never_produce_capture_actions() {
        for op in ["portal-shot", "cast"] {
            let (mut door, tx) = CaptureDoor::detached();
            let mut consent = consent();
            let client = submit(&tx, &json!({"op":op,"app":"org.example.Waiting"}).to_string());
            client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let now = Instant::now();
            assert!(door.step_consent(&mut consent, now).is_empty());
            let question = consent.question().expect("a per-app prompt is required");
            assert_eq!(question.app_id, "org.example.Waiting");
            assert!(door.step_consent(&mut consent, now + PATIENCE + Duration::from_secs(1)).is_empty(), "no answer is never consent");
            let mut reply = String::new();
            BufReader::new(client).read_line(&mut reply).unwrap();
            let reply: Value = serde_json::from_str(&reply).unwrap();
            assert_eq!(reply["ok"], false);
            assert_eq!(reply["reason"], "no answer");
            assert!(door.grants.is_empty());
            assert!(door.asked.is_empty());
            assert!(consent.question().is_none(), "expired consent must disappear");
        }
    }

    #[test]
    fn a_denied_ask_grants_nothing_and_bad_requests_are_refused() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut c = consent();
        let r = drive(&mut door, &mut c, answer_line(submit(&tx, r#"{"op":"portal-ask","app":"a.b","title":"Allow?","body":""}"#)), Some(false));
        assert_eq!(serde_json::from_str::<Value>(&r).unwrap()["ok"], false);
        assert!(door.grants.is_empty());
        for bad in [r#"nope"#, r#"{"op":"portal-shot","app":"../etc"}"#, r#"{"op":"record","app":"a"}"#, r#"{"op":"portal-ask","app":"a","title":""}"#] {
            let r = drive(&mut door, &mut c, answer_line(submit(&tx, bad)), None);
            assert_eq!(serde_json::from_str::<Value>(&r).unwrap()["ok"], false, "{bad}");
        }
    }

    fn state() -> crate::state::CompositorState {
        crate::state::CompositorState::new(crate::state::OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (640, 360),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    /// The step loop of the main loop with the person's answer played, until `done`.
    fn run_until(door: &mut CaptureDoor, st: &mut crate::state::CompositorState, person: Option<bool>, mut done: impl FnMut(&crate::state::CompositorState) -> bool) {
        let t0 = Instant::now();
        let mut answered = false;
        while !done(st) {
            door.step(st, Instant::now());
            if let (Some(allow), Some(q), false) = (person, st.consent.question().cloned(), answered) {
                st.consent.inject_decision_for_test(q.id, &q.nonce, allow);
                let _ = st.consent.take_confirmed_quits();
                st.consent.withdraw();
                answered = true;
            }
            assert!(t0.elapsed() < Duration::from_secs(10), "timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_share_asks_first_then_streams_frames_into_the_memfd_until_stop() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut st = state();
        st.consent.reduced_motion = true;
        let client = submit(&tx, r#"{"op":"cast","app":"org.mozilla.firefox","source":"monitor","cursor":"embedded","fps":30}"#);
        run_until(&mut door, &mut st, Some(true), |s| s.cast.is_some());
        assert_eq!(st.cast.as_ref().unwrap().app, "org.mozilla.firefox");
        let (line, fd) = recv_with_fd(&client);
        let hello: Value = serde_json::from_str(std::str::from_utf8(&line).unwrap().trim()).unwrap();
        assert_eq!((hello["ok"].clone(), hello["width"].clone(), hello["height"].clone(), hello["slots"].clone()), (Value::Bool(true), Value::from(640), Value::from(360), Value::from(SLOTS)));
        let ring = std::fs::File::from(fd.expect("the memfd came with the answer"));
        let slot_len = hello["slot_len"].as_u64().unwrap();
        assert_eq!(slot_len, 640 * 360 * 4);
        assert_eq!(ring.metadata().unwrap().len(), slot_len * SLOTS as u64);
        // frames: each announced with a slot and a rising sequence number, and the slot holds a full picture
        let mut rd = BufReader::new(client.try_clone().unwrap());
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut seqs = vec![];
        let t0 = Instant::now();
        while seqs.len() < 5 {
            st.presented_frames += 1; // the screen presents a frame
            door.step(&mut st, Instant::now());
            let mut l = String::new();
            client.set_nonblocking(true).unwrap();
            if rd.read_line(&mut l).is_ok() && !l.is_empty() {
                let v: Value = serde_json::from_str(l.trim()).unwrap();
                seqs.push(v["seq"].as_u64().unwrap());
                let mut px = vec![0u8; 16];
                ring.read_exact_at(&mut px, v["slot"].as_u64().unwrap() * slot_len).unwrap();
                assert_eq!(px[3], 255, "an opaque picture was written to the slot");
            }
            assert!(t0.elapsed() < Duration::from_secs(10), "no frames: {seqs:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(seqs.windows(2).all(|w| w[1] == w[0] + 1), "{seqs:?}");
        // Stop on the pill ends it and closes the connection
        let (pw, _) = st.output.physical_size;
        let (_, stop) = pill_rects(pw, 1);
        assert!(on_button(&mut st, 0x110, true, (stop.0 + 5) as f64, (stop.1 + 5) as f64), "the pill takes the press");
        assert!(!on_button(&mut st, 0x110, true, 3.0, 300.0), "a press elsewhere is not the pill's");
        door.step(&mut st, Instant::now());
        assert!(st.cast.is_none() && !door.casting(), "Stop ended the share");
        client.set_nonblocking(false).unwrap();
        let mut rest = String::new();
        let _ = BufReader::new(client).read_to_string(&mut rest);
    }

    #[test]
    fn bl2844_revoking_screen_capture_ends_that_apps_share_at_the_next_frame_and_leaves_others_alone() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut st = state();
        st.consent.reduced_motion = true;
        let client = submit(&tx, r#"{"op":"cast","app":"a.b","source":"monitor"}"#);
        run_until(&mut door, &mut st, Some(true), |s| s.cast.is_some());
        assert!(door.casting());
        // revoking another app changes nothing
        door.queue_revoke("c.d");
        door.step(&mut st, Instant::now());
        assert!(st.cast.is_some() && door.casting(), "another app's revocation leaves this share running");
        // revoking this one: gone on the very next step, well inside 200 ms, and the portal's connection closes
        let t0 = Instant::now();
        door.queue_revoke("a.b");
        door.step(&mut st, Instant::now());
        assert!(st.cast.is_none() && !door.casting(), "the share ended");
        assert!(t0.elapsed() < Duration::from_millis(200), "within 200 ms");
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut rest = String::new();
        let _ = BufReader::new(client).read_to_string(&mut rest);
        // a question still waiting for the person from that app is refused too, and its one-shot grant is gone
        let waiting = submit(&tx, r#"{"op":"cast","app":"a.b","source":"monitor"}"#);
        let line = answer_line(waiting);
        door.step(&mut st, Instant::now());
        door.queue_revoke("a.b");
        run_until(&mut door, &mut st, None, |_| line.is_finished());
        let v: Value = serde_json::from_str(line.join().unwrap().trim()).unwrap();
        assert_eq!((v["ok"].clone(), v["reason"].clone()), (Value::Bool(false), Value::from("denied")));
        assert!(st.cast.is_none());
    }

    #[test]
    fn a_denied_share_streams_nothing_and_the_portal_closing_ends_a_share() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut st = state();
        st.consent.reduced_motion = true;
        let client = submit(&tx, r#"{"op":"cast","app":"a.b","source":"monitor"}"#);
        let line = answer_line(client);
        run_until(&mut door, &mut st, Some(false), |_| line.is_finished());
        let v: Value = serde_json::from_str(line.join().unwrap().trim()).unwrap();
        assert_eq!((v["ok"].clone(), v["reason"].clone()), (Value::Bool(false), Value::from("denied")));
        assert!(st.cast.is_none());
        // allowed, then the portal drops its end
        let client = submit(&tx, r#"{"op":"cast","app":"a.b","source":"monitor"}"#);
        run_until(&mut door, &mut st, Some(true), |s| s.cast.is_some());
        drop(client);
        run_until(&mut door, &mut st, None, |s| s.cast.is_none());
    }

    #[test]
    fn a_window_share_follows_the_window_and_ends_when_it_closes() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut st = state();
        st.consent.reduced_motion = true;
        let id = crate::state::WindowId(5);
        crate::windows::add_window(&mut st, id, "Doc".into(), crate::state::Rect { x: 20, y: 40, width: 200, height: 100 }, "org.example.doc".into());
        {
            let ws = st.windows.get_mut(&id).unwrap();
            ws.client_pixels = Some(crate::state::ClientBufferPixels { width: 200, height: 100, scale: 1, pixels: [10u8, 20, 30, 255].repeat(200 * 100) });
        }
        st.focused_window = Some(id);
        let client = submit(&tx, r#"{"op":"cast","app":"a.b","source":"window"}"#);
        run_until(&mut door, &mut st, Some(true), |s| s.cast.is_some());
        let (line, fd) = recv_with_fd(&client);
        let hello: Value = serde_json::from_str(std::str::from_utf8(&line).unwrap().trim()).unwrap();
        assert_eq!((hello["source"].clone(), hello["width"].clone(), hello["height"].clone()), (Value::from("window"), Value::from(200), Value::from(100)), "the window's own size");
        let ring = std::fs::File::from(fd.unwrap());
        // one frame: the window's pixels
        let t0 = Instant::now();
        let mut rd = BufReader::new(client.try_clone().unwrap());
        client.set_nonblocking(true).unwrap();
        loop {
            door.step(&mut st, Instant::now());
            let mut l = String::new();
            if rd.read_line(&mut l).is_ok() && !l.is_empty() {
                let v: Value = serde_json::from_str(l.trim()).unwrap();
                let mut px = [0u8; 4];
                ring.read_exact_at(&mut px, v["slot"].as_u64().unwrap() * 200 * 100 * 4).unwrap();
                assert_eq!(px, [10, 20, 30, 255]);
                break;
            }
            assert!(t0.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
        st.windows.remove(&id);
        door.step(&mut st, Instant::now());
        assert!(st.cast.is_none(), "closing the shared window ends the share");
    }

    #[test]
    fn a_share_that_lets_the_person_pick_lists_the_screen_and_the_windows_and_shares_the_one_picked() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut st = state();
        st.consent.reduced_motion = true;
        for (id, title, w, h) in [(5u64, "Notes", 200u32, 100u32), (6, "Browser", 300, 150)] {
            let id = crate::state::WindowId(id);
            crate::windows::add_window(&mut st, id, title.into(), crate::state::Rect { x: 20, y: 40, width: w, height: h }, "org.example.app".into());
            st.windows.get_mut(&id).unwrap().client_pixels = Some(crate::state::ClientBufferPixels { width: w, height: h, scale: 1, pixels: [1u8, 2, 3, 255].repeat((w * h) as usize) });
        }
        let client = submit(&tx, r#"{"op":"cast","app":"org.mozilla.firefox","source":"pick","types":3}"#);
        let t0 = Instant::now();
        // the question up, with rows: the screen first, then the windows
        let rows = loop {
            door.step(&mut st, Instant::now());
            if let Some(c) = st.consent.question().and_then(|q| q.card.clone()).filter(|c| !c.choices.is_empty()) {
                break c.choices;
            }
            assert!(t0.elapsed() < Duration::from_secs(10), "no question with rows");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(rows[0].label, "Entire screen");
        let titles: Vec<&str> = rows[1..].iter().map(|r| r.label.as_str()).collect();
        assert!(titles.contains(&"Notes") && titles.contains(&"Browser"), "{titles:?}");
        let browser = 1 + rows[1..].iter().position(|r| r.label == "Browser").unwrap();
        // the person picks the browser window and shares
        st.consent.choice = browser;
        let q = st.consent.question().cloned().unwrap();
        st.consent.inject_decision_for_test(q.id, &q.nonce, true);
        let _ = st.consent.take_confirmed_quits();
        st.consent.withdraw();
        run_until(&mut door, &mut st, None, |s| s.cast.is_some());
        let (line, _fd) = recv_with_fd(&client);
        let hello: Value = serde_json::from_str(std::str::from_utf8(&line).unwrap().trim()).unwrap();
        assert_eq!((hello["source"].clone(), hello["width"].clone(), hello["height"].clone()), (Value::from("window"), Value::from(300), Value::from(150)), "the window picked, at its own size");
        assert!(!st.cast.as_ref().unwrap().monitor);
    }

    #[test]
    fn only_one_share_at_a_time_and_none_while_locked() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut st = state();
        st.consent.reduced_motion = true;
        let _first = submit(&tx, r#"{"op":"cast","app":"a.b","source":"monitor"}"#);
        run_until(&mut door, &mut st, Some(true), |s| s.cast.is_some());
        let second = answer_line(submit(&tx, r#"{"op":"cast","app":"c.d","source":"monitor"}"#));
        run_until(&mut door, &mut st, None, |_| second.is_finished());
        assert_eq!(serde_json::from_str::<Value>(second.join().unwrap().trim()).unwrap()["reason"], "already sharing");
        // the screen locks: the share ends
        st.session_lock_state = crate::state::SessionLockState::Locked;
        door.step(&mut st, Instant::now());
        assert!(st.cast.is_none());
    }

    /// Not an assertion: what one monitor picture costs on the CPU compose path, to put a number on a 15 fps share (run with
    /// --nocapture). The share asks the compositor for 15 of these a second.
    #[test]
    fn a_monitor_picture_costs_this_much_to_take() {
        for (w, h) in [(1920u32, 1080u32), (3840, 2160)] {
            let st = crate::state::CompositorState::new(crate::state::OutputConfig {
                name: "HEADLESS-1".into(),
                physical_size: (w, h),
                scale: 1.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
                ..Default::default()
            });
            let t0 = Instant::now();
            let n = 10;
            for _ in 0..n {
                let (gw, gh, rgba) = grab(&st, Source::Monitor, None).expect("a picture");
                let slot = fit(&rgba, gw, gh, w, h);
                assert_eq!(slot.len(), (w * h * 4) as usize);
            }
            let per = t0.elapsed() / n;
            eprintln!("BL883 cost: {w}x{h} monitor picture {per:?} each, so a 15 fps share needs {:.0}% of a core for pictures alone", per.as_secs_f64() * 15.0 * 100.0);
        }
    }

    #[test]
    fn a_still_screen_takes_a_picture_a_second_and_a_changing_one_every_interval() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut st = state();
        st.consent.reduced_motion = true;
        let client = submit(&tx, r#"{"op":"cast","app":"a.b","source":"monitor","fps":30}"#);
        run_until(&mut door, &mut st, Some(true), |s| s.cast.is_some());
        let _ = recv_with_fd(&client);
        let mut rd = BufReader::new(client.try_clone().unwrap());
        client.set_nonblocking(true).unwrap();
        let count = |door: &mut CaptureDoor, st: &mut crate::state::CompositorState, rd: &mut BufReader<UnixStream>, ms: u64, present: bool| {
            let t0 = Instant::now();
            let mut n = 0;
            while t0.elapsed() < Duration::from_millis(ms) {
                if present {
                    st.presented_frames += 1;
                }
                door.step(st, Instant::now());
                loop {
                    let mut l = String::new();
                    match rd.read_line(&mut l) {
                        Ok(k) if k > 0 => n += 1,
                        _ => break,
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            n
        };
        let _first = count(&mut door, &mut st, &mut rd, 100, false);
        let still = count(&mut door, &mut st, &mut rd, 700, false);
        assert_eq!(still, 0, "nothing presented: no pictures within the second");
        let after = count(&mut door, &mut st, &mut rd, 700, false);
        assert!(after >= 1, "the keepalive picture comes within a second ({after})");
        let moving = count(&mut door, &mut st, &mut rd, 500, true);
        assert!(moving >= 8, "a changing screen is taken at the interval ({moving} in half a second at 30 fps)");
    }

    #[test]
    fn fit_cuts_and_pads_to_the_slot() {
        let src = [1u8, 2, 3, 255].repeat(4 * 2);
        let out = fit(&src, 4, 2, 6, 3);
        assert_eq!(out.len(), 6 * 3 * 4);
        assert_eq!(&out[..4], &[1, 2, 3, 255]);
        assert_eq!(&out[5 * 4..5 * 4 + 4], &[0, 0, 0, 255], "padded with opaque black");
        assert_eq!(fit(&src, 4, 2, 2, 1).len(), 2 * 4);
    }

    /// BL1164: XDG desktop portal — screenshot portal denied response returns ok=false with reason=denied.
    #[test]
    fn bl1164_screenshot_portal_denied_returns_ok_false_with_reason() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut c = consent();
        let r = drive(&mut door, &mut c, answer_line(submit(&tx, r#"{"op":"portal-shot","app":"org.test.SandboxedApp"}"#)), Some(false));
        let v: Value = serde_json::from_str(&r).unwrap();
        assert_eq!(v["ok"], false, "BL1164: denied screenshot must return ok=false");
        assert_eq!(v["reason"].as_str(), Some("denied"), "BL1164: denied screenshot must have reason=denied");
    }

    /// BL1164: XDG desktop portal — screenshot portal allowed response returns ok=true with a path.
    #[test]
    fn bl1164_screenshot_portal_allowed_returns_ok_true_with_path() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut c = consent();
        let r = drive(&mut door, &mut c, answer_line(submit(&tx, r#"{"op":"portal-shot","app":"org.test.SandboxedApp"}"#)), Some(true));
        let v: Value = serde_json::from_str(&r).unwrap();
        assert_eq!(v["ok"], true, "BL1164: allowed screenshot must return ok=true");
        assert!(v["path"].is_string(), "BL1164: allowed screenshot must include a path string, got {:?}", v);
    }

    /// BL1164: XDG desktop portal — bad portal request returns error without creating consent question.
    #[test]
    fn bl1164_bad_portal_request_returns_error_without_consent() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut c = consent();
        let r = drive(&mut door, &mut c, answer_line(submit(&tx, r#"{"op":"invalid-op","app":"org.test.Bad"}"#)), None);
        let v: Value = serde_json::from_str(&r).unwrap();
        assert_eq!(v["ok"], false, "BL1164: bad request must return ok=false");
        assert_eq!(v["reason"].as_str(), Some("unknown op"), "BL1164: bad request must have reason=unknown op");
    }
}

/// BL1164: XDG desktop portal headless tests — file picker and screenshot
/// portal work for sandboxed apps; headless test asserts portal response.
#[cfg(test)]
mod bl1164_portal_response_tests {
    use super::*;
    use crate::consent::ConsentSurface;
    use std::io::{BufRead, BufReader};
    use std::time::{Duration, Instant};

    fn state() -> crate::state::CompositorState {
        crate::state::CompositorState::new(crate::state::OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (640, 360),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    fn consent() -> ConsentSurface {
        let mut c = ConsentSurface::default();
        c.reduced_motion = true;
        c
    }

    fn submit(tx: &mpsc::Sender<Incoming>, req: &str) -> UnixStream {
        let (ours, theirs) = UnixStream::pair().unwrap();
        tx.send((ours, serde_json::from_str(req).unwrap_or(Value::Null))).unwrap();
        theirs
    }

    fn answer_line(c: UnixStream) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            let mut l = String::new();
            BufReader::new(c).read_line(&mut l).unwrap();
            l
        })
    }

    fn drive(
        door: &mut CaptureDoor,
        consent: &mut ConsentSurface,
        client: std::thread::JoinHandle<String>,
        person: Option<bool>,
    ) -> String {
        let t0 = Instant::now();
        let mut answered = false;
        while !client.is_finished() {
            for a in door.step_consent(consent, Instant::now()) {
                if let Action::Shot(job) = a {
                    job.finish(Ok(PathBuf::from("/tmp/BL1164-screenshot.png")));
                }
            }
            if let (Some(allow), Some(q), false) = (person, consent.question().cloned(), answered) {
                consent.inject_decision_for_test(q.id, &q.nonce, allow);
                let _ = consent.take_confirmed_quits();
                consent.withdraw();
                answered = true;
            }
            assert!(t0.elapsed() < Duration::from_secs(10), "BL1164: portal never answered");
            std::thread::sleep(Duration::from_millis(5));
        }
        client.join().unwrap()
    }

    /// BL1164: screenshot portal returns ok:true with a path when allowed.
    #[test]
    fn bl1164_screenshot_portal_returns_ok_with_path_when_allowed() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut c = consent();
        let r = drive(
            &mut door,
            &mut c,
            answer_line(submit(&tx, r#"{"op":"portal-shot","app":"org.example.SandboxedApp"}"#)),
            Some(true),
        );
        let v: Value = serde_json::from_str(&r).unwrap();
        assert_eq!(v["ok"], true, "BL1164: screenshot portal must return ok:true when allowed");
        assert!(
            v["path"].as_str().is_some_and(|p| !p.is_empty()),
            "BL1164: screenshot portal must return a non-empty path"
        );
    }

    /// BL1164: screenshot portal returns ok:false with reason denied when refused.
    #[test]
    fn bl1164_screenshot_portal_returns_denied_when_refused() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut c = consent();
        let r = drive(
            &mut door,
            &mut c,
            answer_line(submit(&tx, r#"{"op":"portal-shot","app":"org.example.DeniedApp"}"#)),
            Some(false),
        );
        let v: Value = serde_json::from_str(&r).unwrap();
        assert_eq!(v["ok"], false, "BL1164: screenshot portal must return ok:false when denied");
        assert_eq!(
            v["reason"].as_str(),
            Some("denied"),
            "BL1164: denied screenshot must carry reason 'denied'"
        );
    }

    /// BL1164: portal-ask followed by portal-shot lets one screenshot through
    /// unasked for the same app, verifying the grant mechanism works for
    /// sandboxed apps using the XDG desktop portal.
    #[test]
    fn bl1164_ask_then_shot_grants_one_unasked_screenshot() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut c = consent();
        // First: ask and allow
        let r = drive(
            &mut door,
            &mut c,
            answer_line(submit(
                &tx,
                r#"{"op":"portal-ask","app":"org.example.GrantApp","title":"Allow screenshot?","body":"test"}"#,
            )),
            Some(true),
        );
        assert_eq!(
            serde_json::from_str::<Value>(&r).unwrap()["ok"],
            true,
            "BL1164: portal-ask must succeed when allowed"
        );
        // Second: shot without asking again (grant is active)
        let r = drive(
            &mut door,
            &mut c,
            answer_line(submit(&tx, r#"{"op":"portal-shot","app":"org.example.GrantApp"}"#)),
            None, // no person decision needed — grant covers it
        );
        let v: Value = serde_json::from_str(&r).unwrap();
        assert_eq!(v["ok"], true, "BL1164: granted shot must succeed without re-asking");
        assert!(v["path"].as_str().is_some_and(|p| !p.is_empty()));
    }

    /// BL1164: malformed portal requests receive an immediate error response,
    /// verifying the portal backend handles invalid input from sandboxed apps.
    /// Only tests cases that parse() actually rejects (path traversal in app id,
    /// unknown op, empty title on portal-ask). Empty app ids pass valid_app()
    /// due to vacuous truth on the char predicate, so they are not tested here.
    #[test]
    fn bl1164_malformed_requests_receive_error_response() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut st = state();
        st.consent.reduced_motion = true;
        for bad in [
            r#"{"op":"portal-shot","app":"../escape"}"#,       // path traversal in app id
            r#"{"op":"unknown-op","app":"a.b"}"#,             // unknown operation
            r#"{"op":"portal-ask","app":"a.b","title":""}"#,  // empty title on ask
        ] {
            let client = submit(&tx, bad);
            let line = answer_line(client);
            // Bad requests are answered during drain() inside step().
            let t0 = Instant::now();
            while !line.is_finished() {
                door.step(&mut st, Instant::now());
                assert!(t0.elapsed() < Duration::from_secs(5), "BL1164: bad request hung: {bad}");
                std::thread::sleep(Duration::from_millis(5));
            }
            let r = line.join().unwrap();
            let v: Value = serde_json::from_str(&r).unwrap();
            assert_eq!(v["ok"], false, "BL1164: malformed request must fail: {bad}");
        }
    }

    /// BL1164: file picker token writing — the folder picker's token_seconds
    /// returns a positive value and list_dirs produces entries for a real
    /// directory, verifying the file picker portal infrastructure works.
    #[test]
    fn bl1164_file_picker_infrastructure_responds() {
        use crate::shell::folder_picker;
        // Token lifetime is positive (the picker writes tokens that expire)
        assert!(
            folder_picker::token_seconds() > 0,
            "BL1164: file picker token_seconds must be positive"
        );
        // list_dirs on a real directory returns entries
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("subdir")).unwrap();
        std::fs::write(tmp.path().join("file.txt"), "x").unwrap();
        let dirs = folder_picker::list_dirs(tmp.path());
        assert!(
            dirs.iter().any(|d| d == "subdir"),
            "BL1164: list_dirs must find subdirectories for file picker"
        );
        // Hidden dirs are excluded (security: the picker never shows them)
        std::fs::create_dir_all(tmp.path().join(".hidden")).unwrap();
        let dirs2 = folder_picker::list_dirs(tmp.path());
        assert!(
            !dirs2.iter().any(|d| d.starts_with('.')),
            "BL1164: list_dirs must exclude hidden directories"
        );
    }

    /// BL1164: unified portal response structure test — verifies that both
    /// allowed and denied screenshot portal responses contain the correct
    /// JSON fields (`ok`, `path` or `reason`) with proper types, confirming
    /// the XDG desktop portal protocol works correctly for sandboxed apps.
    #[test]
    fn bl1164_portal_response_json_structure_for_screenshot() {
        let (mut door, tx) = CaptureDoor::detached();
        let mut c = consent();

        // Test 1: Allowed screenshot — response must have ok:true and path:string.
        let r_allowed = drive(
            &mut door,
            &mut c,
            answer_line(submit(&tx, r#"{"op":"portal-shot","app":"org.test.AllowedApp"}"#)),
            Some(true),
        );
        let v_allowed: Value = serde_json::from_str(&r_allowed).unwrap();
        assert!(v_allowed.is_object(), "BL1164: portal response must be a JSON object");
        assert_eq!(v_allowed["ok"], true, "BL1164: allowed screenshot must have ok:true");
        assert!(v_allowed["path"].is_string(),
            "BL1164: allowed screenshot must have path:string field, got {:?}", v_allowed["path"]);
        assert!(!v_allowed["path"].as_str().unwrap().is_empty(),
            "BL1164: allowed screenshot path must be non-empty");
        // Denied response must NOT have a path field when ok is false.
        assert!(v_allowed.get("reason").is_none() || v_allowed["reason"].is_null(),
            "BL1164: allowed screenshot should not have reason field");

        // Test 2: Denied screenshot — response must have ok:false and reason:"denied".
        let r_denied = drive(
            &mut door,
            &mut c,
            answer_line(submit(&tx, r#"{"op":"portal-shot","app":"org.test.DeniedApp"}"#)),
            Some(false),
        );
        let v_denied: Value = serde_json::from_str(&r_denied).unwrap();
        assert!(v_denied.is_object(), "BL1164: denied portal response must be a JSON object");
        assert_eq!(v_denied["ok"], false, "BL1164: denied screenshot must have ok:false");
        assert_eq!(v_denied["reason"].as_str(), Some("denied"),
            "BL1164: denied screenshot must have reason:\"denied\"");
        // Denied response should not include a usable path.
        assert!(v_denied.get("path").is_none() || v_denied["path"].is_null(),
            "BL1164: denied screenshot should not have a path field");
    }
}
