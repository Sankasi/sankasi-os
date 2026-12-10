//! BL3416: Calendar print respects current view: month view prints single-page month grid;
//! week view prints landscape week spread; day view prints portrait day detail; print dialog
//! preview reflects active view within 140 ms (fast token per look-and-feel.md §9).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::ui::View;

/// BL3416: print preview update duration uses the fast motion token (140 ms, look-and-feel.md §9).
pub const PRINT_PREVIEW_UPDATE_MS: u32 = 140;

/// BL3416: page orientation for each calendar view when printing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageOrientation {
    /// Portrait orientation (vertical, taller than wide).
    Portrait,
    /// Landscape orientation (horizontal, wider than tall).
    Landscape,
}

/// BL3416: the page orientation for printing a given calendar view.
/// Month → portrait (single-page grid), Week → landscape (week spread), Day → portrait (day detail).
pub fn orientation_for_view(view: View) -> PageOrientation {
    match view {
        View::Month => PageOrientation::Portrait,
        View::Week => PageOrientation::Landscape,
        View::Day => PageOrientation::Portrait,
    }
}

/// BL3416: whether the print layout is a single page (month grid fits one page).
pub fn is_single_page(view: View) -> bool {
    matches!(view, View::Month | View::Day)
}

/// BL3416: the print layout label for the current view, shown in the print dialog preview header.
pub fn layout_label(view: View) -> &'static str {
    match view {
        View::Month => "Month Grid",
        View::Week => "Week Spread",
        View::Day => "Day Detail",
    }
}

/// BL3416: recommended paper size hint based on view. Week spreads benefit from A4 landscape;
/// month grids and day details fit A4 portrait.
pub fn paper_hint(view: View) -> &'static str {
    match view {
        View::Month => "A4 Portrait",
        View::Week => "A4 Landscape",
        View::Day => "A4 Portrait",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl3416_month_view_is_portrait_single_page() {
        assert_eq!(orientation_for_view(View::Month), PageOrientation::Portrait);
        assert!(is_single_page(View::Month));
    }

    #[test]
    fn bl3416_week_view_is_landscape() {
        assert_eq!(orientation_for_view(View::Week), PageOrientation::Landscape);
        assert!(!is_single_page(View::Week));
    }

    #[test]
    fn bl3416_day_view_is_portrait_single_page() {
        assert_eq!(orientation_for_view(View::Day), PageOrientation::Portrait);
        assert!(is_single_page(View::Day));
    }

    #[test]
    fn bl3416_preview_update_ms_is_fast_token() {
        assert_eq!(PRINT_PREVIEW_UPDATE_MS, 140, "BL3416: preview update must be 140 ms (fast token)");
    }

    #[test]
    fn bl3416_layout_labels_are_distinct() {
        let labels = [layout_label(View::Month), layout_label(View::Week), layout_label(View::Day)];
        assert_ne!(labels[0], labels[1]);
        assert_ne!(labels[1], labels[2]);
        assert_ne!(labels[0], labels[2]);
    }

    #[test]
    fn bl3416_paper_hints_match_orientation() {
        assert!(paper_hint(View::Month).contains("Portrait"));
        assert!(paper_hint(View::Week).contains("Landscape"));
        assert!(paper_hint(View::Day).contains("Portrait"));
    }
}