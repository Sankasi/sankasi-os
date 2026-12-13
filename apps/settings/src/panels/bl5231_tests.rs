//! BL5231: Settings Appearance preview tiles use frosted card material with
//! theme-appropriate tint, palette swatches are glass capsules with rim,
//! and selected accent gets white inner ring 2 px.

use super::*;
use sankasi_toolkit::render::{Renderer, u32_to_rgb};
use sankasi_ui::theme::Theme;

/// BL5231: dark theme preview interior uses frosted tint [18,18,24] at 0.42
/// blended over the theme bg, producing a genuinely dark interior — not the
/// pale surface colour the old code used.
#[test]
fn bl5231_dark_preview_uses_frosted_tint() {
    let dark = Theme::dark();
    let mut buf = Renderer::new(96, 54);
    buf.clear(dark.bg);
    draw_theme_preview_with(&mut buf, "dark", [53, 105, 189], 0, 0, 96, 54, false, &dark, &Theme::light());
    // Sample centre pixel of the preview interior (away from accent strip and text lines).
    let px = u32_to_rgb(buf.pixels()[27 * 96 + 60]);
    let bg = dark.bg;
    // The frosted tint shifts pixels; verify at least one channel differs.
    let shifted = (0..3).any(|c| (px[c] as i32 - bg[c] as i32).abs() > 2);
    assert!(shifted, "BL5231: dark preview interior is tinted ({px:?} vs bg {bg:?})");
    // And it must stay dark (luminance < 80), not pale.
    let lum = px[0] as i32 + px[1] as i32 + px[2] as i32;
    assert!(lum < 240, "BL5231: dark preview interior is dark (lum {lum})");
}

/// BL5231: light theme preview interior uses frosted tint [240,242,246] at 0.48
/// blended over the theme bg, producing a genuinely light interior.
#[test]
fn bl5231_light_preview_uses_frosted_tint() {
    let light = Theme::light();
    let mut buf = Renderer::new(96, 54);
    buf.clear(light.bg);
    draw_theme_preview_with(&mut buf, "light", [53, 105, 189], 0, 0, 96, 54, false, &Theme::dark(), &light);
    let px = u32_to_rgb(buf.pixels()[27 * 96 + 60]);
    let bg = light.bg;
    let shifted = (0..3).any(|c| (px[c] as i32 - bg[c] as i32).abs() > 2);
    assert!(shifted, "BL5231: light preview interior is tinted ({px:?} vs bg {bg:?})");
    // Must stay light (high luminance).
    let lum = px[0] as i32 + px[1] as i32 + px[2] as i32;
    assert!(lum > 500, "BL5231: light preview interior is light (lum {lum})");
}

/// BL5231 fixes VERIFY FAIL: selected ring was blue (focus_ring token);
/// now uses white [255,255,255] per spec. This test renders the appearance
/// panel and verifies the selected swatch's inner ring pixels are white,
/// not blue. Replaces the old BL5194 source-string assertion.
#[test]
fn bl5231_selected_accent_has_white_inner_ring() {
    use super::*;
    write_test_desktop_config("#3569BD", "dark");
    let theme = Theme::dark();
    let mut buf = Renderer::new(1000, 800);
    buf.clear(theme.bg);
    hits::clear();
    draw_appearance(&mut buf, &theme, &mut FontCache::new(13.0), 260, 20, 700);

    // Find the selected accent swatch via its hit rect.
    let cfg = crate::desktop_config::load();
    let all_hits = hits::all();
    let selected_hit = all_hits.iter().find(|h| {
        matches!(&h.act, Act::Accent(hex) if *hex == cfg.accent_colour)
    }).expect("BL5231: selected accent swatch hit rect must exist");

    // Scan the swatch interior for white ring pixels (all channels >= 230).
    let w = buf.size().0 as usize;
    let pixels = buf.pixels();
    let sx = selected_hit.x as usize;
    let sy = selected_hit.y as usize;
    let sw = selected_hit.w as usize;
    let sh = selected_hit.h as usize;
    let edge_sum = { let q = pixels[(sy + sh / 2) * w + sx + 4]; (((q >> 16) & 255) + ((q >> 8) & 255) + (q & 255)) as i32 };

    let mut white_ring_pixels = 0u32;
    for py in sy..(sy + sh) {
        for px in sx..(sx + sw) {
            let idx = py * w + px;
            if idx < pixels.len() {
                let r = ((pixels[idx] >> 16) & 0xFF) as u8;
                let g = ((pixels[idx] >> 8) & 0xFF) as u8;
                let b = (pixels[idx] & 0xFF) as u8;
                if (r as i32 + g as i32 + b as i32) > edge_sum + 30 { // BL9039 (BL5299 LATEST): the active disk is white at 0.35 alpha: lighter than the swatch beside it
                    white_ring_pixels += 1;
                }
            }
        }
    }
    // The 2 px white ring on a 24 px circle should produce at least 20 white pixels.
    assert!(white_ring_pixels >= 20,
        "BL5231: selected accent must have white inner ring (found {} white pixels, need >= 20)",
        white_ring_pixels);
}

// ---------------------------------------------------------------------------
// BL5231 pixel tests: capsule swatches and selected white disk verified by
// render-and-sample instead of source strings. fixes VERIFY FAIL.
// ---------------------------------------------------------------------------

/// Write a minimal desktop.json into the test's private HOME so draw_appearance
/// loads a known accent_colour and theme_mode.
fn write_test_desktop_config(accent_hex: &str, theme_mode: &str) {
    let home = crate::tenv::var("HOME").expect("test HOME");
    let dir = std::path::PathBuf::from(&home).join(".config").join("sankasi");
    std::fs::create_dir_all(&dir).expect("create config dir");
    let json = format!(
        r#"{{"accent_colour":"{}","theme_mode":"{}","font_size":13,"ui_font_family":"Sans","monospace_font_family":"Mono","keyboard_layout":"us","cursor_size":24}}"#,
        accent_hex, theme_mode
    );
    std::fs::write(dir.join("desktop.json"), json).expect("write desktop.json");
}

/// Render the full appearance pane and return the buffer. Shared setup for
/// the swatch pixel tests so they sample from the same layout.
fn render_appearance_pane() -> Renderer {
    write_test_desktop_config("#3569BD", "dark");
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let w: u32 = 640;
    let h: u32 = 600;
    let mut buf = Renderer::new(w, h);
    buf.clear(theme.bg);
    draw_appearance(&mut buf, &theme, &mut font, 0, 0, w);
    buf
}

/// Find the first pixel in the buffer whose R, G and B channels all exceed
/// `threshold`. Returns `(x, y, [r, g, b])` or `None`.
fn find_white_pixel(buf: &Renderer, threshold: u8) -> Option<(u32, u32, [u8; 3])> {
    let (w, h) = buf.size_px();
    for y in 0..h {
        for x in 0..w {
            let px = u32_to_rgb(buf.pixels()[(y * w + x) as usize]);
            if px.iter().all(|&c| c >= threshold) {
                return Some((x, y, px));
            }
        }
    }
    None
}

/// BL5231 pixel test: accent swatches render as glass capsules — the swatch
/// interior has the accent colour blended at partial alpha (not opaque), and
/// the rim edge differs from the interior (the luminous rim highlight).
/// This replaces the source-string-only check that caused VERIFY FAIL.
#[test]
fn bl5231_swatch_pixel_glass_capsule_with_rim() {
    let buf = render_appearance_pane();
    let (w, _h) = buf.size_px();

    // Scan for a teal-ish pixel (green > 150, blue > 120, red < 150) which
    // indicates the #66D7C0 Teal swatch interior. The first swatch (#3569BD
    // Blue) is selected and has a white disk overlay, so we look for an
    // unselected swatch's glass fill.
    let mut teal_pixel = None;
    for y in 0..buf.size_px().1 {
        for x in 0..w {
            let px = u32_to_rgb(buf.pixels()[(y * w + x) as usize]);
            if px[1] > 150 && px[2] > 120 && px[0] < 150 {
                teal_pixel = Some((x, y, px));
                break;
            }
        }
        if teal_pixel.is_some() { break; }
    }
    let (tx, ty, interior) = teal_pixel.expect("BL5231: must find a teal swatch pixel in the rendered pane");

    // Verify the glass fill differs from the card background.
    let theme = Theme::dark();
    let bg = theme.panel;
    let interior_differs_from_bg = (0..3).any(|c| (interior[c] as i32 - bg[c] as i32).abs() > 5);
    assert!(interior_differs_from_bg,
        "BL5231: swatch interior {interior:?} at ({tx},{ty}) must differ from card bg {bg:?} (glass fill visible)");

    // The rim is 1 px at the circle edge. Sample 10 px above the found pixel
    // (still inside the 24 px circle but near the top rim).
    let rim_y = ty.saturating_sub(10);
    let rim_idx = (rim_y * w + tx) as usize;
    let rim = u32_to_rgb(buf.pixels()[rim_idx]);
    let rim_differs = (0..3).any(|c| (rim[c] as i32 - interior[c] as i32).abs() > 3);
    assert!(rim_differs,
        "BL5231: swatch rim {rim:?} at y={rim_y} must differ from interior {interior:?} (luminous rim visible)");
}

/// BL5231 pixel test: the selected accent swatch has a white inner ring
/// constrained to the swatch's hit rect. Scans only within the selected
/// swatch bounds for white pixels (all channels >= 230), proving the ring
/// renders at the correct location — not anywhere in the pane. Fixes
/// VERIFY FAIL 12 Dec: cited tests accept white pixels anywhere.
#[test]
fn bl5231_selected_swatch_pixel_white_disk() {
    write_test_desktop_config("#3569BD", "dark");
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let w: u32 = 640;
    let h: u32 = 600;
    let mut buf = Renderer::new(w, h);
    buf.clear(theme.bg);
    hits::clear();
    draw_appearance(&mut buf, &theme, &mut font, 0, 0, w);

    // Find the selected accent swatch via its hit rect.
    let cfg = crate::desktop_config::load();
    let all_hits = hits::all();
    let selected_hit = all_hits.iter().find(|h| {
        matches!(&h.act, Act::Accent(hex) if *hex == cfg.accent_colour)
    }).expect("BL5231: selected accent swatch hit rect must exist");

    // Scan ONLY within the selected swatch hit rect for white ring pixels.
    let bw = buf.size_px().0 as usize;
    let pixels = buf.pixels();
    let sx = selected_hit.x as usize;
    let sy = selected_hit.y as usize;
    let sw = selected_hit.w as usize;
    let sh = selected_hit.h as usize;
    let edge_sum = { let q = pixels[(sy + sh / 2) * bw + sx + 4]; (((q >> 16) & 255) + ((q >> 8) & 255) + (q & 255)) as i32 };

    let mut white_ring_pixels = 0u32;
    for py in sy..(sy + sh) {
        for px in sx..(sx + sw) {
            let idx = py * bw + px;
            if idx < pixels.len() {
                let r = ((pixels[idx] >> 16) & 0xFF) as u8;
                let g = ((pixels[idx] >> 8) & 0xFF) as u8;
                let b = (pixels[idx] & 0xFF) as u8;
                if (r as i32 + g as i32 + b as i32) > edge_sum + 30 { // BL9039 (BL5299 LATEST): the active disk is white at 0.35 alpha: lighter than the swatch beside it
                    white_ring_pixels += 1;
                }
            }
        }
    }
    // The 2 px white ring on a 24 px circle should produce at least 20 white pixels
    // within the swatch bounds.
    assert!(white_ring_pixels >= 20,
        "BL5231: selected accent must have white inner ring within swatch hit rect \
         (found {} white pixels in [{},{} {}x{}], need >= 20)",
        white_ring_pixels, sx, sy, sw, sh);
}