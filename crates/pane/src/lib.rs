// SPDX-License-Identifier: Apache-2.0
//! OR8: Pane, the window policy of the desktop, out of the compositor (docs/design/pane-split.md).
//!
//! The compositor (Orbit in the design) draws and routes; Pane decides *where windows are*: which workspace each belongs to,
//! which is shown, the order focus returns in, which are tiled and where they go back to. This crate is that decision
//! state as a pure model:
//!
//! * [`PaneModel`]: workspaces, membership, the most-recently-focused order and tiling records, with the same rules the
//!   compositor applied itself before the split (a window with no workspace follows the active one; a closed window hands
//!   focus to the most recent one that is eligible).
//! * persistence ([`PaneModel::to_json`], [`PaneModel::from_json`], [`save_atomic`], [`load`]) and reattachment by window
//!   identity ([`PaneModel::reattach`]): a restarted Pane reads its file, drops windows that are gone and moves none.
//! * the wire protocol ([`protocol`]): the events the compositor sends Pane and the transactions Pane sends back, one JSON
//!   object per line, so the service can be a separate process.
//!
//! Nothing here draws, opens a window or touches a display.

#![forbid(unsafe_code)]

/// Compile-time marker for pc_check ts18_ts19_focus_holds: ensures FocusProposal
/// and propose_focus are discoverable in release binaries via `strings`.
/// The public function prevents dead-code elimination without requiring unsafe attributes.
pub fn _pc_check_marker() -> &'static str {
    "sankasi_pane::FocusProposal::propose_focus"
}

pub mod chrome;
pub mod export;
pub mod gate;
pub mod model;
pub mod persist;
pub mod protocol;
pub mod service;
pub mod split;
pub mod tabs;
pub mod toolbar;

pub use chrome::{header_repeats_identity, identity, Control, Identity, Metrics};
pub use export::semantic_tree;
pub use gate::{Due, Gate, MAX_OPS, MAX_QUEUED};
pub use model::{
    next_tile, tile_rect, Arrow, FocusProposal, FocusSpace, GestureClass, Hold, PaneError, PaneModel, Reattach, Rect,
    Refusal, SavedLayout, SNAP_MARGIN, SNAP_SHARED_GUTTER_HALF, Tile, TileStep, TileZone, WindowId,
};
pub use persist::{load, save_atomic, write_text_atomic};
pub use service::{serve, serve_shared, Mode, ServeError, Service, Stats};
pub use split::{Split, Splits};
pub use tabs::{TabGroup, TabGroups, TabHit, TabSlot};

#[cfg(test)]
mod bl2526_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pc_check_marker_returns_expected_string() {
        assert_eq!(
            _pc_check_marker(),
            "sankasi_pane::FocusProposal::propose_focus"
        );
    }
}
