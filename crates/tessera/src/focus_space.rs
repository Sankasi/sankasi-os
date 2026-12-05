//! TS13–TS15: Focus Space (fullscreen promotion with origin record and orphan reporting).
//!
//! Per Tessera §9.3–9.4 and merged-window-arrangement.md §2 decision 4:
//! - TS13: `request_focus_space` creates a dedicated workspace and records origin before promotion.
//! - TS14: `exit_focus_space` restores to origin; if origin workspace is gone, reports orphan.
//! - TS15: Esc exits Focus Space and restores; reachable and escapable without a trackpad.
//!
//! No pixels, no capture. Pure decisions returning named refusals.

use crate::Refusal;
use serde::{Deserialize, Serialize};

/// A rectangle in display coordinates. Pure data, no pixel operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frame {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

/// The origin record written before any promotion to fullscreen (Focus Space).
/// Per Tessera §9.3: records where the window came from so decline or exit can restore it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OriginRecord {
    /// The workspace index the window came from. Set to `usize::MAX` when the workspace is removed.
    pub origin_workspace: usize,
    /// The frame it held there.
    pub origin_frame: Frame,
    /// Its tiling or staging neighbours at the time (window ids).
    pub origin_set: Vec<u64>,
    /// The workspace index that was removed (only set when origin_workspace == usize::MAX).
    #[serde(default)]
    pub removed_origin: Option<usize>,
}

/// An orphan event: a window whose originating workspace no longer exists.
/// Per Tessera §9.4: reported, never silently dropped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrphanEvent {
    /// The window that lost its origin.
    pub window: u64,
    /// The workspace index that no longer exists.
    pub missing_origin: usize,
    /// The workspace index the window was parked on (always the currently visible one).
    pub parked_on: usize,
}

/// The result of requesting a Focus Space (fullscreen promotion).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FocusSpaceResult {
    /// Promotion accepted: a new workspace was created, origin recorded.
    Accepted {
        new_workspace: usize,
        origin: OriginRecord,
    },
    /// Promotion refused with a named reason.
    Refused(Refusal),
}

/// The result of exiting a Focus Space (decline / Esc / restore).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExitFocusSpaceResult {
    /// Restored to origin successfully.
    Restored { origin: OriginRecord },
    /// Origin workspace is gone; window parked on visible workspace, orphan reported.
    Orphaned(OrphanEvent),
    /// Exit refused (e.g. hold active during transit).
    Refused(Refusal),
}

/// Pure arrangement state for Focus Space decisions. No pixels, no capture.
#[derive(Debug, Clone)]
pub struct FocusSpaceState {
    /// Number of workspaces.
    pub workspace_count: usize,
    /// Index of the currently visible workspace.
    pub visible_workspace: usize,
    /// Windows currently in fullscreen (Focus Space) with their origin records.
    pub fullscreen_windows: Vec<(u64, OriginRecord)>,
    /// Recent orphan events for diagnostics.
    pub orphan_events: Vec<OrphanEvent>,
    /// Generation counter: incremented on every state change.
    pub generation: u64,
}

impl FocusSpaceState {
    /// Create a new state with one default workspace.
    pub fn new() -> Self {
        Self {
            workspace_count: 1,
            visible_workspace: 0,
            fullscreen_windows: Vec::new(),
            orphan_events: Vec::new(),
            generation: 0,
        }
    }

    /// TS13: Request a Focus Space for a window. Creates a dedicated workspace, records origin.
    /// Per Tessera §9.3: origin is recorded before any promotion.
    pub fn request_focus_space(
        &mut self,
        window: u64,
        current_frame: Frame,
        current_neighbours: Vec<u64>,
    ) -> FocusSpaceResult {
        // Check if window is already in a Focus Space
        if self.fullscreen_windows.iter().any(|(w, _)| *w == window) {
            return FocusSpaceResult::Refused(Refusal::new(
                "already-fullscreen",
                format!("window {window}"),
                false,
            ));
        }

        let origin = OriginRecord {
            origin_workspace: self.visible_workspace,
            origin_frame: current_frame,
            origin_set: current_neighbours,
            removed_origin: None,
        };

        let new_workspace = self.workspace_count;
        self.workspace_count += 1;
        self.visible_workspace = new_workspace;
        self.fullscreen_windows.push((window, origin.clone()));
        self.generation += 1;

        FocusSpaceResult::Accepted {
            new_workspace,
            origin,
        }
    }

    /// TS14/TS15: Exit a Focus Space. Restores to origin, or reports orphan if origin is gone.
    /// Per Tessera §9.4: if the originating workspace no longer exists, the window is placed
    /// on the currently visible workspace and reported as orphaned. Never discarded.
    pub fn exit_focus_space(&mut self, window: u64) -> ExitFocusSpaceResult {
        let idx = match self
            .fullscreen_windows
            .iter()
            .position(|(w, _)| *w == window)
        {
            Some(i) => i,
            None => {
                return ExitFocusSpaceResult::Refused(Refusal::new(
                    "not-in-focus-space",
                    format!("window {window}"),
                    false,
                ));
            }
        };

        let (_, origin) = self.fullscreen_windows.remove(idx);

        // Check if origin workspace was invalidated by remove_workspace (usize::MAX sentinel)
        if origin.origin_workspace == usize::MAX {
            let orphan = OrphanEvent {
                window,
                missing_origin: origin.removed_origin.unwrap_or(0),
                parked_on: self.visible_workspace,
            };
            self.orphan_events.push(orphan.clone());
            self.generation += 1;
            return ExitFocusSpaceResult::Orphaned(orphan);
        }

        // Restore: switch back to origin workspace
        self.visible_workspace = origin.origin_workspace;
        self.generation += 1;
        ExitFocusSpaceResult::Restored { origin }
    }

    /// Remove a workspace by index. Shifts higher indices down. Returns true if removed.
    /// Does NOT remove the last workspace.
    /// Origin records referencing the removed workspace are marked with `usize::MAX` so
    /// `exit_focus_space` can detect them as orphaned (Tessera §9.4).
    pub fn remove_workspace(&mut self, ws: usize) -> bool {
        if self.workspace_count <= 1 || ws >= self.workspace_count {
            return false;
        }
        self.workspace_count -= 1;
        // Shift visible workspace if needed
        if self.visible_workspace == ws {
            self.visible_workspace = 0;
        } else if self.visible_workspace > ws {
            self.visible_workspace -= 1;
        }
        // Shift or invalidate origin references in fullscreen windows
        for (_, origin) in &mut self.fullscreen_windows {
            if origin.origin_workspace == ws {
                // Origin workspace was removed — store the actual index and mark as invalid
                origin.removed_origin = Some(ws);
                origin.origin_workspace = usize::MAX;
            } else if origin.origin_workspace > ws {
                origin.origin_workspace -= 1;
            }
        }
        self.generation += 1;
        true
    }
}

impl Default for FocusSpaceState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── TS13: request_focus_space creates a dedicated workspace with origin record ──

    #[test]
    fn ts13_request_focus_space_creates_workspace_and_records_origin() {
        let mut state = FocusSpaceState::new();
        let original_ws = state.visible_workspace;
        let frame = Frame {
            x: 10,
            y: 20,
            w: 800,
            h: 600,
        };
        let neighbours = vec![100, 200];

        let result = state.request_focus_space(42, frame, neighbours.clone());

        match result {
            FocusSpaceResult::Accepted {
                new_workspace,
                origin,
            } => {
                assert_ne!(new_workspace, original_ws, "must create a NEW workspace");
                assert_eq!(state.workspace_count, 2);
                assert_eq!(state.visible_workspace, new_workspace);
                assert_eq!(origin.origin_workspace, original_ws);
                assert_eq!(origin.origin_frame, frame);
                assert_eq!(origin.origin_set, neighbours);
                assert_eq!(state.fullscreen_windows.len(), 1);
                assert_eq!(state.fullscreen_windows[0].0, 42);
            }
            other => panic!("expected Accepted, got {:?}", other),
        }
    }

    #[test]
    fn ts13_duplicate_focus_space_is_refused() {
        let mut state = FocusSpaceState::new();
        let frame = Frame {
            x: 0,
            y: 0,
            w: 100,
            h: 100,
        };

        state.request_focus_space(42, frame, vec![]);
        let result = state.request_focus_space(42, frame, vec![]);

        match result {
            FocusSpaceResult::Refused(r) => {
                assert_eq!(r.name, "already-fullscreen");
                assert!(!r.retry_meaningful);
            }
            other => panic!("expected Refused, got {:?}", other),
        }
    }

    #[test]
    fn ts13_generation_increments_on_focus_space() {
        let mut state = FocusSpaceState::new();
        let g0 = state.generation;
        state.request_focus_space(
            42,
            Frame {
                x: 0,
                y: 0,
                w: 100,
                h: 100,
            },
            vec![],
        );
        assert_eq!(state.generation, g0 + 1);
    }

    // ── TS14: orphan reporting when origin workspace is gone ──

    #[test]
    fn ts14_exit_focus_space_restores_when_origin_exists() {
        let mut state = FocusSpaceState::new();
        let original_ws = state.visible_workspace;
        let frame = Frame {
            x: 0,
            y: 0,
            w: 100,
            h: 100,
        };

        state.request_focus_space(42, frame, vec![]);
        let result = state.exit_focus_space(42);

        match result {
            ExitFocusSpaceResult::Restored { origin } => {
                assert_eq!(origin.origin_workspace, original_ws);
                assert_eq!(state.visible_workspace, original_ws);
                assert!(state.fullscreen_windows.is_empty());
                assert!(state.orphan_events.is_empty());
            }
            other => panic!("expected Restored, got {:?}", other),
        }
    }

    #[test]
    fn ts14_exit_focus_space_reports_orphan_when_origin_gone() {
        let mut state = FocusSpaceState::new();
        let original_ws = state.visible_workspace;

        state.request_focus_space(
            42,
            Frame {
                x: 0,
                y: 0,
                w: 100,
                h: 100,
            },
            vec![],
        );
        // Remove the origin workspace while the window is in Focus Space
        assert!(state.remove_workspace(original_ws));

        let result = state.exit_focus_space(42);

        match result {
            ExitFocusSpaceResult::Orphaned(event) => {
                assert_eq!(event.window, 42);
                assert_eq!(event.missing_origin, original_ws);
                assert_eq!(event.parked_on, state.visible_workspace);
                assert_eq!(state.orphan_events.len(), 1);
                assert_eq!(state.orphan_events[0], event);
                // Window must NOT be discarded
                assert!(state.fullscreen_windows.is_empty()); // removed from fullscreen
                                                              // But parked on visible workspace (not dropped)
                assert!(event.parked_on < state.workspace_count);
            }
            other => panic!("expected Orphaned, got {:?}", other),
        }
    }

    #[test]
    fn ts14_orphan_never_discards_window() {
        let mut state = FocusSpaceState::new();
        state.request_focus_space(
            42,
            Frame {
                x: 0,
                y: 0,
                w: 100,
                h: 100,
            },
            vec![],
        );
        let original_ws = state.fullscreen_windows[0].1.origin_workspace;
        state.remove_workspace(original_ws);
        state.exit_focus_space(42);

        // The orphan event must exist — proof the window was not silently dropped
        assert!(!state.orphan_events.is_empty());
        assert_eq!(state.orphan_events[0].window, 42);
    }

    // ── TS15: reachable and escapable (Esc exits Focus Space) ──

    #[test]
    fn ts15_esc_exits_focus_space_and_restores() {
        let mut state = FocusSpaceState::new();
        let original_ws = state.visible_workspace;
        let frame = Frame {
            x: 50,
            y: 50,
            w: 1920,
            h: 1080,
        };

        // Enter Focus Space
        let enter = state.request_focus_space(42, frame, vec![]);
        assert!(matches!(enter, FocusSpaceResult::Accepted { .. }));
        assert_ne!(state.visible_workspace, original_ws);

        // Esc exits (modelled as exit_focus_space)
        let exit = state.exit_focus_space(42);
        match exit {
            ExitFocusSpaceResult::Restored { origin } => {
                assert_eq!(origin.origin_frame, frame);
                assert_eq!(state.visible_workspace, original_ws);
            }
            other => panic!("Esc should restore, got {:?}", other),
        }
    }

    #[test]
    fn ts15_exit_nonexistent_focus_space_is_refused() {
        let mut state = FocusSpaceState::new();

        let result = state.exit_focus_space(999);
        match result {
            ExitFocusSpaceResult::Refused(r) => {
                assert_eq!(r.name, "not-in-focus-space");
                assert!(!r.retry_meaningful);
            }
            other => panic!("expected Refused, got {:?}", other),
        }
    }

    #[test]
    fn ts15_multiple_focus_spaces_independent() {
        let mut state = FocusSpaceState::new();
        let f1 = Frame {
            x: 0,
            y: 0,
            w: 100,
            h: 100,
        };
        let f2 = Frame {
            x: 200,
            y: 200,
            w: 200,
            h: 200,
        };

        state.request_focus_space(1, f1, vec![]);
        let ws1 = state.visible_workspace;

        // Second window enters its own Focus Space from within w1's workspace
        state.request_focus_space(2, f2, vec![]);
        let ws2 = state.visible_workspace;

        assert_ne!(ws1, ws2);
        assert_eq!(state.fullscreen_windows.len(), 2);

        // Exit w2 first
        let r2 = state.exit_focus_space(2);
        assert!(matches!(r2, ExitFocusSpaceResult::Restored { .. }));
        assert_eq!(state.visible_workspace, ws1);

        // Exit w1
        let r1 = state.exit_focus_space(1);
        assert!(matches!(r1, ExitFocusSpaceResult::Restored { .. }));
        assert!(state.fullscreen_windows.is_empty());
    }
}
