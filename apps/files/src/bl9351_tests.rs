//! BL9351 (astra48/files-sidebar-rules): widely tracked headings and long
//! full-opacity rules read as mechanical in 10-files-sidebar.png.
//!
//! Tests that:
//! 1. Section heading tracking is the 0.5 px SECTION_HEADER_TRACKING constant
//!    and measures ≤ 0.5 px (plus sub-pixel rounding) on the rendered surface.
//! 2. Every sidebar divider rule spans content width minus 24 px (12 px inset
//!    each side, matching the card gutters) — row rules and storage rules alike.
//! 3. Rules are drawn in the divider token at α 0.12, never a full-opacity
//!    stroke: the rendered rule pixel equals the token blended over the
//!    surface at 31/255, not the solid line colour.

use super::*;
use sankasi_toolkit::render::{pack, Renderer};

/// BL9351-1: the heading tracking constant is 0.5 px and draw_section_header
/// advances by it (not the old 4.0/5.0 px, nor BL9222's superseded 0.22 px).
#[test]
fn bl9351_heading_tracking_constant_is_half_px() {
    let src = include_str!("sidebar.rs");
    assert!(src.contains("const SECTION_HEADER_TRACKING: f32 = 0.5;"),
        "BL9351: SECTION_HEADER_TRACKING must be 0.5 px");
    let fn_start = src.find("fn draw_section_header(")
        .expect("draw_section_header must exist");
    let fn_end = src[fn_start..].find("\n/// Legacy helper")
        .map(|i| fn_start + i).unwrap_or(src.len());
    let body = &src[fn_start..fn_end];
    assert!(body.contains("glyph_w + SECTION_HEADER_TRACKING * font.role_scale()"),
        "BL9351: heading advance must add SECTION_HEADER_TRACKING per glyph");
    assert!(!body.contains("glyph_w + 4.0") && !body.contains("glyph_w + 5.0")
            && !body.contains("+ 0.22"),
        "BL9351: old wide (4/5 px) and superseded (0.22 px) tracking must be gone");
}

/// BL9351-2: rendered heading spacing measures ≤ 0.5 px tracking. Two identical
/// glyphs ("AA") sit one advance apart: ink extent of "AA" minus ink extent of
/// "A" is measure("A") + tracking, up to 0.5 px of cx.round() placement rounding.
/// The old 4/5 px tracking would measure ~4-5 px here.
#[test]
fn bl9351_heading_tracking_measures_at_most_half_px() {
    let theme = Theme::light();
    let bg = [200u8, 200, 200];
    let ink_extent = |text: &str| -> u32 {
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(160, 40);
        buf.clear(bg);
        draw_section_header(&mut buf, &mut font, 8, 0, text, &theme);
        let (w, h) = buf.size();
        let bgp = pack(bg);
        let mut min_x = w;
        let mut max_x = 0u32;
        for y in 0..h {
            for x in 0..w {
                if buf.pixels()[(y * w + x) as usize] != bgp {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                }
            }
        }
        assert!(max_x >= min_x, "heading must render ink");
        max_x - min_x + 1
    };
    let one = ink_extent("A");
    let two = ink_extent("AA");
    let mut font = FontCache::new(13.0);
    let advance = sankasi_toolkit::typography::with_role_scaled(
        sankasi_toolkit::typography::Role::Caption, font.role_scale(), |hf| {
            hf.set_size(11.0 * font.role_scale());
            hf.measure("A")
        });
    let measured = (two - one) as f32 - advance;
    assert!(measured <= 1.0,
        "BL9351: heading tracking must measure ≤ 0.5 px (plus ≤ 0.5 px glyph \
         placement rounding); measured {} px extra advance", measured);
    assert!(measured >= -0.5,
        "BL9351: glyphs must not overlap (measured {} px)", measured);
}

/// Shared rule assertion: one contiguous run at `y`, starting `inset` px inside
/// the content edge, `content_w - 24` px long, coloured as the divider token
/// blended over the background at α 0.12 (31/255) — not a solid stroke.
fn assert_rule(buf: &Renderer, bg: [u8; 3], theme: &Theme, y: u32, content_x: i32, content_w: u32) {
    let (w, h) = buf.size();
    assert!(y < h, "rule row must be inside the buffer");
    let bgp = pack(bg);
    let mut start = None;
    let mut end = 0u32;
    let mut count = 0u32;
    for x in 0..w {
        if buf.pixels()[(y * w + x) as usize] != bgp {
            if start.is_none() { start = Some(x); }
            end = x;
            count += 1;
        }
    }
    let start = start.expect("BL9351: divider rule must render");
    assert_eq!(count, end - start + 1, "BL9351: rule must be one contiguous run");
    assert_eq!(start, (content_x + 12) as u32,
        "BL9351: rule must start 12 px inside the content edge");
    assert_eq!(count, content_w - 24,
        "BL9351: rule length must be content width minus 24 px");
    // α 0.12 → 31/255, blended with the renderer's integer blend.
    let divider = theme.token("divider").unwrap_or(theme.line);
    let a = 31u32;
    let inv = 255 - a;
    let expected: Vec<u8> = (0..3).map(|c| {
        let s = divider[c] as u32;
        let d = bg[c] as u32;
        ((s * a + d * inv) / 255) as u8
    }).collect();
    let px = buf.pixels()[(y * w + start + count / 2) as usize];
    let got = [((px >> 16) & 0xff) as u8, ((px >> 8) & 0xff) as u8, (px & 0xff) as u8];
    for c in 0..3 {
        assert_eq!(got[c], expected[c],
            "BL9351: rule must be the divider token at α 0.12 over the surface \
             (channel {} got {} expected {}); a full-opacity stroke would read \
             {:?} instead", c, got[c], expected[c], divider);
    }
    assert_ne!(got, divider, "BL9351: rule must not be a full-opacity stroke");
}

/// BL9351-3: a place row's divider rule matches the content inset and α.
#[test]
fn bl9351_row_divider_rule_matches_content_inset() {
    let theme = Theme::light();
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    let bg = [200u8, 200, 200];
    let mut buf = Renderer::new(232, 60);
    buf.clear(bg);
    draw_sidebar_row_with_icon(&mut buf, &mut font, &mut icons, &theme,
        0, 0, 232, "Home", "home-symbolic", theme.fg, true, [52, 49, 47]);
    assert_rule(&buf, bg, &theme, STANDARD_ROW_H as u32, 0, 232);
}

/// BL9351-4: a storage row's divider rule matches the content inset and α
/// (was a full-opacity stroke spanning only the capacity bar width).
#[test]
fn bl9351_storage_divider_rule_matches_content_inset() {
    let theme = Theme::light();
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    let bg = [200u8, 200, 200];
    let mut buf = Renderer::new(240, 60);
    buf.clear(bg);
    draw_storage_row(&mut buf, &mut font, &mut icons, &theme, 8, 8, 224,
        "USB", "500 MB free", "500 MB used", 0.5,
        theme.fg, theme.mut_, theme.accent, [52, 49, 47], true, true);
    assert_rule(&buf, bg, &theme, 8 + 35, 8, 224);
}

/// BL9351-5: all three sidebar divider paths route through the shared rule
/// helper (divider token, α 0.12, content width minus 24) — no full-opacity
/// 1 px `line` stroke survives in any of them.
#[test]
fn bl9351_divider_paths_use_token_at_012_alpha() {
    let src = include_str!("sidebar.rs");
    assert!(src.contains("const DIVIDER_RULE_ALPHA: f32 = 0.12;"),
        "BL9351: DIVIDER_RULE_ALPHA must be 0.12");
    let helper_start = src.find("fn draw_sidebar_divider(")
        .expect("draw_sidebar_divider must exist");
    let helper_end = src[helper_start..].find("\n/// BL5588")
        .map(|i| helper_start + i).unwrap_or(src.len());
    let helper = &src[helper_start..helper_end];
    assert!(helper.contains("fill_rect_alpha"),
        "BL9351: rule must alpha-blend, not fill solid");
    assert!(helper.contains("token(\"divider\")"),
        "BL9351: rule must use the divider token");
    assert!(helper.contains("DIVIDER_RULE_ALPHA"),
        "BL9351: rule must use the 0.12 alpha constant");
    assert!(helper.contains("saturating_sub(2 * DIVIDER_RULE_INSET as u32)"),
        "BL9351: rule length must be content width minus 24 px");
    for fname in ["fn draw_sidebar_row(", "fn draw_sidebar_row_with_icon(",
                  "fn draw_storage_row_with_label_width("] {
        let start = src.find(fname).unwrap_or_else(|| panic!("{fname} must exist"));
        let end = src[start..].find("\n/// ").or_else(|| src[start..].find("\nfn "))
            .map(|i| start + i).unwrap_or(src.len());
        let body = &src[start..end];
        assert!(body.contains("draw_sidebar_divider("),
            "BL9351: {fname} must draw its rule via draw_sidebar_divider");
        assert!(!body.contains(", 1, line)"),
            "BL9351: {fname} must not keep a full-opacity 1 px line stroke");
    }
}