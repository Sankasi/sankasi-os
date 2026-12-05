// SPDX-License-Identifier: Apache-2.0
//! The wire between the compositor and Pane, one JSON object per line.
//!
//! Compositor to Pane: [`Event`] (what happened to windows, the frame tick). Pane to compositor: [`Transaction`] (ordered
//! changes, applied together on a frame tick, each with a sequence number) and the compositor's [`Reply`] to it. Pane never
//! asks the compositor to draw: a [`Op::Geometry`] asks that the window's geometry be set (the compositor asks the client to
//! resize and the client's own commit moves the surface).

use serde::{Deserialize, Serialize};

use crate::model::{Rect, Refusal, TileZone, WindowId};

/// The version of this protocol.
pub const PROTOCOL_VERSION: u32 = 1;

/// The longest line either side accepts.
pub const MAX_LINE_BYTES: usize = 1 << 20;

/// A window as the compositor reports it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveWindow {
    pub id: WindowId,
    pub app_id: String,
    pub geometry: Rect,
    pub minimized: bool,
}

/// Compositor to Pane.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// First message on a connection, and again after the compositor reconnects.
    Hello {
        protocol: u32,
    },
    /// Every window there is now: what a restarted Pane reattaches to.
    Windows {
        windows: Vec<LiveWindow>,
    },
    WindowOpened {
        id: WindowId,
        app_id: String,
        geometry: Rect,
    },
    WindowClosed {
        id: WindowId,
    },
    WindowGeometry {
        id: WindowId,
        geometry: Rect,
    },
    /// A window was minimised or restored.
    WindowMinimized {
        id: WindowId,
        minimized: bool,
    },
    /// Who has the keyboard focus now.
    FocusChanged {
        id: Option<WindowId>,
    },
    /// The area windows may use (what no panel or dock reserves), for tiling.
    Usable {
        area: Rect,
    },
    /// A frame tick: the moment a transaction sent now would land in the next frame.
    Tick {
        frame: u64,
    },
    /// TS13: a window entered a Focus Space (a dedicated workspace created for it).
    FocusSpaceEntered {
        window: WindowId,
        workspace: usize,
        origin_workspace: usize,
    },
    /// TS13: a window exited its Focus Space and returned to its origin (or was parked if the origin is gone).
    FocusSpaceExited {
        window: WindowId,
        returned_to: usize,
        orphaned: bool,
    },
    /// TS12: a named refusal was produced by Pane or the compositor.
    Refused {
        refusal: Refusal,
    },
    /// TS18: a focus proposal outcome (accepted, refused, or deferred).
    FocusProposed {
        proposal: crate::model::FocusProposal,
    },
    /// TS19: a connection-owned hold was added.
    HoldAdded {
        connection_id: u64,
        tag: String,
        gesture: crate::model::GestureClass,
        reason: String,
    },
    /// TS19: a connection-owned hold was released.
    HoldReleased {
        connection_id: u64,
        tag: String,
    },
    /// TS19: all holds for a connection were released (owner disconnected).
    ConnectionHoldsReleased {
        connection_id: u64,
        count: usize,
    },
}

/// One change of a [`Transaction`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    Geometry {
        id: WindowId,
        rect: Rect,
    },
    Visible {
        id: WindowId,
        visible: bool,
    },
    /// Stacking order, bottom first; windows not named keep their place.
    Order {
        ids: Vec<WindowId>,
    },
    Focus {
        id: Option<WindowId>,
    },
}

/// Pane to compositor: changes that all land in one frame or not at all.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transaction {
    pub seq: u64,
    /// The tick it was made for; the compositor drops one made for a tick that has passed (stale).
    pub frame: Option<u64>,
    pub ops: Vec<Op>,
}

/// Pane to compositor: the first line a Pane sends when it is the authority (a shadow Pane sends no hello). The compositor
/// holds the focus hand-over back for an authority and for no other Pane.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneHello {
    pub pane_hello: PaneHelloBody,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneHelloBody {
    pub protocol: u32,
    pub mode: String,
}

/// The line an authority Pane sends first.
pub fn authority_hello_line() -> String {
    encode_line(&PaneHello {
        pane_hello: PaneHelloBody {
            protocol: PROTOCOL_VERSION,
            mode: "authority".into(),
        },
    })
}

/// The compositor's answer to a transaction.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Reply {
    Applied { seq: u64 },
    Rejected { seq: u64, reason: String },
}

/// Why a line was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum ProtocolError {
    TooLong,
    Format(String),
}

impl std::fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProtocolError::TooLong => write!(f, "line longer than {MAX_LINE_BYTES} bytes"),
            ProtocolError::Format(e) => write!(f, "not a message: {e}"),
        }
    }
}

impl std::error::Error for ProtocolError {}

/// A message as one line (no newline inside; the caller adds the newline).
pub fn encode_line<T: Serialize>(message: &T) -> String {
    serde_json::to_string(message).unwrap_or_default()
}

/// A line as a message.
pub fn decode_line<'a, T: Deserialize<'a>>(line: &'a str) -> Result<T, ProtocolError> {
    if line.len() > MAX_LINE_BYTES {
        return Err(ProtocolError::TooLong);
    }
    serde_json::from_str(line.trim_end()).map_err(|e| ProtocolError::Format(e.to_string()))
}

/// The tile a transaction would give a window: its zone's rectangle in the usable area.
pub fn tile_ops(id: WindowId, zone: TileZone, usable: Rect) -> Vec<Op> {
    vec![Op::Geometry {
        id,
        rect: crate::model::tile_rect(zone, usable),
    }]
}
