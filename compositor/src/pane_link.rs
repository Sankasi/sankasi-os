//! OR8 step 3b (docs/design/pane-split.md): the compositor's end of the link to the Pane service.
//!
//! The compositor listens on a Unix socket (`$XDG_RUNTIME_DIR/sankasi/pane.sock`, folder 0700, socket 0600); Pane connects, so a
//! restart of either side is a reconnect. Only the person's own processes are admitted (the kernel's word, `CallerIdentity`). One
//! connection at a time: a new one replaces the old. On every connect the compositor sends `Hello`, the whole list of windows,
//! the usable area and the focus (the order it came in too), so a restarted Pane reattaches by identity; after that it sends what changed (a window
//! opened, closed, moved or minimised, the focus, the usable area), found by comparing the windows with what Pane was last told,
//! so no window code has to know about Pane. Lines Pane sends are transactions: they go to the layout queue (`layout_tx`) and
//! the replies go back. Every read and write is non-blocking and bounded: a Pane that is slow, silent or hostile can never stall
//! the compositor, and the compositor keeps the layout it has whenever Pane is away.

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

use sankasi_pane::protocol::{
    decode_line, encode_line, Event, LiveWindow, PaneHello, Reply, Transaction, MAX_LINE_BYTES,
    PROTOCOL_VERSION,
};
use sankasi_pane::Rect as PRect;

use crate::state::{CompositorState, Rect};

/// The most unsent bytes kept for a Pane that does not read; past this the connection is dropped.
pub const MAX_OUTBOX: usize = 4 << 20;

#[derive(Clone, PartialEq)]
struct Known {
    app_id: String,
    geometry: PRect,
    minimized: bool,
}

struct Conn {
    stream: UnixStream,
    inbox: Vec<u8>,
    outbox: Vec<u8>,
}

/// The link.
pub struct PaneLink {
    listener: UnixListener,
    path: PathBuf,
    conn: Option<Conn>,
    /// What Pane was last told, to find what changed.
    known: BTreeMap<u64, Known>,
    focus: Option<u64>,
    usable: Option<PRect>,
    /// This compositor lets an authority Pane decide the focus hand-over (`SANKASI_PANE_AUTHORITY=1`; off otherwise).
    authority_enabled: bool,
    /// The connected Pane said it is the authority.
    pane_is_authority: bool,
    pub connects: u64,
    pub dropped: u64,
    pub refused_peers: u64,
    pub bad_lines: u64,
}

fn prect(r: Rect) -> PRect {
    PRect {
        x: r.x,
        y: r.y,
        width: r.width,
        height: r.height,
    }
}

impl PaneLink {
    /// Listens on `path`. A socket file left by an earlier run is replaced; one that something still answers on is not.
    pub fn bind(path: &Path) -> std::io::Result<PaneLink> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
        if path.exists() {
            if UnixStream::connect(path).is_ok() {
                return Err(std::io::Error::new(
                    ErrorKind::AddrInUse,
                    "another compositor answers on the Pane socket",
                ));
            }
            std::fs::remove_file(path)?;
        }
        let listener = UnixListener::bind(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        Ok(PaneLink {
            listener,
            path: path.to_path_buf(),
            conn: None,
            known: BTreeMap::new(),
            focus: None,
            usable: None,
            authority_enabled: false,
            pane_is_authority: false,
            connects: 0,
            dropped: 0,
            refused_peers: 0,
            bad_lines: 0,
        })
    }

    /// The link to the Pane service: always created at the default place (`$XDG_RUNTIME_DIR/sankasi/pane.sock`)
    /// or at `SANKASI_PANE_SOCKET` if set. OR8: the Pane service is part of the desktop architecture
    /// (docs/design/pane-split.md); the socket must exist for the service to connect.
    pub fn from_env() -> Option<PaneLink> {
        let path = sankasi_env::var_os("SANKASI_PANE_SOCKET")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let run = std::env::var_os("XDG_RUNTIME_DIR")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("/run/user/1000"));
                run.join("sankasi").join("pane.sock")
            });
        match PaneLink::bind(&path) {
            Ok(mut l) => {
                l.authority_enabled =
                    sankasi_env::var("SANKASI_PANE_AUTHORITY").ok().as_deref() == Some("1");
                tracing::info!(socket = %path.display(), "OR8: listening for the Pane service");
                Some(l)
            }
            Err(e) => {
                tracing::warn!(error = %e, "OR8: the Pane socket could not be opened; no Pane link");
                None
            }
        }
    }

    /// Let an authority Pane decide the focus hand-over after a close (a Pane that did not say it is the authority never does).
    pub fn set_authority_enabled(&mut self, on: bool) {
        self.authority_enabled = on;
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether a Pane is connected.
    pub fn connected(&self) -> bool {
        self.conn.is_some()
    }

    fn drop_conn(&mut self) {
        if self.conn.take().is_some() {
            self.dropped += 1;
        }
        self.pane_is_authority = false;
        self.known.clear();
    }

    fn send(&mut self, line: String) {
        if let Some(c) = self.conn.as_mut() {
            c.outbox.extend_from_slice(line.as_bytes());
            c.outbox.push(b'\n');
        }
    }

    /// Everything Pane needs on a new connection.
    fn greet(&mut self, state: &CompositorState) {
        self.known = snapshot(state);
        self.focus = state.focused_window.map(|w| w.0);
        let usable = prect(usable(state));
        self.usable = Some(usable);
        self.send(encode_line(&Event::Hello {
            protocol: PROTOCOL_VERSION,
        }));
        let windows: Vec<LiveWindow> = self
            .known
            .iter()
            .map(|(id, k)| LiveWindow {
                id: *id,
                app_id: k.app_id.clone(),
                geometry: k.geometry,
                minimized: k.minimized,
            })
            .collect();
        self.send(encode_line(&Event::Windows { windows }));
        self.send(encode_line(&Event::Usable { area: usable }));
        // the order the focus came in, oldest first, so Pane has the history it needs to say who gets the focus next; the last
        // one is the window that has it now
        let order: Vec<u64> = state
            .focus_mru()
            .map(|w| w.0)
            .filter(|id| self.known.contains_key(id))
            .collect();
        for id in order.iter().rev() {
            self.send(encode_line(&Event::FocusChanged { id: Some(*id) }));
        }
        if order.first().copied() != self.focus || order.is_empty() {
            self.send(encode_line(&Event::FocusChanged { id: self.focus }));
        }
    }

    fn accept(&mut self, state: &CompositorState) {
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    // only the person's own processes, as the kernel says
                    let own = sankasi_caller_identity::CallerIdentity::of(&stream)
                        .map(|c| c.is_this_user())
                        .unwrap_or(false);
                    if !own || stream.set_nonblocking(true).is_err() {
                        self.refused_peers += 1;
                        continue;
                    }
                    self.drop_conn();
                    self.conn = Some(Conn {
                        stream,
                        inbox: Vec::new(),
                        outbox: Vec::new(),
                    });
                    self.connects += 1;
                    self.greet(state);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => return,
                Err(_) => return,
            }
        }
    }

    fn read(&mut self, state: &mut CompositorState) {
        let mut lines: Vec<Vec<u8>> = vec![];
        let mut dead = false;
        if let Some(c) = self.conn.as_mut() {
            let mut buf = [0u8; 16384];
            loop {
                match c.stream.read(&mut buf) {
                    Ok(0) => {
                        dead = true;
                        break;
                    }
                    Ok(n) => {
                        c.inbox.extend_from_slice(&buf[..n]);
                        if c.inbox.len() > 4 * MAX_LINE_BYTES {
                            dead = true;
                            break;
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => {
                        dead = true;
                        break;
                    }
                }
            }
            while let Some(nl) = c.inbox.iter().position(|b| *b == b'\n') {
                let rest = c.inbox.split_off(nl + 1);
                let mut line = std::mem::replace(&mut c.inbox, rest);
                line.pop();
                lines.push(line);
            }
            // a line that goes on without an end is refused: it would grow for ever
            if c.inbox.len() > MAX_LINE_BYTES {
                dead = true;
            }
        }
        for line in lines {
            let text = String::from_utf8_lossy(&line);
            if text.trim().is_empty() {
                continue;
            }
            match decode_line::<Transaction>(&text) {
                Ok(tx) => crate::layout_tx::submit(state, tx),
                Err(_) => match decode_line::<PaneHello>(&text) {
                    Ok(h) => {
                        self.pane_is_authority = h.pane_hello.mode == "authority"
                            && h.pane_hello.protocol == PROTOCOL_VERSION
                    }
                    Err(_) => self.bad_lines += 1,
                },
            }
        }
        if dead {
            self.drop_conn();
        }
    }

    /// What changed in the windows, the focus and the usable area since Pane was last told, as events.
    fn changes(&mut self, state: &CompositorState) -> Vec<Event> {
        let now = snapshot(state);
        let mut out = vec![];
        for (id, k) in &now {
            match self.known.get(id) {
                None => out.push(Event::WindowOpened {
                    id: *id,
                    app_id: k.app_id.clone(),
                    geometry: k.geometry,
                }),
                Some(old) => {
                    if old.geometry != k.geometry {
                        out.push(Event::WindowGeometry {
                            id: *id,
                            geometry: k.geometry,
                        });
                    }
                    if old.minimized != k.minimized {
                        out.push(Event::WindowMinimized {
                            id: *id,
                            minimized: k.minimized,
                        });
                    }
                }
            }
        }
        for id in self.known.keys() {
            if !now.contains_key(id) {
                out.push(Event::WindowClosed { id: *id });
            }
        }
        // closes before the focus that follows them, so Pane can tell who the compositor handed the focus to
        let focus = state.focused_window.map(|w| w.0);
        if focus != self.focus {
            out.push(Event::FocusChanged { id: focus });
            self.focus = focus;
        }
        let usable = prect(usable(state));
        if self.usable != Some(usable) {
            out.push(Event::Usable { area: usable });
            self.usable = Some(usable);
        }
        self.known = now;
        out
    }

    fn flush(&mut self) {
        let mut dead = false;
        if let Some(c) = self.conn.as_mut() {
            if c.outbox.len() > MAX_OUTBOX {
                dead = true;
            }
            while !dead && !c.outbox.is_empty() {
                match c.stream.write(&c.outbox) {
                    Ok(0) => dead = true,
                    Ok(n) => {
                        c.outbox.drain(..n);
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => dead = true,
                }
            }
        }
        if dead {
            self.drop_conn();
        }
    }

    /// One pass of the main loop, after the layout commit: new connection, transactions in, what changed out, replies out.
    pub fn poll(&mut self, state: &mut CompositorState) {
        self.accept(state);
        self.read(state);
        self.sync_authority(state);
        if self.conn.is_some() {
            for ev in self.changes(state) {
                self.send(encode_line(&ev));
            }
            for r in state.layout.take_replies() {
                self.send(encode_line::<Reply>(&r));
            }
        } else {
            // nobody to answer: the replies are not kept
            let _ = state.layout.take_replies();
        }
        self.flush();
        self.sync_authority(state);
    }

    /// Whether Pane decides the focus hand-over: this compositor allows it, a Pane is connected and said it is the authority.
    fn sync_authority(&mut self, state: &mut CompositorState) {
        state.layout.authority =
            self.authority_enabled && self.pane_is_authority && self.conn.is_some();
    }
}

impl Drop for PaneLink {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn snapshot(state: &CompositorState) -> BTreeMap<u64, Known> {
    state
        .windows
        .values()
        .map(|w| {
            (
                w.id.0,
                Known {
                    app_id: w.app_id.clone(),
                    geometry: prect(w.geometry),
                    minimized: w.minimized,
                },
            )
        })
        .collect()
}

fn usable(state: &CompositorState) -> Rect {
    let (x, y, width, height) = crate::windows::usable_area(state);
    Rect {
        x,
        y,
        width,
        height,
    }
}
