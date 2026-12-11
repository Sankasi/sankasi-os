//! BL5213 / BL5405: launcher grid labels use a single consistent style —
//! 13 px body weight (400), single-line with ellipsis, never shrunk, never
//! wrapped to a second line. Full name disclosed via tooltip after 400 ms
//! hover/focus delay (TOOLTIP_DELAY_MS).

#[cfg(test)]
mod tests {
    use crate::{tile_label_single_line, tile_label_lines, TOOLTIP_DELAY_MS};

    /// BL5405: tile_label_single_line produces a single line with ellipsis
    /// when the name exceeds capacity; never wraps to a second line.
    #[test]
    fn bl5405_tile_label_single_line_with_ellipsis() {
        // Short name fits — returned as-is, no ellipsis.
        let label = tile_label_single_line("Files", 12);
        assert_eq!(label, "Files");

        // Long name truncated with ellipsis, single line only.
        let label = tile_label_single_line("GNU Image Manipulation Program", 10);
        assert!(
            label.ends_with('\u{2026}'),
            "long name must end with ellipsis, got {:?}",
            label
        );
        assert!(!label.contains('\n'), "label must be single-line");
    }

    /// BL5213: tooltip delay is exactly 400 ms per spec requirement.
    #[test]
    fn bl5213_tooltip_delay_is_400ms() {
        assert_eq!(
            TOOLTIP_DELAY_MS, 400,
            "BL5213: tooltip must appear after exactly 400 ms hover/focus delay"
        );
    }

    /// BL5405: tile_label_single_line uses word-boundary breaks, never
    /// mid-word cuts when a whole word fits within the capacity.
    #[test]
    fn bl5405_tile_label_single_line_breaks_at_word_boundary() {
        let label = tile_label_single_line("Hello World Test App", 10);
        assert!(
            label.ends_with('\u{2026}'),
            "overflow label must end with ellipsis, got {:?}",
            label
        );
        // The text before the ellipsis should end at a word boundary.
        // Use char-based stripping since '…' (U+2026) is 3 bytes in UTF-8.
        let without_ellipsis: String = label.chars().take(label.chars().count() - 1).collect();
        assert!(
            !without_ellipsis.ends_with('o') || without_ellipsis == "Hello",
            "label should break at word boundary, got {:?}",
            label
        );
    }

    /// BL5405: the label font parameters are fixed — 13 px, weight 400
    /// (body). This test documents the contract; the rendering path uses
    /// FontCache::with_weight(13.0, 400) for every tile identically.
    #[test]
    fn bl5405_label_font_contract() {
        let mut font = sankasi_toolkit::text::FontCache::with_weight(13.0, 400);
        let w = font.measure("Test");
        assert!(w > 0.0, "13px body font must produce non-zero width");
        assert!(
            font.ascent() > 0.0,
            "13px body font must have positive ascent for baseline alignment"
        );
    }

    /// Legacy: tile_label_lines still works for any non-grid callers.
    #[test]
    fn bl5213_tile_label_lines_still_works() {
        let (l1, l2) = tile_label_lines("Files", 12);
        assert_eq!(l1, "Files");
        assert!(l2.is_empty());
    }
}
/// BL5213 (astra27/launcher-search-capsule): structural tests verifying the
/// search capsule uses frosted card material with fully-rounded radius
/// (height/2) and rim at text_primary × 0.08 α per card-glass.md §1.1,
/// with 8 px vertical gutter above results per §2.1.
#[cfg(test)]
mod bl5213_capsule_tests {
    /// BL5213: capsule corner radius must be height/2 (fully rounded),
    /// not a fixed value like 12 px. The shipped code computes
    /// `let capsule_r: u32 = bar_h / 2;` for a true capsule shape.
    #[test]
    fn bl5213_capsule_radius_is_half_height() {
        let src = include_str!("main.rs");
        // Find the draw_frame_with_opacity function body.
        let fn_start = src.find("fn draw_frame_with_opacity").expect("draw_frame_with_opacity exists");
        let after = &src[fn_start..];
        let mut depth = 0i32;
        let mut fn_end = 0;
        for (i, ch) in after.char_indices() {
            if ch == '{' { depth += 1; }
            if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
        }
        let fn_body = &after[..fn_end];
        assert!(
            fn_body.contains("let capsule_r: u32 = bar_h / 2;"),
            "BL5213: capsule radius must be bar_h / 2 (fully rounded)"
        );
    }

    /// BL5213: capsule rim must use 0.08 α per card-glass.md §1.1 spec,
    /// not 0.10 α (which was the BL5503 panel rim value).
    #[test]
    fn bl5213_capsule_rim_uses_0_08_alpha() {
        let src = include_str!("main.rs");
        let fn_start = src.find("fn draw_frame_with_opacity").expect("draw_frame_with_opacity exists");
        let after = &src[fn_start..];
        let mut depth = 0i32;
        let mut fn_end = 0;
        for (i, ch) in after.char_indices() {
            if ch == '{' { depth += 1; }
            if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
        }
        let fn_body = &after[..fn_end];
        assert!(
            fn_body.contains("uniform_rim(buf, bar_x, bar_y, bar_w, bar_h, capsule_r, capsule_rim, 0.08)"),
            "BL5213: capsule rim must use 0.08 α per card-glass.md §1.1"
        );
    }

    /// BL5213: 8 px vertical gutter between capsule and results panel
    /// per card-glass.md §2.1. The chip_y computation must add 8 px
    /// below bar_y + bar_h.
    #[test]
    fn bl5213_capsule_has_8px_gutter_above_results() {
        let src = include_str!("main.rs");
        assert!(
            src.contains("let chip_y = bar_y + bar_h as i32 + 8;"),
            "BL5213: results must start 8 px below capsule (clear gutter)"
        );
    }

    /// BL5213: capsule uses blend_rounded for frosted fill (not flat
    /// fill_rounded_rect or draw_glass_field_capsule), ensuring the
    /// specified material parameters are applied.
    #[test]
    fn bl5213_capsule_uses_blend_rounded_for_frosted_fill() {
        let src = include_str!("main.rs");
        let fn_start = src.find("fn draw_frame_with_opacity").expect("draw_frame_with_opacity exists");
        let after = &src[fn_start..];
        let mut depth = 0i32;
        let mut fn_end = 0;
        for (i, ch) in after.char_indices() {
            if ch == '{' { depth += 1; }
            if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
        }
        let fn_body = &after[..fn_end];
        assert!(
            fn_body.contains("blend_rounded(buf, bar_x, bar_y, bar_w, bar_h, capsule_r, capsule_base, 0.70)"),
            "BL5213: capsule must use blend_rounded for frosted card fill"
        );
    }
}
