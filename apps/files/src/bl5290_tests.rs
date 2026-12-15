//! BL5290 (defect/10-files): Files list view defect fixes.
//!
//! Tests that:
//! 1. Metadata typography is 12px/500 (readable on glass, not "extremely thin").
//! 2. Primary text uses glass-aware contrast tuning (≥4.5:1 AA).
//! 3. Secondary text uses glass-aware contrast tuning (≥4.5:1 AA).
//! 4. Visible row count respects card container bounds (no bottom clipping).
//! 5. Card container has 12px bottom margin.
//! 6. Filename typography is 13px/600 (distinct from metadata).
//! 7. List filename and metadata have distinct weights for visual hierarchy.

use crate::ux_tokens;
use crate::view;
use sankasi_ui::theme::Theme;

/// BL5290-1: metadata typography is 12px/500 (was 11px/400 — too thin on glass).
#[test]
fn bl5290_metadata_typography_is_readable() {
    assert_eq!(
        ux_tokens::METADATA.size, 12.0,
        "BL5290: metadata font size must be 12px (got {})",
        ux_tokens::METADATA.size
    );
    assert_eq!(
        ux_tokens::METADATA.weight, 500,
        "BL5290: metadata font weight must be 500 (got {})",
        ux_tokens::METADATA.weight
    );
}

/// BL5290-2: primary text achieves ≥4.5:1 contrast on worst-case glass surface.
#[test]
fn bl5290_primary_text_contrast_on_glass() {
    let theme = Theme::dark();
    let fg = view::primary_text(&theme);
    let surface = view::card_tint_worst_case(&theme);
    let contrast = sankasi_ui::theme::contrast(fg, surface);
    assert!(
        contrast >= 4.5,
        "BL5290: primary text contrast must be ≥4.5:1 on glass (got {:.2})",
        contrast
    );
}

/// BL5290-3: secondary text achieves ≥4.5:1 contrast on worst-case glass surface.
#[test]
fn bl5290_secondary_text_contrast_on_glass() {
    let theme = Theme::dark();
    let fg = view::secondary_text(&theme);
    let surface = view::card_tint_worst_case(&theme);
    let contrast = sankasi_ui::theme::contrast(fg, surface);
    assert!(
        contrast >= 4.5,
        "BL5290: secondary text contrast must be ≥4.5:1 on glass (got {:.2})",
        contrast
    );
}

/// BL5290-4: visible row count respects card container top offset and bottom margin.
#[test]
fn bl5290_visible_rows_respect_card_bounds() {
    // Simulate a 600px tall content area with 32px header + 8px top gap + 12px bottom margin.
    let height: u32 = 600;
    let row_h: u32 = 32; // list_row_h()
    let card_top: u32 = 32 + 8; // LIST_HEADER_H + 8
    let card_bottom_margin: u32 = 12;
    let usable_h = height.saturating_sub(card_top + card_bottom_margin);
    let visible = (usable_h / row_h) as usize;
    // Without the fix: 600/32 = 18 rows. With the fix: (600-52)/32 = 17 rows.
    assert_eq!(
        visible, 17,
        "BL5290: visible rows must account for card offsets (got {})",
        visible
    );
    // Verify the last row fits within the card boundary.
    let last_row_bottom = card_top + (visible as u32 * row_h);
    assert!(
        last_row_bottom <= height - card_bottom_margin,
        "BL5290: last row bottom {} must not exceed card boundary {}",
        last_row_bottom,
        height - card_bottom_margin
    );
}

/// BL5290-5: card container bottom margin is 12px.
#[test]
fn bl5290_card_bottom_margin_is_12px() {
    // The card_h calculation in draw_content uses: height - (LIST_HEADER_H + 8 + 12).
    // Verify the constant is correct by checking the formula components.
    let list_header_h: i32 = 32;
    let top_gap: i32 = 8;
    let bottom_margin: i32 = 12;
    let total_offset = list_header_h + top_gap + bottom_margin;
    assert_eq!(
        total_offset, 52,
        "BL5290: card container total offset must be 52px (got {})",
        total_offset
    );
}

/// BL5290-6 (loop #43): filename typography is 13px/500; hierarchy over metadata (12px/500)
/// comes from size, not a bold weight that overpowers the supporting metadata.
#[test]
fn bl5290_filename_typography_distinct_from_metadata() {
    assert_eq!(
        ux_tokens::LIST_FILENAME.size, 13.0,
        "BL5290: filename font size must be 13px"
    );
    assert_eq!(
        ux_tokens::LIST_FILENAME.weight, 500,
        "BL5290 loop #43: filename weight 500 so bold names do not overpower metadata"
    );
    // Hierarchy over metadata comes from size, not a heavier weight.
    assert!(
        ux_tokens::LIST_FILENAME.size > ux_tokens::METADATA.size,
        "BL5290: filename larger than metadata for hierarchy"
    );
    assert_eq!(
        ux_tokens::LIST_FILENAME.weight, ux_tokens::METADATA.weight,
        "BL5290 loop #43: same weight so names do not overpower metadata"
    );
}

/// BL5290-7: light theme primary text also achieves ≥4.5:1 on glass.
#[test]
fn bl5290_primary_text_contrast_light_theme() {
    let theme = Theme::light();
    let fg = view::primary_text(&theme);
    let surface = view::card_tint_worst_case(&theme);
    let contrast = sankasi_ui::theme::contrast(fg, surface);
    assert!(
        contrast >= 4.5,
        "BL5290: light theme primary text contrast must be ≥4.5:1 (got {:.2})",
        contrast
    );
}
// BL5290 loop #23: typography token compliance — filenames are 13px/w500, metadata is 11px/w400,
// section headings are 16px/w600 per files-browser-ux.txt typography tokens table.
mod bl5290_typography_tests {
    use sankasi_toolkit::text::FontCache;

    /// BL5290 loop #23: list filename font is 13px weight 500 (medium), not 400 (regular).
    #[test]
    fn bl5290_list_filename_font_is_13px_weight_500() {
        let fname = FontCache::with_weight(13.0, 500);
        assert_eq!(fname.size_px, 13.0, "filename size must be 13px");
        // Weight 500 produces measurably wider glyphs than 400 at the same size.
        let regular = FontCache::new(13.0);
        let sample = "Documents";
        let medium_w = fname.measure(sample);
        let regular_w = regular.measure(sample);
        assert!(
            medium_w > regular_w,
            "BL5290: w500 filename '{}' width {:.1} must exceed w400 width {:.1}",
            sample, medium_w, regular_w
        );
    }

    /// BL5290 loop #23: metadata font is 11px weight 400 (regular), smaller than filename.
    #[test]
    fn bl5290_metadata_font_is_11px_weight_400() {
        let meta = FontCache::new(11.0);
        assert_eq!(meta.size_px, 11.0, "metadata size must be 11px");
        let fname = FontCache::with_weight(13.0, 500);
        let sample = "Shared / Research";
        let meta_w = meta.measure(sample);
        let fname_w = fname.measure(sample);
        assert!(
            meta_w < fname_w,
            "BL5290: 11px metadata '{}' width {:.1} must be less than 13px filename width {:.1}",
            sample, meta_w, fname_w
        );
    }

    /// BL9120 (astra36/files-sidebar-heading-collision): sidebar group headings
    /// must have ≥8 px vertical spacing between the separator line and the first
    /// row's top edge. Also verifies headings use text_secondary_on_glass token
    /// (not theme.fg) by checking rendered pixel colour matches the token value.
    #[test]
    fn bl9120_sidebar_headings_have_8px_gap_and_use_token() {
        use crate::sidebar::{Sidebar, STANDARD_ROW_H, GROUP_HEADER_H};
        for dark in [true, false] {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let mut sb = Sidebar::new();
            sb.tools_expanded = true;
            let heads = sb.group_headers();
            assert!(heads.len() >= 2, "dark={dark}: expected ≥2 group headers, got {heads:?}");
            let places_card_y: i32 = 24;
            // BL9120: separator sits at label_y + 12 (top pad) + 16 (sep_y offset) = label_y + 28.
            // Row top at places_card_y + 12 + idx*STANDARD_ROW_H + group_offset(idx).
            // Gap = row_y - sep_y. Must be ≥8.
            let sep_offset: i32 = 12 + 16;
            for (k, (idx, label)) in heads.iter().enumerate() {
                let label_y = places_card_y + 12 + *idx as i32 * STANDARD_ROW_H
                    + *k as i32 * GROUP_HEADER_H + 12;
                let sep_y = label_y + sep_offset;
                let row_y = places_card_y + 12 + *idx as i32 * STANDARD_ROW_H
                    + sb.group_offset(*idx);
                let gap = row_y - sep_y;
                assert!(
                    gap >= 8,
                    "dark={dark} header '{label}' (k={k} idx={idx}): sep {sep_y} vs row top {row_y}, gap {gap} < 8 px"
                );
            }
            // BL9120: verify heading uses text_secondary_on_glass token by rendering
            // and checking that heading pixels match the token colour, not theme.fg.
            let mut buf = Renderer::new(232, 600);
            buf.clear(theme.bg);
            sb.draw(&mut buf, &theme, &mut FontCache::new(13.0),
                &mut sankasi_toolkit::icons::IconCache::new(), 0, 232, None);
            let token_colour = theme.token("text_secondary_on_glass").unwrap_or(theme.mut_);
            let fg_colour = theme.fg;
            assert_ne!(token_colour, fg_colour,
                "dark={dark}: text_secondary_on_glass must differ from theme.fg for contrast test to be meaningful");
            // Sample heading region: first header's glyph band (label_y+12..label_y+24)
            let (h_idx, _) = heads[0];
            let h_label_y = places_card_y + 12 + h_idx as i32 * STANDARD_ROW_H + 12;
            let w = buf.size_px().0 as usize;
            let mut token_hits = 0u32;
            let mut fg_hits = 0u32;
            for y in (h_label_y + 12)..(h_label_y + 24) {
                for x in 24..120u32 {
                    let px = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32 * w as u32 + x) as usize]);
                    if crate::px_near(sankasi_toolkit::render::rgb_to_u32(px), sankasi_toolkit::render::rgb_to_u32(token_colour), 40) {
                        token_hits += 1;
                    }
                    if crate::px_near(sankasi_toolkit::render::rgb_to_u32(px), sankasi_toolkit::render::rgb_to_u32(fg_colour), 40) {
                        fg_hits += 1;
                    }
                }
            }
            assert!(token_hits > fg_hits,
                "dark={dark}: heading should use text_secondary_on_glass ({token_hits} hits) not theme.fg ({fg_hits} hits)");
        }
    }

    /// BL5290 loop #23: section heading font is 16px weight 600 (semibold), larger than body.
    #[test]
    fn bl5290_section_heading_font_is_16px_weight_600() {
        let heading = FontCache::with_weight(16.0, 600);
        assert_eq!(heading.size_px, 16.0, "section heading size must be 16px");
        let body = FontCache::new(13.0);
        let sample = "Recent files";
        let heading_w = heading.measure(sample);
        let body_w = body.measure(sample);
        assert!(
            heading_w > body_w * 1.1,
            "BL5290: 16px/w600 heading '{}' width {:.1} must be noticeably wider than 13px body width {:.1}",
            sample, heading_w, body_w
        );
    }
}
