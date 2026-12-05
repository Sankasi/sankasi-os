//! BL2928: Confirmation dialog button order in RTL locales.
//!
//! In ar-SA and he-IL, Cancel appears on the left and Confirm on the right
//! (the reverse of LTR). Button min-width expands to fit +40% label length
//! without overflow. Pseudo-locale strings are used for testing.

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Minimum button width in logical pixels (matches permission_dialog::BUTTON_MIN_W).
pub const BUTTON_MIN_W: i32 = 100;

/// Button height in logical pixels (matches permission_dialog::BUTTON_H).
pub const BUTTON_H: i32 = 32;

/// Gap between buttons in logical pixels.
pub const BUTTON_GAP: i32 = 8;

/// Horizontal padding inside each button (left + right).
pub const BUTTON_PAD_X: i32 = 32;

/// Label expansion factor for pseudo-locale testing (+40%).
pub const PSEUDO_LOCALE_EXPANSION: f64 = 1.4;

/// Panel inner horizontal padding.
pub const PAD_X: i32 = 24;

/// Panel content width (matches permission_dialog::PANEL_W - 2*PAD_X).
pub const CONTENT_W: i32 = 352;

// ---------------------------------------------------------------------------
// Text direction
// ---------------------------------------------------------------------------

/// Text direction for dialog layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextDirection {
    /// Left-to-right (default): Confirm right, Cancel left.
    Ltr,
    /// Right-to-left (ar-SA, he-IL): Cancel left, Confirm right.
    Rtl,
}

impl TextDirection {
    /// Determine text direction from a locale tag.
    pub fn from_locale(locale: &str) -> Self {
        let lower = locale.to_lowercase();
        if lower.starts_with("ar") || lower.starts_with("he") {
            TextDirection::Rtl
        } else {
            TextDirection::Ltr
        }
    }
}

// ---------------------------------------------------------------------------
// Button layout
// ---------------------------------------------------------------------------

/// Computed button positions for a confirmation dialog.
#[derive(Clone, Debug, PartialEq)]
pub struct DialogButtonLayout {
    /// Cancel button rect (x, y, w, h).
    pub cancel: (i32, i32, i32, i32),
    /// Confirm button rect (x, y, w, h).
    pub confirm: (i32, i32, i32, i32),
    /// Text direction used.
    pub direction: TextDirection,
}

/// Compute the width of a button given its label text width.
/// Expands by `expansion` factor (1.0 = normal, 1.4 = pseudo-locale).
pub fn button_width(label_text_width: i32, expansion: f64) -> i32 {
    let expanded = (label_text_width as f64 * expansion).ceil() as i32;
    (expanded + BUTTON_PAD_X).max(BUTTON_MIN_W)
}

/// Lay out Cancel and Confirm buttons for a dialog panel.
///
/// `panel_x` is the panel's left edge in screen coordinates.
/// `buttons_y` is the vertical position of the button row.
/// `cancel_label_w` and `confirm_label_w` are the measured text widths.
/// `expansion` is the label expansion factor (1.0 normal, 1.4 pseudo-locale).
pub fn layout_buttons(
    panel_x: i32,
    buttons_y: i32,
    cancel_label_w: i32,
    confirm_label_w: i32,
    direction: TextDirection,
    expansion: f64,
) -> DialogButtonLayout {
    let cw = button_width(cancel_label_w, expansion);
    let cfw = button_width(confirm_label_w, expansion);

    let right_edge = panel_x + PAD_X + CONTENT_W;

    match direction {
        TextDirection::Ltr => {
            // LTR: Confirm right-aligned, Cancel to its left.
            let confirm_x = right_edge - cfw;
            let cancel_x = confirm_x - BUTTON_GAP - cw;
            DialogButtonLayout {
                cancel: (cancel_x, buttons_y, cw, BUTTON_H),
                confirm: (confirm_x, buttons_y, cfw, BUTTON_H),
                direction,
            }
        }
        TextDirection::Rtl => {
            // RTL: Cancel left-aligned, Confirm to its right.
            let cancel_x = panel_x + PAD_X;
            let confirm_x = cancel_x + cw + BUTTON_GAP;
            DialogButtonLayout {
                cancel: (cancel_x, buttons_y, cw, BUTTON_H),
                confirm: (confirm_x, buttons_y, cfw, BUTTON_H),
                direction,
            }
        }
    }
}

/// Check whether both buttons fit within the panel content area without overflow.
pub fn buttons_fit(layout: &DialogButtonLayout, panel_x: i32) -> bool {
    let left_edge = panel_x + PAD_X;
    let right_edge = panel_x + PAD_X + CONTENT_W;

    let min_x = layout.cancel.0.min(layout.confirm.0);
    let max_x = (layout.cancel.0 + layout.cancel.2).max(layout.confirm.0 + layout.confirm.2);

    min_x >= left_edge && max_x <= right_edge
}

/// Generate a pseudo-locale string by expanding the original by +40%.
/// Inserts extra characters to simulate longer translations.
pub fn pseudo_locale_string(original: &str) -> String {
    let target_len = (original.len() as f64 * PSEUDO_LOCALE_EXPANSION).ceil() as usize;
    let mut result = String::from(original);
    // Pad with repeated last character or spaces to reach target length.
    while result.len() < target_len {
        result.push('̃'); // combining tilde as visual expansion marker
    }
    result
}

// ---------------------------------------------------------------------------
// BL2928 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2928_tests {
    use super::*;

    // -- Locale detection ------------------------------------------------

    #[test]
    fn bl2928_he_il_is_rtl() {
        assert_eq!(TextDirection::from_locale("he-IL"), TextDirection::Rtl);
    }

    #[test]
    fn bl2928_ar_sa_is_rtl() {
        assert_eq!(TextDirection::from_locale("ar-SA"), TextDirection::Rtl);
    }

    #[test]
    fn bl2928_en_us_is_ltr() {
        assert_eq!(TextDirection::from_locale("en-US"), TextDirection::Ltr);
    }

    #[test]
    fn bl2928_de_de_is_ltr() {
        assert_eq!(TextDirection::from_locale("de-DE"), TextDirection::Ltr);
    }

    #[test]
    fn bl2928_case_insensitive_locale() {
        assert_eq!(TextDirection::from_locale("HE-il"), TextDirection::Rtl);
        assert_eq!(TextDirection::from_locale("AR-sa"), TextDirection::Rtl);
    }

    // -- Button width expansion ------------------------------------------

    #[test]
    fn bl2928_button_width_normal() {
        let w = button_width(60, 1.0);
        assert_eq!(w, (60 + BUTTON_PAD_X).max(BUTTON_MIN_W));
    }

    #[test]
    fn bl2928_button_width_expanded_40_percent() {
        let normal = button_width(60, 1.0);
        let expanded = button_width(60, PSEUDO_LOCALE_EXPANSION);
        assert!(
            expanded > normal,
            "BL2928: +40% expansion must produce wider button"
        );
        // 60 * 1.4 = 84, + 32 pad = 116
        assert_eq!(expanded, 116);
    }

    #[test]
    fn bl2928_button_width_respects_min() {
        let w = button_width(10, 1.0);
        assert_eq!(w, BUTTON_MIN_W, "BL2928: narrow labels must still meet min-width");
    }

    #[test]
    fn bl2928_expansion_factor_is_1_point_4() {
        assert!(
            (PSEUDO_LOCALE_EXPANSION - 1.4).abs() < f64::EPSILON,
            "BL2928: pseudo-locale expansion must be +40%"
        );
    }

    // -- RTL button positions --------------------------------------------

    #[test]
    fn bl2928_rtl_cancel_left_confirm_right() {
        let layout = layout_buttons(100, 200, 50, 60, TextDirection::Rtl, 1.0);
        assert!(
            layout.cancel.0 < layout.confirm.0,
            "BL2928: in RTL, Cancel must be left of Confirm"
        );
        assert_eq!(layout.direction, TextDirection::Rtl);
    }

    #[test]
    fn bl2928_rtl_cancel_starts_at_content_left() {
        let panel_x = 100;
        let layout = layout_buttons(panel_x, 200, 50, 60, TextDirection::Rtl, 1.0);
        assert_eq!(
            layout.cancel.0,
            panel_x + PAD_X,
            "BL2928: RTL Cancel must start at content left edge"
        );
    }

    #[test]
    fn bl2928_rtl_confirm_follows_cancel_with_gap() {
        let layout = layout_buttons(100, 200, 50, 60, TextDirection::Rtl, 1.0);
        let expected_confirm_x = layout.cancel.0 + layout.cancel.2 + BUTTON_GAP;
        assert_eq!(
            layout.confirm.0, expected_confirm_x,
            "BL2928: RTL Confirm must follow Cancel with {} px gap",
            BUTTON_GAP
        );
    }

    // -- LTR button positions --------------------------------------------

    #[test]
    fn bl2928_ltr_confirm_right_cancel_left() {
        let layout = layout_buttons(100, 200, 50, 60, TextDirection::Ltr, 1.0);
        assert!(
            layout.confirm.0 > layout.cancel.0,
            "BL2928: in LTR, Confirm must be right of Cancel"
        );
    }

    #[test]
    fn bl2928_ltr_confirm_right_aligned() {
        let panel_x = 100;
        let layout = layout_buttons(panel_x, 200, 50, 60, TextDirection::Ltr, 1.0);
        let right_edge = panel_x + PAD_X + CONTENT_W;
        assert_eq!(
            layout.confirm.0 + layout.confirm.2,
            right_edge,
            "BL2928: LTR Confirm must be right-aligned to content edge"
        );
    }

    // -- Buttons fit within panel ----------------------------------------

    #[test]
    fn bl2928_rtl_buttons_fit_normal_labels() {
        let layout = layout_buttons(100, 200, 50, 60, TextDirection::Rtl, 1.0);
        assert!(
            buttons_fit(&layout, 100),
            "BL2928: normal RTL buttons must fit within panel"
        );
    }

    #[test]
    fn bl2928_rtl_buttons_fit_expanded_labels() {
        let layout = layout_buttons(100, 200, 80, 90, TextDirection::Rtl, PSEUDO_LOCALE_EXPANSION);
        assert!(
            buttons_fit(&layout, 100),
            "BL2928: +40% expanded RTL buttons must fit without overflow"
        );
    }

    #[test]
    fn bl2928_ltr_buttons_fit_expanded_labels() {
        let layout = layout_buttons(100, 200, 80, 90, TextDirection::Ltr, PSEUDO_LOCALE_EXPANSION);
        assert!(
            buttons_fit(&layout, 100),
            "BL2928: +40% expanded LTR buttons must fit without overflow"
        );
    }

    // -- Pseudo-locale string generation ---------------------------------

    #[test]
    fn bl2928_pseudo_locale_expands_string() {
        let original = "Cancel";
        let expanded = pseudo_locale_string(original);
        assert!(
            expanded.len() >= (original.len() as f64 * PSEUDO_LOCALE_EXPANSION) as usize,
            "BL2928: pseudo-locale string must be at least +40% longer"
        );
    }

    #[test]
    fn bl2928_pseudo_locale_preserves_prefix() {
        let original = "Delete";
        let expanded = pseudo_locale_string(original);
        assert!(
            expanded.starts_with(original),
            "BL2928: pseudo-locale must preserve original text as prefix"
        );
    }

    // -- Button dimensions -----------------------------------------------

    #[test]
    fn bl2928_button_height_is_32() {
        assert_eq!(BUTTON_H, 32, "BL2928: button height must be 32 px");
    }

    #[test]
    fn bl2928_button_min_width_is_100() {
        assert_eq!(BUTTON_MIN_W, 100, "BL2928: button min-width must be 100 px");
    }

    #[test]
    fn bl2928_button_gap_is_8() {
        assert_eq!(BUTTON_GAP, 8, "BL2928: button gap must be 8 px");
    }

    // -- Full RTL dialog scenario ----------------------------------------

    #[test]
    fn bl2928_he_il_delete_confirmation_no_clipping() {
        // Simulate he-IL delete confirmation with pseudo-locale expanded labels.
        let cancel_label = pseudo_locale_string("ביטול"); // "Cancel" in Hebrew
        let confirm_label = pseudo_locale_string("מחק"); // "Delete" in Hebrew

        // Estimate text widths (Hebrew chars ~10px each at 13px font).
        let cancel_w = cancel_label.len() as i32 * 10;
        let confirm_w = confirm_label.len() as i32 * 10;

        let layout = layout_buttons(200, 400, cancel_w, confirm_w, TextDirection::Rtl, 1.0);

        assert_eq!(layout.direction, TextDirection::Rtl);
        assert!(
            layout.cancel.0 < layout.confirm.0,
            "BL2928: he-IL Cancel must be left of Confirm"
        );
        assert!(
            buttons_fit(&layout, 200),
            "BL2928: he-IL dialog buttons must not clip with pseudo-locale strings"
        );
    }

    #[test]
    fn bl2928_ar_sa_confirmation_no_clipping() {
        let cancel_label = pseudo_locale_string("إلغاء"); // "Cancel" in Arabic
        let confirm_label = pseudo_locale_string("تأكيد"); // "Confirm" in Arabic

        let cancel_w = cancel_label.len() as i32 * 10;
        let confirm_w = confirm_label.len() as i32 * 10;

        let layout = layout_buttons(150, 300, cancel_w, confirm_w, TextDirection::Rtl, 1.0);

        assert!(
            buttons_fit(&layout, 150),
            "BL2928: ar-SA dialog buttons must not clip with pseudo-locale strings"
        );
    }
}