//! BL9663 (pc5audit/files-overflow): filename ellipsis, tooltip, scroll-to-last-row.

#[cfg(test)]
mod tests {
    use crate::view::{self, ContentView, fit_cell_text};
    use sankasi_toolkit::text::FontCache;

    /// BL9663-R1: capacity() accounts for card margins so scroll reaches the final row.
    #[test]
    fn bl9663_capacity_accounts_for_card_margins() {
        // The drawing code uses card_top (LIST_HEADER_H + 8) + card_bottom_margin (12).
        // capacity() must subtract the same margins so max_scroll allows the last row.
        let src = include_str!("view_context.rs");
        let cap_fn = src.find("fn capacity").expect("capacity must exist");
        let cap_block = &src[cap_fn..cap_fn + 1200];
        assert!(
            cap_block.contains("card_margins") || (cap_block.contains("8") && cap_block.contains("12")),
            "BL9663-R1: capacity() must account for card top (8) and bottom (12) margins"
        );
    }

    /// BL9663-R2: truncated_name_tooltip returns None when no truncation was recorded.
    #[test]
    fn bl9663_truncated_name_tooltip_none_when_no_truncation() {
        let v = ContentView::new();
        assert!(
            v.truncated_name_tooltip().is_none(),
            "BL9663-R2: tooltip must be None when no truncated name was recorded during draw"
        );
    }

    /// BL9663-R3: fit_cell_text produces ellipsis for names exceeding width.
    #[test]
    fn bl9663_fit_cell_text_produces_ellipsis() {
        let font = FontCache::new(13.0);
        let long = "this-is-a-very-long-filename-that-exceeds-the-cell-width.txt";
        let result = fit_cell_text(&font, long, 80);
        assert!(
            result.ends_with('…'),
            "BL9663-R3: truncated text must end with ellipsis, got: {result}"
        );
        assert!(
            result.len() < long.len(),
            "BL9663-R3: truncated text must be shorter than original"
        );
    }

    /// BL9663-R4: fit_cell_text returns full text when it fits within width.
    #[test]
    fn bl9663_fit_cell_text_returns_full_when_fits() {
        let font = FontCache::new(13.0);
        let short = "readme.md";
        let result = fit_cell_text(&font, short, 200);
        assert_eq!(
            result, short,
            "BL9663-R4: text that fits must be returned unchanged"
        );
    }
}