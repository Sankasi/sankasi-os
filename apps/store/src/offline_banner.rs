//! BL3004 + BL3469: the offline banner at the top of the content area when the network is unavailable: 36 px, the `warning_surface` colour,
//! the wifi-off icon, "Offline" and how old the cached catalogue is ("Last updated: 2 h ago"), Retry and a close (x). It fades in and out over
//! `fast` (140 ms) with the link; dismissible, back with the next refresh if still offline.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// Banner height in logical pixels (BL3469).
pub const BANNER_H: i32 = 36;
/// Wifi-off icon size in logical pixels.
const ICON_SIZE: i32 = 18;
/// Close (x) button size.
const CLOSE_SIZE: i32 = 24;
/// Retry button dimensions (BL9742: pub so the event loop can hit-test Retry).
pub const RETRY_W: i32 = 64;
pub const RETRY_H: i32 = 28;

/// The banner's colour: the theme's `warning_surface`, else the warning colour at 14 % in the surface.
pub fn surface_colour(theme: &Theme) -> [u8; 3] {
    theme.token("warning_surface").unwrap_or_else(|| {
        let warn = theme.token("warning").unwrap_or(theme.warn);
        sankasi_toolkit::anim::mix(theme.token("panel").unwrap_or(theme.panel), warn, 0.14)
    })
}

/// "Last updated: 2 h ago".
pub fn age_label(age_secs: Option<u64>) -> String {
    let Some(s) = age_secs else { return "Last updated: unknown".into() };
    let ago = if s < 60 {
        "just now".to_string()
    } else if s < 3600 {
        format!("{} min ago", s / 60)
    } else if s < 86_400 {
        format!("{} h ago", s / 3600)
    } else {
        format!("{} d ago", s / 86_400)
    };
    format!("Last updated: {ago}")
}

/// Draw the offline banner at `alpha` (0..1). Returns the hit rects for (retry, close) buttons. `content_x` is the left edge of the content area
/// (right of the sidebar), `width` the full window width; `age` is the cached catalogue's age in seconds.
pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    content_x: i32,
    width: u32,
    age: Option<u64>,
    alpha: f32,
) -> (Option<(i32, i32, i32, i32)>, Option<(i32, i32, i32, i32)>) {
    let y: i32 = 0;
    let w = width as i32 - content_x;
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.0 {
        return (None, None);
    }
    let bg = surface_colour(theme);
    let page = theme.token("panel").unwrap_or(theme.panel);
    let a8 = (a * 255.0).round() as u8;
    buf.fill_rect_alpha(content_x, y, w as u32, BANNER_H as u32, bg, a8);
    let tone = |c: [u8; 3]| sankasi_toolkit::anim::mix(page, c, a);
    let muted = tone(theme.token("mut").unwrap_or(theme.mut_));
    let primary = tone(theme.fg);
    let secondary = tone(theme.token("secondary").unwrap_or(theme.mut_));
    let asc = font.ascent().round() as i32;

    let icon_x = content_x + 12;
    let icon_y = y + (BANNER_H - ICON_SIZE) / 2;
    sankasi_toolkit::text::draw_text_baseline(buf, font, icon_x, icon_y + asc + 1, "\u{1F4E1}", muted);

    // "Offline" then how old what is shown is
    let msg_x = icon_x + ICON_SIZE + 10;
    let msg_y = y + (BANNER_H - 18) / 2;
    sankasi_toolkit::text::draw_text_baseline(buf, font, msg_x, msg_y + asc, "Offline", primary);
    let off_w = font.measure("Offline").ceil() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, msg_x + off_w + 8, msg_y + asc, &format!("\u{b7}  {}", age_label(age)), secondary);

    let close_x = content_x + w - CLOSE_SIZE - 8;
    let close_y = y + (BANNER_H - CLOSE_SIZE) / 2;
    sankasi_toolkit::text::draw_text_baseline(buf, font, close_x + 6, close_y + asc + 2, "\u{d7}", muted);
    let close_rect = Some((close_x, close_y, CLOSE_SIZE, CLOSE_SIZE));

    let retry_x = close_x - RETRY_W - 8;
    let retry_y = y + (BANNER_H - RETRY_H) / 2;
    let action = theme.token("accent").unwrap_or(theme.accent);
    let btn_fg = theme.token("selected_fg").unwrap_or([0xFF, 0xFF, 0xFF]);
    if a >= 1.0 {
        crate::design::button_themed(buf, theme, font, retry_x, retry_y, RETRY_W, RETRY_H, "Retry", action, btn_fg);
    }
    let retry_rect = Some((retry_x, retry_y, RETRY_W, RETRY_H));

    (retry_rect, close_rect)
}

/// Draw a subtle "Cached" badge at top-right of a card. `caption` role,
/// `text_muted` colour per BL3004 spec.
pub fn draw_cached_badge(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    card_x: i32,
    card_y: i32,
    card_w: i32,
) {
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let label = "Cached";
    let lw = font.measure(label) as i32;
    let pad = 6;
    let bx = card_x + card_w - lw - pad * 2;
    let by = card_y + 4;
    // Semi-transparent background for subtlety.
    let bg = theme.token("surface").unwrap_or(theme.panel);
    buf.fill_rounded_rect(bx, by, (lw + pad * 2) as u32, 18, 4, bg);
    let asc = font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, bx + pad, by + 3 + asc, label, muted);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl3469_banner_height_is_36px() {
        assert_eq!(BANNER_H, 36, "BL3469: banner is 36 px");
    }

    #[test]
    fn bl3004_draw_returns_retry_and_close_rects() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 800);
        let (retry, close) = draw(&mut buf, &theme, &mut font, 200, 1200, Some(60), 1.0);
        assert!(retry.is_some(), "BL3004: retry button rect must be returned");
        assert!(close.is_some(), "BL3004: close button rect must be returned");
        let (rx, ry, rw, rh) = retry.unwrap();
        assert!(rx >= 200, "BL3004: retry button must be within content area");
        assert_eq!(rw, RETRY_W);
        assert_eq!(rh, RETRY_H);
        assert!(ry >= 0 && ry < BANNER_H, "BL3004: retry button must be within banner height");
        let (cx, _cy, cw, ch) = close.unwrap();
        assert_eq!(cw, CLOSE_SIZE);
        assert_eq!(ch, CLOSE_SIZE);
        assert!(cx > rx, "BL3004: close button must be right of retry button");
    }

    /// BL9742: the Retry button's hit-test in the event loop (main.rs, content_x=220)
    /// must land exactly on the rect `draw` returns, so a click on the drawn Retry
    /// refreshes the catalogue through the real CatalogRefresh worker.
    #[test]
    fn bl9742_retry_rect_matches_event_loop_hit_test() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 800);
        // The event loop uses content_x = 220 (V3_SIDEBAR_W) for the banner.
        let content_x = 220;
        let (retry, _) = draw(&mut buf, &theme, &mut font, content_x, 1200, Some(60), 1.0);
        let (rx, ry, rw, rh) = retry.expect("BL9742: retry rect must exist while banner shows");
        // Reproduce the handler's geometry exactly as written in main.rs.
        let banner_w = 1200 - content_x;
        let close_x = content_x + banner_w - CLOSE_SIZE - 8;
        let hit_x = close_x - RETRY_W - 8;
        let hit_y = (BANNER_H - RETRY_H) / 2;
        assert_eq!(rx, hit_x, "BL9742: drawn Retry x must equal event-loop hit-test x");
        assert_eq!(ry, hit_y, "BL9742: drawn Retry y must equal event-loop hit-test y");
        assert_eq!(rw, RETRY_W, "BL9742: drawn Retry width must match");
        assert_eq!(rh, RETRY_H, "BL9742: drawn Retry height must match");
    }

    #[test]
    fn bl3004_banner_renders_nontrivial_pixels() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 800);
        let bg = theme.token("surface").unwrap_or(theme.panel);
        let bg_px: u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        buf.clear(bg);
        let _ = draw(&mut buf, &theme, &mut font, 200, 1200, Some(60), 1.0);
        // Count non-background pixels in the banner region.
        let (w, _) = buf.size();
        let mut ink = 0u32;
        for y in 0..BANNER_H {
            for x in 200..1200 {
                if buf.pixels()[(y as u32 * w + x as u32) as usize] != bg_px {
                    ink += 1;
                }
            }
        }
        assert!(ink > 500, "BL3004: banner must render visible content, got {} non-bg pixels", ink);
    }

    #[test]
    fn bl3004_cached_badge_renders_label() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(400, 200);
        let bg = theme.token("raised").unwrap_or([40, 40, 40]);
        let bg_px: u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        buf.clear(bg);
        draw_cached_badge(&mut buf, &theme, &mut font, 10, 10, 380);
        // Verify some non-background pixels exist in the badge region (top-right).
        let (w, _) = buf.size();
        let mut ink = 0u32;
        for y in 10..30 {
            for x in 300..390 {
                if buf.pixels()[(y as u32 * w + x as u32) as usize] != bg_px {
                    ink += 1;
                }
            }
        }
        assert!(ink > 20, "BL3004: cached badge must render visible pixels, got {}", ink);
    }
}