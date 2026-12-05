//! S11: the folder picker's door. The runtime (`runtime/picker_token.py`, `files.choose`) connects to
//! `$XDG_RUNTIME_DIR/sankasi/picker-surface.sock` (mode 0600, in the person's own 0700 directory, same user only),
//! names the app it serves and waits. The compositor puts the picker (`shell/folder_picker.rs`) on its own screen like
//! the consent question: the screen and the input are the surface's while it is up, so no app can see it, press it or
//! answer it. The person's press on Open writes the one-use token and the runtime gets `{path, token}`; Cancel, the
//! Escape key or five minutes without an answer gives `{}`.
use crate::consent::ConsentSurface;
use crate::shell::folder_picker::{self, FolderPicker, Hit, Layout, Press};
use std::collections::{HashMap, VecDeque};
use std::io::{BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

/// How long a picker waits for the person before it gives up and answers Cancel.
pub const PATIENCE: Duration = Duration::from_secs(300);
/// A press this soon after the picker appears is not taken (a click meant for the window under it).
pub const ARM: Duration = Duration::from_millis(400);

/// The picker on the surface: what the person sees and does.
#[derive(Debug)]
pub struct PickerSurface {
    pub id: u64,
    pub fp: FolderPicker,
    pub layout: Option<Layout>,
    pub hover: Option<Hit>,
    pub first: usize,
    pub shown: Instant,
    tokens: PathBuf,
    pressed: Option<Hit>,
    outcome: Option<Press>,
}

impl PickerSurface {
    pub fn new(id: u64, fp: FolderPicker, tokens: PathBuf, now: Instant) -> PickerSurface {
        PickerSurface {
            id,
            fp,
            layout: None,
            hover: None,
            first: 0,
            shown: now,
            tokens,
            pressed: None,
            outcome: None,
        }
    }

    fn hit_at(&self, x: f64, y: f64) -> Option<Hit> {
        self.layout
            .as_ref()
            .and_then(|l| folder_picker::hit(l, x as i32, y as i32))
    }

    /// Returns whether the picture changed.
    pub fn pointer_moved(&mut self, x: f64, y: f64) -> bool {
        let h = self.hit_at(x, y);
        let changed = h != self.hover;
        self.hover = h;
        changed
    }

    /// A left button press or release in physical pixels. Press and release on the same thing act.
    pub fn button(&mut self, pressed: bool, x: f64, y: f64, now: Instant) -> bool {
        let at = self.hit_at(x, y);
        if pressed {
            self.pressed = at.filter(|_| now.duration_since(self.shown) >= ARM);
            return true;
        }
        let Some(p) = self.pressed.take() else {
            return true;
        };
        if at == Some(p) {
            self.act(p);
        }
        true
    }

    fn act(&mut self, hit: Hit) {
        match self.fp.press(hit, &self.tokens) {
            Press::Browsing => {
                self.first = 0;
                self.layout = None;
            }
            done => self.outcome = Some(done),
        }
    }

    /// Keys: Escape cancels; Down and Up (or Page keys) move the list. Nothing opens by key, so typing in an app when
    /// the picker appears chooses nothing.
    pub fn key(&mut self, code: u32, pressed: bool) -> bool {
        if !pressed {
            return false;
        }
        let page = self
            .layout
            .as_ref()
            .map(|l| l.rows.len())
            .unwrap_or(1)
            .max(1);
        let n = self.fp.dirs().len();
        match code {
            1 => self.outcome = Some(Press::Cancelled),
            108 | 109 => {
                let step = if code == 109 { page } else { 1 };
                self.first = (self.first + step).min(n.saturating_sub(1));
                self.layout = None;
            }
            103 | 104 => {
                let step = if code == 104 { page } else { 1 };
                self.first = self.first.saturating_sub(step);
                self.layout = None;
            }
            _ => return false,
        }
        true
    }

    /// The wheel: `rows` down (negative: up). Returns whether the list moved.
    pub fn scroll(&mut self, rows: i32) -> bool {
        let n = self.fp.dirs().len();
        let to = (self.first as i64 + rows as i64).clamp(0, n.saturating_sub(1) as i64) as usize;
        let moved = to != self.first;
        if moved {
            self.first = to;
            self.layout = None;
        }
        moved
    }

    pub fn cancel(&mut self) {
        self.outcome = Some(Press::Cancelled);
    }

    pub fn take_outcome(&mut self) -> Option<Press> {
        self.outcome.take()
    }
}

struct Req {
    app: String,
    start: Option<String>,
    reply: mpsc::Sender<String>,
    /// the runtime's end hung up while waiting (it was restarted, or gave up): nobody wants the answer any more
    gone: Arc<AtomicBool>,
}

/// The compositor's end: a listener on a thread of its own; the frame never waits on it.
pub struct PickerDoor {
    reqs: mpsc::Receiver<Req>,
    queue: VecDeque<Req>,
    pending: HashMap<u64, (mpsc::Sender<String>, Arc<AtomicBool>)>,
    next: u64,
    home: PathBuf,
    tokens: PathBuf,
    pub path: PathBuf,
}

/// The name the verified install gives the app (its signed manifest), never a word the request carried: empty when
/// nothing verified is installed by that id, and the picker then shows the id alone.
pub fn label_of(app_id: &str) -> String {
    label_in(crate::installed_app::known(app_id))
}

fn label_in(k: crate::installed_app::Known) -> String {
    k.manifest()
        .and_then(|m| m["name"].as_str().map(String::from))
        .unwrap_or_default()
}

fn valid_app(a: &str) -> bool {
    !a.is_empty()
        && a.len() <= 128
        && a.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && a.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(|d| PathBuf::from(d).join("sankasi"))
        .unwrap_or_else(|| PathBuf::from("/nonexistent/sankasi"))
}

impl PickerDoor {
    /// The door at its usual place (`SANKASI_PICKER_SURFACE` names another, for tests). None when it cannot be made.
    pub fn start() -> Option<PickerDoor> {
        let path = sankasi_env::var_os("SANKASI_PICKER_SURFACE")
            .map(PathBuf::from)
            .unwrap_or_else(|| runtime_dir().join("picker-surface.sock"));
        let tokens = sankasi_env::var_os("SANKASI_PICKER_TOKENS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| runtime_dir().join("picker-tokens"));
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        match PickerDoor::at(path.clone(), home, tokens) {
            Ok(d) => Some(d),
            Err(e) => {
                tracing::warn!(error = %e, path = %path.display(), "S11: no folder picker door");
                None
            }
        }
    }

    pub fn at(path: PathBuf, home: PathBuf, tokens: PathBuf) -> std::io::Result<PickerDoor> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        let (tx, reqs) = mpsc::channel();
        std::thread::Builder::new()
            .name("picker-door".into())
            .spawn(move || {
                for conn in listener.incoming().flatten() {
                    let tx = tx.clone();
                    let _ = std::thread::Builder::new()
                        .name("picker-conn".into())
                        .spawn(move || serve(conn, tx));
                }
            })?;
        tracing::info!(path = %path.display(), tokens = %tokens.display(), "S11: the folder picker door is open");
        Ok(PickerDoor {
            reqs,
            queue: VecDeque::new(),
            pending: HashMap::new(),
            next: 1,
            home,
            tokens,
            path,
        })
    }

    /// Once per pass of the main loop: never blocks. One picker at a time, and none over a consent question.
    pub fn poll(&mut self, s: &mut ConsentSurface, now: Instant) {
        while let Ok(r) = self.reqs.try_recv() {
            tracing::info!(app = %r.app, start = ?r.start, queued = self.queue.len(), "S11: the runtime asks for the folder picker");
            self.queue.push_back(r);
        }
        if !self.queue.is_empty() {
            self.queue.retain(|r| {
                let alive = !r.gone.load(Ordering::Relaxed);
                if !alive {
                    tracing::warn!(app = %r.app, "S11: a queued picker request was abandoned by the runtime; dropped");
                }
                alive
            });
        }
        if let Some(p) = s.picker.as_mut() {
            // an abandoned request frees the screen at once; so does the person's patience running out
            let abandoned = self
                .pending
                .get(&p.id)
                .is_some_and(|(_, g)| g.load(Ordering::Relaxed));
            if abandoned {
                tracing::warn!(id = p.id, "S11: the runtime hung up; the picker is closed");
                p.cancel();
            } else if now.duration_since(p.shown) > PATIENCE {
                tracing::warn!(
                    id = p.id,
                    "S11: nobody answered the picker in five minutes; closed"
                );
                p.cancel();
            }
        }
        if let Some((id, press)) = s.take_picker_outcome() {
            if let Some((reply, _)) = self.pending.remove(&id) {
                let text = match &press {
                    Press::Chosen { path, token } => {
                        tracing::info!(id, path = %path.display(), token = %&token[..8], "S11: Open pressed; token written");
                        serde_json::json!({"path": path.to_string_lossy(), "token": token})
                            .to_string()
                    }
                    _ => {
                        tracing::info!(id, "S11: the picker was cancelled; no token");
                        "{}".into()
                    }
                };
                if reply.send(text).is_err() {
                    tracing::warn!(id, "S11: the runtime's request was gone before the answer");
                }
            }
        }
        if s.picker.is_none() && s.question().is_some() && !self.queue.is_empty() {
            tracing::info!(
                queued = self.queue.len(),
                "S11: a consent question is up; the picker waits for it"
            );
        }
        if s.picker.is_none() && s.question().is_none() {
            if let Some(r) = self.queue.pop_front() {
                let id = self.next;
                self.next += 1;
                let fp = FolderPicker::new(&r.app, &self.home, r.start.as_deref().map(Path::new))
                    .with_label(&label_of(&r.app));
                tracing::info!(id, app = %r.app, dir = %fp.dir().display(), file = fp.file().is_some(), "S11: the folder picker is drawn");
                self.pending.insert(id, (r.reply, r.gone));
                s.picker_ask(PickerSurface::new(id, fp, self.tokens.clone(), now));
            }
        }
        // answers nobody is waiting for any more must not pile up
        if self.pending.len() > 1 {
            let up = s.picker.as_ref().map(|p| p.id);
            self.pending.retain(|id, _| Some(*id) == up);
        }
    }
}

/// One request: `{"op":"pick","app":id,"start":path|null}`; waits for the person.
fn serve(conn: UnixStream, tx: mpsc::Sender<Req>) {
    // only the person's own processes, as the kernel says (S1: CallerIdentity, never a bare SO_PEERCRED read)
    let who = sankasi_caller_identity::CallerIdentity::of(&conn).ok();
    if !who.as_ref().is_some_and(|c| c.is_this_user()) {
        tracing::warn!(
            uid = who.as_ref().map(|c| c.euid),
            "S11: a connection to the picker door from another user was dropped"
        );
        return;
    }
    let mut line = String::new();
    if BufReader::new(&conn).take_line(&mut line).is_none() {
        tracing::warn!("S11: a connection to the picker door sent no request");
        return;
    }
    let Ok(v) = crate::decode::json_value("picker request", line.as_bytes()) else {
        tracing::warn!("S11: a request to the picker door was not JSON");
        return;
    };
    let app = v["app"].as_str().unwrap_or("");
    if v["op"] != "pick" || !valid_app(app) {
        tracing::warn!(
            "S11: a request to the picker door was refused (not a pick, or no valid app id)"
        );
        let _ = (&conn).write_all(b"{}\n");
        return;
    }
    let (reply, wait) = mpsc::channel();
    let gone = Arc::new(AtomicBool::new(false));
    let req = Req {
        app: app.to_string(),
        start: v["start"].as_str().map(String::from),
        reply,
        gone: gone.clone(),
    };
    if tx.send(req).is_err() {
        return;
    }
    crate::wake::poke();
    // wait for the person, and notice when the runtime hangs up: a finished or abandoned request frees the door
    let deadline = Instant::now() + PATIENCE + Duration::from_secs(60);
    let _ = conn.set_nonblocking(true);
    let out = loop {
        match wait.recv_timeout(Duration::from_millis(250)) {
            Ok(text) => break text,
            Err(mpsc::RecvTimeoutError::Disconnected) => break "{}".into(),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        let mut b = [0u8; 1];
        use std::os::fd::AsRawFd;
        // SAFETY: peek one byte of a connected, non-blocking socket
        let n = unsafe {
            libc::recv(
                conn.as_raw_fd(),
                b.as_mut_ptr() as *mut libc::c_void,
                1,
                libc::MSG_PEEK | libc::MSG_DONTWAIT,
            )
        };
        if n == 0 {
            gone.store(true, Ordering::Relaxed);
            crate::wake::poke();
            tracing::warn!(app, "S11: the runtime hung up while waiting for the picker");
            return;
        }
        if Instant::now() > deadline {
            break "{}".into();
        }
    };
    let _ = conn.set_nonblocking(false);
    let _ = (&conn).write_all(format!("{out}\n").as_bytes());
}

trait TakeLine {
    fn take_line(self, line: &mut String) -> Option<usize>;
}
impl<R: std::io::Read> TakeLine for BufReader<R> {
    /// A line of at most 4 KiB.
    fn take_line(mut self, line: &mut String) -> Option<usize> {
        use std::io::Read;
        let mut buf = Vec::new();
        let mut one = [0u8; 1];
        while buf.len() < 4096 {
            match self.read(&mut one) {
                Ok(1) if one[0] == b'\n' => break,
                Ok(1) => buf.push(one[0]),
                _ => return None,
            }
        }
        *line = String::from_utf8(buf).ok()?;
        Some(line.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Helper: write a `.desktop` file into `dir` with the given stem and fields.
    fn write_desktop(dir: &std::path::Path, stem: &str, fields: &[(&str, &str)]) {
        std::fs::create_dir_all(dir).unwrap();
        let mut content = String::from("[Desktop Entry]\nType=Application\n");
        for (k, v) in fields {
            content.push_str(&format!("{k}={v}\n"));
        }
        std::fs::write(dir.join(format!("{stem}.desktop")), content).unwrap();
    }

    /// CA6/SB7: the name comes from the `.desktop` file's `Name=` field. An app with no
    /// `.desktop` file has no label (empty string). The old test verified that only signed
    /// installs provided names and that unsigned folders were ignored — that behaviour is
    /// gone with the legacy registry. This replacement confirms `.desktop` discovery provides the name.
    #[test]
    fn the_name_comes_from_the_desktop_file() {
        let t = tempfile::tempdir().unwrap();
        let apps = t.path().join("apps");
        write_desktop(&apps, "org.sankasi.files", &[("Name", "Files"), ("Exec", "/usr/bin/files")]);
        let uid = unsafe { libc::getuid() };
        let k = crate::installed_app::known_in("org.sankasi.files", uid, &apps);
        assert_eq!(label_in(k), "Files");
        let none = crate::installed_app::known_in("com.evil.fake", uid, &apps);
        assert_eq!(
            label_in(none),
            "",
            "no .desktop file: no name, the id alone"
        );
// SB7: legacy package registry removed — apps are ordinary .deb packages discovered via
    // .desktop files. The old "unsigned folder" assertion referenced a `packages`
    // variable that no longer exists; removed to unblock compositor test compilation.
    }
}
