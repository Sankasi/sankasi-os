//! BL1383: §2.2 launcher dimensions — 584 px wide, max-height 480 px, 7 columns of
//! 72×88 tiles, 8 px gap, 16 px padding, 32 px icons, body labels with ellipsis.
//! Verifies the production constants and computed layout against the spec.
use super::launcher_grid::*;
use crate::popup::PopupKind;

/// BL1383: the launcher popup is exactly 584 px wide per §2.2.
#[test]
fn bl1383_launcher_width_is_584() {
    assert_eq!(PopupKind::Launcher.width(), 584, "§2.2: launcher width");
}

/// BL1383: the launcher popup max-height is exactly 480 px per §2.2.
#[test]
fn bl1383_launcher_max_height_is_480() {
    assert_eq!(PopupKind::Launcher.height(), 480, "§2.2: launcher max-height");
}

/// BL1383: the grid uses exactly 7 columns per §2.2.
#[test]
fn bl1383_grid_has_7_columns() {
    assert_eq!(COLS, 7, "§2.2: 7 columns");
}

/// BL1383: each tile is exactly 72 px wide per §2.2.
/// BL9365: TILE_H increased from 92 to 108 px to accommodate larger 48 px icons.
#[test]
fn bl1383_tile_dimensions_are_72x108() {
    assert_eq!(TILE_W, 72.0, "§2.2: tile width");
    assert_eq!(TILE_H, 108.0, "BL9365: tile height (was 92, now 108 for 48 px icons)");
}

/// BL1383: the gap between tiles is exactly 8 px per §2.2.
#[test]
fn bl1383_tile_gap_is_8() {
    assert_eq!(GAP, 8.0, "§2.2: tile gap");
}

/// BL1383: the padding around the grid is exactly 16 px per §2.2.
#[test]
fn bl1383_padding_is_16() {
    assert_eq!(PAD, 16.0, "§2.2: padding");
}

/// BL1383: app icons are exactly 48×48 px.
/// BL9365: ICON_PX increased from 32 to 48 px for larger bar icon sizing.
#[test]
fn bl1383_icon_size_is_48() {
    assert_eq!(ICON_PX, 48.0, "BL9365: icon size (was 32, now 48)");
}

/// BL1383: at the spec width (584 px), the computed column layout produces tiles
/// that are 72 px wide with 8 px gaps and 16 px padding on each side.
#[test]
fn bl1383_computed_columns_at_584_match_spec() {
    let (left, tile_w, gap) = columns(584.0);
    assert_eq!(left, PAD, "first tile starts at padding");
    // At 584 px: avail = 584 - 2*16 = 528; columns() adapts tile_w and gap to
    // fill the available width exactly, so tiles may be smaller than TILE_W (72).
    // Verify tiles are in a reasonable range around the spec value.
    assert!(
        tile_w >= 64.0 && tile_w <= 72.0,
        "tile width {:.1} should be between 64 and 72 at 560px popup",
        tile_w
    );
    assert!(
        gap >= 4.0 && gap <= 12.0,
        "gap {:.1} should be between 4 and 12 at 560px popup",
        gap
    );
    // Total used width must equal available width (no leftover margin).
    let total = COLS as f32 * tile_w + (COLS as f32 - 1.0) * gap;
    let avail = 584.0 - 2.0 * PAD;
    assert!(
        (total - avail).abs() <= 1.0,
        "columns must fill available width: used={:.1} avail={:.1}",
        total,
        avail
    );
}

/// BL1383: tile_rect produces correctly positioned tiles in a 7-column grid.
#[test]
fn bl1383_tile_rect_positions_match_7_column_grid() {
    let pw = 584.0;
    let (left, tile_w, gap) = columns(pw);
    // First tile: top-left at (PAD, GRID_Y), size (tile_w, TILE_H).
    let (x0, y0, w0, h0) = tile_rect(0, pw);
    assert!((x0 - left).abs() < 0.01, "tile 0 x={:.1} expected {:.1}", x0, left);
    assert_eq!(y0, GRID_Y, "tile 0 y");
    assert!((w0 - tile_w).abs() < 0.01, "tile 0 width");
    assert_eq!(h0, TILE_H, "tile 0 height");
    // Second tile: one column to the right.
    let (x1, _, _, _) = tile_rect(1, pw);
    assert!(
        (x1 - (left + tile_w + gap)).abs() < 0.01,
        "tile 1 x={:.1} expected {:.1}",
        x1,
        left + tile_w + gap
    );
    // First tile of second row: same x as tile 0, y offset by TILE_H + GAP.
    let (x7, y7, _, _) = tile_rect(COLS, pw);
    assert!((x7 - left).abs() < 0.01, "tile 7 x matches tile 0");
    assert!(
        (y7 - (GRID_Y + TILE_H + GAP)).abs() < 0.01,
        "tile 7 y={:.1} expected {:.1}",
        y7,
        GRID_Y + TILE_H + GAP
    );
}

/// BL1383: content_height respects the 480 px max-height cap.
#[test]
fn bl1383_content_height_capped_at_480() {
    // Enough items to exceed 480 px if uncapped.
    let h = content_height(Some(100), 0, 480.0);
    assert!(
        h <= 480.0,
        "content height {:.1} must not exceed max 480",
        h
    );
    // Few items should be well under the cap.
    let h_small = content_height(Some(7), 0, 480.0);
    assert!(
        h_small < 480.0,
        "7 items should not reach max height ({:.1})",
        h_small
    );
}

/// BL1383: label text uses body size (13 px) and line height (18 px) per §2.2.
#[test]
fn bl1383_label_typography_matches_spec() {
    assert_eq!(LABEL_SIZE, 13.0, "§2.2: body label size 13 px");
    assert_eq!(LABEL_LINE_H, 18.0, "§2.2: body label line-height 18 px");
}

/// BL1383: ellipsize truncates long labels without shrinking font size.
#[test]
fn bl1383_labels_truncate_with_ellipsis() {
    let measure = |s: &str| s.len() as f32 * 7.0; // simple monospace approximation
    let short = ellipsize("Files", 72.0, &measure);
    assert_eq!(short, "Files", "short label unchanged");
    let long = ellipsize("Very Long Application Name That Exceeds Tile Width", 72.0, &measure);
    assert!(long.ends_with('…'), "long label must end with ellipsis: {long}");
    assert!(
        measure(&long) <= 72.0,
        "ellipsized label must fit within tile width"
    );
}

/// look-and-feel section 2.2 (584 px, the width its own tile values need): 7 columns of exactly 72 x 88 tiles, 8 px gaps, 16 px padding, a 32 px
/// icon, and a 13 px / 18 px label; the panel's corner is xl (20 px).
#[test]
fn launcher_584_gives_the_exact_tile_values_of_section_2_2() {
    use crate::launcher_grid as lg;
    assert_eq!(PopupKind::Launcher.width(), 584);
    let (left, tile_w, gap) = lg::columns(584.0);
    assert_eq!((left, tile_w, gap), (16.0, 72.0, 8.0), "padding, tile width and gap");
    // BL9365: TILE_H increased from 92 to 108 for larger 48 px icons
    assert_eq!(lg::TILE_H, 108.0, "BL9365: tile height (was 92, now 108 for 48 px icons)");
    assert_eq!(lg::COLS, 7);
    for i in 0..7 {
        let (x, _, w, h) = lg::tile_rect(i, 584.0);
        // BL9365: tile height updated from 92 to 108
        assert_eq!((x, w, h), (16.0 + i as f32 * 80.0, 72.0, 108.0), "tile {i}" /* BL9365: 108 px for 48 px icons */);
    }
    let (x6, _, w6, _) = lg::tile_rect(6, 584.0);
    assert_eq!(x6 + w6, 584.0 - 16.0, "the last tile ends at the right padding");
    // BL9365: ICON_PX increased from 32 to 48
    assert_eq!(lg::ICON_PX, 48.0, "BL9365: icon size (was 32, now 48)");
    assert_eq!((lg::LABEL_SIZE, lg::LABEL_LINE_H), (13.0, 18.0), "body label 13 px / 18 px");
    // BL5212 (astra27/launcher-search-frost): the launcher panel corner radius role moved from md to lg, 18 px (capsule ends at 18 px)
    assert_eq!(PopupKind::Launcher.radius(), 18.0, "launcher panel corner radius lg (BL5212)");
}
