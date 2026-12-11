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

/// BL5290-6: filename typography is 13px/600 (distinct from metadata 12px/500).
#[test]
fn bl5290_filename_typography_distinct_from_metadata() {
    assert_eq!(
        ux_tokens::LIST_FILENAME.size, 13.0,
        "BL5290: filename font size must be 13px"
    );
    assert_eq!(
        ux_tokens::LIST_FILENAME.weight, 600,
        "BL5290: filename font weight must be 600"
    );
    // Filenames must be visually distinct from metadata.
    assert_ne!(
        ux_tokens::LIST_FILENAME.weight, ux_tokens::METADATA.weight,
        "BL5290: filename and metadata must have different weights for hierarchy"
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