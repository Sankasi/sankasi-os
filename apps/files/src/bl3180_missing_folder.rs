//! BL3180: Missing-folder error dialog for the Files app.
//!
//! When an opened path does not exist, the Files app shows a system-errors
//! dialog adapted from the missing-app pattern (system-errors.md §2):
//! 400×200 px, `material.popover` blur 18 px, e4 elevation; folder-with-x
//! glyph 48×48 `text_muted`; title "Folder Not Found" in `title3` 18/24 w650;
//! body "'{path}' does not exist or has been moved." in `body` 13/18
//! `text_secondary`; buttons "Go Home" (`accent` fill) and "Dismiss" (ghost).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

// ---------------------------------------------------------------------------
// Constants — geometry
// ---------------------------------------------------------------------------

/// Dialog width in logical pixels.
pub const DIALOG_WIDTH_PX: u32 = 400;

/// Dialog height in logical pixels.
pub const DIALOG_HEIGHT_PX: u32 = 200;

/// Dialog corner radius: `xl` = 20 px per look-and-feel.md §7.
pub const DIALOG_RADIUS_PX: u32 = 20;

/// Icon size: 48×48 px per system-errors.md §2.2.
pub const ICON_SIZE_PX: u32 = 48;

/// Vertical offset of icon from top inner edge.
pub const ICON_TOP_OFFSET_PX: u32 = 24;

/// Gap between icon and title: `space.3` = 12 px.
pub const ICON_TITLE_GAP_PX: u32 = 12;

/// Gap between title and body: `space.2` = 8 px.
pub const TITLE_BODY_GAP_PX: u32 = 8;

/// Gap between body and button row: `space.4` = 16 px.
pub const BODY_BUTTONS_GAP_PX: u32 = 16;

/// Button bottom padding from dialog inner edge.
pub const BUTTON_BOTTOM_PAD_PX: u32 = 24;

/// Horizontal content padding: `space.5` = 20 px.
pub const CONTENT_PADDING_PX: u32 = 20;

/// Gap between buttons: `space.2` = 8 px.
pub const BUTTON_GAP_PX: u32 = 8;

/// Button height: 32 px per system-errors.md §2.4.
pub const BUTTON_HEIGHT_PX: u32 = 32;

/// Button horizontal padding: `space.4` = 16 px.
pub const BUTTON_H_PAD_PX: u32 = 16;

/// Button minimum width.
pub const BUTTON_MIN_WIDTH_PX: u32 = 100;

/// Button corner radius: `sm` = 6 px.
pub const BUTTON_RADIUS_PX: u32 = 6;

// ---------------------------------------------------------------------------
// Constants — typography
// ---------------------------------------------------------------------------

/// Title font size: `title3` = 18 px per look-and-feel.md §5.
pub const TITLE_FONT_SIZE_PX: f32 = 18.0;

/// Title line-height: 24 px per look-and-feel.md §5.
pub const TITLE_LINE_HEIGHT_PX: f32 = 24.0;

/// Title font weight: 650 per look-and-feel.md §5.
pub const TITLE_FONT_WEIGHT: u32 = 650;

/// Body font size: `body` = 13 px per look-and-feel.md §5.
pub const BODY_FONT_SIZE_PX: f32 = 13.0;

/// Body line-height: 18 px per look-and-feel.md §5.
pub const BODY_LINE_HEIGHT_PX: f32 = 18.0;

/// Body font weight: 400 per look-and-feel.md §5.
pub const BODY_FONT_WEIGHT: u32 = 400;

/// Maximum body text width (dialog width minus horizontal padding).
pub const BODY_MAX_WIDTH_PX: u32 = DIALOG_WIDTH_PX - 2 * CONTENT_PADDING_PX;

// ---------------------------------------------------------------------------
// Constants — colour tokens
// ---------------------------------------------------------------------------

/// Colour token for the icon: `text_muted`.
pub const ICON_COLOUR_TOKEN: &str = "text_muted";

/// Colour token for the title: `text_primary`.
pub const TITLE_COLOUR_TOKEN: &str = "text_primary";

/// Colour token for the body text: `text_secondary`.
pub const BODY_COLOUR_TOKEN: &str = "text_secondary";

/// Fill token for the primary ("Go Home") button: `accent`.
pub const PRIMARY_BUTTON_FILL_TOKEN: &str = "accent";

/// Label colour for the primary button: `accent_fg`.
pub const PRIMARY_BUTTON_LABEL_TOKEN: &str = "accent_fg";

/// Border token for the ghost ("Dismiss") button.
pub const DISMISS_BUTTON_BORDER_TOKEN: &str = "border";

/// Label colour for the dismiss button: `text_action`.
pub const DISMISS_BUTTON_LABEL_TOKEN: &str = "text_action";

// ---------------------------------------------------------------------------
// Constants — material & elevation
// ---------------------------------------------------------------------------

/// Material identifier: `material.popover` with blur 18 px.
pub const MATERIAL_ID: &str = "material.popover";

/// Popover blur radius in pixels.
pub const MATERIAL_BLUR_PX: f32 = 18.0;

/// Elevation level: e4 per system-errors.md §2.1.
pub const ELEVATION_LEVEL: &str = "e4";

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Entry animation duration: `slow` = 360 ms per look-and-feel.md §9.
pub const ENTRY_ANIMATION_MS: u64 = 360;

/// Exit animation duration: `instant` = 80 ms per look-and-feel.md §9.
pub const EXIT_ANIMATION_MS: u64 = 80;

/// Entry scale start value (0.96 → 1.0).
pub const ENTRY_SCALE_START: f32 = 0.96;

/// Entry scale end value.
pub const ENTRY_SCALE_END: f32 = 1.0;

// ---------------------------------------------------------------------------
// Constants — strings
// ---------------------------------------------------------------------------

/// Dialog title text.
pub const DIALOG_TITLE: &str = "Folder Not Found";

/// Primary button label.
pub const PRIMARY_BUTTON_LABEL: &str = "Go Home";

/// Dismiss button label.
pub const DISMISS_BUTTON_LABEL: &str = "Dismiss";

// ---------------------------------------------------------------------------
// Model
// ---------------------------------------------------------------------------

/// State of the missing-folder error dialog.
#[derive(Clone, Debug, PartialEq)]
pub struct MissingFolderDialog {
    /// The path that was not found.
    pub path: String,
    /// Whether the dialog is currently visible.
    pub visible: bool,
    /// When it opened (its 360 ms entry runs from here).
    pub opened: std::time::Instant,
}

impl MissingFolderDialog {
    /// Create a new dialog for the given missing path.
    pub fn new(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            visible: true,
            opened: std::time::Instant::now(),
        }
    }

    /// Format the body message: "'{path}' does not exist or has been moved."
    pub fn body_message(&self) -> String {
        format!("'{}' does not exist or has been moved.", self.path)
    }

    /// Dismiss the dialog.
    pub fn dismiss(&mut self) {
        self.visible = false;
    }

    /// Handle the "Go Home" action: dismisses the dialog and signals
    /// navigation to the home directory. Returns `true` if the dialog
    /// was visible (action consumed).
    pub fn go_home(&mut self) -> bool {
        if self.visible {
            self.visible = false;
            true
        } else {
            false
        }
    }

    /// Whether the dialog should be rendered.
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// How far its entry has come at `now`, 0.0 to 1.0 (ease-out over `slow`, 360 ms); Reduce Motion is at once.
    pub fn entry_progress(&self, now: std::time::Instant, reduced: bool) -> f32 {
        if reduced {
            return 1.0;
        }
        let t = (now.saturating_duration_since(self.opened).as_millis() as f32 / ENTRY_ANIMATION_MS as f32).clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    }

    /// The entry is still moving (the window draws every frame until it is done).
    pub fn animating(&self, now: std::time::Instant, reduced: bool) -> bool {
        self.visible && !reduced && now.saturating_duration_since(self.opened).as_millis() < ENTRY_ANIMATION_MS as u128
    }
}

/// Where everything of the dialog is, in a window `w` x `h`: the dialog box (centred), the icon's top-left, the title's and the body's
/// top-left, and the two buttons, right-aligned inside the padding with a 8 px gap (Dismiss left of Go Home is not the spec: Go Home,
/// the filled one, is the right-most). `go_w` and `dismiss_w` are the label widths.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub dialog: (i32, i32, u32, u32),
    pub icon: (i32, i32),
    pub title: (i32, i32),
    pub body: (i32, i32),
    pub dismiss: (i32, i32, u32, u32),
    pub go_home: (i32, i32, u32, u32),
}

pub fn layout(w: u32, h: u32, go_w: u32, dismiss_w: u32) -> Layout {
    let dx = ((w as i32 - DIALOG_WIDTH_PX as i32) / 2).max(0);
    let dy = ((h as i32 - DIALOG_HEIGHT_PX as i32) / 2).max(0);
    let icon_x = dx + (DIALOG_WIDTH_PX as i32 - ICON_SIZE_PX as i32) / 2;
    let icon_y = dy + ICON_TOP_OFFSET_PX as i32;
    let title_y = icon_y + ICON_SIZE_PX as i32 + ICON_TITLE_GAP_PX as i32;
    let body_y = title_y + TITLE_LINE_HEIGHT_PX as i32 + TITLE_BODY_GAP_PX as i32;
    let by = dy + DIALOG_HEIGHT_PX as i32 - BUTTON_BOTTOM_PAD_PX as i32 - BUTTON_HEIGHT_PX as i32;
    let gw = (go_w + 2 * BUTTON_H_PAD_PX).max(BUTTON_MIN_WIDTH_PX);
    let dw = (dismiss_w + 2 * BUTTON_H_PAD_PX).max(BUTTON_MIN_WIDTH_PX);
    let go_x = dx + DIALOG_WIDTH_PX as i32 - CONTENT_PADDING_PX as i32 - gw as i32;
    let dis_x = go_x - BUTTON_GAP_PX as i32 - dw as i32;
    Layout {
        dialog: (dx, dy, DIALOG_WIDTH_PX, DIALOG_HEIGHT_PX),
        icon: (icon_x, icon_y),
        title: (dx + CONTENT_PADDING_PX as i32, title_y),
        body: (dx + CONTENT_PADDING_PX as i32, body_y),
        dismiss: (dis_x, by, dw, BUTTON_HEIGHT_PX),
        go_home: (go_x, by, gw, BUTTON_HEIGHT_PX),
    }
}

/// Check whether a path exists on the filesystem. Returns `true` if the
/// path does NOT exist (i.e., the dialog should be shown).
pub fn path_is_missing(path: &std::path::Path) -> bool {
    !path.exists()
}

/// Validate that the dialog geometry matches the system-errors spec.
pub fn validate_geometry() -> Result<(), &'static str> {
    if DIALOG_WIDTH_PX != 400 {
        return Err("dialog width must be 400 px");
    }
    if DIALOG_HEIGHT_PX != 200 {
        return Err("dialog height must be 200 px");
    }
    if ICON_SIZE_PX != 48 {
        return Err("icon must be 48×48 px");
    }
    if DIALOG_RADIUS_PX != 20 {
        return Err("dialog radius must be xl (20 px)");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3180_tests {
    use super::*;

    // -- Geometry constants -----------------------------------------------

    #[test]
    fn bl3180_dialog_size_is_400x200() {
        assert_eq!(DIALOG_WIDTH_PX, 400);
        assert_eq!(DIALOG_HEIGHT_PX, 200);
    }

    #[test]
    fn bl3180_dialog_radius_is_xl_20px() {
        assert_eq!(DIALOG_RADIUS_PX, 20);
    }

    #[test]
    fn bl3180_icon_size_is_48x48() {
        assert_eq!(ICON_SIZE_PX, 48);
    }

    #[test]
    fn bl3180_button_height_is_32px() {
        assert_eq!(BUTTON_HEIGHT_PX, 32);
    }

    #[test]
    fn bl3180_button_radius_is_sm_6px() {
        assert_eq!(BUTTON_RADIUS_PX, 6);
    }

    #[test]
    fn bl3180_content_padding_is_space5_20px() {
        assert_eq!(CONTENT_PADDING_PX, 20);
    }

    #[test]
    fn bl3180_button_gap_is_space2_8px() {
        assert_eq!(BUTTON_GAP_PX, 8);
    }

    // -- Typography constants ---------------------------------------------

    #[test]
    fn bl3180_title_is_title3_18_24_w650() {
        assert_eq!(TITLE_FONT_SIZE_PX, 18.0);
        assert_eq!(TITLE_LINE_HEIGHT_PX, 24.0);
        assert_eq!(TITLE_FONT_WEIGHT, 650);
    }

    #[test]
    fn bl3180_body_is_body_13_18_w400() {
        assert_eq!(BODY_FONT_SIZE_PX, 13.0);
        assert_eq!(BODY_LINE_HEIGHT_PX, 18.0);
        assert_eq!(BODY_FONT_WEIGHT, 400);
    }

    // -- Colour tokens ----------------------------------------------------

    #[test]
    fn bl3180_icon_colour_is_text_muted() {
        assert_eq!(ICON_COLOUR_TOKEN, "text_muted");
    }

    #[test]
    fn bl3180_title_colour_is_text_primary() {
        assert_eq!(TITLE_COLOUR_TOKEN, "text_primary");
    }

    #[test]
    fn bl3180_body_colour_is_text_secondary() {
        assert_eq!(BODY_COLOUR_TOKEN, "text_secondary");
    }

    #[test]
    fn bl3180_primary_button_fill_is_accent() {
        assert_eq!(PRIMARY_BUTTON_FILL_TOKEN, "accent");
    }

    #[test]
    fn bl3180_primary_button_label_is_accent_fg() {
        assert_eq!(PRIMARY_BUTTON_LABEL_TOKEN, "accent_fg");
    }

    #[test]
    fn bl3180_dismiss_button_label_is_text_action() {
        assert_eq!(DISMISS_BUTTON_LABEL_TOKEN, "text_action");
    }

    // -- Material & elevation ---------------------------------------------

    #[test]
    fn bl3180_material_is_popover_blur_18() {
        assert_eq!(MATERIAL_ID, "material.popover");
        assert_eq!(MATERIAL_BLUR_PX, 18.0);
    }

    #[test]
    fn bl3180_elevation_is_e4() {
        assert_eq!(ELEVATION_LEVEL, "e4");
    }

    // -- Motion -----------------------------------------------------------

    #[test]
    fn bl3180_entry_animation_is_slow_360ms() {
        assert_eq!(ENTRY_ANIMATION_MS, 360);
    }

    #[test]
    fn bl3180_exit_animation_is_instant_80ms() {
        assert_eq!(EXIT_ANIMATION_MS, 80);
    }

    #[test]
    fn bl3180_entry_scale_range() {
        assert!((ENTRY_SCALE_START - 0.96).abs() < f32::EPSILON);
        assert!((ENTRY_SCALE_END - 1.0).abs() < f32::EPSILON);
    }

    // -- Strings ----------------------------------------------------------

    #[test]
    fn bl3180_dialog_title_text() {
        assert_eq!(DIALOG_TITLE, "Folder Not Found");
    }

    #[test]
    fn bl3180_primary_button_label_text() {
        assert_eq!(PRIMARY_BUTTON_LABEL, "Go Home");
    }

    #[test]
    fn bl3180_dismiss_button_label_text() {
        assert_eq!(DISMISS_BUTTON_LABEL, "Dismiss");
    }

    // -- Model behaviour --------------------------------------------------

    #[test]
    fn bl3180_new_dialog_is_visible() {
        let d = MissingFolderDialog::new("/nonexistent/path");
        assert!(d.is_visible());
        assert_eq!(d.path, "/nonexistent/path");
    }

    #[test]
    fn bl3180_body_message_format() {
        let d = MissingFolderDialog::new("/home/user/Missing");
        assert_eq!(
            d.body_message(),
            "'/home/user/Missing' does not exist or has been moved."
        );
    }

    #[test]
    fn bl3180_dismiss_hides_dialog() {
        let mut d = MissingFolderDialog::new("/tmp/gone");
        assert!(d.is_visible());
        d.dismiss();
        assert!(!d.is_visible());
    }

    #[test]
    fn bl3180_go_home_dismisses_and_returns_true() {
        let mut d = MissingFolderDialog::new("/old/path");
        assert!(d.go_home(), "BL3180: go_home must return true when visible");
        assert!(!d.is_visible());
    }

    #[test]
    fn bl3180_go_home_returns_false_when_already_dismissed() {
        let mut d = MissingFolderDialog::new("/old/path");
        d.dismiss();
        assert!(
            !d.go_home(),
            "BL3180: go_home must return false when already dismissed"
        );
    }

    // -- Path existence check ---------------------------------------------

    #[test]
    fn bl3180_nonexistent_path_is_missing() {
        assert!(path_is_missing(std::path::Path::new(
            "/this/path/definitely/does/not/exist/bl3180"
        )));
    }

    #[test]
    fn bl3180_existing_path_is_not_missing() {
        assert!(!path_is_missing(std::path::Path::new("/tmp")));
    }

    // -- Geometry validation ----------------------------------------------

    #[test]
    fn bl3180_geometry_validates() {
        assert!(
            validate_geometry().is_ok(),
            "BL3180: dialog geometry must match system-errors.md §2 spec"
        );
    }

    // -- Full workflow: open missing path, verify dialog, dismiss ---------

    #[test]
    fn bl3180_full_workflow_dismiss() {
        let path = "/nonexistent/bl3180/test/path";
        assert!(path_is_missing(std::path::Path::new(path)));

        let mut dialog = MissingFolderDialog::new(path);
        assert!(dialog.is_visible());
        assert_eq!(dialog.body_message(), format!("'{}' does not exist or has been moved.", path));

        dialog.dismiss();
        assert!(!dialog.is_visible());
    }

    #[test]
    fn bl3180_full_workflow_go_home() {
        let path = "/another/missing/path";
        assert!(path_is_missing(std::path::Path::new(path)));

        let mut dialog = MissingFolderDialog::new(path);
        assert!(dialog.is_visible());

        let navigated = dialog.go_home();
        assert!(navigated, "BL3180: Go Home must trigger navigation");
        assert!(!dialog.is_visible());
    }

    // -- Spacing arithmetic -----------------------------------------------

    #[test]
    fn bl3180_vertical_layout_matches_spec_206px() {
        // Per system-errors.md §2.2: total vertical usage ≈ 206 px. The 200 px
        // container accommodates this with body text wrapping to two lines at
        // longer app names; the button row stays fixed at 24 px from bottom.
        let total = ICON_TOP_OFFSET_PX
            + ICON_SIZE_PX
            + ICON_TITLE_GAP_PX
            + TITLE_LINE_HEIGHT_PX as u32
            + TITLE_BODY_GAP_PX
            + BODY_LINE_HEIGHT_PX as u32 // single-line body
            + BODY_BUTTONS_GAP_PX
            + BUTTON_HEIGHT_PX
            + BUTTON_BOTTOM_PAD_PX;
        assert_eq!(
            total, 206,
            "BL3180: vertical layout must match system-errors.md §2.2 (≈ 206 px)"
        );
    }

    #[test]
    fn bl3180_body_max_width_allows_wrapping() {
        assert_eq!(BODY_MAX_WIDTH_PX, 360, "BL3180: body max-width = 400 - 2×20 = 360 px");
    }
}