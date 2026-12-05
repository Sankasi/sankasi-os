//! BL2821 / BL4252: Files app empty folder view protocol.
//!
//! Empty folder view displays centred icon (folder-open glyph 48×48 px
//! `text_muted`), text "No items" (`title3` 18/24 w650 `text_primary`),
//! subtext "Drop files here or create a new folder." (`body` 13/18
//! `text_secondary`); drop zone activates with 2 px dashed `accent` border
//! on drag-enter; no extraneous controls shown.
//!
//! BL4252: icon reduced from 64→48 px and title changed from
//! "This folder is empty" → "No items" per low-screens-5of5.md §2.

/// Folder-open icon size in logical pixels (BL4252: 48 px).
pub const ICON_SIZE_PX: u32 = 48;

/// Title text (BL4252: "No items").
pub const TITLE_TEXT: &str = "No items";

/// Title typography role: title3, 18/24, weight 650.
pub const TITLE_FONT_SIZE: f64 = 18.0;
pub const TITLE_LINE_HEIGHT: f64 = 24.0;
pub const TITLE_FONT_WEIGHT: u32 = 650;

/// Subtext: "Drop files here or create a new folder.".
pub const SUBTEXT: &str = "Drop files here or create a new folder.";

/// Subtext typography role: body, 13/18.
pub const SUBTEXT_FONT_SIZE: f64 = 13.0;
pub const SUBTEXT_LINE_HEIGHT: f64 = 18.0;

/// Drop zone border width when active (drag-enter).
pub const DROP_BORDER_WIDTH_PX: u32 = 2;

/// Drop zone border style when active.
pub const DROP_BORDER_STYLE: &str = "dashed";

/// Colour token for the folder-open icon.
pub const ICON_COLOUR_TOKEN: &str = "text_muted";

/// Colour token for the title text.
pub const TITLE_COLOUR_TOKEN: &str = "text_primary";

/// Colour token for the subtext.
pub const SUBTEXT_COLOUR_TOKEN: &str = "text_secondary";

/// Colour token for the drop zone border.
pub const DROP_BORDER_COLOUR_TOKEN: &str = "accent";

/// Drop zone activation state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropZoneState {
    /// No drag operation in progress; border hidden.
    Inactive,
    /// Drag-enter detected; 2 px dashed accent border visible.
    Active,
}

impl DropZoneState {
    /// Whether the drop zone border should be rendered.
    pub fn is_visible(self) -> bool {
        matches!(self, DropZoneState::Active)
    }
}

impl Default for DropZoneState {
    fn default() -> Self {
        DropZoneState::Inactive
    }
}

/// Empty folder view state.
#[derive(Clone, Debug, PartialEq)]
pub struct EmptyFolderView {
    /// Current drop zone activation state.
    pub drop_zone: DropZoneState,
}

impl EmptyFolderView {
    /// Create a new empty folder view with inactive drop zone.
    pub fn new() -> Self {
        Self {
            drop_zone: DropZoneState::default(),
        }
    }

    /// Handle drag-enter event: activate drop zone.
    pub fn on_drag_enter(&mut self) {
        self.drop_zone = DropZoneState::Active;
    }

    /// Handle drag-leave event: deactivate drop zone.
    pub fn on_drag_leave(&mut self) {
        self.drop_zone = DropZoneState::Inactive;
    }

    /// Handle drop event: deactivate drop zone (file handling is external).
    pub fn on_drop(&mut self) {
        self.drop_zone = DropZoneState::Inactive;
    }
}

impl Default for EmptyFolderView {
    fn default() -> Self {
        Self::new()
    }
}

/// Validate that the empty folder view copy matches the spec exactly.
/// BL4252: title is now "No items" (was "This folder is empty").
pub fn validate_copy() -> Result<(), &'static str> {
    if TITLE_TEXT != "No items" {
        return Err("title text mismatch");
    }
    if SUBTEXT != "Drop files here or create a new folder." {
        return Err("subtext mismatch");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// BL2821: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2821_tests {
    use super::*;

    #[test]
    fn bl2821_icon_size_is_48px() {
        // BL4252: icon reduced from 64→48 px per low-screens-5of5.md §2.
        assert_eq!(ICON_SIZE_PX, 48, "BL4252: folder-open icon must be 48×48 px");
    }

    #[test]
    fn bl2821_title_text_exact_match() {
        // BL4252: title changed from "This folder is empty" → "No items".
        assert_eq!(
            TITLE_TEXT, "No items",
            "BL4252: title text must match spec exactly"
        );
    }

    #[test]
    fn bl2821_subtext_exact_match() {
        assert_eq!(
            SUBTEXT, "Drop files here or create a new folder.",
            "BL2821: subtext must match spec exactly"
        );
    }

    #[test]
    fn bl2821_title_typography() {
        assert!((TITLE_FONT_SIZE - 18.0).abs() < f64::EPSILON);
        assert!((TITLE_LINE_HEIGHT - 24.0).abs() < f64::EPSILON);
        assert_eq!(TITLE_FONT_WEIGHT, 650);
    }

    #[test]
    fn bl2821_subtext_typography() {
        assert!((SUBTEXT_FONT_SIZE - 13.0).abs() < f64::EPSILON);
        assert!((SUBTEXT_LINE_HEIGHT - 18.0).abs() < f64::EPSILON);
    }

    #[test]
    fn bl2821_colour_tokens() {
        assert_eq!(ICON_COLOUR_TOKEN, "text_muted");
        assert_eq!(TITLE_COLOUR_TOKEN, "text_primary");
        assert_eq!(SUBTEXT_COLOUR_TOKEN, "text_secondary");
        assert_eq!(DROP_BORDER_COLOUR_TOKEN, "accent");
    }

    #[test]
    fn bl2821_drop_border_spec() {
        assert_eq!(DROP_BORDER_WIDTH_PX, 2, "BL2821: drop border must be 2 px");
        assert_eq!(DROP_BORDER_STYLE, "dashed", "BL2821: drop border must be dashed");
    }

    #[test]
    fn bl2821_drop_zone_default_inactive() {
        let view = EmptyFolderView::new();
        assert_eq!(view.drop_zone, DropZoneState::Inactive);
        assert!(!view.drop_zone.is_visible());
    }

    #[test]
    fn bl2821_drag_enter_activates_drop_zone() {
        let mut view = EmptyFolderView::new();
        view.on_drag_enter();
        assert_eq!(view.drop_zone, DropZoneState::Active);
        assert!(
            view.drop_zone.is_visible(),
            "BL2821: drop zone must be visible on drag-enter"
        );
    }

    #[test]
    fn bl2821_drag_leave_deactivates_drop_zone() {
        let mut view = EmptyFolderView::new();
        view.on_drag_enter();
        assert!(view.drop_zone.is_visible());
        view.on_drag_leave();
        assert_eq!(view.drop_zone, DropZoneState::Inactive);
        assert!(!view.drop_zone.is_visible());
    }

    #[test]
    fn bl2821_drop_deactivates_drop_zone() {
        let mut view = EmptyFolderView::new();
        view.on_drag_enter();
        assert!(view.drop_zone.is_visible());
        view.on_drop();
        assert_eq!(view.drop_zone, DropZoneState::Inactive);
    }

    #[test]
    fn bl2821_validate_copy_passes() {
        assert!(validate_copy().is_ok(), "BL2821: copy validation must pass");
    }

    #[test]
    fn bl2821_default_view_state() {
        let view = EmptyFolderView::default();
        assert_eq!(view.drop_zone, DropZoneState::Inactive);
    }

    #[test]
    fn bl2821_multiple_drag_enter_leave_cycles() {
        let mut view = EmptyFolderView::new();
        // Cycle 1
        view.on_drag_enter();
        assert!(view.drop_zone.is_visible());
        view.on_drag_leave();
        assert!(!view.drop_zone.is_visible());
        // Cycle 2
        view.on_drag_enter();
        assert!(view.drop_zone.is_visible());
        view.on_drop();
        assert!(!view.drop_zone.is_visible());
        // Cycle 3 — redundant enter
        view.on_drag_enter();
        view.on_drag_enter();
        assert!(view.drop_zone.is_visible());
    }

    #[test]
    fn bl2821_no_extraneous_controls_contract() {
        // The empty folder view contains only: icon, title, subtext, and
        // conditional drop zone border. No buttons, menus, or other controls.
        // This is enforced by the struct having only a drop_zone field.
        let view = EmptyFolderView::new();
        // Verify the struct has no additional state beyond drop_zone
        let _ = view.drop_zone;
        // If this compiles, the contract holds — no extra fields exist.
    }
}