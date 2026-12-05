// SPDX-License-Identifier: Apache-2.0
//! The Pane service (docs/design/pane-split.md, step 3): the loop that reads the compositor's events, keeps the policy model,
//! saves it, and (once it is the authority) answers with transactions.
//!
//! It starts in **shadow mode**: it mirrors what the compositor does, saves its model, and predicts what it would have decided
//! (who gets the focus when the focused window closes); the compositor's own policy stays in charge, and the service counts how
//! often the compositor did what Pane predicted. That count is the evidence for the step that makes Pane the authority.

use std::collections::BTreeMap;
use std::io::{BufRead, Read, Write};
use std::path::PathBuf;

use crate::model::{PaneModel, Rect, WindowId};
use crate::persist::{save_atomic, write_text_atomic};
use crate::protocol::{
    decode_line, encode_line, Event, LiveWindow, Op, Reply, Transaction, MAX_LINE_BYTES,
    PROTOCOL_VERSION,
};

/// Who decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The compositor decides; Pane mirrors, saves and predicts.
    Shadow,
    /// Pane decides and sends transactions.
    Authority,
}

/// Counters of what the service has seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Stats {
    pub events: u64,
    pub bad_lines: u64,
    pub saves: u64,
    pub save_errors: u64,
    /// The focus the compositor gave after a close was the one Pane predicted.
    pub focus_agreed: u64,
    /// It was another window (or none).
    pub focus_disagreed: u64,
    /// Replies from the compositor to transactions Pane sent: applied whole, or refused whole.
    pub applied: u64,
    pub rejected: u64,
}

/// Why a connection ended.
#[derive(Debug)]
pub enum ServeError {
    Io(std::io::Error),
    /// The first message was not a `Hello`, or named another protocol version.
    Handshake(String),
    /// A line longer than the protocol allows.
    LineTooLong,
}

impl std::fmt::Display for ServeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ServeError::Io(e) => write!(f, "connection error: {e}"),
            ServeError::Handshake(why) => write!(f, "handshake refused: {why}"),
            ServeError::LineTooLong => write!(f, "a line longer than {MAX_LINE_BYTES} bytes"),
        }
    }
}

impl std::error::Error for ServeError {}

impl From<std::io::Error> for ServeError {
    fn from(e: std::io::Error) -> Self {
        ServeError::Io(e)
    }
}

/// The service state.
pub struct Service {
    model: PaneModel,
    mode: Mode,
    path: Option<PathBuf>,
    /// Where the counters are written for a person or a check to read ([`Service::with_status`]).
    status_path: Option<PathBuf>,
    /// Where the accessibility tree is written ([`Service::with_a11y`]) and the text last written.
    a11y_path: Option<PathBuf>,
    a11y_text: Option<String>,
    status_written: Stats,
    status_events_at: u64,
    seq: u64,
    /// Windows the compositor has, from its events.
    live: BTreeMap<WindowId, LiveWindow>,
    focused: Option<WindowId>,
    usable: Option<Rect>,
    /// After the focused window closed: who Pane would have given the focus to (`Some(None)` = nobody).
    predicted_focus: Option<Option<WindowId>>,
    /// Transactions decided while handling an event, for [`Mode::Authority`] to hand back.
    outbox: Vec<Transaction>,
    stats: Stats,
}

impl Service {
    /// A service with a model (read from `path` by the caller, or new) that saves to `path` when it changes.
    pub fn new(model: PaneModel, mode: Mode, path: Option<PathBuf>) -> Self {
        Service {
            model,
            mode,
            path,
            status_path: None,
            a11y_path: None,
            a11y_text: None,
            status_written: Stats::default(),
            status_events_at: 0,
            seq: 0,
            live: BTreeMap::new(),
            focused: None,
            usable: None,
            predicted_focus: None,
            outbox: Vec::new(),
            stats: Stats::default(),
        }
    }

    pub fn model(&self) -> &PaneModel {
        &self.model
    }

    /// Mutable access to the model for external control commands (e.g. release_connection_holds).
    pub fn model_mut(&mut self) -> &mut PaneModel {
        &mut self.model
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// The area windows may use, as the compositor last said.
    pub fn usable(&self) -> Option<Rect> {
        self.usable
    }

    /// The window the compositor says has the focus.
    pub fn focused(&self) -> Option<WindowId> {
        self.focused
    }

    /// The compositor's answer to a transaction.
    pub fn handle_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Applied { .. } => self.stats.applied += 1,
            Reply::Rejected { .. } => self.stats.rejected += 1,
        }
        if self.status_due() {
            self.write_status();
        }
    }

    fn next_seq(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }

    /// Keep the counters in a status file too: [`Service::write_status`] writes it when the agreement counts or the replies change,
    /// every 100 events, and when a connection ends.
    pub fn with_status(mut self, path: PathBuf) -> Self {
        self.status_path = Some(path);
        self
    }

    /// Keep the accessibility tree of Pane's model in a file too ([`crate::export::semantic_tree`]), written when the model changes
    /// and when a window's geometry or the focus does.
    pub fn with_a11y(mut self, path: PathBuf) -> Self {
        self.a11y_path = Some(path);
        self
    }

    /// The accessibility tree now.
    pub fn a11y_tree(&self) -> serde_json::Value {
        let windows: Vec<LiveWindow> = self.live.values().cloned().collect();
        crate::export::semantic_tree(&self.model, &windows, self.focused)
    }

    fn write_a11y_if_changed(&mut self) {
        let Some(path) = self.a11y_path.clone() else {
            return;
        };
        // the tree depends on the model and on what the compositor said about the windows: its text is the thing to compare
        let text = self.a11y_tree().to_string();
        if self.a11y_text.as_deref() == Some(text.as_str()) {
            return;
        }
        if write_text_atomic(&path, &text).is_ok() {
            self.a11y_text = Some(text);
        } else {
            self.stats.save_errors += 1;
        }
    }

    /// The status text: what a person or a check reads on the PC. `focus_agreed` and `focus_disagreed` are the evidence for making
    /// Pane the authority; `windows` is how many the compositor last said it has.
    pub fn status_json(&self) -> String {
        serde_json::json!({
            "version": 1,
            "mode": match self.mode { Mode::Shadow => "shadow", Mode::Authority => "authority" },
            "windows": self.live.len(),
            "revision": self.model.revision(),
            "stats": self.stats,
        })
        .to_string()
    }

    /// Writes the status file now (when there is one).
    pub fn write_status(&mut self) {
        let Some(path) = self.status_path.clone() else {
            return;
        };
        match write_text_atomic(&path, &self.status_json()) {
            Ok(()) => {
                self.status_written = self.stats;
                self.status_events_at = self.stats.events;
            }
            Err(_) => self.stats.save_errors += 1,
        }
    }

    fn status_due(&self) -> bool {
        let (a, w) = (self.stats, self.status_written);
        self.status_path.is_some()
            && (a.focus_agreed != w.focus_agreed
                || a.focus_disagreed != w.focus_disagreed
                || a.applied != w.applied
                || a.rejected != w.rejected
                || a.events >= self.status_events_at + 100
                || (self.status_events_at == 0 && a.events > 0))
    }

    fn save_if_changed(&mut self, before: u64) {
        if self.model.revision() == before {
            return;
        }
        if let Some(path) = &self.path {
            match save_atomic(path, &self.model) {
                Ok(()) => self.stats.saves += 1,
                Err(_) => self.stats.save_errors += 1,
            }
        }
    }

    /// One event from the compositor. In [`Mode::Authority`] the answer is transactions to send; in [`Mode::Shadow`] it is empty.
    pub fn handle(&mut self, event: Event) -> Vec<Transaction> {
        self.stats.events += 1;
        let before = self.model.revision();
        match event {
            Event::Hello { .. } => {}
            Event::Windows { windows } => {
                // (a restarted Pane or a reconnect): match the file to the windows there are now
                let ids: Vec<(WindowId, String)> =
                    windows.iter().map(|w| (w.id, w.app_id.clone())).collect();
                let report = self.model.reattach(&ids);
                self.live = windows.into_iter().map(|w| (w.id, w)).collect();
                // windows Pane never heard of are announced to it now
                for id in report.unknown {
                    if let Some(w) = self.live.get(&id) {
                        let app = w.app_id.clone();
                        self.model.window_opened(id, &app);
                    }
                }
            }
            Event::WindowOpened {
                id,
                app_id,
                geometry,
            } => {
                self.model.window_opened(id, &app_id);
                self.live.insert(
                    id,
                    LiveWindow {
                        id,
                        app_id,
                        geometry,
                        minimized: false,
                    },
                );
            }
            Event::WindowClosed { id } => {
                if self.focused == Some(id) {
                    // who Pane would hand the focus to: the most recently focused window that is still there and not minimised
                    let live = &self.live;
                    let next = self.model.focus_after_close(|w| {
                        w != id && live.get(&w).is_some_and(|l| !l.minimized)
                    });
                    self.predicted_focus = Some(next);
                    self.focused = None;
                    // the authority gives the focus to that window (nobody to give it to: nothing to send)
                    if self.mode == Mode::Authority {
                        if let Some(next) = next {
                            let seq = self.next_seq();
                            self.outbox.push(Transaction {
                                seq,
                                frame: None,
                                ops: vec![Op::Focus { id: Some(next) }],
                            });
                        }
                    }
                }
                self.model.window_closed(id);
                self.live.remove(&id);
            }
            Event::WindowGeometry { id, geometry } => {
                if let Some(w) = self.live.get_mut(&id) {
                    w.geometry = geometry;
                }
            }
            Event::WindowMinimized { id, minimized } => {
                if let Some(w) = self.live.get_mut(&id) {
                    w.minimized = minimized;
                }
            }
            Event::FocusChanged { id } => {
                // an authority's compositor holds the focus back until Pane's answer arrives: the gap (nobody has it) is not the
                // answer, so the prediction waits for the window that takes it
                if self.mode == Mode::Authority
                    && id.is_none()
                    && matches!(self.predicted_focus, Some(Some(_)))
                {
                    self.focused = None;
                    self.save_if_changed(before);
                    self.write_a11y_if_changed();
                    return std::mem::take(&mut self.outbox);
                }
                if let Some(predicted) = self.predicted_focus.take() {
                    if predicted == id {
                        self.stats.focus_agreed += 1;
                    } else {
                        self.stats.focus_disagreed += 1;
                    }
                }
                self.focused = id;
                if let Some(id) = id {
                    self.model.note_focus(id);
                }
            }
            Event::Usable { area } => self.usable = Some(area),
            Event::Tick { .. } => {}
            // TS13: Focus Space events are informational; Pane records them but takes no action (the compositor
            // already applied the workspace switch and window move that created or exited the focus space).
            Event::FocusSpaceEntered { .. } | Event::FocusSpaceExited { .. } => {}
            // TS12: a named refusal from the compositor is recorded for diagnostics.
            Event::Refused { refusal } => self.model.record_refusal(refusal),
            // TS18/TS19: focus proposals and holds are informational events from the compositor;
            // Pane records refusals but takes no action on proposals or hold notifications (the
            // compositor already applied the state change that triggered them).
            Event::FocusProposed { .. }
            | Event::HoldAdded { .. }
            | Event::HoldReleased { .. }
            | Event::ConnectionHoldsReleased { .. } => {}
        }
        self.save_if_changed(before);
        self.write_a11y_if_changed();
        if self.status_due() {
            self.write_status();
        }
        match self.mode {
            Mode::Shadow => vec![],
            Mode::Authority => std::mem::take(&mut self.outbox),
        }
    }
}

/// Serves one connection: the first line must be a `Hello` of this protocol version; then each line is an event handled by
/// `service`, and the transactions it answers with are written back, one per line. A line that is not a message is counted and
/// skipped (a reply to a transaction is handled as one); a line over the limit ends the connection. Ends `Ok` when the other
/// side closes.
pub fn serve<R: BufRead, W: Write>(
    service: &mut Service,
    reader: R,
    writer: W,
) -> Result<(), ServeError> {
    let mut access = service;
    let result = serve_loop(&mut access, reader, writer);
    // a connection that ends leaves the counters on disk
    access.write_status();
    result
}

/// Like `serve`, but the service is shared with other threads (the control socket): it is locked for one message at a time,
/// never for the whole connection, so a control command is answered while the compositor stays connected (TS19).
pub fn serve_shared<R: BufRead, W: Write>(
    service: &std::sync::Mutex<Service>,
    reader: R,
    writer: W,
) -> Result<(), ServeError> {
    let mut access = service;
    let result = serve_loop(&mut access, reader, writer);
    access.with(|s| s.write_status());
    result
}

/// How `serve_loop` reaches the service: directly, or through a lock taken per message.
trait Access {
    fn with<T>(&mut self, f: impl FnOnce(&mut Service) -> T) -> T;
}

impl Access for &mut Service {
    fn with<T>(&mut self, f: impl FnOnce(&mut Service) -> T) -> T {
        f(self)
    }
}

impl Access for &std::sync::Mutex<Service> {
    fn with<T>(&mut self, f: impl FnOnce(&mut Service) -> T) -> T {
        let mut g = self.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut g)
    }
}

fn serve_loop<A: Access, R: BufRead, W: Write>(
    service: &mut A,
    mut reader: R,
    mut writer: W,
) -> Result<(), ServeError> {
    let mut line = String::new();
    let mut first = true;
    loop {
        line.clear();
        let n = reader
            .by_ref()
            .take(MAX_LINE_BYTES as u64 + 2)
            .read_line(&mut line)?;
        if n == 0 {
            return Ok(());
        }
        if line.len() > MAX_LINE_BYTES {
            return Err(ServeError::LineTooLong);
        }
        if line.trim().is_empty() {
            continue;
        }
        let event: Event = match decode_line(&line) {
            Ok(e) => e,
            Err(_) if first => {
                return Err(ServeError::Handshake(
                    "the first message is not a message".into(),
                ))
            }
            Err(_) => {
                // the compositor's replies to transactions share the line stream with its events (their `type` values differ)
                match decode_line::<Reply>(&line) {
                    Ok(reply) => service.with(|s| s.handle_reply(reply)),
                    Err(_) => service.with(|s| s.stats.bad_lines += 1),
                }
                continue;
            }
        };
        if first {
            match &event {
                Event::Hello { protocol } if *protocol == PROTOCOL_VERSION => {}
                Event::Hello { protocol } => {
                    return Err(ServeError::Handshake(format!(
                        "protocol {protocol}, this Pane speaks {PROTOCOL_VERSION}"
                    )))
                }
                _ => {
                    return Err(ServeError::Handshake(
                        "the first message is not a hello".into(),
                    ))
                }
            }
            first = false;
        }
        for tx in service.with(|s| s.handle(event)) {
            writer.write_all(encode_line(&tx).as_bytes())?;
            writer.write_all(b"\n")?;
        }
        writer.flush()?;
    }
}
