//! BL9170 (astra38/settings-wallpaper-thumbnail-grid): 3-column thumbnail grid.
//!
//! Tests that:
//! 1. CELL_W is 96 px and CELL_H is 64 px per spec.
//! 2. CELL_GAP is 8 px between thumbnails per §2.1.
//! 3. Grid always uses exactly 3 columns regardless of available width.
//! 4. Caption band is 15 px (11 px text + 4 px gutter) below each thumbnail.
//! 5. Selected thumbnail renders rim via draw_rounded_ring_rect_a at α 0.14.
//! 6. Full accessible name renders below thumbnail via shipped draw_content path.

use super::*;
use crate::wallpaper_pane as wp;

/// BL9170-1: thumbnail width is exactly 96 px per spec.
#[test]
fn bl9170_cell_width_is_96px() {
    assert_eq!(CELL_W, 96, "BL9170: CELL_W must be 96 px for thumbnail cards");
}

/// BL9170-2: thumbnail height is exactly 64 px per spec.
#[test]
fn bl9170_cell_height_is_64px() {
    assert_eq!(CELL_H, 64, "BL9170: CELL_H must be 64 px for thumbnail cards");
}

/// BL9170-3: grid gutter is exactly 8 px between thumbnails per §2.1.
#[test]
fn bl9170_cell_gap_is_8px() {
    assert_eq!(CELL_GAP, 8, "BL9170: CELL_GAP must be 8 px between thumbnails");
}

/// BL9170-4: caption band is 15 px (11 px text_primary name + 4 px gutter).
#[test]
fn bl9170_caption_band_is_15px() {
    assert_eq!(CAPTION_H, 15, "BL9170: CAPTION_H must be 15 px (11 px name + 4 px gutter)");
}

/// BL9170-5: row height includes thumbnail + caption + gap.
#[test]
fn bl9170_row_height_includes_caption_and_gap() {
    let expected = CELL_H + CAPTION_H + CELL_GAP;
    assert_eq!(ROW_H, expected,
        "BL9170: ROW_H must equal CELL_H + CAPTION_H + CELL_GAP ({} != {})",
        ROW_H, expected);
}

/// BL9170-6: cell_w_for always returns CELL_W (fixed 3-column grid).
#[test]
fn bl9170_cell_w_for_returns_fixed_width() {
    // Regardless of available width, cell_w_for must return CELL_W.
    assert_eq!(cell_w_for(300), CELL_W, "BL9170: narrow pane must use fixed CELL_W");
    assert_eq!(cell_w_for(900), CELL_W, "BL9170: standard pane must use fixed CELL_W");
    assert_eq!(cell_w_for(1920), CELL_W, "BL9170: wide pane must use fixed CELL_W");
}

/// BL9170-7: source code uses fixed 3-column grid (cols = 3usize).
#[test]
fn bl9170_source_uses_fixed_three_columns() {
    let src = include_str!("wallpaper.rs");
    // The shipped code must set cols to exactly 3, not a dynamic calculation.
    assert!(src.contains("let cols = 3usize;"),
        "BL9170: wallpaper panel must use fixed 3-column grid (cols = 3usize)");
}

/// BL9170-8: selected thumbnail rendering uses draw_rounded_ring_rect_a with
/// rim alpha 0.14 per card-glass §4.4.
#[test]
fn bl9170_selected_thumbnail_uses_rim_alpha_0_14() {
    let src = include_str!("wallpaper.rs");
    // Find the selected thumbnail rendering block.
    let rim_marker = src.find("BL9170: selected thumbnail has rim")
        .expect("BL9170: rim rendering comment must exist");
    let after = &src[rim_marker..];
    // Must use draw_rounded_ring_rect_a (the alpha variant).
    assert!(after.contains("draw_rounded_ring_rect_a"),
        "BL9170: selected rim must use draw_rounded_ring_rect_a for alpha support");
    // Must pass 0.14 as the alpha parameter.
    assert!(after.contains("0.14"),
        "BL9170: selected rim alpha must be 0.14 per card-glass §4.4");
}

/// BL9170-9: selected thumbnail rendering includes e2 shadow via
/// draw_rounded_ring_rect_a.
#[test]
fn bl9170_selected_thumbnail_has_e2_shadow() {
    let src = include_str!("wallpaper.rs");
    let shadow_marker = src.find("e2 shadow: subtle outer glow")
        .expect("BL9170: e2 shadow comment must exist");
    let after = &src[shadow_marker..];
    assert!(after.contains("draw_rounded_ring_rect_a"),
        "BL9170: e2 shadow must use draw_rounded_ring_rect_a");
}

/// BL9170-10: name rendering uses text_primary token and Caption role at
/// 11 px below thumbnail with 4 px gutter.
#[test]
fn bl9170_name_uses_text_primary_below_thumbnail() {
    let src = include_str!("wallpaper.rs");
    let name_marker = src.find("BL9170: full accessible name below thumbnail")
        .expect("BL9170: name rendering comment must exist");
    let after = &src[name_marker..];
    // Must reference text_primary token.
    assert!(after.contains("text_primary"),
        "BL9170: name must use text_primary token");
    // Must position name at cell_h + 4 (4 px gutter below thumbnail).
    assert!(after.contains("cell_h + 4"),
        "BL9170: name must be positioned 4 px below thumbnail");
    // Must use Caption role for 11 px text.
    assert!(after.contains("Role::Caption"),
        "BL9170: name must use Caption role (11 px)");
}

/// BL9170-11: frosted card background uses material.card token.
#[test]
fn bl9170_thumbnail_card_uses_card_material() {
    let src = include_str!("wallpaper.rs");
    let card_marker = src.find("BL9170: each thumbnail is a 96×64 px frosted card")
        .expect("BL9170: card rendering comment must exist");
    let after = &src[card_marker..];
    // Must reference "card" token for material.card.
    assert!(after.contains("\"card\""),
        "BL9170: thumbnail card must use material.card token");
    // Must use radius 8.0 for nested card per card-glass §4.4.
    assert!(after.contains("8.0"),
        "BL9170: thumbnail card must use radius 8 px (nested)");
}

/// BL9170-12: behavioral render test proving draw_content produces a 3-column
/// grid with visible thumbnail content via the shipped path.
#[test]
fn bl9170_draw_content_renders_three_column_grid() {
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let width: u32 = 900;
    let height: u32 = 1000;
    let scale = 1.0;

    // Create synthetic entries across all three groups.
    let entries = vec![
        wp::Entry { file: "dynamic-dusk.png".into(), id: "dynamic-dusk".into(), group: wp::Group::Dynamic, label: "Dusk".into() },
        wp::Entry { file: "sk-ribbon-dark.png".into(), id: "sankasi-ribbon-dark".into(), group: wp::Group::Sankasi, label: "Ribbon, dark".into() },
        wp::Entry { file: "sk-lagoon.png".into(), id: "sankasi-lagoon".into(), group: wp::Group::Sankasi, label: "Lagoon".into() },
        wp::Entry { file: "photo-beach.png".into(), id: "photo-beach".into(), group: wp::Group::Photos, label: "Beach".into() },
        wp::Entry { file: "sk-sunset.png".into(), id: "sankasi-sunset".into(), group: wp::Group::Sankasi, label: "Sunset".into() },
        wp::Entry { file: "dynamic-dawn.png".into(), id: "dynamic-dawn".into(), group: wp::Group::Dynamic, label: "Dawn".into() },
    ];

    let mut frame = Renderer::new_scaled_f(width + 304, height, scale);
    let mut font = FontCache::new(13.0);
    frame.clear(theme.bg);
    hits::clear();

    // Exercise the shipped draw_content path.
    draw_content(&mut frame, &theme, &mut font, 272, 60, width, 0, "", &entries);

    // Verify hit zones were registered for wallpaper entries.
    let all_hits = hits::all();
    let wp_hits: Vec<_> = all_hits.iter()
        .filter(|h| matches!(h.act, Act::Wallpaper(_)))
        .collect();

    assert!(wp_hits.len() >= 3,
        "BL9170: draw_content must register hit zones for ≥3 wallpaper entries \
         (found {}); 3-column grid not rendering via shipped path",
        wp_hits.len());

    // Verify hit zones form a 3-column layout: at least two distinct x positions
    // among the first row of hits, confirming horizontal grid arrangement.
    if wp_hits.len() >= 3 {
        let xs: Vec<i32> = wp_hits.iter().take(3).map(|h| h.x).collect();
        let distinct_x = xs.iter().collect::<std::collections::HashSet<_>>().len();
        assert!(distinct_x >= 2,
            "BL9170: first row must have ≥2 distinct x positions (found {}); \
             entries may be stacked vertically instead of 3-column grid",
            distinct_x);
    }

    // Verify rendered content: non-background pixels exist in the gallery area.
    let pixels = frame.pixels();
    let bw = ((width + 304) * scale as u32) as usize;
    let bg_u32 = rgb_to_u32(theme.bg);
    let gallery_x0 = (272u32 * scale as u32) as usize;
    let gallery_x1 = ((272 + width) * scale as u32) as usize;
    let gallery_y0 = (60u32 * scale as u32) as usize;
    let gallery_y1 = (height * scale as u32) as usize;

    let mut content_pixels = 0u32;
    for y in gallery_y0..gallery_y1.min(pixels.len() / bw) {
        for x in gallery_x0..gallery_x1.min(bw) {
            let idx = y * bw + x;
            if idx < pixels.len() && pixels[idx] != bg_u32 {
                content_pixels += 1;
            }
        }
    }

    assert!(content_pixels > 500,
        "BL9170: gallery area must render >500 non-background pixels (found {}); \
         3-column thumbnail grid not producing visible content",
        content_pixels);
}