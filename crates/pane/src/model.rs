// SPDX-License-Identifier: Apache-2.0
//! The policy state: workspaces, membership, focus order, tiling.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// A window's identity for the life of the compositor's session (the compositor's own id; it does not change while the
/// window lives, so Pane can reattach to it after a restart).
pub type WindowId = u64;

/// A rectangle in output pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Where a tiled window sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TileZone {
    LeftHalf,
    RightHalf,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    /// Thirds and two thirds of the width: for wide screens, a document beside a reference.
    LeftThird,
    MiddleThird,
    RightThird,
    LeftTwoThirds,
    RightTwoThirds,
}

impl TileZone {
    /// Every zone, in the order the tile picker lists them: halves, quarters, thirds.
    pub const ALL: [TileZone; 11] = [
        TileZone::LeftHalf,
        TileZone::RightHalf,
        TileZone::TopLeft,
        TileZone::TopRight,
        TileZone::BottomLeft,
        TileZone::BottomRight,
        TileZone::LeftThird,
        TileZone::MiddleThird,
        TileZone::RightThird,
        TileZone::LeftTwoThirds,
        TileZone::RightTwoThirds,
    ];

    /// The words for a zone, as the picker and the accessibility tree say them.
    pub fn label(self) -> &'static str {
        match self {
            TileZone::LeftHalf => "left half",
            TileZone::RightHalf => "right half",
            TileZone::TopLeft => "top left",
            TileZone::TopRight => "top right",
            TileZone::BottomLeft => "bottom left",
            TileZone::BottomRight => "bottom right",
            TileZone::LeftThird => "left third",
            TileZone::MiddleThird => "middle third",
            TileZone::RightThird => "right third",
            TileZone::LeftTwoThirds => "left two thirds",
            TileZone::RightTwoThirds => "right two thirds",
        }
    }

    /// The group the picker puts a zone in.
    pub fn group(self) -> &'static str {
        match self {
            TileZone::LeftHalf | TileZone::RightHalf => "halves",
            TileZone::TopLeft
            | TileZone::TopRight
            | TileZone::BottomLeft
            | TileZone::BottomRight => "quarters",
            _ => "thirds",
        }
    }
}

/// An arrow key of the tiling shortcuts (Super+arrow).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrow {
    Left,
    Right,
    Up,
    Down,
}

/// What a Super+arrow press does to a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileStep {
    /// tile it into this zone
    Zone(TileZone),
    Maximize,
    /// back to the size it had before it was tiled or maximised (a window that was neither is minimised by the caller)
    Restore,
}

/// Where Super+`key` takes a window that is in `cur` (None: floating). The arrows walk the zones instead of only reaching them:
/// Left and Right go to the half on that side and then, pressed again, through two thirds and one third and back; Up from a half
/// makes it the quarter above, from a floating window maximises it; Down from a half restores it, from a top quarter goes to the
/// quarter below, and from a bottom quarter restores. The arrow that points away from a window's side crosses to the other side (the half
/// there), so the arrows never strand a window.
pub fn next_tile(cur: Option<TileZone>, key: Arrow) -> TileStep {
    use TileZone::*;
    match (cur, key) {
        (None, Arrow::Left) => TileStep::Zone(LeftHalf),
        (None, Arrow::Right) => TileStep::Zone(RightHalf),
        (None, Arrow::Up) => TileStep::Maximize,
        (None, Arrow::Down) => TileStep::Restore,

        (Some(LeftHalf), Arrow::Left) => TileStep::Zone(LeftTwoThirds),
        (Some(LeftTwoThirds), Arrow::Left) => TileStep::Zone(LeftThird),
        (Some(LeftThird), Arrow::Left) => TileStep::Zone(LeftHalf),
        (Some(RightHalf), Arrow::Right) => TileStep::Zone(RightTwoThirds),
        (Some(RightTwoThirds), Arrow::Right) => TileStep::Zone(RightThird),
        (Some(RightThird), Arrow::Right) => TileStep::Zone(RightHalf),

        // pointing away from its side: the other side (a half or two thirds becomes the half there; a third crosses by way of the
        // middle; a quarter becomes the quarter beside it), so Super+Left then Super+Right is the left half and then the right half
        (Some(LeftHalf | LeftTwoThirds | LeftThird | TopLeft | BottomLeft), Arrow::Right) => match cur {
            Some(LeftThird) => TileStep::Zone(MiddleThird),
            Some(TopLeft) => TileStep::Zone(TopRight),
            Some(BottomLeft) => TileStep::Zone(BottomRight),
            _ => TileStep::Zone(RightHalf),
        },
        (Some(RightHalf | RightTwoThirds | RightThird | TopRight | BottomRight), Arrow::Left) => match cur {
            Some(RightThird) => TileStep::Zone(MiddleThird),
            Some(TopRight) => TileStep::Zone(TopLeft),
            Some(BottomRight) => TileStep::Zone(BottomLeft),
            _ => TileStep::Zone(LeftHalf),
        },
        (Some(MiddleThird), Arrow::Left) => TileStep::Zone(LeftThird),
        (Some(MiddleThird), Arrow::Right) => TileStep::Zone(RightThird),

        // quarters on the same side: toward the half
        (Some(TopLeft | BottomLeft), Arrow::Left) => TileStep::Zone(LeftHalf),
        (Some(TopRight | BottomRight), Arrow::Right) => TileStep::Zone(RightHalf),

        // a half: Up is the quarter above; Down gives the window back (docs/user-guide.md: Super+Down restores a snapped window), and
        // the quarters are walked in their column: Down from the top one is the bottom one, Up from it is the top one again
        (Some(LeftHalf), Arrow::Up) => TileStep::Zone(TopLeft),
        (Some(RightHalf), Arrow::Up) => TileStep::Zone(TopRight),
        (Some(LeftHalf | RightHalf), Arrow::Down) => TileStep::Restore,
        (Some(TopLeft), Arrow::Down) => TileStep::Zone(BottomLeft),
        (Some(TopRight), Arrow::Down) => TileStep::Zone(BottomRight),
        (Some(BottomLeft), Arrow::Up) => TileStep::Zone(TopLeft),
        (Some(BottomRight), Arrow::Up) => TileStep::Zone(TopRight),
        (Some(TopLeft | TopRight), Arrow::Up) => TileStep::Maximize,
        (Some(BottomLeft | BottomRight), Arrow::Down) => TileStep::Restore,

        // thirds: Up fills the screen, Down gives the window back
        (Some(_), Arrow::Up) => TileStep::Maximize,
        (Some(_), Arrow::Down) => TileStep::Restore,
    }
}

/// BL3160: workspace margin applied to all snap rects (look-and-feel.md §6 space.2 = 8 px).
pub const SNAP_MARGIN: u32 = 8;

/// The rectangle of a tile zone inside the usable area (the area no panel or dock reserves): halves and quarters; the right and
/// bottom parts take the odd pixel. BL3160: all rects are inset by [`SNAP_MARGIN`] so snapped windows maintain an 8 px workspace margin.
/// BL5249: side-by-side halves share 0 px gap at the divider (the outer margin stays at 8 px);
/// the left half extends to the midpoint and the right half starts there, so their edges meet
/// exactly. Quarters and thirds keep the full margin on every side.
pub fn tile_rect(zone: TileZone, usable: Rect) -> Rect {
    let m = SNAP_MARGIN as i32;
    let (ux, uy, uw, uh) = (usable.x + m, usable.y + m, usable.width.saturating_sub(2 * SNAP_MARGIN), usable.height.saturating_sub(2 * SNAP_MARGIN));
    let (half_w, half_h) = (uw / 2, uh / 2);
    // BL5249: for side-by-side halves, the usable area is NOT inset horizontally — the two
    // halves fill the full width with 0 px gap at the divider. The vertical margin stays.
    let (sx, sw) = match zone {
        TileZone::LeftHalf | TileZone::RightHalf => (usable.x, usable.width),
        _ => (ux, uw),
    };
    let shw = sw / 2;
    match zone {
        TileZone::LeftHalf => Rect {
            x: sx,
            y: uy,
            width: shw,
            height: uh,
        },
        TileZone::RightHalf => Rect {
            x: sx + shw as i32,
            y: uy,
            width: sw - shw,
            height: uh,
        },
        TileZone::TopLeft => Rect {
            x: ux,
            y: uy,
            width: half_w,
            height: half_h,
        },
        TileZone::TopRight => Rect {
            x: ux + half_w as i32,
            y: uy,
            width: uw - half_w,
            height: half_h,
        },
        TileZone::BottomLeft => Rect {
            x: ux,
            y: uy + half_h as i32,
            width: half_w,
            height: uh - half_h,
        },
        TileZone::BottomRight => Rect {
            x: ux + half_w as i32,
            y: uy + half_h as i32,
            width: uw - half_w,
            height: uh - half_h,
        },
        TileZone::LeftThird => Rect {
            x: ux,
            y: uy,
            width: uw / 3,
            height: uh,
        },
        TileZone::MiddleThird => Rect {
            x: ux + (uw / 3) as i32,
            y: uy,
            width: uw / 3,
            height: uh,
        },
        TileZone::RightThird => Rect {
            x: ux + 2 * (uw / 3) as i32,
            y: uy,
            width: uw - 2 * (uw / 3),
            height: uh,
        },
        TileZone::LeftTwoThirds => Rect {
            x: ux,
            y: uy,
            width: 2 * (uw / 3),
            height: uh,
        },
        TileZone::RightTwoThirds => Rect {
            x: ux + (uw / 3) as i32,
            y: uy,
            width: uw - uw / 3,
            height: uh,
        },
    }
}

/// A tiled window: its zone and the geometry it returns to when it is dragged out of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tile {
    pub zone: TileZone,
    pub restore: Option<Rect>,
}

/// BL4888: a saved workspace layout: a name and the tile zones of the windows it was made from, in order, so the
/// same arrangement can be put back over whatever windows are on the desktop later.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedLayout {
    pub name: String,
    pub zones: Vec<TileZone>,
}

/// What [`PaneModel::reattach`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reattach {
    /// Windows Pane knew and the compositor still has, under the same app id.
    pub kept: Vec<WindowId>,
    /// Windows Pane knew that are gone (or came back under another app id): their entries are dropped.
    pub dropped: Vec<WindowId>,
    /// Windows the compositor has that Pane had never heard of: they follow the active workspace until told otherwise.
    pub unknown: Vec<WindowId>,
}

/// A named refusal: why an operation was denied, with the subject it concerns and whether the caller may retry.
/// TS12: every refusal the compositor or Pane produces carries one of these names so diagnostics and logs are
/// answerable without a debugger.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    /// The machine-readable name (frame-not-legal, zone-unavailable, seam-limited, workspace-limit,
    /// transit-in-progress, focus-refused, focus-deferred, hold-active, state-incoherent).
    pub name: String,
    /// What the refusal is about: a window id, a workspace index, or a free-form subject.
    pub subject: String,
    /// Whether the caller may retry later (true) or must treat this as permanent (false).
    pub retry: bool,
}

impl Refusal {
    pub fn new(name: impl Into<String>, subject: impl Into<String>, retry: bool) -> Self {
        Refusal {
            name: name.into(),
            subject: subject.into(),
            retry,
        }
    }
}

/// A Focus Space (TS13): a dedicated workspace created for a single window. When the window exits the focus
/// space, it returns to its origin workspace/frame/set. If the origin is gone, the window parks on the visible
/// workspace and is reported orphaned (TS14).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusSpace {
    /// The workspace index that is the focus space.
    pub workspace: usize,
    /// The window this focus space was created for.
    pub window: WindowId,
    /// The workspace the window came from (returns here on exit).
    pub origin_workspace: usize,
    /// The tile zone the window had before entering the focus space, if any.
    pub origin_tile: Option<TileZone>,
    /// The restore rect the window had before entering the focus space, if any.
    pub origin_restore: Option<Rect>,
}

/// Why a state file could not be read.
#[derive(Debug, PartialEq, Eq)]
pub enum PaneError {
    /// Not JSON, or JSON of another shape.
    Format(String),
    /// A newer or older file than this Pane reads.
    Version(u32),
    /// The file is JSON of this shape but names things that cannot be (no workspaces, an active workspace past the end).
    Invalid(&'static str),
}

impl std::fmt::Display for PaneError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PaneError::Format(e) => write!(f, "pane state is not readable: {e}"),
            PaneError::Version(v) => write!(f, "pane state version {v} is not supported"),
            PaneError::Invalid(why) => write!(f, "pane state is not valid: {why}"),
        }
    }
}

impl std::error::Error for PaneError {}

/// The version of the state file this Pane writes and reads.
pub const STATE_VERSION: u32 = 1;

/// The window policy state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneModel {
    version: u32,
    /// Workspace ids in strip order.
    workspaces: Vec<u32>,
    /// Next desktop identity; deleting a desktop must never reuse its queued-command identity.
    #[serde(default)]
    next_workspace_id: u64,
    /// Index into `workspaces` of the one shown.
    active: usize,
    /// Explicit workspace (an index) per window; a window with none follows the active workspace.
    membership: BTreeMap<WindowId, usize>,
    /// Windows by most recent focus, newest first.
    mru: Vec<WindowId>,
    tiles: BTreeMap<WindowId, Tile>,
    /// Windows shown as tabs of one frame (the chrome row's strip).
    #[serde(default)]
    tab_groups: crate::tabs::TabGroups,
    /// Windows side by side with one divider.
    #[serde(default)]
    splits: crate::split::Splits,
    /// The app id each known window had when it opened: the identity [`PaneModel::reattach`] checks.
    apps: BTreeMap<WindowId, String>,
    /// Focus Spaces (TS13): dedicated workspaces created for individual windows, with their origin recorded.
    #[serde(default)]
    focus_spaces: Vec<FocusSpace>,
    /// Named refusals (TS12): the most recent refusal per name, kept for diagnostics. Not persisted across restarts.
    #[serde(skip)]
    refusals: Vec<Refusal>,
    /// Connection-owned holds (TS19): scoped by gesture class, reason-bearing, released when the owner disconnects.
    #[serde(default)]
    holds: Vec<Hold>,
    /// TS17: Workspace names in strip order, parallel to `workspaces`.
    #[serde(default)]
    workspace_names: Vec<String>,
    /// TS17: Whether each workspace is transient staging (hidden from the bar), parallel to `workspaces`.
    #[serde(default)]
    workspace_staging: Vec<bool>,
    /// BL4888: saved workspace layouts: named tile-zone arrangements one can put back on any set of windows.
    #[serde(default)]
    layouts: Vec<SavedLayout>,
    /// TS17: Declared maximum number of workspaces; `None` means no limit.
    #[serde(default)]
    workspace_limit: Option<usize>,
    /// BL572: Optional output binding per workspace index; None means unbound (follows focus).
    #[serde(default)]
    workspace_outputs: Vec<Option<u64>>,
    /// BL2526: Whether tiling mode is enabled per workspace, parallel to `workspaces`.
    /// When true, windows on that workspace are arranged in a binary-split layout with 4 px gaps.
    #[serde(default)]
    workspace_tiling: Vec<bool>,
    /// Counts every change, so a writer knows when the file is out of date and a reader can tell a stale one.
    revision: u64,
}

impl Default for PaneModel {
    fn default() -> Self {
        Self::new()
    }
}

impl PaneModel {
    /// One workspace, nothing in it.
    pub fn new() -> Self {
        PaneModel {
            version: STATE_VERSION,
            workspaces: vec![0],
            next_workspace_id: 1,
            active: 0,
            membership: BTreeMap::new(),
            mru: vec![],
            tiles: BTreeMap::new(),
            tab_groups: Default::default(),
            splits: Default::default(),
            apps: BTreeMap::new(),
            focus_spaces: Vec::new(),
            refusals: Vec::new(),
            holds: Vec::new(),
            workspace_names: vec!["Workspace 1".to_string()],
            workspace_staging: vec![false],
            layouts: Vec::new(),
            workspace_limit: None,
            workspace_outputs: vec![None],
            workspace_tiling: vec![false],
            revision: 0,
        }
    }

    fn touch(&mut self) {
        self.revision += 1;
    }

    /// Counts the changes made so far.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    // ---- workspaces -----------------------------------------------------------------------------------------------

    /// Workspace ids in strip order.
    pub fn workspaces(&self) -> &[u32] {
        &self.workspaces
    }

    /// The index of the shown workspace.
    pub fn active_workspace(&self) -> usize {
        self.active
    }

    /// Shows workspace `index`. Moves no window; only which workspace is current for new and unassigned windows. False (and
    /// nothing changes) when there is no such workspace.
    pub fn switch_workspace(&mut self, index: usize) -> bool {
        if index < self.workspaces.len() {
            if self.active != index {
                self.active = index;
                self.touch();
            }
            true
        } else {
            false
        }
    }

    /// A new workspace at the end of the strip; its index. Returns a refusal if the declared
    /// maximum (TS17) has been reached.
    pub fn add_workspace(&mut self) -> Result<usize, Refusal> {
        if let Some(max) = self.workspace_limit {
            if self.workspaces.len() >= max {
                let r = Refusal::new(
                    "workspace-limit",
                    format!("maximum {} workspaces reached", max),
                    false,
                );
                self.refusals.push(r.clone());
                return Err(r);
            }
        }
        let next = self.next_workspace_id.max(
            self.workspaces.iter().copied().max().map_or(0, |id| id as u64 + 1),
        );
        let Ok(next) = u32::try_from(next) else {
            let refusal = Refusal::new("workspace-id-limit", "workspace identities exhausted", false);
            self.refusals.push(refusal.clone());
            return Err(refusal);
        };
        self.next_workspace_id = next as u64 + 1;
        self.workspaces.push(next);
        self.workspace_names
            .push(format!("Workspace {}", self.workspaces.len()));
        self.workspace_staging.push(false);
        self.workspace_outputs.push(None);
        self.workspace_tiling.push(false);
        self.touch();
        Ok(self.workspaces.len() - 1)
    }

    /// TS17: Remove workspace at `index`. Windows on it move to the active workspace. The active
    /// workspace cannot be removed. Focus spaces on the removed workspace are cleaned up and their
    /// windows parked on the active workspace as orphaned (TS14). Returns false if the index is
    /// invalid or is the active workspace.
    pub fn remove_workspace(&mut self, index: usize) -> bool {
        if index >= self.workspaces.len() || index == self.active || self.workspaces.len() <= 1 {
            return false;
        }
        // Move windows from the removed workspace to the active one.
        let to_move: Vec<WindowId> = self
            .membership
            .iter()
            .filter(|(_, &ws)| ws == index)
            .map(|(&id, _)| id)
            .collect();
        for id in to_move {
            self.set_window_workspace(id, Some(self.active));
        }
        // Clean up focus spaces on the removed workspace (TS14 orphan path).
        let fs_to_remove: Vec<usize> = self
            .focus_spaces
            .iter()
            .enumerate()
            .filter(|(_, fs)| fs.workspace == index)
            .map(|(i, _)| i)
            .collect();
        for &i in fs_to_remove.iter().rev() {
            let fs = self.focus_spaces.remove(i);
            self.set_window_workspace(fs.window, Some(self.active));
            let r = Refusal::new(
                "state-incoherent",
                format!(
                    "window {} focus space workspace {} removed; parked on {}",
                    fs.window, fs.workspace, self.active
                ),
                false,
            );
            self.refusals.push(r);
        }
        // Adjust membership indices above the removed one.
        let adjustments: Vec<(WindowId, usize)> = self
            .membership
            .iter()
            .filter(|(_, &ws)| ws > index)
            .map(|(&id, &ws)| (id, ws - 1))
            .collect();
        for (id, ws) in adjustments {
            self.membership.insert(id, ws);
        }
        // Adjust focus space workspace indices above the removed one.
        for fs in &mut self.focus_spaces {
            if fs.workspace > index {
                fs.workspace -= 1;
            }
            if fs.origin_workspace > index {
                fs.origin_workspace -= 1;
            }
        }
        // Adjust active index if it was above the removed one.
        if self.active > index {
            self.active -= 1;
        }
        self.workspaces.remove(index);
        self.workspace_names.remove(index);
        self.workspace_staging.remove(index);
        self.workspace_outputs.remove(index);
        self.touch();
        true
    }

    /// TS17: Rename a workspace. Returns false if the index is invalid.
    pub fn rename_workspace(&mut self, index: usize, name: String) -> bool {
        if index < self.workspace_names.len() {
            self.workspace_names[index] = name;
            self.touch();
            true
        } else {
            false
        }
    }

    /// TS17: Workspace names in strip order.
    pub fn workspace_names(&self) -> &[String] {
        &self.workspace_names
    }

    /// TS17: Set the declared maximum number of workspaces. `None` means no limit.
    pub fn set_workspace_limit(&mut self, limit: Option<usize>) {
        self.workspace_limit = limit;
        self.touch();
    }

    /// TS17: The declared maximum number of workspaces, if any.
    pub fn workspace_limit(&self) -> Option<usize> {
        self.workspace_limit
    }

    /// BL572: Bind a workspace to a specific output. Pass None to unbind.
    /// Returns false if the workspace index is invalid.
    pub fn set_workspace_output(&mut self, index: usize, output_id: Option<u64>) -> bool {
        if index < self.workspace_outputs.len() {
            if self.workspace_outputs[index] != output_id {
                self.workspace_outputs[index] = output_id;
                self.touch();
            }
            true
        } else {
            false
        }
    }

    /// BL572: The output a workspace is bound to, if any.
    pub fn workspace_output(&self, index: usize) -> Option<u64> {
        self.workspace_outputs.get(index).copied().flatten()
    }

    /// BL2526: Whether tiling mode is enabled for a workspace.
    pub fn workspace_tiling(&self, index: usize) -> bool {
        self.workspace_tiling.get(index).copied().unwrap_or(false)
    }

    /// BL2526: Enable or disable tiling mode for a workspace. Returns false if the index is invalid.
    pub fn set_workspace_tiling(&mut self, index: usize, enabled: bool) -> bool {
        if index < self.workspace_tiling.len() {
            if self.workspace_tiling[index] != enabled {
                self.workspace_tiling[index] = enabled;
                self.touch();
            }
            true
        } else {
            false
        }
    }

    /// BL2526: Toggle tiling mode for the active workspace. Returns the new state.
    pub fn toggle_tiling(&mut self) -> bool {
        let ws = self.active;
        while self.workspace_tiling.len() <= ws {
            self.workspace_tiling.push(false);
        }
        let new_state = !self.workspace_tiling[ws];
        self.workspace_tiling[ws] = new_state;
        self.touch();
        new_state
    }

    /// BL2526: compute binary-split tile rects for `n` windows in `usable` area with `gap` px between tiles.
    /// Windows are split recursively: first split is vertical (left/right), second is horizontal (top/bottom),
    /// alternating. Returns one Rect per window in MRU order.
    pub fn binary_split_layout(n: usize, usable: Rect, gap: u32) -> Vec<Rect> {
        if n == 0 {
            return Vec::new();
        }
        if n == 1 {
            return vec![usable];
        }
        let mut rects = Vec::with_capacity(n);
        Self::binary_split_recurse(&mut rects, n, usable, gap, true);
        rects
    }

    fn binary_split_recurse(out: &mut Vec<Rect>, count: usize, area: Rect, gap: u32, vertical: bool) {
        if count == 1 {
            out.push(area);
            return;
        }
        let left_count = count / 2;
        let right_count = count - left_count;
        let g = gap as i32;
        if vertical {
            let half_w = (area.width as i32 - g) / 2;
            let left = Rect { x: area.x, y: area.y, width: half_w.max(1) as u32, height: area.height };
            let right = Rect { x: area.x + half_w + g, y: area.y, width: (area.width as i32 - half_w - g).max(1) as u32, height: area.height };
            Self::binary_split_recurse(out, left_count, left, gap, !vertical);
            Self::binary_split_recurse(out, right_count, right, gap, !vertical);
        } else {
            let half_h = (area.height as i32 - g) / 2;
            let top = Rect { x: area.x, y: area.y, width: area.width, height: half_h.max(1) as u32 };
            let bottom = Rect { x: area.x, y: area.y + half_h + g, width: area.width, height: (area.height as i32 - half_h - g).max(1) as u32 };
            Self::binary_split_recurse(out, left_count, top, gap, !vertical);
            Self::binary_split_recurse(out, right_count, bottom, gap, !vertical);
        }
    }

    /// TS17: Mark a workspace as transient staging (hidden from the bar). Returns false if the
    /// index is invalid.
    pub fn set_workspace_staging(&mut self, index: usize, staging: bool) -> bool {
        if index < self.workspace_staging.len() {
            self.workspace_staging[index] = staging;
            self.touch();
            true
        } else {
            false
        }
    }

    /// TS17: Whether a workspace is transient staging (hidden from the bar).
    pub fn is_workspace_staging(&self, index: usize) -> bool {
        self.workspace_staging.get(index).copied().unwrap_or(false)
    }

    /// TS17: Reorder workspaces by moving the workspace at `from` to position `to`. Both indices
    /// must be valid. Returns false if either is out of range or they are equal.
    pub fn reorder_workspace(&mut self, from: usize, to: usize) -> bool {
        if from >= self.workspaces.len() || to >= self.workspaces.len() || from == to {
            return false;
        }
        let ws_id = self.workspaces.remove(from);
        let name = self.workspace_names.remove(from);
        let staging = self.workspace_staging.remove(from);
        self.workspaces.insert(to, ws_id);
        self.workspace_names.insert(to, name);
        self.workspace_staging.insert(to, staging);
        // Adjust membership, focus spaces, and active index for the shift.
        let (lo, hi) = if from < to { (from, to) } else { (to, from) };
        let dir: i32 = if from < to { -1 } else { 1 };
        for ws in self.membership.values_mut() {
            if *ws >= lo && *ws <= hi {
                if *ws == from {
                    *ws = to;
                } else {
                    *ws = (*ws as i32 + dir) as usize;
                }
            }
        }
        for fs in &mut self.focus_spaces {
            for idx in [&mut fs.workspace, &mut fs.origin_workspace] {
                if *idx >= lo && *idx <= hi {
                    if *idx == from {
                        *idx = to;
                    } else {
                        *idx = (*idx as i32 + dir) as usize;
                    }
                }
            }
        }
        if self.active >= lo && self.active <= hi {
            if self.active == from {
                self.active = to;
            } else {
                self.active = (self.active as i32 + dir) as usize;
            }
        }
        self.touch();
        true
    }

    /// Puts a window on workspace `index`, or (`None`) back to following the active one. An index past the strip is ignored.
    pub fn set_window_workspace(&mut self, id: WindowId, workspace: Option<usize>) {
        match workspace {
            Some(w) if w < self.workspaces.len() => {
                if self.membership.insert(id, w) != Some(w) {
                    self.touch();
                }
            }
            Some(_) => {}
            None => {
                if self.membership.remove(&id).is_some() {
                    self.touch();
                }
            }
        }
    }

    /// The workspace a window is on: its own, else the active one.
    pub fn window_workspace(&self, id: WindowId) -> usize {
        self.membership.get(&id).copied().unwrap_or(self.active)
    }

    /// The workspace a window was put on, if it was put on one.
    pub fn assigned_workspace(&self, id: WindowId) -> Option<usize> {
        self.membership.get(&id).copied()
    }

    /// Whether a window is shown: it is on the active workspace.
    pub fn is_visible(&self, id: WindowId) -> bool {
        self.is_visible_on_workspace(id, self.active)
    }

    /// The same visibility contract for a monitor's selected workspace.
    pub fn is_visible_on_workspace(&self, id: WindowId, workspace: usize) -> bool {
        self.window_workspace(id) == workspace && !self.tab_groups.is_hidden(id)
    }

    // ---- windows and focus ----------------------------------------------------------------------------------------

    /// A window opened: Pane notes its identity. It follows the active workspace until put elsewhere.
    pub fn window_opened(&mut self, id: WindowId, app_id: &str) {
        if self.apps.get(&id).map(String::as_str) != Some(app_id) {
            self.apps.insert(id, app_id.to_string());
            self.touch();
        }
    }

    /// A window closed: every record of it goes, and the focus order forgets it.
    pub fn window_closed(&mut self, id: WindowId) {
        let had = self.membership.remove(&id).is_some()
            | self.tiles.remove(&id).is_some()
            | self.apps.remove(&id).is_some()
            | self.tab_groups.remove(id)
            | self.splits.remove(id);
        let before = self.mru.len();
        self.mru.retain(|w| *w != id);
        if had || self.mru.len() != before {
            self.touch();
        }
    }

    /// A window took the keyboard focus: it goes first in the order.
    pub fn note_focus(&mut self, id: WindowId) {
        if self.mru.first() != Some(&id) {
            self.mru.retain(|w| *w != id);
            self.mru.insert(0, id);
            self.touch();
        }
    }

    /// Windows by most recent focus, newest first.
    pub fn mru(&self) -> &[WindowId] {
        &self.mru
    }

    /// Raises the named windows to the top in the order given (the last one topmost); windows not named keep their order below
    /// them. Stacking follows the focus order, so this is how Pane orders windows.
    pub fn raise(&mut self, ids: &[WindowId]) {
        let mut next: Vec<WindowId> = ids.iter().rev().copied().collect();
        let mut seen = BTreeSet::new();
        next.retain(|w| seen.insert(*w));
        let named: BTreeSet<WindowId> = next.iter().copied().collect();
        next.extend(self.mru.iter().copied().filter(|w| !named.contains(w)));
        if next != self.mru {
            self.mru = next;
            self.touch();
        }
    }

    /// Who gets the focus when the focused window goes: the most recently focused window `eligible` accepts (the compositor
    /// says a minimised one is not), or nobody.
    pub fn focus_after_close(&self, eligible: impl Fn(WindowId) -> bool) -> Option<WindowId> {
        self.mru.iter().copied().find(|w| eligible(*w))
    }

    // ---- tiling ---------------------------------------------------------------------------------------------------

    /// A window was tiled into `zone`; `restore` is where it was.
    pub fn set_tile(&mut self, id: WindowId, zone: TileZone, restore: Option<Rect>) {
        let t = Tile { zone, restore };
        if self.tiles.insert(id, t) != Some(t) {
            self.touch();
        }
    }

    /// A window left its tile.
    pub fn clear_tile(&mut self, id: WindowId) {
        if self.tiles.remove(&id).is_some() {
            self.touch();
        }
    }

    // ---- saved workspace layouts (BL4888) -------------------------------------------------------------------------

    /// BL4888: the saved layouts, in the order they were saved.
    pub fn layouts(&self) -> &[SavedLayout] {
        &self.layouts
    }

    /// BL4888: saves the tile zones of `windows` (in the order given) as a named layout. A layout of the same
    /// name is replaced. Refused ("state-incoherent") when fewer than two of the windows are tiled: a layout
    /// of nothing saves nothing. Returns the layout's window count.
    pub fn save_layout(&mut self, name: &str, windows: &[WindowId]) -> Result<usize, Refusal> {
        let zones: Vec<TileZone> = windows.iter().filter_map(|w| self.tiles.get(w).map(|t| t.zone)).collect();
        self.save_layout_zones(name, zones)
    }

    /// BL4888: saves `zones` directly as a named layout: the compositor derives them from the windows it sees
    /// (a split view clears Pane's tile records, so the compositor's `tiled_zone` is the truth). A layout of the
    /// same name is replaced; fewer than two zones is refused.
    pub fn save_layout_zones(&mut self, name: &str, zones: Vec<TileZone>) -> Result<usize, Refusal> {
        let n = zones.len();
        if zones.len() < 2 {
            let r = Refusal::new(
                "state-incoherent",
                format!("layout {name}: {} tiled windows is not a layout", zones.len()),
                false,
            );
            self.refusals.push(r.clone());
            return Err(r);
        }
        let layout = SavedLayout { name: name.to_string(), zones };
        match self.layouts.iter().position(|l| l.name == name) {
            Some(i) => self.layouts[i] = layout,
            None => self.layouts.push(layout),
        }
        self.touch();
        Ok(n)
    }

    /// BL4888: drops the named layout. True when there was one.
    pub fn delete_layout(&mut self, name: &str) -> bool {
        let before = self.layouts.len();
        self.layouts.retain(|l| l.name != name);
        if self.layouts.len() != before {
            self.touch();
            true
        } else {
            false
        }
    }

    /// BL4888: the named layout, if there is one.
    pub fn layout(&self, name: &str) -> Option<&SavedLayout> {
        self.layouts.iter().find(|l| l.name == name)
    }

    pub fn tile(&self, id: WindowId) -> Option<&Tile> {
        self.tiles.get(&id)
    }

    // ---- focus spaces (TS13) ---------------------------------------------------------------------------------------

    /// Creates a dedicated Focus Space for `window`: a new workspace is added, the window is moved there, and its
    /// origin workspace/tile/restore are recorded so it can return on exit. Returns the new workspace index, or a
    /// named refusal if the operation cannot proceed (TS12).
    pub fn request_focus_space(&mut self, window: WindowId) -> Result<usize, Refusal> {
        // The window must be known; an unknown window cannot enter a focus space.
        if !self.apps.contains_key(&window) {
            let r = Refusal::new(
                "state-incoherent",
                format!("window {window} not known"),
                false,
            );
            self.refusals.push(r.clone());
            return Err(r);
        }
        // A window already in a focus space cannot enter another.
        if self.focus_spaces.iter().any(|fs| fs.window == window) {
            let r = Refusal::new(
                "focus-refused",
                format!("window {window} already in a focus space"),
                true,
            );
            self.refusals.push(r.clone());
            return Err(r);
        }
        let origin_ws = self.window_workspace(window);
        let origin_tile = self.tiles.get(&window).map(|t| t.zone);
        let origin_restore = self.tiles.get(&window).and_then(|t| t.restore);
        let fs_index = self.add_workspace()?;
        self.set_window_workspace(window, Some(fs_index));
        self.clear_tile(window);
        self.switch_workspace(fs_index);
        self.focus_spaces.push(FocusSpace {
            workspace: fs_index,
            window,
            origin_workspace: origin_ws,
            origin_tile,
            origin_restore,
        });
        self.touch();
        Ok(fs_index)
    }

    /// Exits the Focus Space for `window`: the window returns to its origin workspace and tile/restore. If the
    /// origin workspace no longer exists, the window parks on the active workspace and is reported orphaned (TS14).
    /// Returns `Ok(true)` if a focus space was exited, `Ok(false)` if the window was not in one, or a refusal.
    pub fn exit_focus_space(&mut self, window: WindowId) -> Result<bool, Refusal> {
        let pos = match self.focus_spaces.iter().position(|fs| fs.window == window) {
            Some(p) => p,
            None => return Ok(false),
        };
        let fs = self.focus_spaces.remove(pos);
        // Origin gone? Park on the active workspace and report orphaned.
        if fs.origin_workspace >= self.workspaces.len() {
            self.set_window_workspace(window, Some(self.active));
            let r = Refusal::new(
                "state-incoherent",
                format!(
                    "window {} origin workspace {} gone; parked on {}",
                    window, fs.origin_workspace, self.active
                ),
                false,
            );
            self.refusals.push(r);
        } else {
            self.set_window_workspace(window, Some(fs.origin_workspace));
            if let Some(zone) = fs.origin_tile {
                self.set_tile(window, zone, fs.origin_restore);
            }
        }
        self.touch();
        Ok(true)
    }

    /// The Focus Space a window is in, if any.
    pub fn focus_space_of(&self, window: WindowId) -> Option<&FocusSpace> {
        self.focus_spaces.iter().find(|fs| fs.window == window)
    }

    /// All active Focus Spaces.
    pub fn focus_spaces(&self) -> &[FocusSpace] {
        &self.focus_spaces
    }

    // ---- named refusals (TS12) -------------------------------------------------------------------------------------

    /// Records a named refusal for diagnostics. The most recent refusal per name is kept.
    pub fn record_refusal(&mut self, refusal: Refusal) {
        self.refusals.retain(|r| r.name != refusal.name);
        self.refusals.push(refusal);
    }

    /// The most recent refusals, one per name.
    pub fn refusals(&self) -> &[Refusal] {
        &self.refusals
    }

    /// Clears all recorded refusals (e.g. after diagnostics have been read).
    pub fn clear_refusals(&mut self) {
        self.refusals.clear();
    }

    // ---- tabs and split view --------------------------------------------------------------------------------------

    pub fn tab_groups(&self) -> &crate::tabs::TabGroups {
        &self.tab_groups
    }

    pub fn splits(&self) -> &crate::split::Splits {
        &self.splits
    }

    /// `dragged` becomes a tab of `target`'s frame (a window cannot be tabbed and split at once). True when anything changed.
    pub fn tab_together(&mut self, target: WindowId, dragged: WindowId) -> bool {
        self.splits.remove(target);
        self.splits.remove(dragged);
        self.clear_tile(dragged);
        let changed = self.tab_groups.merge(target, dragged);
        if changed {
            self.touch();
        }
        changed
    }

    /// Shows this tab of its frame.
    pub fn select_tab(&mut self, id: WindowId) -> bool {
        let changed = self.tab_groups.activate(id);
        if changed {
            self.touch();
        }
        changed
    }

    /// Takes a window out of its frame into a window of its own.
    pub fn untab(&mut self, id: WindowId) -> bool {
        let changed = self.tab_groups.remove(id);
        if changed {
            self.touch();
        }
        changed
    }

    /// Two windows side by side (`left` on the left); either leaves a tab group or split it was in.
    pub fn split_view(&mut self, left: WindowId, right: WindowId) -> bool {
        if left == right {
            return false;
        }
        self.tab_groups.remove(left);
        self.tab_groups.remove(right);
        self.clear_tile(left);
        self.clear_tile(right);
        let changed = self.splits.split(left, right);
        if changed {
            self.touch();
        }
        changed
    }

    /// The share of the width the left window of `id`'s split takes, per mille (a two-thirds and one-third pair is 667).
    pub fn set_split_share(&mut self, id: WindowId, share: u16) -> bool {
        let changed = self.splits.set_share(id, share);
        if changed {
            self.touch();
        }
        changed
    }

    /// Ends the split `id` is in.
    pub fn end_split(&mut self, id: WindowId) -> bool {
        let changed = self.splits.remove(id);
        if changed {
            self.touch();
        }
        changed
    }

    /// The divider of `id`'s split dragged to `x`: both geometries as one transaction's ops (empty when nothing moved).
    pub fn drag_divider(&mut self, id: WindowId, usable: Rect, x: i32) -> Vec<crate::protocol::Op> {
        if self.splits.drag(id, usable, x) {
            self.touch();
            self.splits.geometry_ops(id, usable)
        } else {
            vec![]
        }
    }

    // ---- persistence and reattachment -----------------------------------------------------------------------------

    /// The state as the file holds it.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Reads a state file's text.
    pub fn from_json(text: &str) -> Result<PaneModel, PaneError> {
        let mut m: PaneModel =
            serde_json::from_str(text).map_err(|e| PaneError::Format(e.to_string()))?;
        if m.version != STATE_VERSION {
            return Err(PaneError::Version(m.version));
        }
        if m.workspaces.is_empty() {
            return Err(PaneError::Invalid("no workspace"));
        }
        if m.active >= m.workspaces.len() {
            return Err(PaneError::Invalid("the active workspace is past the strip"));
        }
        if m.membership.values().any(|w| *w >= m.workspaces.len()) {
            return Err(PaneError::Invalid(
                "a window is on a workspace past the strip",
            ));
        }
        // Older state files predate optional output bindings. Keep the parallel
        // vector aligned so a restored desktop can bind/add/remove workspaces.
        m.workspace_outputs.resize(m.workspaces.len(),None);
        // Old snapshots lack the counter. Retain existing IDs and allocate above them.
        m.next_workspace_id = m.next_workspace_id.max(
            m.workspaces.iter().copied().max().map_or(0, |id| id as u64 + 1),
        );
        Ok(m)
    }

    /// A restarted Pane matches its file to the windows the compositor has now. A window both know, under the same app id,
    /// keeps its workspace, tile and place in the focus order: nothing about it changes, so nothing moves. A window Pane
    /// knew that is gone (or whose id now belongs to another app) loses its entries. A window Pane never heard of is only
    /// reported.
    pub fn reattach(&mut self, live: &[(WindowId, String)]) -> Reattach {
        let mut report = Reattach::default();
        let known: Vec<WindowId> = self.apps.keys().copied().collect();
        for id in known {
            match live.iter().find(|(l, _)| *l == id) {
                Some((_, app)) if self.apps.get(&id) == Some(app) => report.kept.push(id),
                _ => {
                    self.window_closed(id);
                    report.dropped.push(id);
                }
            }
        }
        // entries without an identity (a membership or a place in the focus order for a window never announced) are not
        // trusted either when the window is gone
        let live_ids: Vec<WindowId> = live.iter().map(|(i, _)| *i).collect();
        let stray: Vec<WindowId> = self
            .membership
            .keys()
            .chain(self.tiles.keys())
            .chain(self.mru.iter())
            .copied()
            .filter(|w| !live_ids.contains(w))
            .collect();
        for id in stray {
            self.window_closed(id);
            if !report.dropped.contains(&id) {
                report.dropped.push(id);
            }
        }
        for (id, _) in live {
            if !self.apps.contains_key(id) {
                report.unknown.push(*id);
            }
        }
        report.kept.sort_unstable();
        report.dropped.sort_unstable();
        report.unknown.sort_unstable();
        report
    }
}

impl PaneModel {
    /// The changes that make the windows in `windows` shown or hidden as the model says: one [`Op::Visible`] each. Pane sends
    /// these after switching workspace.
    pub fn visibility_ops(&self, windows: &[WindowId]) -> Vec<crate::protocol::Op> {
        windows
            .iter()
            .map(|&id| crate::protocol::Op::Visible {
                id,
                visible: self.is_visible(id),
            })
            .collect()
    }
}

// ---- TS18: Focus proposals -----------------------------------------------------------------------------------------------

/// The outcome of a focus proposal (TS18): focus is never forced onto an invisible window or workspace; it is
/// proposed and either accepted, refused with a named reason, or deferred until an expected holder becomes eligible.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum FocusProposal {
    /// Focus lands on `window` in `workspace`.
    Accepted { window: WindowId, workspace: usize },
    /// Focus cannot land: named refusal with subject and retry flag.
    Refused(Refusal),
    /// Focus is deferred: `expected_holder` should receive it when eligible; `reason` names why now is not the time.
    Deferred {
        expected_holder: Option<WindowId>,
        reason: String,
    },
}

impl PaneModel {
    /// Proposes focus for `window` (TS18). Returns Accepted if the window is visible on its workspace, Refused if the
    /// window is unknown/minimised/on a hidden workspace, or Deferred if no eligible window exists yet but one is
    /// expected (e.g. a window is opening). Workspace change re-derives focus: proposing on a non-active workspace
    /// refuses rather than silently switching.
    pub fn propose_focus(&self, window: WindowId) -> FocusProposal {
        // Unknown window: refuse permanently.
        if !self.apps.contains_key(&window) {
            return FocusProposal::Refused(Refusal::new(
                "focus-refused",
                format!("window {window} not known"),
                false,
            ));
        }
        let ws = self.window_workspace(window);
        // Window on a hidden workspace: refuse (workspace change must re-derive focus explicitly).
        if ws != self.active {
            return FocusProposal::Refused(Refusal::new(
                "focus-refused",
                format!(
                    "window {window} is on workspace {ws}, active is {}",
                    self.active
                ),
                true,
            ));
        }
        // Minimised windows cannot take focus.
        // (PaneModel does not track minimised state directly; the compositor filters before proposing.
        //  If a minimised window reaches here via stale state, treat as deferred.)
        // Visible and on active workspace: accept.
        if self.is_visible(window) {
            FocusProposal::Accepted {
                window,
                workspace: ws,
            }
        } else {
            // Hidden by tab group: defer to the active tab of that group.
            if let Some(active_tab) = self.tab_groups.group_of(window).map(|g| g.active) {
                FocusProposal::Deferred {
                    expected_holder: Some(active_tab),
                    reason: format!("window {window} is hidden behind tab {active_tab}"),
                }
            } else {
                FocusProposal::Refused(Refusal::new(
                    "focus-refused",
                    format!("window {window} is not visible"),
                    true,
                ))
            }
        }
    }

    /// After a workspace switch, re-derives which window should hold focus (TS18). Returns the most recently focused
    /// visible window on the new active workspace, or None if the workspace is empty.
    pub fn focus_after_workspace_switch(&self) -> Option<WindowId> {
        self.mru.iter().copied().find(|w| self.is_visible(*w))
    }
}

// ---- TS19: Connection-owned holds ----------------------------------------------------------------------------------------

/// A gesture class that a hold can scope to (TS19). Holds block specific operations, not everything.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GestureClass {
    /// Blocks tiling and snapping.
    Tile,
    /// Blocks workspace switches.
    WorkspaceSwitch,
    /// Blocks focus changes.
    FocusChange,
    /// Blocks window close.
    Close,
    /// Blocks all arrangement changes.
    All,
}

/// A connection-owned hold (TS19): scoped by gesture class, reason-bearing, released when the owning connection
/// disconnects. Holds are identified by `(connection_id, tag)` so one connection can hold multiple independent
/// reasons and release them individually.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hold {
    /// Opaque identifier for the connection that owns this hold (e.g. compositor session id, service pid).
    pub connection_id: u64,
    /// Caller-chosen tag distinguishing multiple holds from the same connection.
    pub tag: String,
    /// What this hold blocks.
    pub gesture: GestureClass,
    /// Human-readable reason for diagnostics and refusal messages.
    pub reason: String,
}

impl Hold {
    /// Whether this hold blocks the given gesture class. `All` blocks everything.
    pub fn blocks(&self, gesture: &GestureClass) -> bool {
        self.gesture == GestureClass::All || self.gesture == *gesture
    }
}

impl PaneModel {
    /// Adds a connection-owned hold (TS19). Returns Err if a hold with the same (connection_id, tag) already exists.
    pub fn add_hold(&mut self, hold: Hold) -> Result<(), Refusal> {
        if self
            .holds
            .iter()
            .any(|h| h.connection_id == hold.connection_id && h.tag == hold.tag)
        {
            let r = Refusal::new(
                "hold-active",
                format!("hold {}.{} already active", hold.connection_id, hold.tag),
                true,
            );
            self.refusals.push(r.clone());
            return Err(r);
        }
        self.holds.push(hold);
        self.touch();
        Ok(())
    }

    /// Releases a specific hold by (connection_id, tag). Returns true if a hold was removed.
    pub fn release_hold(&mut self, connection_id: u64, tag: &str) -> bool {
        let before = self.holds.len();
        self.holds
            .retain(|h| !(h.connection_id == connection_id && h.tag == tag));
        if self.holds.len() != before {
            self.touch();
            true
        } else {
            false
        }
    }

    /// Releases all holds owned by `connection_id` (TS19: holds are released when the owner disconnects).
    pub fn release_connection_holds(&mut self, connection_id: u64) -> usize {
        let before = self.holds.len();
        self.holds.retain(|h| h.connection_id != connection_id);
        let removed = before - self.holds.len();
        if removed > 0 {
            self.touch();
        }
        removed
    }

    /// Whether any active hold blocks the given gesture class.
    pub fn is_held(&self, gesture: &GestureClass) -> bool {
        self.holds.iter().any(|h| h.blocks(gesture))
    }

    /// The holds blocking a gesture, for refusal messages.
    pub fn blocking_holds(&self, gesture: &GestureClass) -> Vec<&Hold> {
        self.holds.iter().filter(|h| h.blocks(gesture)).collect()
    }

    /// All active holds.
    pub fn holds(&self) -> &[Hold] {
        &self.holds
    }

    /// Checks whether a gesture is blocked by holds; returns a named refusal if so.
    pub fn check_hold(&mut self, gesture: &GestureClass) -> Result<(), Refusal> {
        let blockers = self.blocking_holds(gesture);
        if blockers.is_empty() {
            Ok(())
        } else {
            let reasons: Vec<&str> = blockers.iter().map(|h| h.reason.as_str()).collect();
            let r = Refusal::new(
                "hold-active",
                format!(
                    "blocked by {} hold(s): {}",
                    blockers.len(),
                    reasons.join("; ")
                ),
                true,
            );
            self.refusals.push(r.clone());
            Err(r)
        }
    }
}

#[cfg(test)]
mod bl572_tests {
    use super::*;

    #[test]
    fn left_walks_half_two_thirds_third_and_back() {
        use TileZone::*;
        let mut z = None;
        let mut seen = vec![];
        for _ in 0..4 {
            match next_tile(z, Arrow::Left) {
                TileStep::Zone(n) => {
                    seen.push(n);
                    z = Some(n);
                }
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(seen, [LeftHalf, LeftTwoThirds, LeftThird, LeftHalf]);
        let mut z = None;
        let mut seen = vec![];
        for _ in 0..4 {
            if let TileStep::Zone(n) = next_tile(z, Arrow::Right) {
                seen.push(n);
                z = Some(n);
            }
        }
        assert_eq!(seen, [RightHalf, RightTwoThirds, RightThird, RightHalf]);
    }

    #[test]
    fn up_and_down_move_between_halves_and_quarters_and_maximise_and_restore() {
        use TileZone::*;
        assert_eq!(next_tile(None, Arrow::Up), TileStep::Maximize);
        assert_eq!(next_tile(Some(LeftHalf), Arrow::Up), TileStep::Zone(TopLeft));
        assert_eq!(next_tile(Some(RightHalf), Arrow::Down), TileStep::Restore, "Super+Down restores a snapped half");
        assert_eq!(next_tile(Some(LeftHalf), Arrow::Down), TileStep::Restore);
        assert_eq!(next_tile(Some(TopLeft), Arrow::Down), TileStep::Zone(BottomLeft));
        assert_eq!(next_tile(Some(BottomRight), Arrow::Up), TileStep::Zone(TopRight));
        assert_eq!(next_tile(Some(TopLeft), Arrow::Left), TileStep::Zone(LeftHalf));
        assert_eq!(next_tile(Some(BottomRight), Arrow::Right), TileStep::Zone(RightHalf));
        assert_eq!(next_tile(Some(BottomLeft), Arrow::Down), TileStep::Restore);
        assert_eq!(next_tile(Some(TopRight), Arrow::Up), TileStep::Maximize);
        assert_eq!(next_tile(Some(LeftThird), Arrow::Up), TileStep::Maximize);
        assert_eq!(next_tile(Some(RightTwoThirds), Arrow::Down), TileStep::Restore);
    }

    #[test]
    fn an_arrow_pointing_away_from_the_side_crosses_to_the_other_side_and_no_zone_is_a_dead_end() {
        use TileZone::*;
        assert_eq!(next_tile(Some(LeftHalf), Arrow::Right), TileStep::Zone(RightHalf), "Super+Left then Super+Right is the right half (check-wn6)");
        assert_eq!(next_tile(Some(RightHalf), Arrow::Left), TileStep::Zone(LeftHalf));
        assert_eq!(next_tile(Some(LeftTwoThirds), Arrow::Right), TileStep::Zone(RightHalf));
        assert_eq!(next_tile(Some(LeftThird), Arrow::Right), TileStep::Zone(MiddleThird));
        assert_eq!(next_tile(Some(MiddleThird), Arrow::Right), TileStep::Zone(RightThird));
        assert_eq!(next_tile(Some(TopLeft), Arrow::Right), TileStep::Zone(TopRight));
        for z in TileZone::ALL {
            let mut cur = Some(z);
            let mut reached = false;
            for _ in 0..5 {
                match next_tile(cur, Arrow::Left) {
                    TileStep::Zone(n) => {
                        cur = Some(n);
                        reached |= n == LeftHalf;
                    }
                    _ => {
                        reached = true;
                        break;
                    }
                }
            }
            assert!(reached, "{z:?}: Left never reaches the left half or a restore");
        }
    }

    /// BL572: new PaneModel starts with no workspace-output bindings.
    #[test]
    fn bl572_starts_unbound() {
        let m = PaneModel::new();
        assert_eq!(m.workspace_output(0), None, "BL572: workspace 0 must start unbound");
    }

    /// BL572: set_workspace_output binds a workspace to an output.
    #[test]
    fn bl572_bind_workspace_to_output() {
        let mut m = PaneModel::new();
        assert!(m.set_workspace_output(0, Some(42)), "BL572: bind must succeed");
        assert_eq!(m.workspace_output(0), Some(42), "BL572: workspace 0 must be bound to output 42");
    }

    /// BL572: unbinding a workspace returns None.
    #[test]
    fn bl572_unbind_workspace() {
        let mut m = PaneModel::new();
        m.set_workspace_output(0, Some(42));
        assert!(m.set_workspace_output(0, None), "BL572: unbind must succeed");
        assert_eq!(m.workspace_output(0), None, "BL572: workspace 0 must be unbound");
    }

    /// BL572: invalid workspace index returns false.
    #[test]
    fn bl572_invalid_index_refused() {
        let mut m = PaneModel::new();
        assert!(!m.set_workspace_output(99, Some(1)), "BL572: invalid index must return false");
    }

    /// BL572: add_workspace extends workspace_outputs with None.
    #[test]
    fn bl572_add_workspace_extends_outputs() {
        let mut m = PaneModel::new();
        m.set_workspace_output(0, Some(10));
        let idx = m.add_workspace().expect("BL572: add_workspace must succeed");
        assert_eq!(m.workspace_output(idx), None, "BL572: new workspace must start unbound");
        assert_eq!(m.workspace_output(0), Some(10), "BL572: existing binding preserved");
    }

    /// BL572: remove_workspace cleans up workspace_outputs.
    #[test]
    fn bl572_remove_workspace_cleans_outputs() {
        let mut m = PaneModel::new();
        m.add_workspace().unwrap(); // workspace 1
        m.add_workspace().unwrap(); // workspace 2
        m.set_workspace_output(0, Some(10));
        m.set_workspace_output(1, Some(20));
        m.set_workspace_output(2, Some(30));
        // Switch to workspace 0 so we can remove workspace 1
        m.switch_workspace(0);
        assert!(m.remove_workspace(1), "BL572: remove must succeed");
        // Workspace 2 shifted to index 1
        assert_eq!(m.workspace_output(1), Some(30), "BL572: shifted workspace keeps binding");
        assert_eq!(m.workspace_output(0), Some(10), "BL572: unaffected workspace keeps binding");
    }

    /// BL572: rebinding same output is idempotent (no extra revision bump).
    #[test]
    fn bl572_rebind_same_output_idempotent() {
        let mut m = PaneModel::new();
        m.set_workspace_output(0, Some(42));
        let rev_before = m.revision();
        m.set_workspace_output(0, Some(42));
        assert_eq!(m.revision(), rev_before, "BL572: rebind same value must not bump revision");
    }
}

#[cfg(test)]
mod bl572_cx8_identity_tests {
    use super::*;

    #[test]
    fn deleted_workspace_identity_is_not_reused_even_after_restart() {
        let mut model = PaneModel::new();
        let index = model.add_workspace().unwrap();
        let deleted = model.workspaces()[index];
        assert!(model.remove_workspace(index));
        let mut restored = PaneModel::from_json(&model.to_json()).unwrap();
        let replacement = restored.add_workspace().unwrap();
        assert_eq!(replacement, index, "the public index can be reused");
        assert!(restored.workspaces()[replacement] > deleted, "the stable identity cannot be reused");
    }

    #[test]
    fn legacy_workspace_snapshot_initializes_the_identity_counter_above_existing_ids() {
        let mut model = PaneModel::new();
        model.add_workspace().unwrap();
        model.add_workspace().unwrap();
        let mut legacy: serde_json::Value = serde_json::from_str(&model.to_json()).unwrap();
        legacy.as_object_mut().unwrap().remove("next_workspace_id");
        let mut restored = PaneModel::from_json(&legacy.to_string()).unwrap();
        assert_eq!(restored.workspaces(), &[0, 1, 2]);
        let next = restored.add_workspace().unwrap();
        assert_eq!(restored.workspaces()[next], 3);
    }

    #[test]
    fn exhausted_workspace_identity_refuses_without_wrapping_into_an_existing_desktop() {
        let mut model = PaneModel::new();
        model.next_workspace_id = u32::MAX as u64;
        let last = model.add_workspace().unwrap();
        assert_eq!(model.workspaces()[last], u32::MAX);
        let before = model.workspaces().to_vec();
        assert!(model.add_workspace().is_err());
        assert_eq!(model.workspaces(), before);
    }

    // ---------------------------------------------------------------------------
    // BL3160 Tests: 8 px workspace margin on all snap zones
    // ---------------------------------------------------------------------------

    #[test]
    fn bl3160_snap_margin_constant_is_8px() {
        assert_eq!(SNAP_MARGIN, 8, "BL3160: workspace margin must be 8 px per look-and-feel.md §6 space.2");
    }

    // BL5249: side-by-side halves share 0 px gap at the divider — the horizontal margin is
    // removed for LeftHalf/RightHalf so their edges meet exactly at the midpoint. The vertical
    // margin (8 px top/bottom) is unchanged.
    #[test]
    fn bl5249_left_half_zero_gap_at_divider() {
        let usable = Rect { x: 0, y: 32, width: 1920, height: 1048 };
        let r = tile_rect(TileZone::LeftHalf, usable);
        // No horizontal inset: x=0, width=1920/2=960; vertical inset stays: y=40, h=1032
        assert_eq!(r.x, 0, "BL5249: left half starts at usable x (no horizontal margin)");
        assert_eq!(r.width, 960, "BL5249: left half is exactly half of usable width");
        assert_eq!(r.y, 40, "BL3160: top margin still applies (32 + 8)");
        assert_eq!(r.height, 1032, "BL3160: vertical inset unchanged (1048 - 16)");
    }

    #[test]
    fn bl5249_right_half_zero_gap_at_divider() {
        let usable = Rect { x: 0, y: 32, width: 1920, height: 1048 };
        let r = tile_rect(TileZone::RightHalf, usable);
        // No horizontal inset: x=960, width=1920-960=960; vertical inset stays
        assert_eq!(r.x, 960, "BL5249: right half starts at exact midpoint (0 px gap)");
        assert_eq!(r.width, 960, "BL5249: right half fills remaining width exactly");
        assert_eq!(r.y, 40, "BL3160: top margin still applies");
        assert_eq!(r.height, 1032, "BL3160: vertical inset unchanged");
    }

    #[test]
    fn bl5249_side_by_side_halves_share_edge_with_zero_gap() {
        let usable = Rect { x: 0, y: 32, width: 1920, height: 1048 };
        let left = tile_rect(TileZone::LeftHalf, usable);
        let right = tile_rect(TileZone::RightHalf, usable);
        assert_eq!(
            left.x + left.width as i32,
            right.x,
            "BL5249: left right-edge must equal right left-edge (0 px divider gap)"
        );
        assert_eq!(left.y, right.y, "BL5249: both halves share the same top");
        assert_eq!(left.height, right.height, "BL5249: both halves share the same height");
    }

    #[test]
    fn bl3160_top_left_quarter_respects_8px_margin() {
        let usable = Rect { x: 0, y: 0, width: 1920, height: 1080 };
        let r = tile_rect(TileZone::TopLeft, usable);
        // Inset usable: x=8, y=8, w=1904, h=1064; half_w=952, half_h=532
        assert_eq!(r.x, 8, "BL3160: left margin");
        assert_eq!(r.y, 8, "BL3160: top margin");
        assert_eq!(r.width, 952, "BL3160: quarter width (1904 / 2)");
        assert_eq!(r.height, 532, "BL3160: quarter height (1064 / 2)");
    }

    #[test]
    fn bl3160_bottom_right_quarter_respects_8px_margin() {
        let usable = Rect { x: 0, y: 0, width: 1920, height: 1080 };
        let r = tile_rect(TileZone::BottomRight, usable);
        // Inset usable: x=8, y=8, w=1904, h=1064; half_w=952, half_h=532
        assert_eq!(r.x, 960, "BL3160: right quarter x (8 + 952)");
        assert_eq!(r.y, 540, "BL3160: bottom quarter y (8 + 532)");
        assert_eq!(r.width, 952, "BL3160: right quarter width (1904 - 952)");
        assert_eq!(r.height, 532, "BL3160: bottom quarter height (1064 - 532)");
    }

    #[test]
    fn bl3160_all_zones_fit_within_usable_area_with_margin() {
        let usable = Rect { x: 0, y: 32, width: 1920, height: 1048 };
        for zone in TileZone::ALL {
            let r = tile_rect(zone, usable);
            // BL5249: side-by-side halves have no horizontal margin (0 px divider gap),
            // so their x can be 0 and right edge can equal usable.width. All other zones
            // keep the 8 px margin on every side.
            let is_half = matches!(zone, TileZone::LeftHalf | TileZone::RightHalf);
            if is_half {
                assert!(r.x >= 0, "BL5249: {:?} x={} must be >= 0", zone, r.x);
                assert!(r.x + r.width as i32 <= 1920, "BL5249: {:?} right edge {} must be <= 1920", zone, r.x + r.width as i32);
            } else {
                assert!(r.x >= 8, "BL3160: {:?} x={} must be >= 8 px margin", zone, r.x);
                assert!(r.x + r.width as i32 <= 1912, "BL3160: {:?} right edge {} must be <= 1920-8", zone, r.x + r.width as i32);
            }
            assert!(r.y >= 40, "BL3160: {:?} y={} must be >= 32+8 px margin", zone, r.y);
            assert!(r.y + r.height as i32 <= 1072, "BL3160: {:?} bottom edge {} must be <= 32+1048-8", zone, r.y + r.height as i32);
        }
    }
}
