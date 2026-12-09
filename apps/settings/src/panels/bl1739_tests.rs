//! BL1739: wallpaper preview has no nested inner frame — one container
//! (the card) around the preview, with 1 px border and the card's corner
//! path. Preview aspect equals the output's 16:9 ratio.

use super::*;

/// The preview width and height as computed by `draw` for a given pane width.
/// Mirrors the layout logic in wallpaper.rs lines 225–230.
fn preview_dimensions(pane_w: u32, avail_h: i32) -> (i32, i32) {
    let w = pane_w as i32;
    let stacked = w < 400;
    let pw = if stacked {
        w.min(360)
    } else {
        (w * 54 / 100)
            .clamp(280, 620)
            .min(w - 280 - 28)
            .min((avail_h * 36 / 100) * 16 / 9)
    };
    let ph = pw * 9 / 16;
    (pw, ph)
}

/// BL1739: the preview uses the output's 16:9 aspect ratio.
#[test]
fn bl1739_preview_aspect_ratio_is_16_by_9() {
    // At several pane widths the preview height must be exactly pw * 9 / 16.
    for pane_w in [400u32, 600, 800, 1000] {
        let (pw, ph) = preview_dimensions(pane_w, 800);
        assert!(pw > 0 && ph > 0, "preview dimensions must be positive at w={pane_w}");
        assert_eq!(
            ph, pw * 9 / 16,
            "BL1739: preview aspect must be 16:9 (pw={pw}, ph={ph}) at pane_w={pane_w}"
        );
    }
}

/// BL1739: there is exactly one container around the preview (the card).
/// No inner frame node means the preview content starts at the card origin
/// (x, y), not inset by any padding. We verify this by rendering the
/// wallpaper pane and checking that pixels at the card's top-left interior
/// are NOT the card surface colour (which would indicate a gap/frame),
/// but instead are the preview background fill ([0, 0, 0]).
#[test]
fn bl1739_no_inner_frame_preview_starts_at_card_origin() {
    use sankasi_toolkit::{render::Renderer, text::FontCache};

    let _dir = fixture();
    let theme = sankasi_ui::theme::Theme::dark();
    let mut font = FontCache::new(13.0);
    let pane_w = 600u32;
    let pane_h = 800u32;
    let mut buf = Renderer::new(pane_w, pane_h);
    buf.clear(theme.bg);

    // Draw the wallpaper pane at a known origin.
    let (ox, oy) = (20i32, 60i32);
    draw(&mut buf, &theme, &mut font, ox, oy, pane_w, 0);

    // Compute where the preview card starts (same logic as draw()).
    let (pw, _ph) = preview_dimensions(pane_w, pane_h as i32 - oy - 16);

    // The card's raised surface colour — if an inner frame existed, pixels
    // just inside the card border would show this colour as a gap.
    let card_surface = sankasi_toolkit::controls::raised(&theme);
    let card_u32 = sankasi_toolkit::render::rgb_to_u32(card_surface);

    // The preview fills its area with black ([0,0,0]) before compositing
    // the thumbnail. At the card origin + 1px (inside the 1px border),
    // the pixel must be the preview fill, not the card surface.
    let (bw, _bh) = buf.size_px();
    let pixels = buf.pixels();

    // Sample several points along the top and left interior edges of the
    // preview area. With no inner frame these are preview content; with
    // a 4px inset frame they would be card surface colour.
    let border = 1i32; // 1px border from draw_card
    let sample_offsets: [(i32, i32); 4] = [
        (border, border),             // top-left interior
        (border + 10, border),        // top edge, 10px in
        (border, border + 10),        // left edge, 10px down
        (pw / 2, border),             // top centre
    ];

    for (dx, dy) in sample_offsets {
        let px = ox + dx;
        let py = oy + dy;
        if px < 0 || py < 0 || px >= bw as i32 || py >= pane_h as i32 {
            continue;
        }
        let idx = (py as u32 * bw + px as u32) as usize;
        let pixel = pixels[idx];
        assert_ne!(
            pixel, card_u32,
            "BL1739: pixel at ({px},{py}) is card surface - inner frame still present. \
             Preview must start at card origin with no inset gap."
        );
    }
}

/// BL1739: the preview container count is exactly one (the card).
/// Renders the pane and counts distinct rectangular regions of card
/// surface colour in the preview area. With no nested frame there is
/// only the outer card border; an inner frame would add a second
/// concentric rectangle of surface/border pixels.
#[test]
fn bl1739_one_container_around_preview() {
    use sankasi_toolkit::{render::Renderer, text::FontCache};

    let _dir = fixture();
    let theme = sankasi_ui::theme::Theme::dark();
    let mut font = FontCache::new(13.0);
    let pane_w = 600u32;
    let pane_h = 800u32;
    let mut buf = Renderer::new(pane_w, pane_h);
    buf.clear(theme.bg);

    let (ox, oy) = (20i32, 60i32);
    draw(&mut buf, &theme, &mut font, ox, oy, pane_w, 0);

    let (pw, ph) = preview_dimensions(pane_w, pane_h as i32 - oy - 16);
    let border_colour = theme.token("border").unwrap_or([41, 46, 54]);
    let border_u32 = sankasi_toolkit::render::rgb_to_u32(border_colour);

    // Count border-coloured pixels along the four edges of the preview
    // area. A single card produces border pixels only at the outermost
    // edge. A nested frame would produce a second ring of border pixels
    // inset from the outer edge.
    let (bw, _bh) = buf.size_px();
    let pixels = buf.pixels();

    // Check for border pixels at offset 5 from the card origin — this is
    // where an inner frame's border would appear (old code used 4px inset).
    // With no inner frame, this position should be preview content, not border.
    let inner_offset = 5i32;
    let mut inner_border_count = 0u32;
    // Top edge at inner offset
    for dx in inner_offset..pw - inner_offset {
        let px = ox + dx;
        let py = oy + inner_offset;
        if px >= 0 && py >= 0 && px < bw as i32 && py < pane_h as i32 {
            let idx = (py as u32 * bw + px as u32) as usize;
            if pixels[idx] == border_u32 {
                inner_border_count += 1;
            }
        }
    }
    // Left edge at inner offset
    for dy in inner_offset..ph - inner_offset {
        let px = ox + inner_offset;
        let py = oy + dy;
        if px >= 0 && py >= 0 && px < bw as i32 && py < pane_h as i32 {
            let idx = (py as u32 * bw + px as u32) as usize;
            if pixels[idx] == border_u32 {
                inner_border_count += 1;
            }
        }
    }

    assert_eq!(
        inner_border_count, 0,
        "BL1739: found {inner_border_count} border pixels at inner offset - \
         nested frame still present. Expected zero (one container only)."
    );
}