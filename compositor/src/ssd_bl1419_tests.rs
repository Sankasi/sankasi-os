//! BL1419 (compositor, high): window title bar must not display app name (WN1 rule). The SSD renders no title text; a headless
//! render of the title bar with a known window title asserts that the title text zone (right of the control buttons) contains
//! no pixels matching the SsdLook title or glyph colours. Both dark and light themes are tested at 1x and 2x scale.

use super::*;
use crate::shell::{draw_ssd_at, SsdLook};

/// Render the SSD title bar for a window with the given title into a pixel buffer and return it along with dimensions and look.
fn render_titlebar(title: &str, focused: bool, dark: bool, scale: u32) -> (Vec<u8>, u32, u32, SsdLook) {
    let _home = crate::home_guard();
    let (mut state, id) = super::tests::test_state_with_window(focused);
    // Set a distinctive window title that would be visible if rendered as text.
    state.windows.get_mut(&id).unwrap().title = title.into();
    let ws = &state.windows[&id];
    let tb = titlebar_rect(ws);
    let (w, h) = (tb.width * scale, tb.height * scale);
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let look = SsdLook::for_windows(&crate::theme::Theme::default(), dark);
    draw_ssd_at(&mut pixels, w, h, ws, scale, (tb.x, tb.y), &look);
    // BL3375: the Always on top pin is a control, not title text: clear its target so the scan sees only what is not a control
    let pin = pin_button_rect(ws);
    for y in 0..h {
        for x in ((pin.x - tb.x) as u32 * scale)..(((pin.x - tb.x) as u32 + pin.width) * scale).min(w) {
            let i = ((y * w + x) * 4) as usize;
            pixels[i..i + 4].copy_from_slice(&[0, 0, 0, 0]);
        }
    }
    (pixels, w, h, look)
}

/// The title text zone starts after the rightmost control button and extends to the right edge of the title bar,
/// vertically centred in the bar. Returns (x_start, y_start, width, height) in pixel coordinates.
fn title_text_zone(w: u32, h: u32, scale: u32) -> (u32, u32, u32, u32) {
    // Controls occupy roughly the left 100 px (3 buttons × ~28 px step + margin) at 1x.
    // The title text zone is everything right of that, vertically in the middle third of the bar.
    let controls_right = 110 * scale;
    let zone_x = controls_right;
    let zone_w = w.saturating_sub(zone_x).saturating_sub(8 * scale); // 8 px right margin
    let zone_h = h / 3;
    let zone_y = h / 3; // middle third
    (zone_x, zone_y, zone_w.max(1), zone_h.max(1))
}

/// Count pixels in the zone whose colour matches any of the candidate text colours within tolerance.
/// If the SSD were rendering title text, these colours would appear as glyph pixels.
fn text_colour_pixel_count(
    pixels: &[u8],
    w: u32,
    zone: (u32, u32, u32, u32),
    candidates: &[[u8; 3]],
    tolerance: i32,
) -> u32 {
    let (zx, zy, zw, zh) = zone;
    let mut count = 0u32;
    for y in zy..zy + zh {
        for x in zx..zx + zw {
            let idx = ((y * w + x) * 4) as usize;
            if idx + 2 >= pixels.len() {
                continue;
            }
            let pr = pixels[idx] as i32;
            let pg = pixels[idx + 1] as i32;
            let pb = pixels[idx + 2] as i32;
            for c in candidates {
                let dr = (pr - c[0] as i32).abs();
                let dg = (pg - c[1] as i32).abs();
                let db = (pb - c[2] as i32).abs();
                if dr <= tolerance && dg <= tolerance && db <= tolerance {
                    count += 1;
                    break;
                }
            }
        }
    }
    count
}

#[test]
fn bl1419_ssd_title_bar_renders_no_title_text_glyphs_in_either_theme_at_1x_and_2x() {
    // A long, distinctive title that would produce many visible glyphs if rendered.
    let title = "Document - Untitled Spreadsheet Application Window";
    for dark in [true, false] {
        for scale in [1u32, 2u32] {
            let (pixels, w, h, look) = render_titlebar(title, true, dark, scale);
            let zone = title_text_zone(w, h, scale);
            assert!(
                zone.2 > 20 * scale,
                "title text zone must be wide enough to detect glyphs: {zone:?} at scale {scale}"
            );
            // Check for any pixel matching the title or glyph colours (active theme).
            // Anti-aliased text would produce pixels near these colours.
            let candidates = [look.title, look.glyph, look.glyph_hover];
            let glyph_pixels = text_colour_pixel_count(&pixels, w, zone, &candidates, 12);
            assert_eq!(
                glyph_pixels, 0,
                "BL1419: title bar contains {glyph_pixels} pixels matching title/glyph colours \
                 in the title text zone - title text may be rendering. dark={dark} scale={scale} zone={zone:?}"
            );
        }
    }
}

#[test]
fn bl1419_ssd_inactive_title_bar_also_renders_no_title_text() {
    let title = "Inactive Window With A Long Descriptive Title";
    for dark in [true, false] {
        let (pixels, w, h, look) = render_titlebar(title, false, dark, 1);
        let zone = title_text_zone(w, h, 1);
        // Check inactive title and glyph colours too.
        let candidates = [
            look.title,
            look.title_inactive,
            look.glyph,
            look.glyph_inactive,
        ];
        let glyph_pixels = text_colour_pixel_count(&pixels, w, zone, &candidates, 12);
        assert_eq!(
            glyph_pixels, 0,
            "BL1419: inactive title bar contains {glyph_pixels} pixels matching title/glyph colours - \
             title text may be rendering. dark={dark}"
        );
    }
}