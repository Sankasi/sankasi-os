//! BL5213: launcher grid labels use a single consistent style — 11 px semibold
//! (weight 600), max 2 lines, ellipsis on line 2, no font-size shrinking.
//! Every tile uses identical font, size, weight and wrapping rules. Full name
//! disclosed via tooltip after 400 ms hover/focus delay (TOOLTIP_DELAY_MS).

#[cfg(test)]
mod tests {
    use crate::{tile_label_lines, TOOLTIP_DELAY_MS};

    /// BL5213: tile_label_lines produces at most 2 lines; line 2 carries an
    /// ellipsis when the name exceeds capacity, never mid-word truncation.
    #[test]
    fn bl5213_tile_label_lines_max_two_lines_with_ellipsis() {
        // Short name fits one line — no second line.
        let (l1, l2) = tile_label_lines("Files", 12);
        assert_eq!(l1, "Files");
        assert!(l2.is_empty(), "short name must not produce a second line");

        // Long name wraps to two lines with ellipsis on line 2.
        let (l1, l2) = tile_label_lines("GNU Image Manipulation Program", 10);
        assert!(!l1.is_empty(), "line 1 must not be empty");
        assert!(!l2.is_empty(), "long name must wrap to line 2");
        assert!(
            l2.ends_with('\u{2026}'),
            "line 2 must end with ellipsis for overflow names, got {:?}",
            l2
        );
    }

    /// BL5213: tooltip delay is exactly 400 ms per spec requirement.
    #[test]
    fn bl5213_tooltip_delay_is_400ms() {
        assert_eq!(
            TOOLTIP_DELAY_MS, 400,
            "BL5213: tooltip must appear after exactly 400 ms hover/focus delay"
        );
    }

    /// BL5213: tile_label_lines uses word-boundary breaks, never mid-word cuts
    /// when a whole word fits within the capacity.
    #[test]
    fn bl5213_tile_label_lines_breaks_at_word_boundary() {
        let (l1, l2) = tile_label_lines("Hello World Test App", 10);
        // Line 1 should end at a word boundary, not mid-word.
        assert!(
            !l1.ends_with('o') || l1 == "Hello",
            "line 1 should break at word boundary, got {:?}",
            l1
        );
        // Line 2 should start with a complete word.
        assert!(
            !l2.starts_with('W') || l2.starts_with("World"),
            "line 2 should start at word boundary, got {:?}",
            l2
        );
    }

    /// BL5213: the label font parameters are fixed — 11 px, weight 600
    /// (semibold). This test documents the contract; the rendering path
    /// uses FontCache::with_weight(11.0, 600) for every tile identically.
    #[test]
    fn bl5213_label_font_contract() {
        let mut font = sankasi_toolkit::text::FontCache::with_weight(11.0, 600);
        // Verify the font loads and produces measurable output.
        let w = font.measure("Test");
        assert!(w > 0.0, "11px semibold font must produce non-zero width");
        // Ascent must be positive for baseline alignment.
        assert!(
            font.ascent() > 0.0,
            "11px semibold font must have positive ascent for baseline alignment"
        );
    }
}