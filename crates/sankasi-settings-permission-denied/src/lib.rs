//! BL2823: Settings permission-denied state for restricted panes.
//!
//! Shows shield-lock icon (48×48 px `warning` token), headline
//! "Administrator access required" (`title3` 18/24 w650 `text_primary`),
//! body "Contact your system administrator to modify these settings."
//! (`body` 13/18 `text_secondary`); no action buttons shown; pane remains
//! visible but all controls disabled with aria-disabled="true".
//! Design decision: informative rather than blocking; preserves context.

/// Shield-lock icon size in logical pixels (square).
pub const ICON_SIZE_PX: u32 = 48;

/// Icon name for the shield-lock symbol.
pub const ICON_NAME: &str = "shield-lock";

/// Icon colour token reference.
pub const ICON_COLOUR_TOKEN: &str = "warning";

/// Headline text displayed when access is denied.
pub const HEADLINE_TEXT: &str = "Administrator access required";

/// Headline typography: font size in px.
pub const HEADLINE_FONT_SIZE_PX: u32 = 18;

/// Headline typography: line height in px.
pub const HEADLINE_LINE_HEIGHT_PX: u32 = 24;

/// Headline typography: font weight.
pub const HEADLINE_FONT_WEIGHT: u32 = 650;

/// Headline text colour token reference.
pub const HEADLINE_COLOUR_TOKEN: &str = "text_primary";

/// Headline style name per look-and-feel spec.
pub const HEADLINE_STYLE: &str = "title3";

/// Body text displayed below the headline.
pub const BODY_TEXT: &str = "Contact your system administrator to modify these settings.";

/// Body typography: font size in px.
pub const BODY_FONT_SIZE_PX: u32 = 13;

/// Body typography: line height in px.
pub const BODY_LINE_HEIGHT_PX: u32 = 18;

/// Body typography: font weight (normal).
pub const BODY_FONT_WEIGHT: u32 = 400;

/// Body text colour token reference.
pub const BODY_COLOUR_TOKEN: &str = "text_secondary";

/// Body style name per look-and-feel spec.
pub const BODY_STYLE: &str = "body";

/// The aria-disabled attribute value applied to all controls in a restricted pane.
pub const ARIA_DISABLED_VALUE: &str = "true";

/// Whether action buttons are shown in the permission-denied state.
pub const SHOW_ACTION_BUTTONS: bool = false;

/// Typography specification for a text element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typography {
    /// Font size in logical pixels.
    pub font_size_px: u32,
    /// Line height in logical pixels.
    pub line_height_px: u32,
    /// Font weight (e.g. 400 = normal, 650 = semibold).
    pub font_weight: u32,
    /// Colour token reference.
    pub colour_token: &'static str,
    /// Style name from the design spec.
    pub style_name: &'static str,
}

/// Permission-denied state descriptor for a restricted Settings pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionDeniedState {
    /// Icon name to display.
    pub icon_name: &'static str,
    /// Icon size in logical pixels.
    pub icon_size_px: u32,
    /// Icon colour token.
    pub icon_colour_token: &'static str,
    /// Headline typography.
    pub headline_typography: Typography,
    /// Headline text.
    pub headline_text: &'static str,
    /// Body typography.
    pub body_typography: Typography,
    /// Body text.
    pub body_text: &'static str,
    /// Whether any action buttons should be rendered.
    pub show_action_buttons: bool,
    /// The aria-disabled value for all controls in the pane.
    pub aria_disabled: &'static str,
}

impl PermissionDeniedState {
    /// Create the standard BL2823 permission-denied state.
    pub fn new() -> Self {
        Self {
            icon_name: ICON_NAME,
            icon_size_px: ICON_SIZE_PX,
            icon_colour_token: ICON_COLOUR_TOKEN,
            headline_typography: Typography {
                font_size_px: HEADLINE_FONT_SIZE_PX,
                line_height_px: HEADLINE_LINE_HEIGHT_PX,
                font_weight: HEADLINE_FONT_WEIGHT,
                colour_token: HEADLINE_COLOUR_TOKEN,
                style_name: HEADLINE_STYLE,
            },
            headline_text: HEADLINE_TEXT,
            body_typography: Typography {
                font_size_px: BODY_FONT_SIZE_PX,
                line_height_px: BODY_LINE_HEIGHT_PX,
                font_weight: BODY_FONT_WEIGHT,
                colour_token: BODY_COLOUR_TOKEN,
                style_name: BODY_STYLE,
            },
            body_text: BODY_TEXT,
            show_action_buttons: SHOW_ACTION_BUTTONS,
            aria_disabled: ARIA_DISABLED_VALUE,
        }
    }
}

impl Default for PermissionDeniedState {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// BL2823: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2823_tests {
    use super::*;

    #[test]
    fn bl2823_icon_is_shield_lock_at_48px() {
        assert_eq!(ICON_NAME, "shield-lock", "BL2823: icon must be shield-lock");
        assert_eq!(ICON_SIZE_PX, 48, "BL2823: icon must be 48×48 px");
        assert_eq!(ICON_COLOUR_TOKEN, "warning", "BL2823: icon uses warning token");
    }

    #[test]
    fn bl2823_headline_text_and_typography() {
        assert_eq!(HEADLINE_TEXT, "Administrator access required");
        assert_eq!(HEADLINE_STYLE, "title3");
        assert_eq!(HEADLINE_FONT_SIZE_PX, 18, "BL2823: headline 18 px");
        assert_eq!(HEADLINE_LINE_HEIGHT_PX, 24, "BL2823: headline 24 px line-height");
        assert_eq!(HEADLINE_FONT_WEIGHT, 650, "BL2823: headline weight 650");
        assert_eq!(HEADLINE_COLOUR_TOKEN, "text_primary");
    }

    #[test]
    fn bl2823_body_text_and_typography() {
        assert_eq!(BODY_TEXT, "Contact your system administrator to modify these settings.");
        assert_eq!(BODY_STYLE, "body");
        assert_eq!(BODY_FONT_SIZE_PX, 13, "BL2823: body 13 px");
        assert_eq!(BODY_LINE_HEIGHT_PX, 18, "BL2823: body 18 px line-height");
        assert_eq!(BODY_FONT_WEIGHT, 400, "BL2823: body weight 400 (normal)");
        assert_eq!(BODY_COLOUR_TOKEN, "text_secondary");
    }

    #[test]
    fn bl2823_no_action_buttons_shown() {
        assert!(!SHOW_ACTION_BUTTONS, "BL2823: no action buttons in permission-denied state");
    }

    #[test]
    fn bl2823_all_controls_disabled_with_aria() {
        assert_eq!(ARIA_DISABLED_VALUE, "true", "BL2823: aria-disabled must be 'true'");
    }

    #[test]
    fn bl2823_permission_denied_state_defaults() {
        let state = PermissionDeniedState::new();
        assert_eq!(state.icon_name, "shield-lock");
        assert_eq!(state.icon_size_px, 48);
        assert_eq!(state.icon_colour_token, "warning");
        assert_eq!(state.headline_text, "Administrator access required");
        assert_eq!(state.headline_typography.font_size_px, 18);
        assert_eq!(state.headline_typography.line_height_px, 24);
        assert_eq!(state.headline_typography.font_weight, 650);
        assert_eq!(state.headline_typography.colour_token, "text_primary");
        assert_eq!(state.body_text, "Contact your system administrator to modify these settings.");
        assert_eq!(state.body_typography.font_size_px, 13);
        assert_eq!(state.body_typography.line_height_px, 18);
        assert_eq!(state.body_typography.font_weight, 400);
        assert_eq!(state.body_typography.colour_token, "text_secondary");
        assert!(!state.show_action_buttons);
        assert_eq!(state.aria_disabled, "true");
    }

    #[test]
    fn bl2823_pane_remains_visible_but_controls_disabled() {
        // Design decision: informative rather than blocking; preserves context.
        // The pane renders its content (icon, headline, body) but every interactive
        // control within it carries aria-disabled="true".
        let state = PermissionDeniedState::new();
        assert_eq!(state.aria_disabled, "true", "BL2823: controls must be disabled");
        assert!(!state.show_action_buttons, "BL2823: no recovery actions offered");
        // The state itself is non-empty — the pane is visible
        assert!(!state.headline_text.is_empty(), "BL2823: headline must be present");
        assert!(!state.body_text.is_empty(), "BL2823: body must be present");
        assert!(state.icon_size_px > 0, "BL2823: icon must have positive size");
    }

    #[test]
    fn bl2823_informative_not_blocking_contract() {
        // Verify the design decision: the state provides information (what happened
        // and what to do) without offering direct remediation. This preserves the
        // user's navigation context while clearly communicating the restriction.
        let state = PermissionDeniedState::new();

        // Informative: tells the user what's wrong and what to do
        assert!(
            state.headline_text.contains("Administrator"),
            "BL2823: headline must name who can help"
        );
        assert!(
            state.body_text.contains("system administrator"),
            "BL2823: body must direct user to the right person"
        );

        // Not blocking: no buttons, no retry, no escalation path in the UI
        assert!(!state.show_action_buttons, "BL2823: must not offer action buttons");
    }

    #[test]
    fn bl2823_default_matches_new() {
        let from_new = PermissionDeniedState::new();
        let from_default = PermissionDeniedState::default();
        assert_eq!(from_new, from_default, "BL2823: Default impl must match new()");
    }
}