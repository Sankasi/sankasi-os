//! OR8 step 2 (docs/design/pane-split.md): layout changes from Pane land as transactions on the frame tick, whole or not at all.
//!
//! A [`Transaction`] (platform/pane protocol) is submitted at any time and waits in a bounded queue. In the layout-commit phase of
//! a frame ([`commit`]) the ones due come out, oldest first, and each is checked against the windows as they are: every window it
//! names exists, a geometry is a size a window can have, no window it resizes still has an earlier resize in flight, the focus
//! goes to a window that can take it. If any change fails, **none** is applied and the reply is `Rejected` with the reason; if
//! all pass they are applied together and the reply is `Applied`. A resize is "in flight" from the configure sent to the client
//! until the client commits a buffer (or [`RESIZE_TIMEOUT_FRAMES`] frames pass, so a hung client does not block Pane for good).
//!
//! The replies wait in [`LayoutState::take_replies`]; the in-process Pane of step 2 reads them, the Pane service of step 3 gets
//! them over its socket.

use std::collections::{HashMap, HashSet};

use sankasi_pane::protocol::{Op, Reply, Transaction};
use sankasi_pane::Gate;

use crate::state::{CompositorState, Rect, WindowId};

/// Frames a resize may stay unanswered by the client before Pane may ask again.
pub const RESIZE_TIMEOUT_FRAMES: u64 = 30;
/// The largest width or height a window may be given.
pub const MAX_SIDE: u32 = 16384;
/// How long the compositor waits for the Pane that decides the focus hand-over before it makes the choice itself.
pub const HANDOVER_DEADLINE: std::time::Duration = std::time::Duration::from_millis(250);

/// The queue, the resizes in flight and the windows Pane hid.
#[derive(Default)]
pub struct LayoutState {
    gate: Gate,
    /// Per window: the client's buffer sequence when the resize was asked, and the tick it was asked on.
    in_flight: HashMap<WindowId, (u64, u64)>,
    hidden: HashSet<WindowId>,
    replies: Vec<Reply>,
    ticks: u64,
    pub applied: u64,
    pub rejected: u64,
    /// OR8 step 3b-4: Pane decides who gets the focus when the focused window closes (set by the link: the compositor is enabled
    /// for it and a Pane that said it is the authority is connected).
    pub authority: bool,
    /// Since when the compositor has held the hand-over back, waiting for Pane's answer.
    handover: Option<std::time::Instant>,
    /// How many hand-overs the compositor made itself because Pane did not answer in time or went away.
    pub handover_fallbacks: u64,
}

impl LayoutState {
    /// Takes a transaction in; it is applied on the next tick (or the one it names). A refusal at the door is also a reply.
    pub fn submit(&mut self, tx: Transaction) {
        if let Err(reply) = self.gate.submit(tx) {
            self.rejected += 1;
            self.replies.push(reply);
        }
    }

    /// The replies to transactions since the last call, in order.
    pub fn take_replies(&mut self) -> Vec<Reply> {
        std::mem::take(&mut self.replies)
    }

    /// Whether Pane hid this window (`Op::Visible { visible: false }`).
    pub fn is_hidden(&self, id: WindowId) -> bool {
        self.hidden.contains(&id)
    }

    /// Whether a window has a resize the client has not answered.
    pub fn resize_in_flight(&self, id: WindowId) -> bool {
        self.in_flight.contains_key(&id)
    }

    /// How many transactions wait for a tick.
    pub fn queued(&self) -> usize {
        self.gate.queued()
    }

    /// The focused window closed: when Pane decides, hold the hand-over back and wait for its answer (a `Focus` transaction);
    /// [`commit_at`] makes the compositor's own choice if the answer does not come in time or Pane goes away. False when the
    /// compositor decides, as it always did.
    pub fn defer_focus_handover(&mut self) -> bool {
        if self.authority {
            self.handover.get_or_insert_with(std::time::Instant::now);
            true
        } else {
            false
        }
    }

    /// Whether a hand-over is being held back for Pane.
    pub fn waiting_for_pane(&self) -> bool {
        self.handover.is_some()
    }

    /// Forgets a window that closed.
    pub fn window_closed(&mut self, id: WindowId) {
        self.in_flight.remove(&id);
        self.hidden.remove(&id);
    }
}

/// Submits a transaction to the compositor's layout queue.
pub fn submit(state: &mut CompositorState, tx: Transaction) {
    state.layout.submit(tx);
}

/// The layout-commit phase of one frame: counts the tick and applies what is due.
pub fn commit(state: &mut CompositorState) {
    let frame = state.layout.ticks + 1;
    commit_at(state, frame);
}

/// [`commit`] at a given tick number (ticks only go forward).
pub fn commit_at(state: &mut CompositorState, frame: u64) {
    let mut ls = std::mem::take(&mut state.layout);
    ls.ticks = ls.ticks.max(frame);
    // a resize is answered when the client commits a new buffer; a window that went, or sat on it too long, is let go
    ls.in_flight.retain(|id, (asked_seq, asked_frame)| {
        state
            .windows
            .get(id)
            .is_some_and(|w| w.client_seq == *asked_seq)
            && frame.saturating_sub(*asked_frame) < RESIZE_TIMEOUT_FRAMES
    });
    ls.hidden.retain(|id| state.windows.contains_key(id));
    let due = ls.gate.tick(frame);
    ls.rejected += due.refused.len() as u64;
    ls.replies.extend(due.refused);
    for tx in due.apply {
        match validate(state, &ls, &tx) {
            Ok(()) => {
                apply(state, &mut ls, &tx, frame);
                ls.applied += 1;
                ls.replies.push(Reply::Applied { seq: tx.seq });
            }
            Err(reason) => {
                ls.rejected += 1;
                ls.replies.push(Reply::Rejected {
                    seq: tx.seq,
                    reason,
                });
            }
        }
    }
    // a hand-over held back for Pane: its answer may have come in this tick (the Focus op above cleared it); if Pane went away, or
    // has not answered in time, the compositor makes the choice it always made. A person who took the focus meanwhile has chosen.
    if let Some(since) = ls.handover {
        if state.focused_window.is_some() {
            ls.handover = None;
        } else if !ls.authority || since.elapsed() >= HANDOVER_DEADLINE {
            ls.handover = None;
            ls.handover_fallbacks += 1;
            let next = state
                .pane
                .focus_after_close(|w| {
                    state
                        .windows
                        .get(&WindowId(w))
                        .is_some_and(|ws| !ws.minimized)
                })
                .map(WindowId);
            if next.is_some() {
                crate::windows::set_focus(state, next);
            }
        }
    }
    state.layout = ls;
}

fn window(state: &CompositorState, id: u64) -> Result<&crate::state::WindowState, String> {
    state
        .windows
        .get(&WindowId(id))
        .ok_or_else(|| format!("no window {id}"))
}

/// Every change of the transaction against the windows as they are now; the first that cannot be applied refuses the whole.
fn validate(state: &CompositorState, ls: &LayoutState, tx: &Transaction) -> Result<(), String> {
    for op in &tx.ops {
        match op {
            Op::Geometry { id, rect } => {
                let w = window(state, *id)?;
                if w.fullscreen {
                    return Err(format!("window {id} is full screen"));
                }
                if rect.width < crate::windows::MIN_WINDOW_WIDTH
                    || rect.height < crate::windows::MIN_WINDOW_HEIGHT
                {
                    return Err(format!(
                        "window {id} cannot be smaller than {}x{}",
                        crate::windows::MIN_WINDOW_WIDTH,
                        crate::windows::MIN_WINDOW_HEIGHT
                    ));
                }
                if rect.width > MAX_SIDE || rect.height > MAX_SIDE {
                    return Err(format!("window {id} cannot be larger than {MAX_SIDE}"));
                }
                if ls.resize_in_flight(WindowId(*id)) {
                    return Err(format!("busy: window {id} has a resize in flight"));
                }
            }
            Op::Visible { id, .. } => {
                window(state, *id)?;
            }
            Op::Order { ids } => {
                if ids.is_empty() {
                    return Err("order names no window".into());
                }
                let mut seen = HashSet::new();
                for id in ids {
                    window(state, *id)?;
                    if !seen.insert(*id) {
                        return Err(format!("order names window {id} twice"));
                    }
                }
            }
            Op::Focus { id: Some(id) } => {
                if window(state, *id)?.minimized {
                    return Err(format!(
                        "window {id} is minimised and cannot take the focus"
                    ));
                }
            }
            Op::Focus { id: None } => {}
        }
    }
    Ok(())
}

/// Applies a transaction that passed [`validate`]: nothing here can fail.
fn apply(state: &mut CompositorState, ls: &mut LayoutState, tx: &Transaction, frame: u64) {
    for op in &tx.ops {
        match op {
            Op::Geometry { id, rect } => {
                let wid = WindowId(*id);
                if let Some(w) = state.windows.get_mut(&wid) {
                    w.geometry = Rect {
                        x: rect.x,
                        y: rect.y,
                        width: rect.width,
                        height: rect.height,
                    };
                    ls.in_flight.insert(wid, (w.client_seq, frame));
                    // the client is told the size through the same path every other resize takes
                    state
                        .pending_configure
                        .push((wid, rect.width, rect.height, false));
                }
            }
            Op::Visible { id, visible } => {
                let wid = WindowId(*id);
                if *visible {
                    ls.hidden.remove(&wid);
                } else {
                    ls.hidden.insert(wid);
                }
            }
            Op::Order { ids } => state.pane.raise(ids),
            Op::Focus { id } => {
                // Pane's answer to a hand-over being held back, or any other focus it decides
                ls.handover = None;
                crate::windows::set_focus(state, id.map(WindowId));
            }
        }
    }
    state.wayland_dirty = true;
}
