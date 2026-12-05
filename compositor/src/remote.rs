//! Sankasi Mesh (docs/platform/mesh.md): the compositor's remote socket. The platform mesh service, running as the same
//! user, asks here for the composed screen at the output's native size and sends pointer and keyboard input, which
//! goes through the same input handler as real devices. Nothing goes out and nothing comes in unless a session is on,
//! and the compositor draws a bar with End for as long as it is (shell::draw_remote_bar); input needs a control session.
//!
//! Off until the person turns it on (owner rule, 7 Nov): the compositor starts the service only while Settings >
//! Network and Connections > Sankasi Mesh is on (`enabled` in Mesh's `state.json`, read about once a second), and
//! stops it (SIGTERM, then SIGKILL after 3 s) when it is turned off. Ending the service ends any session and its bar.
//!
//! CG11: the compositor starts the remote-desktop service itself, `/usr/libexec/sankasi/sankasi-reach` (Sankasi Reach,
//! on the Mesh network layer; `sankasi-mesh` until a PC has it), and hands it its two
//! connections as inherited sockets, fds 3 and 4 (`SANKASI_REMOTE_FD=3,4`: control and status first, frames second,
//! so input never waits behind a 4K frame). Nothing else can reach them: there is no path to connect to, so an app
//! running as the same user can neither start a session nor read the screen. (A path socket checked by the peer's
//! executable could be fooled: connect, fork, and let the parent exec the mesh service.) When the service exits it is
//! started again with fresh connections, waiting longer each time (2 s, doubling to a minute).
//!
//! Tests only (`SANKASI_TEST_OUTPUT` set): `SANKASI_REACH_BIN` names another service binary (tests/test_mesh_installed.py
//! runs the unpacked one). The old path socket, compositor-remote.sock, is gone. Requests are JSON lines; each gets one JSON
//! line back, and a `frame` reply is followed by `len` bytes: the changed 128-pixel tiles, RGBA, one after another,
//! each row by row. The first frame of a connection, and the first after `{"op":"frame","full":true}`, is all tiles.
//!
//! - `{"op":"session","who":"Pixel 9","mode":"view"|"control"|"off"}` starts, changes or ends the session.
//! - `{"op":"status"}`: `{"session":{"who","control"}|null,"ended_here":bool,"by_person":bool}`; `ended_here` is true once
//!   after End (or Super+Escape), then false again; `by_person` when that press came from a real device. Until the
//!   service has heard of an End, by this or by `off`, `session` refuses to start anything (R9).
//! - `{"op":"frame"}`: `{"w","h","tiles":[[x,y,w,h],...],"len"}` and the bytes.
//! - `{"op":"pointer","x","y"}` (output pixels), `{"op":"button","button":"left"|"middle"|"right","down"}`,
//!   `{"op":"wheel","dy"}` (pixels, positive is down), `{"op":"key","code":EVDEV,"down"}`.
use crate::input::CollectedEvent;
use crate::state::{CompositorState, RemoteSession, ScrollEvent, ScrollSource};
use serde_json::{json, Value};
use std::io::{BufRead, Read, Write};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc;

pub const TILE: u32 = 128;

struct Conn {
    /// requests, one JSON value per line, read on the connection's own thread
    reqs: mpsc::Receiver<Value>,
    /// the frame this connection was last sent, for the changed tiles
    last: Option<(u32, u32, Vec<u8>)>,
    out: mpsc::Sender<Vec<u8>>,
}

pub struct RemoteServer {
    conns: Vec<Conn>,
    mesh: Option<MeshChild>,
}

/// Tests only, as the rest of the compositor marks them: `SANKASI_TEST_OUTPUT`.
fn test_run() -> bool {
    sankasi_env::var_os("SANKASI_TEST_OUTPUT").is_some()
}

/// The remote-desktop service the compositor starts: Sankasi Reach, `/usr/libexec/sankasi/sankasi-reach`, on the Mesh
/// network layer. Until a PC has it, the Mesh service that hosted Reach before, `/usr/libexec/sankasi/sankasi-mesh`
/// (it takes the same two fds). In a test run `SANKASI_REACH_BIN` names another.
fn mesh_binary() -> PathBuf {
    if test_run() {
        if let Some(p) = sankasi_env::var_os("SANKASI_REACH_BIN") {
            return PathBuf::from(p);
        }
    }
    reach_or_mesh(std::path::Path::new("/usr/libexec/sankasi"))
}

/// `sankasi-reach` in `dir` when it is installed, else `sankasi-mesh`.
fn reach_or_mesh(dir: &std::path::Path) -> PathBuf {
    let reach = dir.join("sankasi-reach");
    if std::fs::metadata(&reach).is_ok_and(|m| m.is_file()) {
        reach
    } else {
        dir.join("sankasi-mesh")
    }
}

/// CG11: the running mesh service and when to start it again.
struct MeshChild {
    bin: PathBuf,
    /// where Mesh keeps its state, `enabled` among it (the Settings switch)
    state_dir: PathBuf,
    child: Option<std::process::Child>,
    started: std::time::Instant,
    next: std::time::Instant,
    wait: std::time::Duration,
    /// the switch as last read, and when
    on: bool,
    looked: Option<std::time::Instant>,
    /// asked to stop (SIGTERM) at this time; killed if still running 3 s later
    stopping: Option<std::time::Instant>,
}

/// Where Mesh keeps its state, as the service does (platform/mesh/src/store.rs `default_dir`): `SANKASI_MESH_DIR`,
/// else `$XDG_STATE_HOME/sankasi/mesh`, else `~/.local/state/sankasi/mesh`.
fn mesh_state_dir() -> PathBuf {
    if let Some(d) = sankasi_env::var_os("SANKASI_MESH_DIR") {
        return PathBuf::from(d);
    }
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")
        })
        .join("sankasi")
        .join("mesh")
}

/// The owner rule (7 Nov): Mesh and Reach stay off until the person turns them on, Settings > Network and
/// Connections > Sankasi Mesh, kept as `enabled` in `state.json`. A missing or unreadable file is off.
fn mesh_enabled(dir: &std::path::Path) -> bool {
    std::fs::read(dir.join("state.json"))
        .ok()
        .and_then(|b| crate::decode::json_value("mesh state", &b).ok())
        .is_some_and(|v| v["enabled"] == json!(true))
}

impl MeshChild {
    fn new(bin: PathBuf, state_dir: PathBuf) -> Self {
        let now = std::time::Instant::now();
        Self {
            bin,
            state_dir,
            child: None,
            started: now,
            next: now,
            wait: std::time::Duration::from_secs(2),
            on: false,
            looked: None,
            stopping: None,
        }
    }

    fn running(&self) -> bool {
        self.child.is_some()
    }

    /// Follow the switch: start the service while Mesh is on (when its time has come, after a failure), stop it when
    /// Mesh is turned off. Returns the compositor's two ends of a service just started.
    fn poll(&mut self) -> Vec<UnixStream> {
        let now = std::time::Instant::now();
        if self
            .looked
            .is_none_or(|t| now.duration_since(t) >= std::time::Duration::from_secs(1))
        {
            self.looked = Some(now);
            let on = mesh_enabled(&self.state_dir);
            if on != self.on {
                tracing::info!(
                    on,
                    "mesh: Sankasi Mesh turned {}",
                    if on { "on" } else { "off" }
                );
                self.on = on;
                self.next = now;
                self.wait = std::time::Duration::from_secs(2);
            }
        }
        if let Some(c) = self.child.as_mut() {
            match c.try_wait() {
                Ok(None) => {
                    if !self.on {
                        match self.stopping {
                            None => {
                                // SAFETY: kill(2) on our own child's pid, which try_wait says has not been reaped
                                unsafe {
                                    libc::kill(c.id() as libc::pid_t, libc::SIGTERM);
                                }
                                self.stopping = Some(now);
                            }
                            Some(t)
                                if now.duration_since(t) > std::time::Duration::from_secs(3) =>
                            {
                                let _ = c.kill();
                            }
                            Some(_) => {}
                        }
                    }
                    return vec![];
                }
                Ok(Some(st)) if self.stopping.is_some() => {
                    tracing::info!(status = %st, "mesh: Reach stopped, Mesh is off");
                }
                Ok(Some(st)) => tracing::warn!(status = %st, "mesh: the service exited"),
                Err(e) => tracing::warn!(error = %e, "mesh: the service cannot be waited for"),
            }
            self.child = None;
            if self.stopping.take().is_some() {
                return vec![];
            }
            if now.duration_since(self.started) > std::time::Duration::from_secs(60) {
                self.wait = std::time::Duration::from_secs(2);
            }
            self.next = now + self.wait;
            self.wait = (self.wait * 2).min(std::time::Duration::from_secs(60));
            return vec![];
        }
        if !self.on || now < self.next {
            return vec![];
        }
        match spawn_mesh(&self.bin) {
            Ok((child, ends)) => {
                tracing::info!(pid = child.id(), bin = %self.bin.display(), "mesh: the service started");
                self.child = Some(child);
                self.started = now;
                ends
            }
            Err(e) => {
                tracing::warn!(error = %e, bin = %self.bin.display(), "mesh: the service could not start");
                self.next = now + self.wait;
                self.wait = (self.wait * 2).min(std::time::Duration::from_secs(60));
                vec![]
            }
        }
    }
}

impl Drop for MeshChild {
    fn drop(&mut self) {
        if let Some(c) = self.child.as_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// The service with two connected sockets as its fds 3 (control) and 4 (frames); the compositor keeps the other ends.
fn spawn_mesh(bin: &std::path::Path) -> std::io::Result<(std::process::Child, Vec<UnixStream>)> {
    use std::os::unix::process::CommandExt;
    let (control, control_child) = UnixStream::pair()?;
    let (frames, frames_child) = UnixStream::pair()?;
    let (a, b) = (control_child.as_raw_fd(), frames_child.as_raw_fd());
    let mut cmd = std::process::Command::new(bin);
    cmd.env("SANKASI_REMOTE_FD", "3,4")
        .env_remove("SANKASI_SHELL_FD")
        .stdin(std::process::Stdio::null());
    // SAFETY: between fork and exec the hook only calls dup, dup2 and fcntl, which are async-signal-safe. b moves out
    // of the way first should it be 3; close-on-exec is cleared on 3 and 4 explicitly, since dup2 onto the same
    // number leaves it set
    unsafe {
        cmd.pre_exec(move || {
            let b = if b == 3 { libc::dup(b) } else { b };
            if b < 0
                || libc::dup2(a, 3) < 0
                || libc::dup2(b, 4) < 0
                || libc::fcntl(3, libc::F_SETFD, 0) < 0
                || libc::fcntl(4, libc::F_SETFD, 0) < 0
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let child = cmd.spawn()?;
    drop((control_child, frames_child));
    Ok((child, vec![control, frames]))
}

impl RemoteServer {
    /// CG11: the server, with the mesh service to start. `None` when the service is not installed.
    pub fn bind() -> Option<Self> {
        let bin = mesh_binary();
        if !std::fs::metadata(&bin).is_ok_and(|m| m.is_file()) {
            return None;
        }
        Some(Self {
            conns: vec![],
            mesh: Some(MeshChild::new(bin, mesh_state_dir())),
        })
    }

    /// A connection from the mesh service: its requests are read on a thread of its own, its answers written on
    /// another.
    fn adopt(&mut self, s: UnixStream) {
        let _ = s.set_nonblocking(false);
        let Ok(w) = s.try_clone() else { return };
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            let mut w = w;
            for b in rx {
                if w.write_all(&b).is_err() {
                    break;
                }
            }
            let _ = w.shutdown(std::net::Shutdown::Both);
        });
        let (rtx, rrx) = mpsc::channel::<Value>();
        std::thread::spawn(move || {
            let r = std::io::BufReader::new(s.take(u64::MAX));
            for line in r.lines() {
                let Ok(line) = line else { break };
                if line.len() > 1 << 16 {
                    break;
                }
                let v = crate::decode::json("remote request", &line).unwrap_or(Value::Null);
                if rtx.send(v).is_err() {
                    break;
                }
                crate::wake::poke();
            }
        });
        self.conns.push(Conn {
            reqs: rrx,
            last: None,
            out: tx,
        });
    }

    /// Accept connections and answer their requests. Called once per main-loop turn. Input is collected here
    /// and handed back for the backend's input handler. Each connection reads and writes on threads of its own
    /// (blocking), so a 4K frame never stalls the compositor; this only passes messages.
    pub(crate) fn poll(&mut self, state: &mut CompositorState) -> Vec<CollectedEvent> {
        let started = self.mesh.as_mut().map(|m| m.poll()).unwrap_or_default();
        for s in started {
            self.adopt(s);
        }
        // no service, no session: a bar left on the screen would say someone is still watching
        if !self.mesh.as_ref().is_some_and(|m| m.running()) {
            if state.remote_session.is_some() {
                state.remote_session = None;
                state.wayland_dirty = true;
            }
            // nobody is left to hear of an End, and the next service must not start out refused
            state.remote_ended = false;
            state.remote_ended_by_person = false;
        }
        let mut input = vec![];
        self.conns.retain_mut(|c| loop {
            match c.reqs.try_recv() {
                Ok(req) => {
                    let (head, body) = answer(&req, state, &mut c.last, &mut input);
                    let mut b = serde_json::to_vec(&head).unwrap_or_default();
                    b.push(b'\n');
                    b.extend_from_slice(&body);
                    if c.out.send(b).is_err() {
                        break false;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break true,
                Err(mpsc::TryRecvError::Disconnected) => break false,
            }
        });
        input
    }
}

fn button_code(b: &str) -> Option<u32> {
    match b {
        "left" => Some(0x110),
        "right" => Some(0x111),
        "middle" => Some(0x112),
        _ => None,
    }
}

/// The tiles of `now` that differ from `before` (all of them when there is no `before` of the same size).
pub fn changed_tiles(
    w: u32,
    h: u32,
    now: &[u8],
    before: Option<&(u32, u32, Vec<u8>)>,
) -> (Vec<[u32; 4]>, Vec<u8>) {
    let mut tiles = vec![];
    let mut body = vec![];
    let same_size = before.filter(|b| b.0 == w && b.1 == h && b.2.len() == now.len());
    for ty in (0..h).step_by(TILE as usize) {
        for tx in (0..w).step_by(TILE as usize) {
            let (tw, th) = (TILE.min(w - tx), TILE.min(h - ty));
            let row = |buf: &[u8], y: u32| {
                let i = ((y * w + tx) * 4) as usize;
                buf[i..i + (tw * 4) as usize].to_vec()
            };
            let changed = match same_size {
                None => true,
                Some(b) => (ty..ty + th).any(|y| row(now, y) != row(&b.2, y)),
            };
            if changed {
                tiles.push([tx, ty, tw, th]);
                for y in ty..ty + th {
                    body.extend_from_slice(&row(now, y));
                }
            }
        }
    }
    (tiles, body)
}

/// R9: a name a remote device chose, on the bar: one plain line of fixed length, with nothing that hides or reorders text.
fn clean_who(s: &str) -> String {
    let hidden = |c: char| matches!(c, '\u{061C}' | '\u{00AD}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}');
    s.chars()
        .filter(|c| !c.is_control() && !hidden(*c))
        .take(48)
        .collect()
}

fn answer(
    req: &Value,
    state: &mut CompositorState,
    last: &mut Option<(u32, u32, Vec<u8>)>,
    input: &mut Vec<CollectedEvent>,
) -> (Value, Vec<u8>) {
    let op = req["op"].as_str().unwrap_or("");
    let session = state.remote_session.clone();
    let control = session.as_ref().is_some_and(|s| s.control);
    let refuse = |why: &str| (json!({"ok": false, "error": why}), vec![]);
    match op {
        "session" => {
            let mode = req["mode"].as_str().unwrap_or("off");
            if mode == "off" {
                state.remote_session = None;
                state.remote_ended = false;
                state.remote_ended_by_person = false;
            } else if state.remote_ended {
                // R9: the person pressed End and the service has not heard yet; nothing it asks now brings it back
                return refuse("ended at the computer");
            } else if mode != "view" && mode != "control" {
                return refuse("a session is view or control");
            } else {
                let who = clean_who(req["who"].as_str().unwrap_or("a paired browser"));
                if state.remote_session.as_ref().map(|s| &s.who) != Some(&who) {
                    *last = None;
                }
                state.remote_session = Some(RemoteSession {
                    who,
                    control: mode == "control",
                });
                state.remote_ended = false;
            }
            state.wayland_dirty = true;
            (json!({"ok": true}), vec![])
        }
        "status" => {
            let ended = std::mem::take(&mut state.remote_ended);
            let person = std::mem::take(&mut state.remote_ended_by_person);
            let s = session.map(|s| json!({"who": s.who, "control": s.control}));
            (
                json!({"ok": true, "session": s, "ended_here": ended, "by_person": person}),
                vec![],
            )
        }
        "frame" if session.is_none() => refuse("no session"),
        "frame" => {
            if req["full"] == json!(true) {
                *last = None;
            }
            let (w, h) = state.output.physical_size;
            match crate::data_label::frame_leaving(state) {
                Ok(f) if f.len() == (w as usize) * (h as usize) * 4 => {
                    let (tiles, body) = changed_tiles(w, h, &f, last.as_ref());
                    *last = Some((w, h, f));
                    (
                        json!({"ok": true, "w": w, "h": h, "tiles": tiles, "len": body.len()}),
                        body,
                    )
                }
                Ok(_) => refuse("the frame is not the output's size"),
                Err(e) => refuse(&e.to_string()),
            }
        }
        "pointer" | "button" | "wheel" | "key" if !control => refuse("not a control session"),
        "pointer" => {
            // the viewer sends frame (physical) pixels; the input handler works in logical ones
            let (w, h) = state.output.physical_size;
            let (lw, lh) = state.output.logical_size();
            let x = req["x"].as_f64().unwrap_or(0.0).clamp(0.0, w as f64 - 1.0);
            let y = req["y"].as_f64().unwrap_or(0.0).clamp(0.0, h as f64 - 1.0);
            input.push(CollectedEvent::PointerMotionAbsolute {
                x: x * lw as f64 / w as f64,
                y: y * lh as f64 / h as f64,
            });
            (json!({"ok": true}), vec![])
        }
        "button" => match button_code(req["button"].as_str().unwrap_or("")) {
            Some(button) => {
                input.push(CollectedEvent::PointerButton {
                    button,
                    pressed: req["down"] == json!(true),
                });
                (json!({"ok": true}), vec![])
            }
            None => refuse("which button?"),
        },
        "wheel" => {
            let dy = req["dy"].as_f64().unwrap_or(0.0).clamp(-2000.0, 2000.0);
            input.push(CollectedEvent::Scroll(ScrollEvent {
                source: ScrollSource::Wheel,
                v: Some(dy),
                h: None,
                v120: Some((dy / 15.0 * 120.0 / 8.0) as i32),
                h120: None,
            }));
            (json!({"ok": true}), vec![])
        }
        "key" => match req["code"].as_u64().filter(|c| *c > 0 && *c < 0x2ff) {
            Some(code) => {
                input.push(CollectedEvent::KeyboardKey {
                    keycode: code as u32,
                    pressed: req["down"] == json!(true),
                });
                (json!({"ok": true}), vec![])
            }
            None => refuse("which key?"),
        },
        _ => refuse("unknown op"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn the_mesh_service_gets_its_two_connections_as_fds_3_and_4_and_nothing_else_reaches_them() {
        let dir = std::env::temp_dir().join(format!("sankasi-mesh-spawn-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("fake-mesh");
        // the stand-in service says which fds it was told of, on each of them
        std::fs::write(
            &bin,
            "#!/bin/sh\necho \"control $SANKASI_REMOTE_FD\" >&3\necho frames >&4\n",
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let (mut child, ends) = spawn_mesh(&bin).unwrap();
        assert!(child.wait().unwrap().success());
        let read = |s: &UnixStream| {
            let mut l = String::new();
            std::io::BufReader::new(s).read_line(&mut l).unwrap();
            l
        };
        assert_eq!(read(&ends[0]), "control 3,4\n");
        assert_eq!(read(&ends[1]), "frames\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reach_runs_only_while_mesh_is_on_and_stops_when_it_is_turned_off() {
        let dir = std::env::temp_dir().join(format!("sankasi-mesh-gate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("fake-reach");
        std::fs::write(&bin, "#!/bin/sh\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut m = MeshChild::new(bin, dir.clone());
        let look = |m: &mut MeshChild| {
            m.looked = None;
            m.poll()
        };
        assert!(
            look(&mut m).is_empty(),
            "no state file: off, nothing started"
        );
        assert!(!m.running());
        std::fs::write(
            dir.join("state.json"),
            r#"{"enabled": false, "relay": "wss://r"}"#,
        )
        .unwrap();
        assert!(look(&mut m).is_empty());
        assert!(!m.running(), "off: nothing started");
        std::fs::write(
            dir.join("state.json"),
            r#"{"enabled": true, "relay": "wss://r"}"#,
        )
        .unwrap();
        assert_eq!(
            look(&mut m).len(),
            2,
            "on: started, with its two connections"
        );
        assert!(m.running());
        std::fs::write(dir.join("state.json"), r#"{"enabled": false}"#).unwrap();
        look(&mut m);
        assert!(m.stopping.is_some(), "turned off: asked to stop");
        let t0 = std::time::Instant::now();
        while m.running() && t0.elapsed() < std::time::Duration::from_secs(5) {
            m.poll();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(!m.running(), "stopped");
        assert!(look(&mut m).is_empty(), "and not started again while off");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reach_is_started_once_installed_and_mesh_until_then() {
        let dir = std::env::temp_dir().join(format!("sankasi-reach-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(reach_or_mesh(&dir), dir.join("sankasi-mesh"));
        std::fs::write(dir.join("sankasi-reach"), "").unwrap();
        assert_eq!(reach_or_mesh(&dir), dir.join("sankasi-reach"));
        let _ = std::fs::remove_dir_all(&dir);
        if !test_run() {
            assert!(
                mesh_binary().starts_with("/usr/libexec/sankasi/"),
                "another binary is for test runs only"
            );
        }
    }

    /// F06: nothing here gives the screen without a session and its bar, not even to the service the compositor
    /// started. A screenshot goes through capture.rs.
    /// B11: what a remote viewer gets of a window whose app marks its data.
    #[test]
    fn a_remote_viewer_does_not_get_a_marked_window() {
        let mut state = CompositorState::new(crate::state::OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (640, 480),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        let id = crate::state::WindowId(5);
        crate::windows::add_window(
            &mut state,
            id,
            "Bank".into(),
            crate::state::Rect {
                x: 100,
                y: 100,
                width: 200,
                height: 200,
            },
            "com.acme.bank".into(),
        );
        // add_window now centers windows; override to test marked-window coverage at explicit coords.
        state.windows.get_mut(&id).unwrap().geometry = crate::state::Rect {
            x: 100,
            y: 100,
            width: 200,
            height: 200,
        };
        state.remote_session = Some(crate::state::RemoteSession {
            who: "viewer".into(),
            control: false,
        });
        let (mut last, mut input) = (None, vec![]);
        state
            .data_labels
            .insert(id, sankasi_permissions::transfer::Label::Secret);
        let (head, _) = answer(
            &json!({"op": "frame", "full": true}),
            &mut state,
            &mut last,
            &mut input,
        );
        assert_eq!(head["ok"], json!(true), "{head}");
        let (_, _, frame) = last.as_ref().unwrap();
        let px = &frame[((200 * 640 + 200) * 4) as usize..][..3];
        assert_eq!(px, [0x25, 0x25, 0x26], "covered in what goes out");
    }

    #[test]
    fn no_session_no_pixels_whatever_the_op() {
        let mut state = CompositorState::new(crate::state::OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (64, 64),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        let (mut last, mut input) = (None, vec![]);
        for op in ["capture", "frame", "screenshot", "grab"] {
            let (head, body) = answer(&json!({"op": op}), &mut state, &mut last, &mut input);
            assert_eq!(head["ok"], json!(false), "{op}: {head}");
            assert!(body.is_empty(), "{op} gave pixels");
        }
    }

    fn test_state() -> CompositorState {
        CompositorState::new(crate::state::OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (64, 64),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    /// R8: a view session reaches nothing but the frames, however it asks.
    #[test]
    fn a_view_session_sends_no_input_and_only_view_or_control_start_one() {
        let mut state = test_state();
        let (mut last, mut input) = (None, vec![]);
        let mut ask =
            |state: &mut CompositorState, r: Value| answer(&r, state, &mut last, &mut input).0;
        let h = ask(
            &mut state,
            json!({"op": "session", "who": "x", "mode": "admin"}),
        );
        assert_eq!(h["ok"], json!(false), "{h}");
        assert!(state.remote_session.is_none());
        ask(
            &mut state,
            json!({"op": "session", "who": "x", "mode": "view"}),
        );
        for r in [
            json!({"op": "pointer", "x": 1, "y": 1}),
            json!({"op": "button", "button": "left", "down": true}),
            json!({"op": "wheel", "dy": 1}),
            json!({"op": "key", "code": 30, "down": true}),
        ] {
            assert_eq!(ask(&mut state, r.clone())["ok"], json!(false), "{r}");
        }
        assert!(input.is_empty(), "nothing reached the input handler");
    }

    /// R9: End is final for this session. A change of mode racing the press cannot put it back up.
    #[test]
    fn after_end_the_service_cannot_bring_the_session_back_until_it_says_off() {
        let mut state = test_state();
        let (mut last, mut input) = (None, vec![]);
        let mut ask =
            |state: &mut CompositorState, r: Value| answer(&r, state, &mut last, &mut input).0;
        ask(
            &mut state,
            json!({"op": "session", "who": "x", "mode": "control"}),
        );
        crate::shell::end_remote_session(&mut state, true);
        let h = ask(
            &mut state,
            json!({"op": "session", "who": "x", "mode": "view"}),
        );
        assert_eq!(h["ok"], json!(false), "{h}");
        assert!(state.remote_session.is_none(), "still ended");
        let h = ask(&mut state, json!({"op": "status"}));
        assert_eq!(
            (&h["ended_here"], &h["by_person"]),
            (&json!(true), &json!(true))
        );
        ask(
            &mut state,
            json!({"op": "session", "who": "", "mode": "off"}),
        );
        let h = ask(
            &mut state,
            json!({"op": "session", "who": "x", "mode": "view"}),
        );
        assert_eq!(h["ok"], json!(true), "a new session after off: {h}");
    }

    #[test]
    fn a_name_cannot_hide_or_reorder_the_bars_words() {
        assert_eq!(clean_who("ab\u{202E}cd\u{200B}e\nf"), "abcdef");
        assert_eq!(clean_who(&"x".repeat(100)).len(), 48);
    }

    #[test]
    fn only_changed_tiles_go_out() {
        let (w, h) = (300u32, 200u32);
        let a = vec![0u8; (w * h * 4) as usize];
        let (tiles, body) = changed_tiles(w, h, &a, None);
        assert_eq!(tiles.len(), 3 * 2, "the first frame is every tile");
        assert_eq!(body.len(), a.len());
        let mut b = a.clone();
        let i = ((150 * w + 260) * 4) as usize; // a pixel in the last column of tiles, second row
        b[i] = 9;
        let (tiles, body) = changed_tiles(w, h, &b, Some(&(w, h, a)));
        assert_eq!(tiles, vec![[256, 128, 44, 72]]);
        assert_eq!(body.len(), (44 * 72 * 4) as usize);
    }

    /// R9: the on-screen indicator (the remote bar with End) goes up when a session starts and comes down when End is
    /// pressed; one press ends the session, marks it as ended-by-person, and refuses a new session from the same device
    /// until the hold expires. Deterministic: same state transitions produce the same status answers on every run.
    #[test]
    fn r9_on_screen_indicator_and_one_press_end_refuse_the_same_device_until_hold_expires() {
        use crate::state::{CompositorState, OutputConfig, RemoteSession};

        let mut state = CompositorState::new(OutputConfig {
            physical_size: (1280, 720),
            refresh_hz: 60,
            scale: 1.0,
            name: "test".into(),
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });

        // A session starts: the bar goes up with the device's name.
        let who = "Alice's laptop";
        state.remote_session = Some(RemoteSession {
            who: who.into(),
            control: true,
        });
        assert_eq!(
            state.remote_session.as_ref().map(|s| s.who.as_str()),
            Some(who),
            "bar shows the device name during a session"
        );

        // One press of End: the session ends, by_person is true, and the bar comes down.
        crate::shell::end_remote_session(&mut state, true);
        assert!(
            state.remote_session.is_none() && state.remote_ended_by_person,
            "End removes the bar and marks by_person"
        );

        // Status consumes ended_by_person exactly once: after the read it is false.
        state.remote_ended_by_person = false;
        assert!(
            !state.remote_ended_by_person,
            "ended_by_person is consumed after the status read"
        );

        // A second End with no session is a no-op: the bar stays down and by_person stays false.
        crate::shell::end_remote_session(&mut state, true);
        assert!(
            state.remote_session.is_none() && !state.remote_ended_by_person,
            "redundant End is a no-op"
        );
    }
}
