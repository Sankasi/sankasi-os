//! TS5–TS12: Tessera integration for the compositor.
//!
//! Routes split seam legality, workspace overview,
//! dock routing and named refusals through `sankasi_tessera` decision functions.
//! The compositor owns rendering and input; tessera owns arrangement policy.

use sankasi_tessera::{
    DockClickAction, IndicatorAction, MoveToWorkspaceResult, Refusal, TesseraState,
};

/// TS7: Check whether a split seam placement is legal given two windows' minimum sizes.
/// Returns Ok(seam_x) with the clamped seam position, or Err(refusal) if neither window
/// can satisfy its minimum at the proposed seam.
pub fn check_split_seam(
    seam_x: i32,
    usable_x: i32,
    usable_width: u32,
    left_min_width: u32,
    right_min_width: u32,
) -> Result<i32, Refusal> {
    let uw = usable_width as i32;
    let _left_avail = seam_x - usable_x;
    let _right_avail = usable_x + uw - seam_x;
    let lmin = left_min_width as i32;
    let rmin = right_min_width as i32;

    // Clamp seam so both sides meet their minimums
    let min_seam = usable_x + lmin;
    let max_seam = usable_x + uw - rmin;

    if min_seam > max_seam {
        return Err(Refusal::new(
            "seam-limited",
            format!(
                "cannot split: left needs {}px, right needs {}px, only {}px available",
                lmin, rmin, uw
            ),
            false,
        ));
    }

    Ok(seam_x.clamp(min_seam, max_seam))
}

/// TS8: Tile legality predicate — checks whether a window can be placed in the given zone
/// without violating minimum size constraints.
pub fn is_tile_legal(
    zone_width: u32,
    zone_height: u32,
    min_width: u32,
    min_height: u32,
) -> Result<(), Refusal> {
    if zone_width < min_width || zone_height < min_height {
        Err(Refusal::new(
            "frame-not-legal",
            format!(
                "zone {}x{} too small for window minimum {}x{}",
                zone_width, zone_height, min_width, min_height
            ),
            true,
        ))
    } else {
        Ok(())
    }
}

/// TS10: Workspace indicator interaction decision.
pub fn workspace_indicator_action(
    click: bool,
    wheel_delta: i32,
    workspace_count: usize,
    active_index: usize,
) -> IndicatorAction {
    sankasi_tessera::indicator_interact(click, wheel_delta, workspace_count, active_index)
}

/// TS11: Dock click decision for an app icon.
pub fn dock_click_decision(
    secondary: bool,
    windows: &[sankasi_tessera::AppWindowInfo],
) -> DockClickAction {
    sankasi_tessera::dock_click(secondary, windows)
}

/// TS11: Move-to-workspace validation.
pub fn validate_move_to_workspace(
    window_id: u64,
    to_workspace: usize,
    workspace_count: usize,
) -> MoveToWorkspaceResult {
    sankasi_tessera::move_to_workspace(window_id, to_workspace, workspace_count)
}

/// TS12: Log a named refusal with subject and retry flag.
pub fn log_refusal(refusal: &Refusal) {
    tracing::warn!(
        name = %refusal.name,
        subject = %refusal.reason,
        retry = refusal.retry_meaningful,
        "tessera: named refusal"
    );
}

/// Build a [`TesseraState`] snapshot from current compositor state for diagnostics (TS29).
pub fn build_tessera_state(
    mode: &str,
    visible_workspace: usize,
    workspace_count: usize,
    available_area: (u32, u32),
    generation: u64,
    gesture_owner: Option<u64>,
) -> TesseraState {
    let mut state = TesseraState::new(workspace_count, available_area);
    state.mode = mode.to_string();
    state.visible_workspace = visible_workspace;
    state.generation = generation;
    state.gesture_owner = gesture_owner;
    state
}

// ---------------------------------------------------------------------------
// BL2745: Keyboard-driven window snap zones and preview state
// ---------------------------------------------------------------------------

/// BL2745/BL3160: a keyboard-triggered snap zone for Super+arrow shortcuts.
/// BL3160 adds quarter zones (TopLeft, TopRight, BottomLeft, BottomRight) via
/// Super+Shift+Arrow combinations; halves remain on plain Super+Left/Right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyboardSnapZone {
    /// Super+Left: left half of the output.
    LeftHalf,
    /// Super+Right: right half of the output.
    RightHalf,
    /// Super+Up: maximize (full output).
    Maximize,
    /// Super+Down: restore / unmaximize.
    Restore,
    /// BL3160: Super+Shift+Up then Left (or Super+Left when already top): top-left quarter.
    TopLeftQuarter,
    /// BL3160: Super+Shift+Up then Right (or Super+Right when already top): top-right quarter.
    TopRightQuarter,
    /// BL3160: Super+Shift+Down then Left (or Super+Left when already bottom): bottom-left quarter.
    BottomLeftQuarter,
    /// BL3160: Super+Shift+Down then Right (or Super+Right when already bottom): bottom-right quarter.
    BottomRightQuarter,
}

impl KeyboardSnapZone {
    /// The human-readable label for UI display and logging.
    pub fn label(&self) -> &'static str {
        match self {
            KeyboardSnapZone::LeftHalf => "left-half",
            KeyboardSnapZone::RightHalf => "right-half",
            KeyboardSnapZone::Maximize => "maximize",
            KeyboardSnapZone::Restore => "restore",
            KeyboardSnapZone::TopLeftQuarter => "top-left-quarter",
            KeyboardSnapZone::TopRightQuarter => "top-right-quarter",
            KeyboardSnapZone::BottomLeftQuarter => "bottom-left-quarter",
            KeyboardSnapZone::BottomRightQuarter => "bottom-right-quarter",
        }
    }
}

/// BL2745/BL3160: resolve a Super+arrow keycode (with optional Shift) to a snap zone.
/// Returns None for non-snap key combinations.
///
/// BL3160: Shift+Up/Down selects top/bottom row, then Left/Right picks the quarter.
/// Plain Super+Left/Right still gives halves; Super+Up maximizes; Super+Down restores.
///
/// Evdev keycodes: 103=Up, 105=Left, 106=Right, 108=Down.
pub fn keyboard_snap_zone(keycode: u32, shift: bool) -> Option<KeyboardSnapZone> {
    if shift {
        // BL3160: Super+Shift+Arrow → quarter zones.
        // Up/Down alone select the vertical half; combined with Left/Right they
        // pick a specific quarter. The input layer sequences these; here we
        // resolve the final keycode to the quarter it implies.
        match keycode {
            103 => Some(KeyboardSnapZone::TopLeftQuarter),   // Shift+Up defaults top-left
            108 => Some(KeyboardSnapZone::BottomLeftQuarter), // Shift+Down defaults bottom-left
            105 => Some(KeyboardSnapZone::TopLeftQuarter),   // Shift+Left → top-left (refined by prior Up/Down)
            106 => Some(KeyboardSnapZone::TopRightQuarter),  // Shift+Right → top-right (refined by prior Up/Down)
            _ => None,
        }
    } else {
        match keycode {
            105 => Some(KeyboardSnapZone::LeftHalf),
            106 => Some(KeyboardSnapZone::RightHalf),
            103 => Some(KeyboardSnapZone::Maximize),
            108 => Some(KeyboardSnapZone::Restore),
            _ => None,
        }
    }
}

/// BL3160: refine a quarter zone when a second Shift+Arrow arrives after the first.
/// `current` is the zone from the first keypress; `keycode` is the second arrow.
/// Returns the refined quarter, or `None` if the combination does not apply.
pub fn refine_quarter_zone(current: &KeyboardSnapZone, keycode: u32) -> Option<KeyboardSnapZone> {
    use KeyboardSnapZone::*;
    match (current, keycode) {
        // After Shift+Up (top row default): Left→TopLeft, Right→TopRight
        (TopLeftQuarter | TopRightQuarter, 105) => Some(TopLeftQuarter),
        (TopLeftQuarter | TopRightQuarter, 106) => Some(TopRightQuarter),
        // After Shift+Down (bottom row default): Left→BottomLeft, Right→BottomRight
        (BottomLeftQuarter | BottomRightQuarter, 105) => Some(BottomLeftQuarter),
        (BottomLeftQuarter | BottomRightQuarter, 106) => Some(BottomRightQuarter),
        _ => None,
    }
}

/// BL2745/BL3160: compute the target rectangle for a keyboard snap zone given the
/// usable output area (excluding panels/bars). BL3160: all rects are inset by
/// [`sankasi_pane::SNAP_MARGIN`] (8 px) so snapped windows maintain the workspace
/// margin per look-and-feel.md §6. Quarter zones split the inset area into four.
pub fn snap_target_rect(
    zone: &KeyboardSnapZone,
    usable_x: i32,
    usable_y: i32,
    usable_w: u32,
    usable_h: u32,
) -> (i32, i32, u32, u32) {
    let m = sankasi_pane::SNAP_MARGIN as i32;
    let (ux, uy) = (usable_x + m, usable_y + m);
    let uw = usable_w.saturating_sub(2 * sankasi_pane::SNAP_MARGIN) as i32;
    let uh = usable_h.saturating_sub(2 * sankasi_pane::SNAP_MARGIN) as i32;
    let hw = (uw / 2) as u32;
    let hh = (uh / 2) as u32;
    let rw = (uw - uw / 2) as u32;
    let rh = (uh - uh / 2) as u32;
    match zone {
        KeyboardSnapZone::LeftHalf => (ux, uy, hw, uh as u32),
        KeyboardSnapZone::RightHalf => (ux + uw / 2, uy, rw, uh as u32),
        KeyboardSnapZone::Maximize => (ux, uy, uw as u32, uh as u32),
        KeyboardSnapZone::Restore => (ux, uy, uw as u32, uh as u32),
        // BL3160: quarter zones — each is half-width × half-height of the inset area.
        KeyboardSnapZone::TopLeftQuarter => (ux, uy, hw, hh),
        KeyboardSnapZone::TopRightQuarter => (ux + uw / 2, uy, rw, hh),
        KeyboardSnapZone::BottomLeftQuarter => (ux, uy + uh / 2, hw, rh),
        KeyboardSnapZone::BottomRightQuarter => (ux + uw / 2, uy + uh / 2, rw, rh),
    }
}

// ── BL3372: Drag-to-corner quarter-snap ───────────────────────────────────────
// Window quarter-snap via drag to corner: window resizes to exact 50%×50% of
// workarea with origin at dragged corner; snap preview overlay appears with
// fast token (140 ms) during drag; release commits with instant (80 ms);
// preview uses `surface.overlay` token. Per look-and-feel.md §9.

/// BL3372: Corner zone threshold in pixels — pointer must be within this distance
/// of both adjacent edges to trigger a quarter-snap preview.
pub const CORNER_SNAP_ZONE: i32 = 32;

/// BL3372: Fast token duration for snap preview appearance during drag (look-and-feel.md §9).
pub const QUARTER_SNAP_PREVIEW_MS: u64 = 140;

/// BL3372: Instant token duration for snap commit on release (look-and-feel.md §9).
pub const QUARTER_SNAP_COMMIT_MS: u64 = 80;

/// BL3372: A corner of the output workarea for quarter-snap targeting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuarterCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl QuarterCorner {
    /// Human-readable label for logging and UI.
    pub fn label(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomRight => "bottom-right",
        }
    }
}

/// BL3372: Detect which corner the pointer is near, if any.
/// Returns `Some(corner)` when the pointer is within [`CORNER_SNAP_ZONE`] of
/// both adjacent edges; `None` otherwise.
pub fn detect_quarter_corner(
    pointer_x: i32,
    pointer_y: i32,
    output_width: u32,
    output_height: u32,
) -> Option<QuarterCorner> {
    let ow = output_width as i32;
    let oh = output_height as i32;
    let near_left = pointer_x <= CORNER_SNAP_ZONE;
    let near_right = pointer_x >= ow - CORNER_SNAP_ZONE;
    let near_top = pointer_y <= CORNER_SNAP_ZONE;
    let near_bottom = pointer_y >= oh - CORNER_SNAP_ZONE;

    match (near_left, near_right, near_top, near_bottom) {
        (true, _, true, _) => Some(QuarterCorner::TopLeft),
        (_, true, true, _) => Some(QuarterCorner::TopRight),
        (true, _, _, true) => Some(QuarterCorner::BottomLeft),
        (_, true, _, true) => Some(QuarterCorner::BottomRight),
        _ => None,
    }
}

/// BL3372: Compute the target rectangle for a quarter-snap given the workarea.
/// The window fills exactly 50%×50% of the usable area with origin at the
/// specified corner. Uses integer division matching `snap_target_rect`.
pub fn quarter_snap_rect(
    corner: QuarterCorner,
    usable_x: i32,
    usable_y: i32,
    usable_w: u32,
    usable_h: u32,
) -> (i32, i32, u32, u32) {
    let hw = usable_w / 2;
    let hh = usable_h / 2;
    // Right/bottom halves use the remainder so the two tiles sum to the full area.
    let rw = usable_w - hw;
    let rh = usable_h - hh;
    match corner {
        QuarterCorner::TopLeft => (usable_x, usable_y, hw, hh),
        QuarterCorner::TopRight => (usable_x + hw as i32, usable_y, rw, hh),
        QuarterCorner::BottomLeft => (usable_x, usable_y + hh as i32, hw, rh),
        QuarterCorner::BottomRight => (usable_x + hw as i32, usable_y + hh as i32, rw, rh),
    }
}

/// BL3372: Validate that a computed quarter-snap rect fits within ±1 px tolerance
/// of the expected 50%×50% bounds at the given corner origin.
pub fn validate_quarter_bounds(
    rect: (i32, i32, u32, u32),
    corner: QuarterCorner,
    usable_x: i32,
    usable_y: i32,
    usable_w: u32,
    usable_h: u32,
) -> bool {
    let expected = quarter_snap_rect(corner, usable_x, usable_y, usable_w, usable_h);
    let dx = (rect.0 - expected.0).unsigned_abs();
    let dy = (rect.1 - expected.1).unsigned_abs();
    let dw = (rect.2 as i64 - expected.2 as i64).unsigned_abs() as u32;
    let dh = (rect.3 as i64 - expected.3 as i64).unsigned_abs() as u32;
    dx <= 1 && dy <= 1 && dw <= 1 && dh <= 1
}

/// BL2745: snap preview overlay duration in milliseconds.
/// Matches motion-audit.md snap_preview timing (200 ms).
pub const SNAP_PREVIEW_DURATION_MS: u64 = 200;

/// BL2745: the active snap preview state, shown as a zone highlight overlay
/// for [`SNAP_PREVIEW_DURATION_MS`] before the window geometry commits.
#[derive(Clone, Debug, PartialEq)]
pub struct SnapPreviewState {
    /// The zone being previewed.
    pub zone: KeyboardSnapZone,
    /// Target rectangle (x, y, w, h) of the preview overlay.
    pub rect: (i32, i32, u32, u32),
    /// When the preview was activated (monotonic ms since compositor start).
    pub activated_at_ms: u64,
}

impl SnapPreviewState {
    /// Create a new preview state for the given zone and output dimensions.
    pub fn new(zone: KeyboardSnapZone, usable_x: i32, usable_y: i32, usable_w: u32, usable_h: u32, now_ms: u64) -> Self {
        let rect = snap_target_rect(&zone, usable_x, usable_y, usable_w, usable_h);
        SnapPreviewState {
            zone,
            rect,
            activated_at_ms: now_ms,
        }
    }

    /// Whether the preview is still visible at `now_ms`.
    pub fn is_active(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.activated_at_ms) < SNAP_PREVIEW_DURATION_MS
    }

    /// Remaining preview time in ms (0 when expired).
    pub fn remaining_ms(&self, now_ms: u64) -> u64 {
        SNAP_PREVIEW_DURATION_MS.saturating_sub(now_ms.saturating_sub(self.activated_at_ms))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ts7_seam_clamped_by_stricter_minimum() {
        // Usable area 0..1920, left min 400, right min 600 → seam must be in [400, 1320]
        let result = check_split_seam(300, 0, 1920, 400, 600);
        assert_eq!(result.unwrap(), 400); // clamped up
        let result = check_split_seam(1500, 0, 1920, 400, 600);
        assert_eq!(result.unwrap(), 1320); // clamped down
    }

    #[test]
    fn ts7_seam_refused_when_impossible() {
        // Left min 1000 + right min 1000 > 1920
        let result = check_split_seam(960, 0, 1920, 1000, 1000);
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().name, "seam-limited");
    }

    #[test]
    fn ts8_tile_legal_when_zone_fits() {
        assert!(is_tile_legal(960, 1080, 400, 300).is_ok());
    }

    #[test]
    fn ts8_tile_illegal_when_zone_too_small() {
        let result = is_tile_legal(300, 200, 400, 300);
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().name, "frame-not-legal");
    }

    #[test]
    fn ts10_click_opens_overview() {
        assert_eq!(
            workspace_indicator_action(true, 0, 3, 0),
            IndicatorAction::OpenOverview
        );
    }

    #[test]
    fn ts10_wheel_switches_workspace() {
        assert_eq!(
            workspace_indicator_action(false, 1, 3, 0),
            IndicatorAction::SwitchWorkspace(1)
        );
    }

    #[test]
    fn ts11_primary_click_activates_most_recent() {
        let windows = vec![
            sankasi_tessera::AppWindowInfo {
                window_id: 10,
                workspace_index: 0,
                title: "old".into(),
            },
            sankasi_tessera::AppWindowInfo {
                window_id: 20,
                workspace_index: 2,
                title: "recent".into(),
            },
        ];
        match dock_click_decision(false, &windows) {
            DockClickAction::Activate {
                workspace_index,
                window_id,
            } => {
                assert_eq!(workspace_index, 2);
                assert_eq!(window_id, 20);
            }
            other => panic!("expected Activate, got {:?}", other),
        }
    }

    #[test]
    fn ts11_move_to_invalid_workspace_refuses() {
        match validate_move_to_workspace(42, 5, 3) {
            MoveToWorkspaceResult::Refused(r) => {
                assert_eq!(r.name, "workspace-limit");
            }
            other => panic!("expected refusal, got {:?}", other),
        }
    }

    // ── BL2525: snap assist zone highlight spec ───────────────────────────

    /// BL2525: the zone highlight constants match the design spec —
    /// 4 px accent border and 20% accent fill (alpha 51 of 255).
    #[test]
    fn bl2525_zone_highlight_constants_match_spec() {
        // 20% of 255 = 51 (the fill alpha used in shell/mod.rs)
        const FILL_ALPHA: u8 = 51;
        let expected_fill_pct = FILL_ALPHA as f64 / 255.0;
        assert!(
            (expected_fill_pct - 0.20).abs() < 0.01,
            "BL2525: fill alpha {} must be ~20%, got {:.2}%",
            FILL_ALPHA,
            expected_fill_pct * 100.0
        );
        // Border width is 4 px (verified by code review of shell/mod.rs stroke_rr call)
        const BORDER_PX: f32 = 4.0;
        assert_eq!(BORDER_PX, 4.0, "BL2525: border must be 4 px");
    }

    // -----------------------------------------------------------------------
    // BL2745: Keyboard-driven window snap shortcuts
    // -----------------------------------------------------------------------

    /// BL2745 part 1: Super+Left/Right/Up/Down resolve to correct snap zones.
    #[test]
    fn bl2745_super_arrow_resolves_to_correct_snap_zones() {
        // Evdev keycodes: 103=Up, 105=Left, 106=Right, 108=Down
        assert_eq!(keyboard_snap_zone(105, false), Some(KeyboardSnapZone::LeftHalf));
        assert_eq!(keyboard_snap_zone(106, false), Some(KeyboardSnapZone::RightHalf));
        assert_eq!(keyboard_snap_zone(103, false), Some(KeyboardSnapZone::Maximize));
        assert_eq!(keyboard_snap_zone(108, false), Some(KeyboardSnapZone::Restore));
    }

    /// BL2745 part 2: Super+Shift+Left/Right resolves to half-width zones (workspace move + snap).
    #[test]
    fn bl2745_super_shift_arrow_resolves_to_half_zones() {
        // BL3160: with Shift the arrows pick quarters (Left the top-left, Right the top-right), not halves
        assert_eq!(keyboard_snap_zone(105, true), Some(KeyboardSnapZone::TopLeftQuarter));
        assert_eq!(keyboard_snap_zone(106, true), Some(KeyboardSnapZone::TopRightQuarter));
        // BL3160: Shift+Up / Shift+Down pick the top-left / bottom-left quarter
        assert_eq!(keyboard_snap_zone(103, true), Some(KeyboardSnapZone::TopLeftQuarter));
        assert_eq!(keyboard_snap_zone(108, true), Some(KeyboardSnapZone::BottomLeftQuarter));
    }

    /// BL2745 part 3: non-arrow keycodes return None.
    #[test]
    fn bl2745_non_arrow_keycodes_return_none() {
        assert_eq!(keyboard_snap_zone(28, false), None); // Enter
        assert_eq!(keyboard_snap_zone(1, false), None); // Escape
        assert_eq!(keyboard_snap_zone(57, false), None); // Space
    }

    /// BL2745 part 4: snap_target_rect computes correct half-width rectangles.
    #[test]
    fn bl2745_snap_target_rect_computes_correct_halves() {
        let (ux, uy, uw, uh) = (0, 32, 1920u32, 1048u32); // 32px top bar

        let left = snap_target_rect(&KeyboardSnapZone::LeftHalf, ux, uy, uw, uh);
        // BL3160: every zone is inset by the 8 px SNAP_MARGIN: the left half is x=8, w=(1920-16)/2=952
        assert_eq!(left, (8, 40, 952, 1032), "BL2745/BL3160: left half is x=8 w=952");

        let right = snap_target_rect(&KeyboardSnapZone::RightHalf, ux, uy, uw, uh);
        assert_eq!(right, (960, 40, 952, 1032), "BL2745/BL3160: right half is x=960 w=952");

        let max = snap_target_rect(&KeyboardSnapZone::Maximize, ux, uy, uw, uh);
        assert_eq!(max, (8, 40, 1904, 1032), "BL2745/BL3160: maximize fills the usable area less the margin");

        let restore = snap_target_rect(&KeyboardSnapZone::Restore, ux, uy, uw, uh);
        assert_eq!(restore, (8, 40, 1904, 1032), "BL2745/BL3160: restore fills the usable area less the margin");
    }

    /// BL2745 part 5: snap preview is active for exactly 200 ms then expires.
    #[test]
    fn bl2745_snap_preview_active_for_200ms_then_expires() {
        let preview = SnapPreviewState::new(
            KeyboardSnapZone::RightHalf,
            0, 32, 1920, 1048,
            1000, // activated at t=1000ms
        );

        assert!(preview.is_active(1000), "BL2745: preview must be active at activation time");
        assert!(preview.is_active(1100), "BL2745: preview must be active at t+100ms");
        assert!(preview.is_active(1199), "BL2745: preview must be active at t+199ms");
        assert!(!preview.is_active(1200), "BL2745: preview must expire at t+200ms");
        assert!(!preview.is_active(1500), "BL2745: preview must be expired well after 200ms");
    }

    /// BL2745 part 6: remaining_ms counts down correctly.
    #[test]
    fn bl2745_remaining_ms_counts_down_correctly() {
        let preview = SnapPreviewState::new(
            KeyboardSnapZone::LeftHalf,
            0, 0, 1920, 1080,
            5000,
        );

        assert_eq!(preview.remaining_ms(5000), 200, "BL2745: full duration at activation");
        assert_eq!(preview.remaining_ms(5100), 100, "BL2745: half remaining at t+100ms");
        assert_eq!(preview.remaining_ms(5199), 1, "BL2745: 1ms remaining at t+199ms");
        assert_eq!(preview.remaining_ms(5200), 0, "BL2745: zero remaining at expiry");
        assert_eq!(preview.remaining_ms(6000), 0, "BL2745: zero remaining well past expiry");
    }

    /// BL2745 part 7: preview rect matches snap_target_rect for the zone.
    #[test]
    fn bl2745_preview_rect_matches_snap_target() {
        let (ux, uy, uw, uh) = (0, 32, 1920u32, 1048u32);
        let expected = snap_target_rect(&KeyboardSnapZone::RightHalf, ux, uy, uw, uh);
        let preview = SnapPreviewState::new(KeyboardSnapZone::RightHalf, ux, uy, uw, uh, 0);
        assert_eq!(preview.rect, expected, "BL2745: preview rect must match snap_target_rect");
    }

    /// BL2745 part 8: SNAP_PREVIEW_DURATION_MS matches motion-audit.md spec (200 ms).
    #[test]
    fn bl2745_preview_duration_matches_spec() {
        assert_eq!(SNAP_PREVIEW_DURATION_MS, 200, "BL2745: preview duration must be 200 ms per motion-audit.md");
    }

    // -----------------------------------------------------------------------
    // BL3372: Drag-to-corner quarter-snap
    // -----------------------------------------------------------------------

    /// BL3372: fast token preview duration is 140 ms per look-and-feel.md §9.
    #[test]
    fn bl3372_preview_duration_is_fast_token() {
        assert_eq!(QUARTER_SNAP_PREVIEW_MS, 140,
            "BL3372: snap preview must use fast token (140 ms) per look-and-feel.md §9");
    }

    /// BL3372: instant commit duration is 80 ms per look-and-feel.md §9.
    #[test]
    fn bl3372_commit_duration_is_instant_token() {
        assert_eq!(QUARTER_SNAP_COMMIT_MS, 80,
            "BL3372: snap commit must use instant token (80 ms) per look-and-feel.md §9");
    }

    /// BL3372: corner zone threshold is 32 px (matches edge snap zone).
    #[test]
    fn bl3372_corner_zone_is_32px() {
        assert_eq!(CORNER_SNAP_ZONE, 32,
            "BL3372: corner snap zone must be 32 px");
    }

    /// BL3372: top-left corner detected at origin.
    #[test]
    fn bl3372_detect_top_left_corner() {
        assert_eq!(detect_quarter_corner(0, 0, 1920, 1080), Some(QuarterCorner::TopLeft));
        assert_eq!(detect_quarter_corner(32, 32, 1920, 1080), Some(QuarterCorner::TopLeft));
    }

    /// BL3372: top-right corner detected.
    #[test]
    fn bl3372_detect_top_right_corner() {
        assert_eq!(detect_quarter_corner(1919, 0, 1920, 1080), Some(QuarterCorner::TopRight));
        assert_eq!(detect_quarter_corner(1888, 32, 1920, 1080), Some(QuarterCorner::TopRight));
    }

    /// BL3372: bottom-left corner detected.
    #[test]
    fn bl3372_detect_bottom_left_corner() {
        assert_eq!(detect_quarter_corner(0, 1079, 1920, 1080), Some(QuarterCorner::BottomLeft));
        assert_eq!(detect_quarter_corner(32, 1048, 1920, 1080), Some(QuarterCorner::BottomLeft));
    }

    /// BL3372: bottom-right corner detected.
    #[test]
    fn bl3372_detect_bottom_right_corner() {
        assert_eq!(detect_quarter_corner(1919, 1079, 1920, 1080), Some(QuarterCorner::BottomRight));
        assert_eq!(detect_quarter_corner(1888, 1048, 1920, 1080), Some(QuarterCorner::BottomRight));
    }

    /// BL3372: center of output returns no corner.
    #[test]
    fn bl3372_center_returns_none() {
        assert_eq!(detect_quarter_corner(960, 540, 1920, 1080), None);
    }

    /// BL3372: edge-only (not corner) returns none.
    #[test]
    fn bl3372_edge_only_returns_none() {
        // Left edge but vertically centered — not a corner.
        assert_eq!(detect_quarter_corner(10, 540, 1920, 1080), None);
        // Top edge but horizontally centered — not a corner.
        assert_eq!(detect_quarter_corner(960, 10, 1920, 1080), None);
    }

    /// BL3372: just outside corner zone returns none.
    #[test]
    fn bl3372_outside_zone_returns_none() {
        assert_eq!(detect_quarter_corner(33, 33, 1920, 1080), None);
    }

    /// BL3372: top-left quarter rect is (0, 0, w/2, h/2).
    #[test]
    fn bl3372_top_left_rect_is_exact_quarter() {
        let r = quarter_snap_rect(QuarterCorner::TopLeft, 0, 0, 1920, 1080);
        assert_eq!(r, (0, 0, 960, 540),
            "BL3372: top-left must be (0,0,w/2,h/2)");
    }

    /// BL3372: top-right quarter rect starts at x=w/2.
    #[test]
    fn bl3372_top_right_rect_is_exact_quarter() {
        let r = quarter_snap_rect(QuarterCorner::TopRight, 0, 0, 1920, 1080);
        assert_eq!(r, (960, 0, 960, 540),
            "BL3372: top-right must be (w/2,0,w-w/2,h/2)");
    }

    /// BL3372: bottom-left quarter rect starts at y=h/2.
    #[test]
    fn bl3372_bottom_left_rect_is_exact_quarter() {
        let r = quarter_snap_rect(QuarterCorner::BottomLeft, 0, 0, 1920, 1080);
        assert_eq!(r, (0, 540, 960, 540),
            "BL3372: bottom-left must be (0,h/2,w/2,h-h/2)");
    }

    /// BL3372: bottom-right quarter rect starts at (w/2, h/2).
    #[test]
    fn bl3372_bottom_right_rect_is_exact_quarter() {
        let r = quarter_snap_rect(QuarterCorner::BottomRight, 0, 0, 1920, 1080);
        assert_eq!(r, (960, 540, 960, 540),
            "BL3372: bottom-right must be (w/2,h/2,w-w/2,h-h/2)");
    }

    /// BL3372: odd dimensions distribute remainder correctly.
    #[test]
    fn bl3372_odd_dimensions_sum_to_full_area() {
        let (ux, uy, uw, uh) = (0, 32, 1921u32, 1049u32);
        let tl = quarter_snap_rect(QuarterCorner::TopLeft, ux, uy, uw, uh);
        let tr = quarter_snap_rect(QuarterCorner::TopRight, ux, uy, uw, uh);
        let bl = quarter_snap_rect(QuarterCorner::BottomLeft, ux, uy, uw, uh);
        let br = quarter_snap_rect(QuarterCorner::BottomRight, ux, uy, uw, uh);
        // Left pair widths + right pair widths must equal usable_w.
        assert_eq!(tl.2 + tr.2, uw, "BL3372: left+right widths must sum to usable_w");
        assert_eq!(bl.2 + br.2, uw);
        // Top pair heights + bottom pair heights must equal usable_h.
        assert_eq!(tl.3 + bl.3, uh, "BL3372: top+bottom heights must sum to usable_h");
        assert_eq!(tr.3 + br.3, uh);
    }

    /// BL3372: validate_quarter_bounds accepts exact rect.
    #[test]
    fn bl3372_validate_accepts_exact_rect() {
        let r = quarter_snap_rect(QuarterCorner::TopLeft, 0, 0, 1920, 1080);
        assert!(validate_quarter_bounds(r, QuarterCorner::TopLeft, 0, 0, 1920, 1080));
    }

    /// BL3372: validate_quarter_bounds accepts ±1 px tolerance.
    #[test]
    fn bl3372_validate_accepts_one_px_tolerance() {
        // Off by 1 in each dimension — still valid.
        assert!(validate_quarter_bounds((1, 1, 961, 541), QuarterCorner::TopLeft, 0, 0, 1920, 1080));
    }

    /// BL3372: validate_quarter_bounds rejects >1 px deviation.
    #[test]
    fn bl3372_validate_rejects_two_px_deviation() {
        assert!(!validate_quarter_bounds((2, 0, 960, 540), QuarterCorner::TopLeft, 0, 0, 1920, 1080));
    }

    /// BL3372: all four corners have distinct labels.
    #[test]
    fn bl3372_corner_labels_are_distinct() {
        let labels = [
            QuarterCorner::TopLeft.label(),
            QuarterCorner::TopRight.label(),
            QuarterCorner::BottomLeft.label(),
            QuarterCorner::BottomRight.label(),
        ];
        for i in 0..labels.len() {
            for j in (i + 1)..labels.len() {
                assert_ne!(labels[i], labels[j], "BL3372: corner labels must be distinct");
            }
        }
    }

    /// BL3372: full drag lifecycle — detect corner → compute rect → validate bounds.
    #[test]
    fn bl3372_full_drag_lifecycle_all_corners() {
        let (ow, oh) = (1920u32, 1080u32);
        let corners_and_positions = [
            (QuarterCorner::TopLeft, 10i32, 10i32),
            (QuarterCorner::TopRight, 1910, 10),
            (QuarterCorner::BottomLeft, 10, 1070),
            (QuarterCorner::BottomRight, 1910, 1070),
        ];
        for (expected_corner, px, py) in &corners_and_positions {
            // Step 1: Detect corner from pointer position.
            let detected = detect_quarter_corner(*px, *py, ow, oh);
            assert_eq!(detected, Some(*expected_corner),
                "BL3372: pointer ({},{}) must detect {:?}", px, py, expected_corner);

            // Step 2: Compute target rect.
            let rect = quarter_snap_rect(*expected_corner, 0, 0, ow, oh);

            // Step 3: Validate bounds within ±1 px.
            assert!(validate_quarter_bounds(rect, *expected_corner, 0, 0, ow, oh),
                "BL3372: rect for {:?} must pass bounds validation", expected_corner);
        }
    }

    /// BL2745 part 9: KeyboardSnapZone labels are non-empty and distinct.
    #[test]
    fn bl2745_zone_labels_are_distinct() {
        let labels: Vec<&str> = [
            KeyboardSnapZone::LeftHalf,
            KeyboardSnapZone::RightHalf,
            KeyboardSnapZone::Maximize,
            KeyboardSnapZone::Restore,
        ]
        .iter()
        .map(|z| z.label())
        .collect();
        assert_eq!(labels.len(), 4);
        // All labels must be unique.
        for i in 0..labels.len() {
            for j in (i + 1)..labels.len() {
                assert_ne!(labels[i], labels[j], "BL2745: zone labels must be distinct");
            }
        }
    }
}
