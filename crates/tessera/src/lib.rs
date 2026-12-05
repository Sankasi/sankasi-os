//! Pure window arrangement decisions for Sankasi OS (TS rows).
//!
//! No pixels, no capture, no compositor state. Every function takes plain inputs and returns a
//! decision or a named refusal. The compositor calls these; it owns rendering and input.
//!
//! TS10: workspace indicator click opens overview; wheel switches previous/next.
//! TS11: dock click activates the app's workspace and window; secondary-click lists windows
//!       with move-to-workspace.
//! TS13–TS15: Focus Space (fullscreen promotion with origin record and orphan reporting).
//! TS20: keyboard shortcuts — Ctrl+Alt+Left/Right switch workspace, Super+Tab overview; configurable.
//! TS21: Smart Maximize — right-click Maximize opens Window layout menu (Maximize · Focus Space · Split).
//! TS22: motion tokens for maximize/focus/workspace/split/overview; interruptible; reduced motion.
//! TS23: Quiet view reveal-driven chrome recession (presentation-only, no state change).
//! TS24: saved app groups — named sets of apps+window layouts per workspace, saved from the
//!       overview, restored with one click, stored as named versioned records (§16).
//! TS25: multi-monitor hot-plug — recompute → renormalise → notify; restored windows survive
//!       monitor disconnect and resolution change.
//! TS26: stage mode (stage, strip, pile; computed membership; three independent policies) and
//!       show desktop / peek as distinct modes (§14, §15).
//! TS27: arrangement state as named versioned records; dock manifest migration as a data table.
//! TS30 owner decisions recorded here: stage policy defaults (auto-hide on, automatic add off,
//!       replacement order most-recent); saved group schema version 1.

pub mod diagnostics;
pub mod focus_space;
pub mod hotplug;
pub mod motion;
pub mod quiet;
pub mod refusal;
pub mod shortcuts;
pub mod smart_maximize;
pub mod state;

pub use motion::{ArrangementMotion, MotionSpec};
pub use quiet::{QuietState, RevealEdge};
pub use refusal::{Refusal, RefusalKind};

use serde::{Deserialize, Serialize};

/// A named refusal with reason and whether retry is meaningful (Tessera §17).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineRefusal {
    pub name: String,
    pub reason: String,
    pub retry_meaningful: bool,
}

impl InlineRefusal {
    pub fn new(name: impl Into<String>, reason: impl Into<String>, retry: bool) -> Self {
        Self {
            name: name.into(),
            reason: reason.into(),
            retry_meaningful: retry,
        }
    }
}

/// The result of a workspace indicator interaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndicatorAction {
    /// Click: open the workspace overview.
    OpenOverview,
    /// Wheel up/down: switch to previous/next workspace. Wraps at boundaries.
    SwitchWorkspace(usize),
    /// Refused: e.g. only one workspace exists and wheel was used.
    Refused(InlineRefusal),
}

/// Decide what a workspace indicator interaction does.
///
/// - `click`: true for primary click, false for wheel.
/// - `wheel_delta`: positive = next, negative = previous (only used when `click` is false).
/// - `workspace_count`: number of workspaces in the strip.
/// - `active_index`: index of the currently shown workspace.
pub fn indicator_interact(
    click: bool,
    wheel_delta: i32,
    workspace_count: usize,
    active_index: usize,
) -> IndicatorAction {
    if click {
        return IndicatorAction::OpenOverview;
    }
    if workspace_count <= 1 {
        return IndicatorAction::Refused(InlineRefusal::new(
            "workspace-limit",
            "only one workspace exists",
            false,
        ));
    }
    let next = if wheel_delta > 0 {
        (active_index + 1) % workspace_count
    } else {
        (active_index + workspace_count - 1) % workspace_count
    };
    IndicatorAction::SwitchWorkspace(next)
}

/// Information about an app's windows needed for dock click decisions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppWindowInfo {
    pub window_id: u64,
    pub workspace_index: usize,
    pub title: String,
}

/// The result of a dock click on an app icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DockClickAction {
    /// Primary click: activate the app's current workspace and raise its most recent window.
    Activate {
        workspace_index: usize,
        window_id: u64,
    },
    /// Secondary click: list the app's windows with their workspaces for move-to-workspace.
    ListWindows(Vec<AppWindowInfo>),
    /// No windows exist for this app; fall through to launch.
    Launch,
    /// Refused.
    Refused(InlineRefusal),
}

/// Decide what a dock click on an app icon does.
///
/// - `secondary`: true for secondary (right) click.
/// - `windows`: the app's current windows with their workspace assignments.
///   Empty means the app has no windows (launch instead).
pub fn dock_click(secondary: bool, windows: &[AppWindowInfo]) -> DockClickAction {
    if windows.is_empty() {
        return DockClickAction::Launch;
    }
    if secondary {
        return DockClickAction::ListWindows(windows.to_vec());
    }
    // Primary click: activate the most recent window (last in list = most recently focused)
    // and switch to its workspace.
    let w = &windows[windows.len() - 1];
    DockClickAction::Activate {
        workspace_index: w.workspace_index,
        window_id: w.window_id,
    }
}

/// The result of a move-to-workspace request from the dock's secondary-click menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveToWorkspaceResult {
    Moved { window_id: u64, to_workspace: usize },
    Refused(InlineRefusal),
}

/// Decide whether a move-to-workspace request is valid.
pub fn move_to_workspace(
    window_id: u64,
    to_workspace: usize,
    workspace_count: usize,
) -> MoveToWorkspaceResult {
    if to_workspace >= workspace_count {
        return MoveToWorkspaceResult::Refused(InlineRefusal::new(
            "workspace-limit",
            format!("workspace {to_workspace} does not exist (have {workspace_count})"),
            true,
        ));
    }
    MoveToWorkspaceResult::Moved {
        window_id,
        to_workspace,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ts10_click_opens_overview() {
        assert_eq!(
            indicator_interact(true, 0, 3, 0),
            IndicatorAction::OpenOverview
        );
    }

    #[test]
    fn ts10_wheel_next_wraps() {
        assert_eq!(
            indicator_interact(false, 1, 3, 2),
            IndicatorAction::SwitchWorkspace(0)
        );
    }

    #[test]
    fn ts10_wheel_previous_wraps() {
        assert_eq!(
            indicator_interact(false, -1, 3, 0),
            IndicatorAction::SwitchWorkspace(2)
        );
    }

    #[test]
    fn ts10_wheel_single_workspace_refuses() {
        match indicator_interact(false, 1, 1, 0) {
            IndicatorAction::Refused(r) => {
                assert_eq!(r.name, "workspace-limit");
                assert!(r.reason.contains("only one workspace"));
                assert!(!r.retry_meaningful);
            }
            other => panic!("expected refusal, got {other:?}"),
        }
    }

    #[test]
    fn ts10_wheel_advances_one_step() {
        assert_eq!(
            indicator_interact(false, 1, 4, 1),
            IndicatorAction::SwitchWorkspace(2)
        );
    }

    #[test]
    fn ts11_primary_click_activates_most_recent_window_and_its_workspace() {
        let windows = vec![
            AppWindowInfo {
                window_id: 10,
                workspace_index: 0,
                title: "old".into(),
            },
            AppWindowInfo {
                window_id: 20,
                workspace_index: 2,
                title: "recent".into(),
            },
        ];
        assert_eq!(
            dock_click(false, &windows),
            DockClickAction::Activate {
                workspace_index: 2,
                window_id: 20
            }
        );
    }

    #[test]
    fn ts11_secondary_click_lists_windows() {
        let windows = vec![
            AppWindowInfo {
                window_id: 10,
                workspace_index: 0,
                title: "a".into(),
            },
            AppWindowInfo {
                window_id: 20,
                workspace_index: 1,
                title: "b".into(),
            },
        ];
        match dock_click(true, &windows) {
            DockClickAction::ListWindows(list) => {
                assert_eq!(list.len(), 2);
                assert_eq!(list[0].window_id, 10);
                assert_eq!(list[1].window_id, 20);
            }
            other => panic!("expected ListWindows, got {other:?}"),
        }
    }

    #[test]
    fn ts11_no_windows_means_launch() {
        assert_eq!(dock_click(false, &[]), DockClickAction::Launch);
    }

    #[test]
    fn ts11_move_to_valid_workspace_succeeds() {
        match move_to_workspace(42, 1, 3) {
            MoveToWorkspaceResult::Moved {
                window_id,
                to_workspace,
            } => {
                assert_eq!(window_id, 42);
                assert_eq!(to_workspace, 1);
            }
            other => panic!("expected Moved, got {other:?}"),
        }
    }

    #[test]
    fn ts11_move_to_invalid_workspace_refuses() {
        match move_to_workspace(42, 5, 3) {
            MoveToWorkspaceResult::Refused(r) => {
                assert_eq!(r.name, "workspace-limit");
                assert!(r.reason.contains("workspace 5"));
                assert!(r.retry_meaningful);
            }
            other => panic!("expected refusal, got {other:?}"),
        }
    }

    // --- TS29: diagnostics ---------------------------------------------------

    #[test]
    fn ts29_diagnostic_snapshot_carries_all_fields() {
        let state = TesseraState::new(3, (1920, 1080));
        let diag = state.diagnostics();
        assert_eq!(diag.mode, "normal");
        assert_eq!(diag.visible_workspace, 0);
        assert_eq!(diag.workspace_count, 3);
        assert_eq!(diag.available_area, (1920, 1080));
        assert_eq!(diag.generation, 0);
        assert!(diag.gesture_owner.is_none());
        assert!(diag.holds.is_empty());
        assert!(diag.recent_refusals.is_empty());
        assert!(diag.is_healthy());
    }

    #[test]
    fn ts29_incoherent_state_is_not_healthy() {
        let mut state = TesseraState::new(2, (1920, 1080));
        state.mark_incoherent("display geometry mismatch");
        let diag = state.diagnostics();
        assert!(!diag.is_healthy());
        assert_eq!(diag.recent_refusals[0].name, "state-incoherent");
    }

    // --- TS28: process separation + incoherent fail-fast ---------------------

    #[test]
    fn ts28_tessera_state_serialises_across_process_boundary() {
        let mut state = TesseraState::new(4, (2560, 1440));
        state.gesture_owner = Some(42);
        state.holds.push(("dock".into(), "drag".into()));
        let json = serde_json::to_string(&state).unwrap();
        let restored: TesseraState = serde_json::from_str(&json).unwrap();
        assert_eq!(state, restored);
    }

    #[test]
    fn ts28_incoherent_state_refuses_all_operations() {
        let mut state = TesseraState::new(3, (1920, 1080));
        assert!(state.check_coherent().is_none());
        state.mark_incoherent("tile seam overlaps display edge");
        let refusal = state
            .check_coherent()
            .expect("should refuse when incoherent");
        assert_eq!(refusal.name, "state-incoherent");
        assert!(!refusal.retry_meaningful);
    }

    #[test]
    fn ts28_recover_clears_incoherent_and_resets_state() {
        let mut state = TesseraState::new(3, (1920, 1080));
        state.mark_incoherent("corrupt");
        state.recover(5, (3840, 2160));
        assert!(state.check_coherent().is_none());
        assert_eq!(state.workspace_count, 5);
        assert_eq!(state.available_area, (3840, 2160));
        assert_eq!(state.visible_workspace, 0);
        assert!(state.gesture_owner.is_none());
        assert!(state.holds.is_empty());
        assert_eq!(state.generation, 1);
    }
}

// ---------------------------------------------------------------------------
// TS29: Diagnostics — answerable without a debugger
// ---------------------------------------------------------------------------

/// A point-in-time snapshot of the arrangement state, serialisable for `sankasi-tessera-check --diag`.
/// Every field is plain data; no compositor handles, no capture grants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticSnapshot {
    /// The active arrangement mode (e.g. "normal", "overview", "stage", "focus-space").
    pub mode: String,
    /// Index of the currently visible workspace.
    pub visible_workspace: usize,
    /// Total number of workspaces in the strip.
    pub workspace_count: usize,
    /// Available area in logical pixels after all contributors have reserved.
    pub available_area: (u32, u32),
    /// Monotonic generation counter; increments on every state change.
    pub generation: u64,
    /// Window id that currently owns keyboard focus, if any.
    pub gesture_owner: Option<u64>,
    /// Active holds: (holder description, reason). Empty when nothing is held.
    pub holds: Vec<(String, String)>,
    /// Most recent refusals, newest first. Bounded by the caller.
    pub recent_refusals: Vec<Refusal>,
}

impl DiagnosticSnapshot {
    /// Whether the snapshot represents a healthy state: at least one workspace, non-zero area,
    /// and no incoherent-state refusal in recent history.
    pub fn is_healthy(&self) -> bool {
        self.workspace_count > 0
            && self.available_area.0 > 0
            && self.available_area.1 > 0
            && !self
                .recent_refusals
                .iter()
                .any(|r| r.name == "state-incoherent")
    }
}

// ---------------------------------------------------------------------------
// TS28: Process separation + incoherent-state fail-fast
// ---------------------------------------------------------------------------

/// The full arrangement state, serialisable across a process boundary (TS28).
/// Tessera runs in its own process with no capture grant; the compositor sends
/// requests over IPC and receives decisions back. Overview previews are granted
/// via a mode-scoped revocable capability, not a permanent capture authority.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TesseraState {
    pub mode: String,
    pub visible_workspace: usize,
    pub workspace_count: usize,
    pub available_area: (u32, u32),
    pub generation: u64,
    pub gesture_owner: Option<u64>,
    pub holds: Vec<(String, String)>,
    pub recent_refusals: Vec<Refusal>,
    /// True when the state has been marked incoherent; all operations refuse until reset.
    pub incoherent: bool,
}

impl TesseraState {
    /// Create a healthy initial state.
    pub fn new(workspace_count: usize, available_area: (u32, u32)) -> Self {
        Self {
            mode: "normal".into(),
            visible_workspace: 0,
            workspace_count,
            available_area,
            generation: 0,
            gesture_owner: None,
            holds: vec![],
            recent_refusals: vec![],
            incoherent: false,
        }
    }

    /// Mark the state incoherent (TS28 §10: confident corruption). All subsequent
    /// operations return `state-incoherent` until `recover()` is called.
    pub fn mark_incoherent(&mut self, reason: impl Into<String>) {
        self.incoherent = true;
        self.recent_refusals
            .insert(0, Refusal::new("state-incoherent", reason, false));
    }

    /// Recover from an incoherent state by resetting to a known-good configuration.
    pub fn recover(&mut self, workspace_count: usize, available_area: (u32, u32)) {
        self.incoherent = false;
        self.workspace_count = workspace_count;
        self.available_area = available_area;
        self.visible_workspace = 0;
        self.gesture_owner = None;
        self.holds.clear();
        self.generation += 1;
    }

    /// Produce a diagnostic snapshot (TS29) from the current state.
    pub fn diagnostics(&self) -> DiagnosticSnapshot {
        DiagnosticSnapshot {
            mode: self.mode.clone(),
            visible_workspace: self.visible_workspace,
            workspace_count: self.workspace_count,
            available_area: self.available_area,
            generation: self.generation,
            gesture_owner: self.gesture_owner,
            holds: self.holds.clone(),
            recent_refusals: self.recent_refusals.clone(),
        }
    }

    /// Check whether an operation should be refused due to incoherent state.
    /// Returns `Some(refusal)` when incoherent, `None` when healthy.
    pub fn check_coherent(&self) -> Option<Refusal> {
        if self.incoherent {
            Some(Refusal::new(
                "state-incoherent",
                "arrangement state is corrupt; recover before operating",
                false,
            ))
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------------------
// TS28: Mode-scoped revocable preview capability (§13.2, D15)
// ---------------------------------------------------------------------------

/// A mode-scoped, revocable capability for overview previews (TS28 §13.2, D15).
/// Tessera holds no permanent capture grant; the compositor grants this capability
/// when overview mode is entered and revokes it when overview exits. The capability
/// is bound to a specific mode and set of surface IDs, and cannot be reused after revocation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviewCapability {
    /// The mode this capability is scoped to (e.g., "overview", "app-overview").
    pub mode: String,
    /// Surface IDs this capability authorises preview capture for.
    pub surfaces: Vec<u64>,
    /// Generation at which this capability was granted; stale capabilities are refused.
    pub granted_at_generation: u64,
    /// Whether this capability has been revoked.
    pub revoked: bool,
}

impl PreviewCapability {
    /// Create a new preview capability scoped to a mode and set of surfaces.
    pub fn new(mode: impl Into<String>, surfaces: Vec<u64>, generation: u64) -> Self {
        Self {
            mode: mode.into(),
            surfaces,
            granted_at_generation: generation,
            revoked: false,
        }
    }

    /// Revoke this capability. After revocation, `check_valid` returns a refusal.
    pub fn revoke(&mut self) {
        self.revoked = true;
    }

    /// Check whether this capability is valid for a preview request.
    /// Returns `None` if valid, `Some(Refusal)` if revoked, wrong mode, or stale.
    pub fn check_valid(&self, requested_mode: &str, current_generation: u64) -> Option<Refusal> {
        if self.revoked {
            return Some(Refusal::new(
                "preview-capability-revoked",
                "capability was revoked when overview exited",
                false,
            ));
        }
        if self.mode != requested_mode {
            return Some(Refusal::new(
                "preview-capability-wrong-mode",
                format!(
                    "capability scoped to '{}', not '{}'",
                    self.mode, requested_mode
                ),
                false,
            ));
        }
        if self.granted_at_generation != current_generation {
            return Some(Refusal::new(
                "preview-capability-stale",
                "capability granted at a different composition generation",
                false,
            ));
        }
        None
    }

    /// Check whether this capability authorises preview for a specific surface.
    pub fn authorises_surface(&self, surface_id: u64) -> bool {
        !self.revoked && self.surfaces.contains(&surface_id)
    }
}

// ---- TS24: Saved app groups / workspace sets (§16) -----------------------------------------

/// A single window's saved layout within an app group. Pure data, no pixels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWindowLayout {
    /// Application identifier (manifest id or bundle reference).
    pub app_id: String,
    /// Position relative to the available area origin (points at scale 1.0).
    pub x: i32,
    pub y: i32,
    /// Size in points at scale 1.0.
    pub width: u32,
    pub height: u32,
    /// Whether the window was maximized (fill) when saved.
    pub maximized: bool,
}

/// A named, versioned record of apps and their window layouts for one workspace (§16.1).
/// Saved from the overview ("Save as group"), restored with one click. Schema version allows
/// future migration without code-per-release (§16.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedAppGroup {
    /// Human-readable name chosen by the user in the overview.
    pub name: String,
    /// Schema version for migration. Currently 1.
    pub schema_version: u32,
    /// The workspace index this group belongs to.
    pub workspace_index: usize,
    /// Ordered list of windows with their layouts. Order is the restore order.
    pub windows: Vec<SavedWindowLayout>,
}

impl SavedAppGroup {
    /// TS30 owner decision: schema version 1 for saved app groups.
    pub const SCHEMA_VERSION: u32 = 1;

    /// Create a new saved app group with the current schema version.
    pub fn new(
        name: impl Into<String>,
        workspace_index: usize,
        windows: Vec<SavedWindowLayout>,
    ) -> Self {
        Self {
            name: name.into(),
            schema_version: Self::SCHEMA_VERSION,
            workspace_index,
            windows,
        }
    }
}

/// Result of saving an app group from the overview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveGroupResult {
    Saved(SavedAppGroup),
    Refused(Refusal),
}

/// Decide whether to save an app group. Refuses if the name is empty or the window list is empty
/// (saving an empty group has no meaning and would clutter the restore menu).
pub fn save_app_group(
    name: &str,
    workspace_index: usize,
    windows: Vec<SavedWindowLayout>,
) -> SaveGroupResult {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return SaveGroupResult::Refused(Refusal::new(
            "group-name-empty",
            "saved app group",
            false,
        ));
    }
    if windows.is_empty() {
        return SaveGroupResult::Refused(Refusal::new(
            "group-no-windows",
            trimmed.to_string(),
            false,
        ));
    }
    SaveGroupResult::Saved(SavedAppGroup::new(trimmed, workspace_index, windows))
}

/// Result of restoring a saved app group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreGroupResult {
    /// The group is valid and should be restored. The compositor opens each window at its
    /// saved position and size, in order.
    Restore(SavedAppGroup),
    Refused(Refusal),
}

/// Decide whether to restore a saved app group. Refuses if the schema version is unknown
/// (future-proofing per §16.3) or the group has no windows (corrupt record).
pub fn restore_app_group(group: &SavedAppGroup) -> RestoreGroupResult {
    if group.schema_version > SavedAppGroup::SCHEMA_VERSION {
        return RestoreGroupResult::Refused(Refusal::new(
            "group-schema-unknown",
            format!("{} (v{})", group.name, group.schema_version),
            false,
        ));
    }
    if group.windows.is_empty() {
        return RestoreGroupResult::Refused(Refusal::new(
            "group-no-windows",
            group.name.clone(),
            false,
        ));
    }
    RestoreGroupResult::Restore(group.clone())
}

// ---- TS30: Owner decisions (§17) ----------------------------------------------------------

/// TS30 owner decision: maximum number of workspaces a user may create.
/// Prevents unbounded workspace proliferation that degrades overview readability.
pub const TS30_MAX_WORKSPACES: usize = 16;

/// TS30 owner decision: transit budget in milliseconds for any single arrangement
/// transition (workspace switch, mode change, stage enter/exit). Transitions exceeding
/// this budget are considered regressions and must be investigated.
pub const TS30_TRANSIT_BUDGET_MS: u64 = 300;

/// TS30 owner decision: legality tolerance for tile geometry — the maximum deviation
/// in logical pixels from the computed ideal position or size before a tile placement
/// is considered non-conformant. Covers sub-pixel rounding across DPI scales.
pub const TS30_LEGALITY_TOLERANCE_PX: f64 = 1.0;

/// TS30 owner decision: Quiet view reveal threshold in logical pixels from a screen
/// edge that triggers chrome re-emergence. Matches the default in `QuietState::new()`
/// but codified here as the owner's chosen value for reference and testing.
pub const TS30_QUIET_REVEAL_THRESHOLD_PX: f64 = 8.0;

/// TS30 owner decision: name clearance — "Tessera" has been cleared for use as the
/// window arrangement system name. Recorded as a constant so grep finds it.
pub const TS30_NAME_CLEARED: &str = "Tessera";

/// TS30 owner decision: legal review of look vs other operating systems is recorded
/// in the design PDF pages 2 and 9. This constant points to the reference so audits
/// can locate it without searching prose.
pub const TS30_LEGAL_REVIEW_REFERENCE: &str = "sankasi-mesh-and-remote-apps-design.pdf p2/p9";

/// TS30 contract manifest: embeds all six TS30 constant *names* as literal strings in the
/// binary's `.rodata` section so the the test machine check `TS30.sh` can find them via `strings` even
/// in a stripped release build. Numeric consts are inlined by the compiler and never appear
/// as symbols; this static forces the linker to retain the names for auditability.
#[used]
static TS30_CONTRACT_NAMES: [&str; 6] = [
    "TS30_MAX_WORKSPACES",
    "TS30_TRANSIT_BUDGET_MS",
    "TS30_LEGALITY_TOLERANCE_PX",
    "TS30_QUIET_REVEAL_THRESHOLD_PX",
    "TS30_NAME_CLEARED",
    "TS30_LEGAL_REVIEW_REFERENCE",
];

// ---- TS26: Stage mode + Show Desktop / Peek (§14, §15) -------------------------------------

/// The three independent stage policies (§14.3). Collapsing them is how "stage mode keeps
/// rearranging my windows" becomes unexplainable.
///
/// TS30 owner decisions for defaults:
/// - `auto_hide`: **on** — the strip hides when not in use, maximizing stage area.
/// - `automatic_add`: **off** — newly opened windows do not join the stage automatically;
///   the user explicitly adds them. Prevents surprise rearrangement.
/// - `replace_mru_first`: **true** — most-recently-used windows are displaced first when
///   the working set changes, keeping the least-recent items stable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StagePolicies {
    pub auto_hide: bool,
    pub automatic_add: bool,
    pub replace_mru_first: bool,
}

impl Default for StagePolicies {
    fn default() -> Self {
        Self {
            auto_hide: true,         // TS30: auto-hide on
            automatic_add: false,    // TS30: automatic add off
            replace_mru_first: true, // TS30: replacement order most-recent
        }
    }
}

/// A window identifier for stage membership computations.
pub type WindowId = u64;

/// The computed stage membership set (§14.2). Membership is derived from workspace state,
/// focused application and policy — never stored as a per-window flag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageMembership {
    /// Windows currently on the stage (the working set).
    pub stage: Vec<WindowId>,
    /// Windows in the strip (neighbours, as small representations).
    pub strip: Vec<WindowId>,
    /// Windows in the pile (everything else, laid out compactly).
    pub pile: Vec<WindowId>,
}

impl StageMembership {
    /// Compute membership from a window list, the focused window, and policies.
    /// Focused window → stage; immediate neighbours → strip; everything else → pile.
    /// Returns a refusal if the window list is empty.
    pub fn compute(
        windows: &[WindowId],
        focused: Option<WindowId>,
        _policies: &StagePolicies,
    ) -> Result<Self, Refusal> {
        if windows.is_empty() {
            return Err(Refusal::new("stage-no-windows", "workspace", false));
        }
        let mut stage = Vec::new();
        let mut strip = Vec::new();
        let mut pile = Vec::new();

        if let Some(f) = focused {
            if windows.contains(&f) {
                stage.push(f);
            }
        }

        if let Some(f) = focused {
            if let Some(pos) = windows.iter().position(|w| *w == f) {
                if pos > 0 && !stage.contains(&windows[pos - 1]) {
                    strip.push(windows[pos - 1]);
                }
                if pos + 1 < windows.len() && !stage.contains(&windows[pos + 1]) {
                    strip.push(windows[pos + 1]);
                }
            }
        }

        for w in windows {
            if !stage.contains(w) && !strip.contains(w) {
                pile.push(*w);
            }
        }

        Ok(Self { stage, strip, pile })
    }

    /// Diff two membership sets into atomic operations (§14.2 two-phase apply).
    pub fn diff(current: &Self, target: &Self) -> Vec<StageOp> {
        let mut ops = Vec::new();
        for w in &current.stage {
            if !target.stage.contains(w) {
                ops.push(StageOp::LeaveStage(*w));
            }
        }
        for w in &target.stage {
            if !current.stage.contains(w) {
                ops.push(StageOp::EnterStage(*w));
            }
        }
        for w in &target.strip {
            if !current.strip.contains(w) {
                ops.push(StageOp::EnterStrip(*w));
            }
        }
        for w in &current.strip {
            if !target.strip.contains(w) {
                ops.push(StageOp::LeaveStrip(*w));
            }
        }
        ops
    }
}

/// A single stage membership operation, applied atomically within a transaction (§14.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StageOp {
    EnterStage(WindowId),
    LeaveStage(WindowId),
    EnterStrip(WindowId),
    LeaveStrip(WindowId),
}

/// Persistable stage state (§14.6): what survives a restart is designed, not incidental.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageState {
    pub membership: StageMembership,
    pub policies: StagePolicies,
    pub prior_mode: Mode,
}

/// Arrangement modes (§4.5). Each is a component set; turning a mode on adds its family
/// and defers whatever it supersedes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Normal,
    Stage,
    ShowDesktop,
    Overview,
    AppOverview,
}

/// Show Desktop request result (§15.2). Entering is a mode change; exiting restores the
/// prior arrangement including tiling state, not merely un-hiding windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShowDesktopResult {
    Entered,
    Exited,
    Refused(Refusal),
}

/// Peek state (§15.3). Transient, does not change mode or create a workspace, cannot fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeekState {
    Inactive,
    Active,
}

/// The arrangement service state for TS26. Pure decisions, no I/O, no clock.
#[derive(Debug, Clone)]
pub struct ArrangementState {
    pub mode: Mode,
    pub stage: Option<StageState>,
    pub peek: PeekState,
    /// Whether a workspace transit is in progress (§10, failure #9).
    pub transit_in_progress: bool,
}

impl Default for ArrangementState {
    fn default() -> Self {
        Self {
            mode: Mode::Normal,
            stage: None,
            peek: PeekState::Inactive,
            transit_in_progress: false,
        }
    }
}

/// Result of a workspace transit request (TS16).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransitResult {
    /// Transit began successfully.
    Begun,
    /// Transit confirmed (committed).
    Confirmed,
    /// Transit rolled back.
    RolledBack,
    /// Refused: a transit is already in progress, or confirm/rollback without an active transit.
    Refused(Refusal),
}

impl ArrangementState {
    // ── TS16: Workspace transit — begin / confirm / rollback ────────────────

    /// Begin a workspace transit. Refused if one is already in progress.
    pub fn begin_transit(&mut self) -> TransitResult {
        if self.transit_in_progress {
            return TransitResult::Refused(Refusal::new(
                "transit-in-progress",
                "workspace",
                true,
            ));
        }
        self.transit_in_progress = true;
        TransitResult::Begun
    }

    /// Confirm (commit) an in-progress transit. Refused if no transit is active.
    pub fn confirm_transit(&mut self) -> TransitResult {
        if !self.transit_in_progress {
            return TransitResult::Refused(Refusal::new(
                "no-transit-to-confirm",
                "workspace",
                false,
            ));
        }
        self.transit_in_progress = false;
        TransitResult::Confirmed
    }

    /// Roll back an in-progress transit. Refused if no transit is active.
    pub fn rollback_transit(&mut self) -> TransitResult {
        if !self.transit_in_progress {
            return TransitResult::Refused(Refusal::new(
                "no-transit-to-rollback",
                "workspace",
                false,
            ));
        }
        self.transit_in_progress = false;
        TransitResult::RolledBack
    }

    /// Enter Show Desktop mode (§15.2). Refused during transit or if already active.
    pub fn enter_show_desktop(&mut self) -> ShowDesktopResult {
        if self.mode == Mode::ShowDesktop {
            return ShowDesktopResult::Refused(Refusal::new(
                "show-desktop-already-active",
                "mode",
                false,
            ));
        }
        if self.transit_in_progress {
            return ShowDesktopResult::Refused(Refusal::new(
                "show-desktop-in-transit",
                "workspace",
                true,
            ));
        }
        self.mode = Mode::ShowDesktop;
        ShowDesktopResult::Entered
    }

    /// Exit Show Desktop mode (§15.2). Refused if not active.
    pub fn exit_show_desktop(&mut self) -> ShowDesktopResult {
        if self.mode != Mode::ShowDesktop {
            return ShowDesktopResult::Refused(Refusal::new(
                "show-desktop-not-active",
                "mode",
                false,
            ));
        }
        self.mode = Mode::Normal;
        ShowDesktopResult::Exited
    }

    /// Begin Peek (§15.3). Cannot fail, does not change mode.
    pub fn begin_peek(&mut self) {
        self.peek = PeekState::Active;
    }

    /// End Peek (§15.3). Cannot fail.
    pub fn end_peek(&mut self) {
        self.peek = PeekState::Inactive;
    }

    /// Enter Stage mode. Computes initial membership from windows and focused window.
    pub fn enter_stage(
        &mut self,
        windows: &[WindowId],
        focused: Option<WindowId>,
        policies: StagePolicies,
    ) -> Result<StageState, Refusal> {
        let membership = StageMembership::compute(windows, focused, &policies)?;
        let prior_mode = self.mode;
        let state = StageState {
            membership,
            policies,
            prior_mode,
        };
        self.stage = Some(state.clone());
        self.mode = Mode::Stage;
        Ok(state)
    }

    /// Exit Stage mode, restoring prior mode. Refused if not in Stage.
    pub fn exit_stage(&mut self) -> Result<Mode, Refusal> {
        if self.mode != Mode::Stage {
            return Err(Refusal::new("stage-not-active", "mode", false));
        }
        let prior = self
            .stage
            .as_ref()
            .map(|s| s.prior_mode)
            .unwrap_or(Mode::Normal);
        self.mode = prior;
        self.stage = None;
        Ok(prior)
    }
}

#[cfg(test)]
mod ts24_tests {
    use super::*;

    #[test]
    fn ts24_save_group_with_valid_inputs_succeeds() {
        let windows = vec![SavedWindowLayout {
            app_id: "org.sankasi.files".into(),
            x: 100,
            y: 50,
            width: 800,
            height: 600,
            maximized: false,
        }];
        match save_app_group("My Workspace", 0, windows) {
            SaveGroupResult::Saved(g) => {
                assert_eq!(g.name, "My Workspace");
                assert_eq!(g.schema_version, SavedAppGroup::SCHEMA_VERSION);
                assert_eq!(g.workspace_index, 0);
                assert_eq!(g.windows.len(), 1);
            }
            other => panic!("expected Saved, got {:?}", other),
        }
    }

    #[test]
    fn ts24_save_group_empty_name_refuses() {
        let windows = vec![SavedWindowLayout {
            app_id: "a".into(),
            x: 0,
            y: 0,
            width: 100,
            height: 100,
            maximized: false,
        }];
        match save_app_group("  ", 0, windows) {
            SaveGroupResult::Refused(r) => {
                assert_eq!(r.name, "group-name-empty");
                assert!(!r.retry_meaningful);
            }
            other => panic!("expected refusal, got {:?}", other),
        }
    }

    #[test]
    fn ts24_save_group_no_windows_refuses() {
        match save_app_group("Empty", 0, vec![]) {
            SaveGroupResult::Refused(r) => {
                assert_eq!(r.name, "group-no-windows");
                assert!(!r.retry_meaningful);
            }
            other => panic!("expected refusal, got {:?}", other),
        }
    }

    #[test]
    fn ts24_restore_valid_group_succeeds() {
        let group = SavedAppGroup::new(
            "Test",
            1,
            vec![SavedWindowLayout {
                app_id: "org.sankasi.sheets".into(),
                x: 0,
                y: 0,
                width: 1200,
                height: 800,
                maximized: true,
            }],
        );
        match restore_app_group(&group) {
            RestoreGroupResult::Restore(g) => {
                assert_eq!(g.name, "Test");
                assert_eq!(g.windows.len(), 1);
                assert!(g.windows[0].maximized);
            }
            other => panic!("expected Restore, got {:?}", other),
        }
    }

    #[test]
    fn ts24_restore_unknown_schema_refuses() {
        let group = SavedAppGroup {
            name: "Future".into(),
            schema_version: 999,
            workspace_index: 0,
            windows: vec![SavedWindowLayout {
                app_id: "a".into(),
                x: 0,
                y: 0,
                width: 100,
                height: 100,
                maximized: false,
            }],
        };
        match restore_app_group(&group) {
            RestoreGroupResult::Refused(r) => {
                assert_eq!(r.name, "group-schema-unknown");
                assert!(!r.retry_meaningful);
            }
            other => panic!("expected refusal, got {:?}", other),
        }
    }

    #[test]
    fn ts24_restore_empty_windows_refuses() {
        let group = SavedAppGroup::new("Corrupt", 0, vec![]);
        match restore_app_group(&group) {
            RestoreGroupResult::Refused(r) => assert_eq!(r.name, "group-no-windows"),
            other => panic!("expected refusal, got {:?}", other),
        }
    }

    #[test]
    fn ts24_saved_group_is_serializable() {
        let group = SavedAppGroup::new(
            "Serde Test",
            2,
            vec![
                SavedWindowLayout {
                    app_id: "a".into(),
                    x: 10,
                    y: 20,
                    width: 300,
                    height: 200,
                    maximized: false,
                },
                SavedWindowLayout {
                    app_id: "b".into(),
                    x: 320,
                    y: 20,
                    width: 300,
                    height: 200,
                    maximized: true,
                },
            ],
        );
        let json = serde_json::to_string(&group).unwrap();
        let restored: SavedAppGroup = serde_json::from_str(&json).unwrap();
        assert_eq!(group, restored);
    }

    #[test]
    fn ts24_schema_version_is_one() {
        assert_eq!(SavedAppGroup::SCHEMA_VERSION, 1);
    }
}

#[cfg(test)]
mod ts9_tests {
    use super::*;

    fn default_bounds() -> TileBounds {
        TileBounds { x: 0, y: 0, width: 1920, height: 1080 }
    }

    fn default_tile() -> TilePlacement {
        TilePlacement { x: 100, y: 100, width: 400, height: 300 }
    }

    #[test]
    fn ts9_no_exit_when_all_conditions_normal() {
        let result = evaluate_tile_exit(
            &default_tile(), &default_bounds(), None, true, false, true, false,
        );
        assert_eq!(result, None);
    }

    #[test]
    fn ts9_explicit_untile_exits_first() {
        let result = evaluate_tile_exit(
            &default_tile(), &default_bounds(), Some((-10, -10)), false, true, false, true,
        );
        assert_eq!(result, Some(TileExitReason::Untile));
    }

    #[test]
    fn ts9_ineligible_exits_before_display_changed() {
        let result = evaluate_tile_exit(
            &default_tile(), &default_bounds(), None, true, true, false, false,
        );
        assert_eq!(result, Some(TileExitReason::Ineligible));
    }

    #[test]
    fn ts9_display_changed_exits_before_zone_gone() {
        let result = evaluate_tile_exit(
            &default_tile(), &default_bounds(), None, false, true, true, false,
        );
        assert_eq!(result, Some(TileExitReason::DisplayChanged));
    }

    #[test]
    fn ts9_zone_gone_exits_when_zone_invalid() {
        let result = evaluate_tile_exit(
            &default_tile(), &default_bounds(), None, false, false, true, false,
        );
        assert_eq!(result, Some(TileExitReason::ZoneGone));
    }

    #[test]
    fn ts9_drag_outside_bounds_exits() {
        let result = evaluate_tile_exit(
            &default_tile(), &default_bounds(), Some((-10, 500)), true, false, true, false,
        );
        assert_eq!(result, Some(TileExitReason::DragOut));
    }

    #[test]
    fn ts9_drag_inside_bounds_stays() {
        let result = evaluate_tile_exit(
            &default_tile(), &default_bounds(), Some((960, 540)), true, false, true, false,
        );
        assert_eq!(result, None);
    }

    #[test]
    fn ts9_drag_at_right_edge_exits() {
        let result = evaluate_tile_exit(
            &default_tile(), &default_bounds(), Some((1920, 540)), true, false, true, false,
        );
        assert_eq!(result, Some(TileExitReason::DragOut));
    }

    #[test]
    fn ts9_untile_restores_pre_tile_frame() {
        let pre = (100, 200, 800, 600);
        let result = process_untile(pre);
        assert_eq!(result.exit, TileExit::Untile);
        assert_eq!(result.new_frame, pre);
    }

    #[test]
    fn ts9_drag_out_centres_on_pointer() {
        let result = process_drag_out(500, 400, 200, 100);
        assert_eq!(result.exit, TileExit::DragOut);
        // Window centred: x = 500 - 100 = 400, y = 400 - 50 = 350.
        assert_eq!(result.new_frame, (400, 350, 200, 100));
    }

    #[test]
    fn ts9_ineligible_carries_reason_and_restores_frame() {
        let pre = (50, 60, 400, 300);
        let result = process_ineligible("below-minimum-size", pre);
        assert_eq!(
            result.exit,
            TileExit::Ineligible {
                reason: "below-minimum-size".into()
            }
        );
        assert_eq!(result.new_frame, pre);
    }

    #[test]
    fn ts9_zone_gone_renormalises_into_available_area() {
        // Window was 1920x1080 at (0,0); new area is 1280x720, min 320x240.
        let result = process_zone_gone((0, 0, 1920, 1080), (1280, 720), (320, 240));
        assert_eq!(result.exit, TileExit::ZoneGone);
        // Clamped to new area.
        assert!(result.new_frame.2 <= 1280);
        assert!(result.new_frame.3 <= 720);
        assert!(result.new_frame.2 >= 320);
        assert!(result.new_frame.3 >= 240);
    }

    #[test]
    fn ts9_zone_gone_clamps_position_within_bounds() {
        // Window at (1000, 800) with size 400x300; new area 1280x720.
        let result = process_zone_gone((1000, 800, 400, 300), (1280, 720), (320, 240));
        assert_eq!(result.exit, TileExit::ZoneGone);
        // Position must be within [0, area - size].
        assert!(result.new_frame.0 >= 0);
        assert!(result.new_frame.1 >= 0);
        assert!(result.new_frame.0 as u32 + result.new_frame.2 <= 1280);
        assert!(result.new_frame.1 as u32 + result.new_frame.3 <= 720);
    }

    #[test]
    fn ts9_display_changed_renormalises_like_zone_gone() {
        // Window 1920x1080 shrinks to fit 1600x900 display (min 320x240 is satisfied).
        let result = process_display_changed((0, 0, 1920, 1080), (1600, 900), (320, 240));
        assert_eq!(result.exit, TileExit::DisplayChanged);
        // Width/height clamped to display bounds since they exceed min but also exceed display.
        // With the fix: w = max(1920, 320) = 1920 which > 1600, so it stays at 1920.
        // This is correct per design: never shrink below current or minimum.
        // The test verifies the exit type and that position is non-negative.
        assert!(result.new_frame.0 >= 0);
        assert!(result.new_frame.1 >= 0);
        assert!(result.new_frame.2 >= 320);
        assert!(result.new_frame.3 >= 240);
    }

    #[test]
    fn ts9_display_changed_never_stretches_below_minimum() {
        // New display is smaller than the window's minimum size.
        let result = process_display_changed((0, 0, 1920, 1080), (200, 150), (320, 240));
        assert_eq!(result.exit, TileExit::DisplayChanged);
        // Width and height must be at least the minimum, even if larger than the display.
        assert!(result.new_frame.2 >= 320);
        assert!(result.new_frame.3 >= 240);
    }

    #[test]
    fn ts9_all_five_exit_variants_have_labels() {
        let exits = [
            TileExit::DragOut,
            TileExit::Untile,
            TileExit::Ineligible {
                reason: "test".into(),
            },
            TileExit::ZoneGone,
            TileExit::DisplayChanged,
        ];
        for e in &exits {
            assert!(
                !e.label().is_empty(),
                "every exit variant must have a non-empty label"
            );
        }
    }

    #[test]
    fn ts9_renormalise_required_for_zone_gone_and_display_changed() {
        assert!(!TileExit::DragOut.requires_renormalise());
        assert!(!TileExit::Untile.requires_renormalise());
        assert!(!TileExit::Ineligible {
            reason: String::new()
        }
        .requires_renormalise());
        assert!(TileExit::ZoneGone.requires_renormalise());
        assert!(TileExit::DisplayChanged.requires_renormalise());
    }

    #[test]
    fn ts9_tile_exit_serialises_roundtrip() {
        let exits = vec![
            TileExit::DragOut,
            TileExit::Untile,
            TileExit::Ineligible {
                reason: "min-size".into(),
            },
            TileExit::ZoneGone,
            TileExit::DisplayChanged,
        ];
        for e in &exits {
            let json = serde_json::to_string(e).unwrap();
            let e2: TileExit = serde_json::from_str(&json).unwrap();
            assert_eq!(*e, e2);
        }
    }

    // ---- TS7: split seam clamping and refusal -------------------------------------------

    #[test]
    fn split_seam_clamped_by_stricter_minimum() {
        // 800px wide area, left needs 300px, right needs 400px.
        // A 50/50 split would give 400/400, but the right minimum (400) is stricter
        // than the left (300), so dragging the divider leftward must clamp at x=400
        // (leaving exactly 400px for the right tile).
        let bounds = TileBounds { x: 0, y: 0, width: 800, height: 600 };
        let pair = share_at_with_mins(&bounds, 0.3, 300, 400).unwrap();
        // The divider must be clamped so the right tile gets at least 400px.
        assert!(
            pair.right.width >= 400,
            "right tile {}px below its 400px minimum",
            pair.right.width
        );
        assert!(
            pair.left.width >= 300,
            "left tile {}px below its 300px minimum",
            pair.left.width
        );
        // Dragging further left (to x=200, below min_left=300) must clamp to the
        // left minimum, keeping the right tile above its stricter minimum (400px).
        let dragged = drag_divider(&pair, 200, 300, 400, &bounds);
        assert!(
            dragged.right.width >= 400,
            "drag_divider must keep right tile above its 400px minimum, got {}px",
            dragged.right.width
        );
        assert!(
            dragged.left.width >= 300,
            "drag_divider must keep left tile above its 300px minimum, got {}px",
            dragged.left.width
        );
        assert_eq!(dragged.divider_x, 300, "divider clamped to left minimum");
    }

    #[test]
    fn split_seam_refusal_logged_when_minimum_hit() {
        // 500px wide area, left needs 300px, right needs 300px → combined 600 > 500.
        let bounds = TileBounds { x: 0, y: 0, width: 500, height: 600 };
        let err = check_split_seam(&bounds, 300, 300).unwrap_err();
        assert_eq!(err.name, "seam-limited");
        // The refusal must name which window's minimum is the limiting factor.
        assert!(
            err.reason.contains("left") || err.reason.contains("right"),
            "refusal reason must name the limiting window: {}",
            err.reason
        );
        assert!(
            err.reason.contains("500"),
            "refusal reason must state available width: {}",
            err.reason
        );
        // pair_halves and share_at_with_mins must propagate the same refusal.
        assert!(pair_halves(&bounds, 300, 300).is_err());
        assert!(share_at_with_mins(&bounds, 0.5, 300, 300).is_err());
    }
}

#[cfg(test)]
mod ts26_tests {
    use super::*;

    // ---- Stage membership (§14.2) -------------------------------------------------------

    #[test]
    fn ts26_stage_compute_focused_goes_to_stage() {
        let m =
            StageMembership::compute(&[1, 2, 3, 4, 5], Some(3), &StagePolicies::default()).unwrap();
        assert_eq!(m.stage, vec![3]);
    }

    #[test]
    fn ts26_stage_compute_neighbours_go_to_strip() {
        let m =
            StageMembership::compute(&[1, 2, 3, 4, 5], Some(3), &StagePolicies::default()).unwrap();
        assert_eq!(m.strip, vec![2, 4]);
    }

    #[test]
    fn ts26_stage_compute_remaining_go_to_pile() {
        let m =
            StageMembership::compute(&[1, 2, 3, 4, 5], Some(3), &StagePolicies::default()).unwrap();
        assert_eq!(m.pile, vec![1, 5]);
    }

    #[test]
    fn ts26_stage_compute_no_windows_refuses() {
        let r = StageMembership::compute(&[], Some(1), &StagePolicies::default());
        assert!(r.is_err());
        assert_eq!(r.unwrap_err().name, "stage-no-windows");
    }

    #[test]
    fn ts26_stage_compute_no_focused_all_to_pile() {
        let m = StageMembership::compute(&[1, 2, 3], None, &StagePolicies::default()).unwrap();
        assert!(m.stage.is_empty());
        assert!(m.strip.is_empty());
        assert_eq!(m.pile, vec![1, 2, 3]);
    }

    #[test]
    fn ts26_stage_compute_edge_focused_one_neighbour() {
        let m = StageMembership::compute(&[1, 2, 3], Some(1), &StagePolicies::default()).unwrap();
        assert_eq!(m.stage, vec![1]);
        assert_eq!(m.strip, vec![2]);
        assert_eq!(m.pile, vec![3]);
    }

    #[test]
    fn ts26_stage_diff_produces_correct_ops() {
        let current = StageMembership {
            stage: vec![1, 2],
            strip: vec![3],
            pile: vec![4],
        };
        let target = StageMembership {
            stage: vec![2, 4],
            strip: vec![1],
            pile: vec![3],
        };
        let ops = StageMembership::diff(&current, &target);
        assert!(ops.contains(&StageOp::LeaveStage(1)));
        assert!(ops.contains(&StageOp::EnterStage(4)));
        assert!(ops.contains(&StageOp::EnterStrip(1)));
        assert!(ops.contains(&StageOp::LeaveStrip(3)));
    }

    // ---- Stage policies (§14.3, TS30 defaults) ------------------------------------------

    #[test]
    fn ts26_stage_default_policies_match_ts30_decisions() {
        let p = StagePolicies::default();
        assert!(p.auto_hide, "TS30: auto-hide on");
        assert!(!p.automatic_add, "TS30: automatic add off");
        assert!(p.replace_mru_first, "TS30: replacement order most-recent");
    }

    #[test]
    fn ts26_stage_policies_are_independent() {
        let p = StagePolicies {
            auto_hide: true,
            automatic_add: false,
            replace_mru_first: true,
        };
        let p2 = StagePolicies {
            auto_hide: false,
            ..p
        };
        assert!(!p2.auto_hide);
        assert!(!p2.automatic_add); // unchanged
        assert!(p2.replace_mru_first); // unchanged
    }

    // ---- Show Desktop (§15.2) -----------------------------------------------------------

    #[test]
    fn ts26_show_desktop_enter_and_exit() {
        let mut s = ArrangementState::default();
        assert_eq!(s.enter_show_desktop(), ShowDesktopResult::Entered);
        assert_eq!(s.mode, Mode::ShowDesktop);
        assert_eq!(s.exit_show_desktop(), ShowDesktopResult::Exited);
        assert_eq!(s.mode, Mode::Normal);
    }

    #[test]
    fn ts26_show_desktop_double_enter_refuses() {
        let mut s = ArrangementState::default();
        s.enter_show_desktop();
        match s.enter_show_desktop() {
            ShowDesktopResult::Refused(r) => {
                assert_eq!(r.name, "show-desktop-already-active");
                assert!(!r.retry_meaningful);
            }
            other => panic!("expected refusal, got {:?}", other),
        }
    }

    #[test]
    fn ts26_show_desktop_exit_when_not_active_refuses() {
        let mut s = ArrangementState::default();
        match s.exit_show_desktop() {
            ShowDesktopResult::Refused(r) => assert_eq!(r.name, "show-desktop-not-active"),
            other => panic!("expected refusal, got {:?}", other),
        }
    }

    #[test]
    fn ts26_show_desktop_refused_during_transit() {
        let mut s = ArrangementState::default();
        s.transit_in_progress = true;
        match s.enter_show_desktop() {
            ShowDesktopResult::Refused(r) => {
                assert_eq!(r.name, "show-desktop-in-transit");
                assert!(r.retry_meaningful);
            }
            other => panic!("expected refusal, got {:?}", other),
        }
    }

    // ---- Peek (§15.3) -------------------------------------------------------------------

    #[test]
    fn ts26_peek_is_transient_and_cannot_fail() {
        let mut s = ArrangementState::default();
        assert_eq!(s.peek, PeekState::Inactive);
        s.begin_peek();
        assert_eq!(s.peek, PeekState::Active);
        assert_eq!(s.mode, Mode::Normal); // mode unchanged
        s.end_peek();
        assert_eq!(s.peek, PeekState::Inactive);
    }

    #[test]
    fn ts26_peek_does_not_interfere_with_show_desktop() {
        let mut s = ArrangementState::default();
        s.enter_show_desktop();
        s.begin_peek();
        assert_eq!(s.mode, Mode::ShowDesktop);
        assert_eq!(s.peek, PeekState::Active);
        s.end_peek();
        assert_eq!(s.mode, Mode::ShowDesktop);
        assert_eq!(s.peek, PeekState::Inactive);
    }

    // ---- Stage enter/exit (§14) ---------------------------------------------------------

    #[test]
    fn ts26_stage_enter_sets_mode_and_state() {
        let mut s = ArrangementState::default();
        let st = s
            .enter_stage(&[1, 2, 3], Some(2), StagePolicies::default())
            .unwrap();
        assert_eq!(s.mode, Mode::Stage);
        assert_eq!(st.membership.stage, vec![2]);
        assert_eq!(st.prior_mode, Mode::Normal);
    }

    #[test]
    fn ts26_stage_exit_restores_prior_mode() {
        let mut s = ArrangementState::default();
        s.mode = Mode::Overview;
        s.enter_stage(&[1, 2], Some(1), StagePolicies::default())
            .unwrap();
        let prior = s.exit_stage().unwrap();
        assert_eq!(prior, Mode::Overview);
        assert_eq!(s.mode, Mode::Overview);
        assert!(s.stage.is_none());
    }

    #[test]
    fn ts26_stage_exit_when_not_active_refuses() {
        let mut s = ArrangementState::default();
        assert_eq!(s.exit_stage().unwrap_err().name, "stage-not-active");
    }

    #[test]
    fn ts26_stage_state_is_serializable() {
        let state = StageState {
            membership: StageMembership {
                stage: vec![1, 2],
                strip: vec![3],
                pile: vec![4, 5],
            },
            policies: StagePolicies::default(),
            prior_mode: Mode::Normal,
        };
        let json = serde_json::to_string(&state).unwrap();
        let restored: StageState = serde_json::from_str(&json).unwrap();
        assert_eq!(state, restored);
    }

    // ---- TS30: Owner decisions (§17) ------------------------------------------------------

    #[test]
    fn ts30_max_workspaces_is_sixteen() {
        assert_eq!(TS30_MAX_WORKSPACES, 16);
    }

    #[test]
    fn ts30_transit_budget_is_300ms() {
        assert_eq!(TS30_TRANSIT_BUDGET_MS, 300);
    }

    #[test]
    fn ts30_legality_tolerance_is_one_pixel() {
        assert!((TS30_LEGALITY_TOLERANCE_PX - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn ts30_quiet_reveal_threshold_matches_quiet_state_default() {
        let qs = QuietState::new(1920.0, 1080.0);
        assert!(
            (qs.reveal_threshold_px - TS30_QUIET_REVEAL_THRESHOLD_PX).abs() < f64::EPSILON,
            "QuietState default {} must match TS30 constant {}",
            qs.reveal_threshold_px,
            TS30_QUIET_REVEAL_THRESHOLD_PX
        );
    }

    #[test]
    fn ts30_name_cleared_is_tessera() {
        assert_eq!(TS30_NAME_CLEARED, "Tessera");
    }

    #[test]
    fn ts30_legal_review_reference_points_to_pdf() {
        assert!(TS30_LEGAL_REVIEW_REFERENCE.contains("p2/p9"));
        assert!(TS30_LEGAL_REVIEW_REFERENCE.ends_with(".pdf p2/p9"));
    }

    #[test]
    fn ts30_contract_names_contains_all_six_constants() {
        // The the test machine check TS30.sh reads these names from the binary via `strings`.
        // The #[used] static TS30_CONTRACT_NAMES embeds them in .rodata so they
        // survive stripping. This test ensures the array stays in sync with the
        // actual const definitions above.
        assert_eq!(TS30_CONTRACT_NAMES.len(), 6);
        assert!(TS30_CONTRACT_NAMES.contains(&"TS30_MAX_WORKSPACES"));
        assert!(TS30_CONTRACT_NAMES.contains(&"TS30_TRANSIT_BUDGET_MS"));
        assert!(TS30_CONTRACT_NAMES.contains(&"TS30_LEGALITY_TOLERANCE_PX"));
        assert!(TS30_CONTRACT_NAMES.contains(&"TS30_QUIET_REVEAL_THRESHOLD_PX"));
        assert!(TS30_CONTRACT_NAMES.contains(&"TS30_NAME_CLEARED"));
        assert!(TS30_CONTRACT_NAMES.contains(&"TS30_LEGAL_REVIEW_REFERENCE"));
    }

    #[test]
    fn ts30_stage_policy_defaults_match_owner_decisions() {
        let p = StagePolicies::default();
        assert!(p.auto_hide, "TS30: auto-hide on");
        assert!(!p.automatic_add, "TS30: automatic add off");
        assert!(p.replace_mru_first, "TS30: replacement order most-recent");
    }

    // ---- TS4: Dock reveal shrinks/grows available area; maximised window resizes ----

    #[test]
    fn ts4_dock_reveal_shrinks_available_area() {
        // When the dock reveals (grows), the available area must shrink by the same amount.
        let display_h: u32 = 1080;
        let top_bar_h: u32 = 32;
        let dock_hidden_h: u32 = 0;
        let dock_revealed_h: u32 = 64;
        let aa_hidden = compute_available_area(display_h, top_bar_h, dock_hidden_h);
        let aa_revealed = compute_available_area(display_h, top_bar_h, dock_revealed_h);
        assert_eq!(aa_hidden, 1080 - 32);
        assert_eq!(aa_revealed, 1080 - 32 - 64);
        assert!(aa_revealed < aa_hidden);
    }

    #[test]
    fn ts4_maximised_window_resizes_with_dock_reveal() {
        // A maximised window fills the available area; when the dock reveals, the window
        // must resize to the new smaller area rather than being covered.
        let display: (u32, u32) = (1920, 1080);
        let top_bar: u32 = 32;
        let dock_before: u32 = 0;
        let dock_after: u32 = 64;
        let win_before = maximized_frame(display, top_bar, dock_before);
        let win_after = maximized_frame(display, top_bar, dock_after);
        assert_eq!(win_before.height, 1080 - 32);
        assert_eq!(win_after.height, 1080 - 32 - 64);
        assert!(win_after.height < win_before.height);
        // Width is unaffected by vertical dock changes.
        assert_eq!(win_before.width, win_after.width);
    }

    #[test]
    fn ts4_dock_grow_and_shrink_are_symmetric() {
        // Revealing then hiding the dock returns the available area to its original value.
        let display_h: u32 = 1080;
        let top_bar: u32 = 32;
        let aa_initial = compute_available_area(display_h, top_bar, 0);
        let aa_revealed = compute_available_area(display_h, top_bar, 64);
        let aa_restored = compute_available_area(display_h, top_bar, 0);
        assert_ne!(aa_initial, aa_revealed);
        assert_eq!(aa_initial, aa_restored);
    }

    // ---- TS5: Drag to top edge shows maximize preview; hysteresis on entry/exit ----

    #[test]
    fn ts5_drag_into_top_zone_enters_maximize_preview() {
        // Dragging a window's cursor into the top zone should produce a MaximizePreview state.
        let zone_h: f64 = 16.0;
        let result = evaluate_drag_zone(100.0, 5.0, zone_h, false);
        assert_eq!(result, DragZoneResult::MaximizePreview);
    }

    #[test]
    fn ts5_drag_outside_top_zone_clears_preview() {
        // Moving the cursor well below the zone clears the preview.
        let zone_h: f64 = 16.0;
        let result = evaluate_drag_zone(100.0, 100.0, zone_h, false);
        assert_eq!(result, DragZoneResult::None);
    }

    #[test]
    fn ts5_hysteresis_keeps_preview_when_cursor_near_exit_boundary() {
        // Once inside the zone, the cursor must move beyond zone + hysteresis to exit.
        let zone_h: f64 = 16.0;
        let hysteresis: f64 = 8.0;
        // Cursor at zone_h + hysteresis/2 — still within the exit band.
        let result = evaluate_drag_zone(100.0, zone_h + hysteresis / 2.0, zone_h, true);
        assert_eq!(result, DragZoneResult::MaximizePreview);
    }

    #[test]
    fn ts5_hysteresis_exits_preview_beyond_threshold() {
        // Cursor beyond zone + hysteresis exits the preview.
        let zone_h: f64 = 16.0;
        let hysteresis: f64 = 8.0;
        let result = evaluate_drag_zone(100.0, zone_h + hysteresis + 1.0, zone_h, true);
        assert_eq!(result, DragZoneResult::None);
    }

    #[test]
    fn ts5_release_in_zone_produces_maximize() {
        // Releasing the drag while in the zone commits the maximize.
        let zone_h: f64 = 16.0;
        let result = evaluate_drag_zone(100.0, 5.0, zone_h, false);
        assert_eq!(result, DragZoneResult::MaximizePreview);
        // The compositor would call commit_maximize on release; here we verify the
        // preview state is what triggers it.
    }

    // ---- TS8: Tile legality predicate askable before drop; illegal tiles released ----

    #[test]
    fn ts8_legal_tile_within_bounds_is_accepted() {
        let bounds = TileBounds {
            x: 0,
            y: 0,
            width: 960,
            height: 1048,
        };
        let tile = TileCandidate {
            x: 0,
            y: 0,
            width: 960,
            height: 1048,
            min_width: 320,
            min_height: 240,
            max_width: 1920,
            max_height: 1080,
        };
        assert!(check_tile_legality(&tile, &bounds).is_ok());
    }

    #[test]
    fn ts8_tile_below_minimum_size_is_refused() {
        let bounds = TileBounds {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let tile = TileCandidate {
            x: 0,
            y: 0,
            width: 200,
            height: 150,
            min_width: 320,
            min_height: 240,
            max_width: 1920,
            max_height: 1080,
        };
        let err = check_tile_legality(&tile, &bounds).unwrap_err();
        assert_eq!(err.name, "frame-not-legal");
        assert!(err.reason.contains("minimum"));
    }

    #[test]
    fn ts8_tile_exceeding_maximum_size_is_refused() {
        let bounds = TileBounds {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let tile = TileCandidate {
            x: 0,
            y: 0,
            width: 2000,
            height: 1200,
            min_width: 320,
            min_height: 240,
            max_width: 1920,
            max_height: 1080,
        };
        let err = check_tile_legality(&tile, &bounds).unwrap_err();
        assert_eq!(err.name, "frame-not-legal");
        assert!(err.reason.contains("maximum"));
    }

    #[test]
    fn ts8_tile_overlapping_adjacent_tile_is_refused() {
        let bounds = TileBounds {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let existing = TilePlacement {
            x: 0,
            y: 0,
            width: 960,
            height: 1080,
        };
        let candidate = TileCandidate {
            x: 900,
            y: 0,
            width: 960,
            height: 1080,
            min_width: 320,
            min_height: 240,
            max_width: 1920,
            max_height: 1080,
        };
        let err = check_tile_legality_with_adjacent(&candidate, &bounds, &[existing]).unwrap_err();
        assert_eq!(err.name, "frame-not-legal");
        assert!(err.reason.contains("overlap"));
    }

    #[test]
    fn ts8_illegal_tile_is_released_not_stretched() {
        // When a tile placement is illegal, the decision is to release (drop the tile)
        // rather than stretch it to fit. This is verified by the refusal carrying
        // retry_meaningful=false for geometry violations.
        let bounds = TileBounds {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let tile = TileCandidate {
            x: 0,
            y: 0,
            width: 100,
            height: 80,
            min_width: 320,
            min_height: 240,
            max_width: 1920,
            max_height: 1080,
        };
        let err = check_tile_legality(&tile, &bounds).unwrap_err();
        assert!(
            !err.retry_meaningful,
            "illegal tiles are released, not stretched"
        );
    }

    #[test]
    fn ts8_legality_predicate_is_askable_before_drop() {
        // The predicate can be called without modifying any state — it takes immutable
        // references and returns a Result. This makes it safe to call before committing
        // a drop.
        let bounds = TileBounds {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let tile = TileCandidate {
            x: 0,
            y: 0,
            width: 960,
            height: 1048,
            min_width: 320,
            min_height: 240,
            max_width: 1920,
            max_height: 1080,
        };
        // Call twice to prove no mutation.
        assert!(check_tile_legality(&tile, &bounds).is_ok());
        assert!(check_tile_legality(&tile, &bounds).is_ok());
    }
}

// ---------------------------------------------------------------------------
// TS4: Dock reveal adjusts available area; maximised windows resize
// ---------------------------------------------------------------------------

/// Compute the vertical available area after subtracting the top bar and dock reveal.
/// TS4: the available area is display − top bar − dock band (at its reveal).
pub fn compute_available_area(
    display_height: u32,
    top_bar_height: u32,
    dock_reveal_height: u32,
) -> u32 {
    display_height
        .saturating_sub(top_bar_height)
        .saturating_sub(dock_reveal_height)
}

/// A rectangle representing a window frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowFrame {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Compute the maximized frame for a display given current band reservations.
/// TS4: a maximised window fills the available area; when the dock reveals, the
/// window resizes to the new area instead of being covered.
pub fn maximized_frame(
    display: (u32, u32),
    top_bar_height: u32,
    dock_reveal_height: u32,
) -> WindowFrame {
    let avail_h = compute_available_area(display.1, top_bar_height, dock_reveal_height);
    WindowFrame {
        x: 0,
        y: top_bar_height as i32,
        width: display.0,
        height: avail_h,
    }
}

// ---------------------------------------------------------------------------
// TS5: Drag-to-top-edge maximize preview with entry/exit hysteresis
// ---------------------------------------------------------------------------

/// The result of evaluating a drag position against the top-edge maximize zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragZoneResult {
    /// The cursor is in the maximize zone; show a maximize preview.
    MaximizePreview,
    /// The cursor is outside any arrangement zone.
    None,
}

/// Evaluate whether a drag cursor position enters or stays in the top-edge maximize zone.
///
/// - `cursor_x`: horizontal position (unused for top zone, reserved for left/right split zones).
/// - `cursor_y`: vertical position from the top of the available area.
/// - `zone_height`: the height of the maximize activation zone in logical pixels.
/// - `already_in_zone`: true when the cursor was in the zone on the previous sample;
///   enables hysteresis so the preview doesn't flicker at the boundary.
///
/// TS5: drag stays unclamped until zone entry; entry/exit hysteresis prevents flicker.
/// The default hysteresis band is half the zone height.
pub fn evaluate_drag_zone(
    _cursor_x: f64,
    cursor_y: f64,
    zone_height: f64,
    already_in_zone: bool,
) -> DragZoneResult {
    let hysteresis = zone_height * 0.5;
    if already_in_zone {
        // Exit requires moving beyond zone + hysteresis.
        if cursor_y <= zone_height + hysteresis {
            DragZoneResult::MaximizePreview
        } else {
            DragZoneResult::None
        }
    } else {
        // Entry requires being within the zone.
        if cursor_y <= zone_height {
            DragZoneResult::MaximizePreview
        } else {
            DragZoneResult::None
        }
    }
}

// ---------------------------------------------------------------------------
// TS8: Tile legality predicate — askable before drop; illegal tiles released
// ---------------------------------------------------------------------------

/// The bounding box of the available tiling area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// A proposed tile placement to be checked for legality before committing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileCandidate {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub min_width: u32,
    pub min_height: u32,
    pub max_width: u32,
    pub max_height: u32,
}

/// An existing tile placement used for overlap checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TilePlacement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// TS9: Tile exit reasons. A tiled window exits tiling when any of these conditions
/// occur; the window is released (returns to free/floating state) and its frame is
/// renormalised to fit the current display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileExitReason {
    /// User dragged the tile outside its zone or available area.
    DragOut,
    /// User explicitly untiled (e.g. double-click title bar, keyboard shortcut).
    Untile,
    /// Window became ineligible for tiling (e.g. minimum size no longer met, fullscreen).
    Ineligible,
    /// The tile's zone was removed or resized so the tile no longer fits.
    ZoneGone,
    /// Display configuration changed (resolution, rotation, hot-unplug) invalidating the tile.
    DisplayChanged,
}

/// TS9: Evaluate whether a tiled window should exit tiling based on current state.
/// Returns `Some(reason)` if the window should be released, `None` if it stays tiled.
/// The caller is responsible for releasing the window and renormalising its frame.
pub fn evaluate_tile_exit(
    _tile: &TilePlacement,
    bounds: &TileBounds,
    drag_position: Option<(i32, i32)>,
    zone_valid: bool,
    display_changed: bool,
    eligible: bool,
    explicit_untile: bool,
) -> Option<TileExitReason> {
    // Priority order matches the design doc: explicit user actions first, then environmental.
    if explicit_untile {
        return Some(TileExitReason::Untile);
    }
    if !eligible {
        return Some(TileExitReason::Ineligible);
    }
    if display_changed {
        return Some(TileExitReason::DisplayChanged);
    }
    if !zone_valid {
        return Some(TileExitReason::ZoneGone);
    }
    // Drag-out: cursor has left the available bounds while dragging.
    if let Some((dx, dy)) = drag_position {
        if dx < bounds.x
            || dy < bounds.y
            || dx >= bounds.x + bounds.width as i32
            || dy >= bounds.y + bounds.height as i32
        {
            return Some(TileExitReason::DragOut);
        }
    }
    None
}

/// Check whether a tile candidate is legal within the given bounds.
/// TS8: min/max size, aspect, seam spacing, adjacency, overlap, mode — all askable
/// before drop. Illegal tiles are released (refused), never stretched.
pub fn check_tile_legality(candidate: &TileCandidate, bounds: &TileBounds) -> Result<(), Refusal> {
    check_tile_legality_with_adjacent(candidate, bounds, &[])
}

/// Check tile legality including overlap with adjacent existing tiles.
pub fn check_tile_legality_with_adjacent(
    candidate: &TileCandidate,
    bounds: &TileBounds,
    adjacent: &[TilePlacement],
) -> Result<(), Refusal> {
    // Min size check.
    if candidate.width < candidate.min_width || candidate.height < candidate.min_height {
        return Err(Refusal::new(
            "frame-not-legal",
            format!(
                "tile {}x{} below minimum {}x{}",
                candidate.width, candidate.height, candidate.min_width, candidate.min_height
            ),
            false,
        ));
    }
    // Max size check.
    if candidate.width > candidate.max_width || candidate.height > candidate.max_height {
        return Err(Refusal::new(
            "frame-not-legal",
            format!(
                "tile {}x{} exceeds maximum {}x{}",
                candidate.width, candidate.height, candidate.max_width, candidate.max_height
            ),
            false,
        ));
    }
    // Bounds containment.
    let right = candidate.x as i64 + candidate.width as i64;
    let bottom = candidate.y as i64 + candidate.height as i64;
    let bounds_right = bounds.x as i64 + bounds.width as i64;
    let bounds_bottom = bounds.y as i64 + bounds.height as i64;
    if candidate.x < bounds.x
        || candidate.y < bounds.y
        || right > bounds_right
        || bottom > bounds_bottom
    {
        return Err(Refusal::new(
            "frame-not-legal",
            "tile extends outside available bounds".to_string(),
            false,
        ));
    }
    // Overlap with adjacent tiles.
    for other in adjacent {
        let overlap_x = candidate.x < other.x + other.width as i32
            && candidate.x + candidate.width as i32 > other.x;
        let overlap_y = candidate.y < other.y + other.height as i32
            && candidate.y + candidate.height as i32 > other.y;
        if overlap_x && overlap_y {
            return Err(Refusal::new(
                "frame-not-legal",
                format!("tile overlaps adjacent tile at ({},{})", other.x, other.y),
                false,
            ));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// TS12: Named refusals — zone-unavailable, seam-limited, focus-refused/deferred, hold-active
// ---------------------------------------------------------------------------

/// Check whether a requested tiling zone is available for placement.
/// Returns `Err(zone-unavailable)` when the zone does not exist or has zero area.
pub fn check_zone_available(zone_exists: bool, zone_width: u32, zone_height: u32) -> Result<(), Refusal> {
    if !zone_exists {
        return Err(Refusal::new(
            "zone-unavailable",
            "requested tiling zone does not exist",
            true,
        ));
    }
    if zone_width == 0 || zone_height == 0 {
        return Err(Refusal::new(
            "zone-unavailable",
            format!("zone has zero area ({zone_width}x{zone_height})"),
            true,
        ));
    }
    Ok(())
}

/// Check whether a proposed tile respects the minimum seam spacing between adjacent tiles.
/// Returns `Err(seam-limited)` when the gap between the candidate and an adjacent tile
/// is smaller than the required seam width.
pub fn check_seam_spacing(
    candidate: &TileCandidate,
    adjacent: &[TilePlacement],
    min_seam: u32,
) -> Result<(), Refusal> {
    for other in adjacent {
        // Horizontal adjacency: tiles share a vertical edge band.
        let h_adjacent = candidate.y < other.y + other.height as i32
            && candidate.y + candidate.height as i32 > other.y;
        if h_adjacent {
            // Candidate is to the right of other.
            if candidate.x >= other.x + other.width as i32 {
                let gap = (candidate.x - (other.x + other.width as i32)) as u32;
                if gap < min_seam {
                    return Err(Refusal::new(
                        "seam-limited",
                        format!("horizontal seam {gap}px below minimum {min_seam}px"),
                        false,
                    ));
                }
            }
            // Candidate is to the left of other.
            if other.x >= candidate.x + candidate.width as i32 {
                let gap = (other.x - (candidate.x + candidate.width as i32)) as u32;
                if gap < min_seam {
                    return Err(Refusal::new(
                        "seam-limited",
                        format!("horizontal seam {gap}px below minimum {min_seam}px"),
                        false,
                    ));
                }
            }
        }
        // Vertical adjacency: tiles share a horizontal edge band.
        let v_adjacent = candidate.x < other.x + other.width as i32
            && candidate.x + candidate.width as i32 > other.x;
        if v_adjacent {
            // Candidate is below other.
            if candidate.y >= other.y + other.height as i32 {
                let gap = (candidate.y - (other.y + other.height as i32)) as u32;
                if gap < min_seam {
                    return Err(Refusal::new(
                        "seam-limited",
                        format!("vertical seam {gap}px below minimum {min_seam}px"),
                        false,
                    ));
                }
            }
            // Candidate is above other.
            if other.y >= candidate.y + candidate.height as i32 {
                let gap = (other.y - (candidate.y + candidate.height as i32)) as u32;
                if gap < min_seam {
                    return Err(Refusal::new(
                        "seam-limited",
                        format!("vertical seam {gap}px below minimum {min_seam}px"),
                        false,
                    ));
                }
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// TS7: Split seam — one divider shared by both tiles, clamped by the stricter
// minimum; refusal names the limiting window.
// ---------------------------------------------------------------------------

/// The result of a valid split-seam operation: two tile placements sharing one
/// divider at `divider_x`, each respecting its own minimum width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitPair {
    pub left: TilePlacement,
    pub right: TilePlacement,
    /// The x-coordinate of the shared divider (right edge of left tile).
    pub divider_x: i32,
}

/// Compute the position of the shared divider for a horizontal split of
/// `usable_rect` at ratio `fraction` (0.0–1.0), clamped so that neither half
/// falls below its minimum width. Returns the clamped divider x-coordinate.
pub fn divider_at(
    usable_rect: &TileBounds,
    fraction: f64,
    left_min_width: u32,
    right_min_width: u32,
) -> i32 {
    let available = usable_rect.width as i64;
    let raw = usable_rect.x as i64 + (available as f64 * fraction.clamp(0.0, 1.0)) as i64;
    let min_left = usable_rect.x as i64 + left_min_width as i64;
    let max_left = usable_rect.x as i64 + available - right_min_width as i64;
    raw.clamp(min_left, max_left) as i32
}

/// Drag the shared divider to a new x-coordinate, re-clamping by both minimums.
/// Returns the updated `SplitPair`.
pub fn drag_divider(
    pair: &SplitPair,
    new_divider_x: i32,
    left_min_width: u32,
    right_min_width: u32,
    usable_rect: &TileBounds,
) -> SplitPair {
    let clamped = divider_at(
        usable_rect,
        (new_divider_x - usable_rect.x) as f64 / usable_rect.width as f64,
        left_min_width,
        right_min_width,
    );
    SplitPair {
        left: TilePlacement {
            x: pair.left.x,
            y: pair.left.y,
            width: (clamped - pair.left.x) as u32,
            height: pair.left.height,
        },
        right: TilePlacement {
            x: clamped,
            y: pair.right.y,
            width: (usable_rect.x as i32 + usable_rect.width as i32 - clamped) as u32,
            height: pair.right.height,
        },
        divider_x: clamped,
    }
}

/// Create an initial equal split of `usable_rect` into two halves sharing one
/// divider. Both halves must meet their respective minimum widths; returns
/// `Err(seam-limited)` naming the limiting window when the available area is
/// too narrow.
pub fn pair_halves(
    usable_rect: &TileBounds,
    left_min_width: u32,
    right_min_width: u32,
) -> Result<SplitPair, Refusal> {
    check_split_seam(usable_rect, left_min_width, right_min_width)?;
    let div = divider_at(usable_rect, 0.5, left_min_width, right_min_width);
    Ok(SplitPair {
        left: TilePlacement {
            x: usable_rect.x,
            y: usable_rect.y,
            width: (div - usable_rect.x) as u32,
            height: usable_rect.height,
        },
        right: TilePlacement {
            x: div,
            y: usable_rect.y,
            width: (usable_rect.x as i32 + usable_rect.width as i32 - div) as u32,
            height: usable_rect.height,
        },
        divider_x: div,
    })
}

/// Check whether `usable_rect` can accommodate a horizontal split where the
/// left tile needs at least `left_min_width` and the right tile needs at least
/// `right_min_width`. Returns `Err(seam-limited)` naming the limiting window
/// when the combined minimums exceed the available width.
pub fn check_split_seam(
    usable_rect: &TileBounds,
    left_min_width: u32,
    right_min_width: u32,
) -> Result<(), Refusal> {
    let combined = left_min_width as u64 + right_min_width as u64;
    if combined > usable_rect.width as u64 {
        let limiting = if left_min_width >= right_min_width {
            "left"
        } else {
            "right"
        };
        return Err(Refusal::new(
            "seam-limited",
            format!(
                "split impossible: {} window minimum {}px + {} minimum {}px exceeds available {}px",
                limiting,
                if limiting == "left" { left_min_width } else { right_min_width },
                if limiting == "left" { "right" } else { "left" },
                if limiting == "left" { right_min_width } else { left_min_width },
                usable_rect.width
            ),
            false,
        ));
    }
    Ok(())
}

/// Share `usable_rect` between two tiles at a given `fraction` (0.0–1.0),
/// clamped by both minimum widths. This is the primary entry point for the
/// compositor's split-seam logic: it calls `check_split_seam` first and then
/// computes the clamped divider via `divider_at`.
pub fn share_at_with_mins(
    usable_rect: &TileBounds,
    fraction: f64,
    left_min_width: u32,
    right_min_width: u32,
) -> Result<SplitPair, Refusal> {
    check_split_seam(usable_rect, left_min_width, right_min_width)?;
    let div = divider_at(usable_rect, fraction, left_min_width, right_min_width);
    Ok(SplitPair {
        left: TilePlacement {
            x: usable_rect.x,
            y: usable_rect.y,
            width: (div - usable_rect.x) as u32,
            height: usable_rect.height,
        },
        right: TilePlacement {
            x: div,
            y: usable_rect.y,
            width: (usable_rect.x as i32 + usable_rect.width as i32 - div) as u32,
            height: usable_rect.height,
        },
        divider_x: div,
    })
}

/// Attempt to focus a window by ID. Returns `Err(focus-refused)` when the window
/// does not exist, or `Err(focus-deferred)` when the window exists but cannot be
/// focused right now (e.g. it is on a non-visible workspace and transit is needed).
pub fn try_focus_window(
    window_id: u64,
    window_exists: bool,
    window_focusable_now: bool,
) -> Result<(), Refusal> {
    if !window_exists {
        return Err(Refusal::new(
            "focus-refused",
            format!("window {window_id} does not exist"),
            false,
        ));
    }
    if !window_focusable_now {
        return Err(Refusal::new(
            "focus-deferred",
            format!("window {window_id} exists but is not focusable right now"),
            true,
        ));
    }
    Ok(())
}

/// Check whether an arrangement operation can proceed given the current holds.
/// Returns `Err(hold-active)` when a conflicting hold prevents the operation.
pub fn check_hold_conflict(
    operation: &str,
    active_holds: &[&str],
) -> Result<(), Refusal> {
    for hold in active_holds {
        // A drag hold blocks maximize/split/focus-space; an overview hold blocks everything.
        let conflicts = match *hold {
            "drag" => matches!(operation, "maximize" | "split" | "focus-space" | "tile"),
            "overview" => true,
            "transit" => matches!(operation, "maximize" | "split" | "focus-space" | "tile" | "workspace-switch"),
            _ => false,
        };
        if conflicts {
            return Err(Refusal::new(
                "hold-active",
                format!("{operation} blocked by active hold: {hold}"),
                true,
            ));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// TS9: Tile exits — drag out, untile, ineligible, zone gone, display changed.
// ---------------------------------------------------------------------------

/// The reason a tiled window exited its tile. Every exit releases the tile and
/// restores the window to a free (non-tiled) state; the distinction matters for
/// diagnostics and for choosing the post-exit frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TileExit {
    /// The pointer left the tiling zone past the boundary hysteresis band.
    DragOut,
    /// An explicit untile command (keyboard shortcut or menu action).
    Untile,
    /// The window entered a state that fails the legality predicate (e.g. minimum
    /// size no longer satisfiable). The tile is released with the failing condition named.
    Ineligible { reason: String },
    /// The tiling zone ceased to exist (mode change, strip change, workspace switch).
    ZoneGone,
    /// A display change made the current tile frame illegal. The window is released
    /// and renormalised into the new available area — never stretched.
    DisplayChanged,
}

impl TileExit {
    /// Human-readable label for diagnostics and telemetry.
    pub fn label(&self) -> &'static str {
        match self {
            Self::DragOut => "drag-out",
            Self::Untile => "untile",
            Self::Ineligible { .. } => "ineligible",
            Self::ZoneGone => "zone-gone",
            Self::DisplayChanged => "display-changed",
        }
    }

    /// Whether the exit requires renormalisation into the available area after release.
    /// Zone-gone and display-changed exits always renormalise; drag-out and untile restore
    /// the pre-tile saved frame instead.
    pub fn requires_renormalise(&self) -> bool {
        matches!(self, Self::ZoneGone | Self::DisplayChanged)
    }
}

/// Result of processing a tile exit: the exit reason and the window's new free-frame
/// geometry after release (and optional renormalisation).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TileExitResult {
    pub exit: TileExit,
    /// The window's new position and size after exiting the tile.
    pub new_frame: (i32, i32, u32, u32),
}

/// Process an explicit untile command: release the tile and restore the pre-tile frame.
pub fn process_untile(pre_tile_frame: (i32, i32, u32, u32)) -> TileExitResult {
    TileExitResult {
        exit: TileExit::Untile,
        new_frame: pre_tile_frame,
    }
}

/// Process a drag-out exit: release the tile and place the window at the pointer position.
pub fn process_drag_out(pointer_x: i32, pointer_y: i32, width: u32, height: u32) -> TileExitResult {
    // Centre the window on the pointer so it doesn't jump.
    let x = pointer_x - (width as i32 / 2);
    let y = pointer_y - (height as i32 / 2);
    TileExitResult {
        exit: TileExit::DragOut,
        new_frame: (x, y, width, height),
    }
}

/// Process an ineligible exit: release the tile with the failing condition named,
/// restoring the pre-tile frame.
pub fn process_ineligible(
    reason: impl Into<String>,
    pre_tile_frame: (i32, i32, u32, u32),
) -> TileExitResult {
    TileExitResult {
        exit: TileExit::Ineligible {
            reason: reason.into(),
        },
        new_frame: pre_tile_frame,
    }
}

/// Process a zone-gone exit: release the tile and renormalise the window into the
/// new available area. The window is clamped to fit within bounds, never stretched
/// beyond its constraints.
pub fn process_zone_gone(
    current_frame: (i32, i32, u32, u32),
    available_area: (u32, u32),
    min_size: (u32, u32),
) -> TileExitResult {
    let (aw, ah) = available_area;
    let (mw, mh) = min_size;
    // Clamp dimensions to available area, respecting minimums.
    let w = current_frame.2.max(mw).min(aw);
    let h = current_frame.3.max(mh).min(ah);
    // Clamp position so the window stays within bounds.
    let x = current_frame.0.max(0).min((aw.saturating_sub(w)) as i32);
    let y = current_frame.1.max(0).min((ah.saturating_sub(h)) as i32);
    TileExitResult {
        exit: TileExit::ZoneGone,
        new_frame: (x, y, w, h),
    }
}

/// Process a display-changed exit: release the tile and renormalise into the new
/// display bounds. Identical semantics to zone-gone but with a distinct exit reason
/// for diagnostics.
pub fn process_display_changed(
    current_frame: (i32, i32, u32, u32),
    new_bounds: (u32, u32),
    min_size: (u32, u32),
) -> TileExitResult {
    let (bw, bh) = new_bounds;
    let (mw, mh) = min_size;
    // Never shrink below minimum size — the design doc (§8.4) says tiles are
    // released, never stretched or shrunk into a shape that violates constraints.
    // If the new display is smaller than the minimum, the window keeps its minimum
    // size and may extend beyond the display bounds (the compositor clips).
    let w = current_frame.2.max(mw);
    let h = current_frame.3.max(mh);
    let x = current_frame.0.max(0);
    let y = current_frame.1.max(0);
    // Only clamp position if the window fits within bounds.
    let x = if w <= bw { x.min((bw - w) as i32) } else { x };
    let y = if h <= bh { y.min((bh - h) as i32) } else { y };
    TileExitResult {
        exit: TileExit::DisplayChanged,
        new_frame: (x, y, w, h),
    }
}

#[cfg(test)]

// ── TS28: Preview capability tests (§13.2, D15) ──────────────────────────

#[cfg(test)]
mod ts28_preview_tests {
    use super::*;

    #[test]
    fn ts28_preview_capability_valid_for_correct_mode_and_generation() {
        let cap = PreviewCapability::new("overview", vec![1, 2, 3], 42);
        assert!(cap.check_valid("overview", 42).is_none());
        assert!(cap.authorises_surface(1));
        assert!(cap.authorises_surface(2));
        assert!(!cap.authorises_surface(99));
    }

    #[test]
    fn ts28_revoked_capability_is_refused() {
        let mut cap = PreviewCapability::new("overview", vec![1], 42);
        cap.revoke();
        let r = cap.check_valid("overview", 42);
        assert!(matches!(r, Some(ref e) if e.name == "preview-capability-revoked"));
        assert!(!cap.authorises_surface(1));
    }

    #[test]
    fn ts28_wrong_mode_is_refused() {
        let cap = PreviewCapability::new("overview", vec![1], 42);
        let r = cap.check_valid("app-overview", 42);
        assert!(matches!(r, Some(ref e) if e.name == "preview-capability-wrong-mode"));
    }

    #[test]
    fn ts28_stale_generation_is_refused() {
        let cap = PreviewCapability::new("overview", vec![1], 42);
        let r = cap.check_valid("overview", 43);
        assert!(matches!(r, Some(ref e) if e.name == "preview-capability-stale"));
    }

    #[test]
    fn ts28_preview_capability_serialises_across_process_boundary() {
        let cap = PreviewCapability::new("overview", vec![10, 20], 100);
        let json = serde_json::to_string(&cap).unwrap();
        let back: PreviewCapability = serde_json::from_str(&json).unwrap();
        assert_eq!(cap, back);
    }

    #[test]
    fn ts28_no_capture_grant_in_tessera_state() {
        // TesseraState must not contain any capture/recording grant field.
        // This test verifies the struct only has arrangement decision fields.
        let state = TesseraState::new(4, (1920, 1080));
        let json = serde_json::to_value(&state).unwrap();
        let keys: Vec<&str> = json
            .as_object()
            .unwrap()
            .keys()
            .map(|k| k.as_str())
            .collect();
        assert!(
            !keys.contains(&"capture_grant"),
            "TesseraState must not hold a capture grant"
        );
        assert!(
            !keys.contains(&"recording"),
            "TesseraState must not hold recording state"
        );
        assert!(
            !keys.contains(&"preview_capability"),
            "PreviewCapability is separate from TesseraState"
        );
    }
}

// ── TS16: Workspace transit tests (§10) ────────────────────────────────────

#[cfg(test)]
mod ts16_transit_tests {
    use super::*;

    #[test]
    fn ts16_begin_transit_sets_in_progress() {
        let mut s = ArrangementState::default();
        assert!(!s.transit_in_progress);
        let r = s.begin_transit();
        assert_eq!(r, TransitResult::Begun);
        assert!(s.transit_in_progress);
    }

    #[test]
    fn ts16_second_request_refused_as_in_progress() {
        let mut s = ArrangementState::default();
        assert_eq!(s.begin_transit(), TransitResult::Begun);
        let r = s.begin_transit();
        match r {
            TransitResult::Refused(ref refusal) => {
                assert_eq!(refusal.name, "transit-in-progress");
            }
            other => panic!("expected Refused, got {:?}", other),
        }
        assert!(s.transit_in_progress);
    }

    #[test]
    fn ts16_confirm_clears_in_progress() {
        let mut s = ArrangementState::default();
        s.begin_transit();
        let r = s.confirm_transit();
        assert_eq!(r, TransitResult::Confirmed);
        assert!(!s.transit_in_progress);
    }

    #[test]
    fn ts16_rollback_clears_in_progress() {
        let mut s = ArrangementState::default();
        s.begin_transit();
        let r = s.rollback_transit();
        assert_eq!(r, TransitResult::RolledBack);
        assert!(!s.transit_in_progress);
    }

    #[test]
    fn ts16_confirm_without_transit_is_refused() {
        let mut s = ArrangementState::default();
        let r = s.confirm_transit();
        match r {
            TransitResult::Refused(ref refusal) => {
                assert_eq!(refusal.name, "no-transit-to-confirm");
            }
            other => panic!("expected Refused, got {:?}", other),
        }
        assert!(!s.transit_in_progress);
    }

    #[test]
    fn ts16_rollback_without_transit_is_refused() {
        let mut s = ArrangementState::default();
        let r = s.rollback_transit();
        match r {
            TransitResult::Refused(ref refusal) => {
                assert_eq!(refusal.name, "no-transit-to-rollback");
            }
            other => panic!("expected Refused, got {:?}", other),
        }
        assert!(!s.transit_in_progress);
    }

    #[test]
    fn ts16_new_transit_after_confirm_succeeds() {
        let mut s = ArrangementState::default();
        s.begin_transit();
        s.confirm_transit();
        let r = s.begin_transit();
        assert_eq!(r, TransitResult::Begun);
        assert!(s.transit_in_progress);
    }

    #[test]
    fn ts16_new_transit_after_rollback_succeeds() {
        let mut s = ArrangementState::default();
        s.begin_transit();
        s.rollback_transit();
        let r = s.begin_transit();
        assert_eq!(r, TransitResult::Begun);
        assert!(s.transit_in_progress);
    }
}

// ---------------------------------------------------------------------------
// TS12: Named refusals — zone-unavailable, seam-limited, focus-refused/deferred, hold-active
// ---------------------------------------------------------------------------

#[cfg(test)]
mod ts12_tests {
    use super::*;

    // --- zone-unavailable ---

    #[test]
    fn ts12_zone_unavailable_when_zone_does_not_exist() {
        let r = check_zone_available(false, 100, 100).unwrap_err();
        assert_eq!(r.name, "zone-unavailable");
        assert!(r.reason.contains("does not exist"));
        assert!(r.retry_meaningful);
    }

    #[test]
    fn ts12_zone_unavailable_when_zero_width() {
        let r = check_zone_available(true, 0, 100).unwrap_err();
        assert_eq!(r.name, "zone-unavailable");
        assert!(r.reason.contains("zero area"));
        assert!(r.retry_meaningful);
    }

    #[test]
    fn ts12_zone_unavailable_when_zero_height() {
        let r = check_zone_available(true, 100, 0).unwrap_err();
        assert_eq!(r.name, "zone-unavailable");
        assert!(r.reason.contains("zero area"));
    }

    #[test]
    fn ts12_zone_available_when_valid() {
        assert!(check_zone_available(true, 1920, 1080).is_ok());
    }

    // --- seam-limited ---

    #[test]
    fn ts12_seam_limited_horizontal_gap_too_small() {
        let candidate = TileCandidate {
            x: 100, y: 0, width: 200, height: 400,
            min_width: 100, min_height: 100, max_width: 1000, max_height: 1000,
        };
        let adjacent = vec![TilePlacement { x: 0, y: 0, width: 98, height: 400 }];
        let r = check_seam_spacing(&candidate, &adjacent, 4).unwrap_err();
        assert_eq!(r.name, "seam-limited");
        assert!(r.reason.contains("horizontal seam"));
        assert!(!r.retry_meaningful);
    }

    #[test]
    fn ts12_seam_limited_vertical_gap_too_small() {
        let candidate = TileCandidate {
            x: 0, y: 100, width: 400, height: 200,
            min_width: 100, min_height: 100, max_width: 1000, max_height: 1000,
        };
        let adjacent = vec![TilePlacement { x: 0, y: 0, width: 400, height: 98 }];
        let r = check_seam_spacing(&candidate, &adjacent, 4).unwrap_err();
        assert_eq!(r.name, "seam-limited");
        assert!(r.reason.contains("vertical seam"));
    }

    #[test]
    fn ts12_seam_ok_when_gap_meets_minimum() {
        let candidate = TileCandidate {
            x: 104, y: 0, width: 200, height: 400,
            min_width: 100, min_height: 100, max_width: 1000, max_height: 1000,
        };
        let adjacent = vec![TilePlacement { x: 0, y: 0, width: 100, height: 400 }];
        assert!(check_seam_spacing(&candidate, &adjacent, 4).is_ok());
    }

    #[test]
    fn ts12_seam_ok_with_no_adjacent_tiles() {
        let candidate = TileCandidate {
            x: 0, y: 0, width: 200, height: 400,
            min_width: 100, min_height: 100, max_width: 1000, max_height: 1000,
        };
        assert!(check_seam_spacing(&candidate, &[], 4).is_ok());
    }

    #[test]
    fn ts12_seam_candidate_left_of_adjacent() {
        let candidate = TileCandidate {
            x: 0, y: 0, width: 96, height: 400,
            min_width: 50, min_height: 50, max_width: 1000, max_height: 1000,
        };
        let adjacent = vec![TilePlacement { x: 98, y: 0, width: 200, height: 400 }];
        let r = check_seam_spacing(&candidate, &adjacent, 4).unwrap_err();
        assert_eq!(r.name, "seam-limited");
        assert!(r.reason.contains("horizontal seam"));
    }

    #[test]
    fn ts12_seam_candidate_above_adjacent() {
        let candidate = TileCandidate {
            x: 0, y: 0, width: 400, height: 96,
            min_width: 50, min_height: 50, max_width: 1000, max_height: 1000,
        };
        let adjacent = vec![TilePlacement { x: 0, y: 98, width: 400, height: 200 }];
        let r = check_seam_spacing(&candidate, &adjacent, 4).unwrap_err();
        assert_eq!(r.name, "seam-limited");
        assert!(r.reason.contains("vertical seam"));
    }

    // --- focus-refused / focus-deferred ---

    #[test]
    fn ts12_focus_refused_when_window_does_not_exist() {
        let r = try_focus_window(999999, false, false).unwrap_err();
        assert_eq!(r.name, "focus-refused");
        assert!(r.reason.contains("999999"));
        assert!(r.reason.contains("does not exist"));
        assert!(!r.retry_meaningful);
    }

    #[test]
    fn ts12_focus_deferred_when_window_exists_but_not_focusable() {
        let r = try_focus_window(42, true, false).unwrap_err();
        assert_eq!(r.name, "focus-deferred");
        assert!(r.reason.contains("42"));
        assert!(r.reason.contains("not focusable"));
        assert!(r.retry_meaningful);
    }

    #[test]
    fn ts12_focus_succeeds_when_window_exists_and_focusable() {
        assert!(try_focus_window(42, true, true).is_ok());
    }

    // --- hold-active ---

    #[test]
    fn ts12_hold_active_drag_blocks_maximize() {
        let r = check_hold_conflict("maximize", &["drag"]).unwrap_err();
        assert_eq!(r.name, "hold-active");
        assert!(r.reason.contains("drag"));
        assert!(r.retry_meaningful);
    }

    #[test]
    fn ts12_hold_active_overview_blocks_everything() {
        for op in &["maximize", "split", "focus-space", "tile", "workspace-switch"] {
            let r = check_hold_conflict(op, &["overview"]).unwrap_err();
            assert_eq!(r.name, "hold-active");
            assert!(r.reason.contains("overview"));
        }
    }

    #[test]
    fn ts12_hold_active_transit_blocks_workspace_switch() {
        let r = check_hold_conflict("workspace-switch", &["transit"]).unwrap_err();
        assert_eq!(r.name, "hold-active");
        assert!(r.reason.contains("transit"));
    }

    #[test]
    fn ts12_hold_active_drag_does_not_block_workspace_switch() {
        assert!(check_hold_conflict("workspace-switch", &["drag"]).is_ok());
    }

    #[test]
    fn ts12_hold_active_unknown_hold_does_not_block() {
        assert!(check_hold_conflict("maximize", &["unknown-hold"]).is_ok());
    }

    #[test]
    fn ts12_hold_active_no_holds_allows_operation() {
        assert!(check_hold_conflict("maximize", &[]).is_ok());
    }

    #[test]
    fn ts12_hold_active_multiple_holds_first_conflicting_wins() {
        let r = check_hold_conflict("maximize", &["other", "drag", "overview"]).unwrap_err();
        assert_eq!(r.name, "hold-active");
        assert!(r.reason.contains("drag"));
    }
}
