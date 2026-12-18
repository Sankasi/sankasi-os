//! BL5292 (defect/11-terminal, P0) loop #99, review 2026-12-17-0226 (11-terminal, 3/5):
//! "Body sample is `#2B2D36`, noticeably lighter and more violet than Obsidian's `window
//! #15181D`. Header/body colours feel like different theme systems."
//!
//! The body was BL9984's hard-coded macOS-grey #2B2D36 beside the header's Obsidian
//! `surface` #15181D — two colour systems in one window. The body is now the theme's own
//! `window` token: in the dark look the whole window (header band and body alike) is the
//! one Obsidian surface, still solid per the owner's BL9984 rule; Light keeps its white
//! body. These tests read the shipped painter's pixels, not the constant.

use super::{draw_frame, FontCache, TabManager};
use crate::config::TermConfig;
use crate::tabs;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_ui::theme::Theme;

const W: u32 = 900;
const H: u32 = 600;

fn frame(theme: &Theme) -> Renderer {
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, W, H);
    tabs.new_tab(&config);
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(W, H);
    // BL9948/BL9984: the shipped path paints the window directly and presents the
    // opaque pixels — no glass key, no vibrancy region.
    draw_frame(&mut buf, theme, &mut font, &tabs);
    buf
}

fn px(buf: &Renderer, x: u32, y: u32) -> u32 {
    buf.pixels()[(y * buf.size().0 + x) as usize]
}

/// The dark body is Obsidian's window surface #15181D — the same one the header band
/// carries — and it is solid everywhere (the owner's no-glass-on-bodies rule).
#[test]
fn bl5292_the_dark_body_is_the_obsidian_window_surface_not_a_second_theme() {
    let theme = Theme::dark();
    let window = theme.token("window").expect("window token");
    assert_eq!(window, [0x15, 0x18, 0x1D], "Obsidian's window surface is #15181D");
    let buf = frame(&theme);
    // Body samples: mid-window and near the bottom, clear of the prompt glyphs.
    // (The toolkit packs RGB with no alpha channel — solid means every sampled
    // pixel IS the window surface, never a wash over a transmitted backdrop.)
    for (x, y) in [(400, 300), (400, 560), (40, 400), (860, 200)] {
        assert_eq!(u32_to_rgb(px(&buf, x, y)), window, "the body at ({x},{y}) must be the window surface");
    }
    // The old body was #2B2D36 — the review's "lighter and more violet" slab.
    let body = u32_to_rgb(px(&buf, 400, 300));
    assert_ne!(body, [43, 45, 54], "the body is no longer the hard-coded #2B2D36");
}

/// Header and body are one surface family: the title row's band and the body below it
/// are the same colour in the dark look, so the window reads as one object.
#[test]
fn bl5292_the_header_band_and_the_body_are_one_colour_in_the_dark_look() {
    let theme = Theme::dark();
    let buf = frame(&theme);
    // The single-session band is tabs::ROW_H tall; sample a point in it clear of the
    // folder artwork (x = 12..28) and the title text (from x = 36): the right half.
    let header = u32_to_rgb(px(&buf, 700, 8));
    let body = u32_to_rgb(px(&buf, 700, 300));
    assert_eq!(header, body, "the header band and the body must be one surface");
    assert_eq!(body, [0x15, 0x18, 0x1D]);
}

/// The light look keeps BL9984's white body with black text (owner rule).
#[test]
fn bl5292_the_light_body_stays_white() {
    let theme = Theme::light();
    let buf = frame(&theme);
    let body = u32_to_rgb(px(&buf, 400, 300));
    assert_eq!(body, [255, 255, 255], "the light body is white per BL9984");
    // The grid starts below the header band; the header stays the surface token.
    let header = u32_to_rgb(px(&buf, 700, 8));
    assert_eq!(header, theme.token("surface").unwrap_or(theme.panel));
    let _ = tabs::ROW_H;
}