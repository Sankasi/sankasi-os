//! BL858: the sidebar is a vibrancy region. The window tells the compositor where it is (`Window::set_vibrancy`, logical
//! px) and presents the frame with alpha: the sidebar's background pixels are fully transparent (the compositor draws the
//! blurred, tinted desktop there) and only the text, icons, and selection pill lie on it, with the alpha they were drawn
//! with. The sidebar is drawn twice, on black and on white; for any alpha-blended drawing the difference of the two
//! results is exactly the coverage (`a = 1 - (white - black)`) and the black result is the premultiplied colour, which is
//! what an Argb8888 buffer holds. The rest of the frame is opaque.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::sidebar::Sidebar;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const STATUSBAR_H: i32 = 28;

/// The vibrancy region (x, y, w, h, material), logical px, for a window `w` x `h`: the sidebar (material 0), between the title bar and the status bar.
pub fn region(w: u32, h: u32) -> (i32, i32, u32, u32, u32) {
    let _ = w;
    let top = crate::layout::sidebar_top();
    (0, top, crate::layout::sidebar_w(), h.saturating_sub((top + STATUSBAR_H) as u32), 0)
}

/// Turn the finished opaque frame `buf` (0x00RRGGBB, scale 1) into a premultiplied ARGB frame whose `region` is
/// transparent behind what the sidebar draws.
pub fn matte_sidebar(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, icons: &mut IconCache, sidebar: &Sidebar) {
    matte_sidebar_inner(buf, theme, font, icons, sidebar, None);
}

/// Keep the actual keyboard outline in the same antialiased alpha mask as its row.
pub fn matte_sidebar_with_focus(buf: &mut Renderer, theme: &Theme, font: &mut FontCache,
    icons: &mut IconCache, sidebar: &Sidebar, focus: &crate::focusnav::FilesFocus) {
    matte_sidebar_inner(buf, theme, font, icons, sidebar, Some(focus));
}

fn matte_sidebar_inner(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, icons: &mut IconCache,
    sidebar: &Sidebar, focus: Option<&crate::focusnav::FilesFocus>) {
    let (w, h) = buf.size();
    let (rx, ry, rw, rh, _mat) = region(w, h);
    if rw == 0 || rh == 0 {
        return;
    }
    // SC5: the sidebar is drawn at the frame's exact scale and laid on the physical grid
    let kf = buf.scale_f();
    let (pw, _) = buf.size_px();
    let (ox, oy) = (buf.px(rx), buf.px(ry));
    let end_y = buf.px(ry + rh as i32);
    let mut render = |bg: [u8; 3]| -> (Vec<u32>, u32, u32) {
        // BL607: keep the window's logical origin during both alpha passes.
        // At 110/120/130% the title row lands between physical pixels. A local
        // tile pasted at round(28*scale) shifts its arcs and can overrun the
        // status band because round(origin)+round(height) != round(end).
        let mut s = Renderer::new_scaled_f(rw, h, kf);
        s.clear(bg);
        sidebar.draw_frosted(&mut s, theme, font, icons, ry, rw, None);
        if let Some(focus) = focus { focus.draw_sidebar_focus_ring(&mut s, theme, (rx, 0)); }
        let (sw, sh) = s.size_px();
        (s.pixels().to_vec(), sw, sh)
    };
    let ((black, rpw, _), (white, _, _)) = crate::controls::with_preserved_hits(||
        (render([0, 0, 0]), render([255, 255, 255])));
    let px = buf.pixels_mut();
    for p in px.iter_mut() {
        *p |= 0xFF00_0000;
    }
    for row in oy..end_y {
        for col in 0..rpw as i32 {
            let i = (row as u32 * rpw + col as u32) as usize;
            let (b, wh) = (black[i], white[i]);
            let ch = |v: u32, s: u32| (v >> s) & 0xFF;
            // coverage from each channel; they agree for a real blend, the mean absorbs rounding
            let a = (0..3).map(|k| 255 - (ch(wh, 16 - 8 * k) as i32 - ch(b, 16 - 8 * k) as i32)).sum::<i32>() / 3;
            let a = a.clamp(0, 255) as u32;
            // premultiplied colour never exceeds the alpha
            let c = |s: u32| ch(b, s).min(a);
            px[(row as u32 * pw + (ox + col) as u32) as usize] = (a << 24) | (c(16) << 16) | (c(8) << 8) | c(0);
        }
    }
}

#[cfg(test)]
mod tests {
    /// BL4411: the whole window is glass: the frame drawn with every root fill black and then white has alpha 0 behind the sidebar, the header
    /// and the page, and its ink and icons are drawn on it. With SANKASI_DUMP_GLASS=/path the premultiplied frame is written (u32 LE, 1280 x 800).
    #[test]
    fn bl4411_the_whole_window_is_glass() {
        // BL4418: SANKASI_DUMP_GLASS_THEME=light dumps the Daylight frame for the compositor's review renders
        let theme = if std::env::var("SANKASI_DUMP_GLASS_THEME").as_deref() == Ok("light") { Theme::light() } else { Theme::dark() };
        let model = crate::FileModel::new();
        let content = crate::view::ContentView::new();
        let (mut black, mut white) = (Renderer::new(1280, 800), Renderer::new(1, 1));
        let mut font = FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        let sidebar = Sidebar::new();
        let toolbar = crate::toolbar::Toolbar::new();
        let focus = crate::focusnav::FilesFocus::new();
        let f = crate::glass_frame(&mut black, &mut white, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content, &focus);
        let alpha = |x: u32, y: u32| f[(y * 1280 + x) as usize] >> 24;
        // BL4948: the footer band (the bottom 28 px) carries the band backing now, not
        // alpha 0; the page probe moves above it, and the canvas probe accepts the faint
        // card backing (a low translucent alpha), never the opaque fill.
        let footer_a = alpha(1270, 790);
        assert!(footer_a > 0 && footer_a < 255, "the footer band is translucent, not opaque: {footer_a}");
        let page_a = alpha(1270, 750);
        assert!(page_a <= 32, "the page is see-through (only the faint card backing): {page_a}");
        assert_eq!(alpha(200, 600), 0, "the sidebar is see-through below its rows");
        // BL4948: the canvas and the footer band carry the faint backing now, so "clear"
        // is alpha 0 plus any low translucent backing alpha (<= 32); the majority of the
        // frame must still be see-through, not the opaque fill that painted over the glass.
        let clear = f.iter().filter(|p| **p >> 24 == 0).count();
        let faint = f.iter().filter(|p| { let a = **p >> 24; a > 0 && a <= 32 }).count();
        let opaque = f.iter().filter(|p| **p >> 24 == 255).count();
        assert!(clear + faint > f.len() * 2 / 5, "clear {clear} + faint {faint} of {}", f.len());
        assert!(opaque > 3_000, "something is drawn: {opaque}");
        assert_eq!(sankasi_toolkit::window_focus::glass_key(), None);
        if let Ok(path) = std::env::var("SANKASI_DUMP_GLASS") {
            std::fs::write(path, f.iter().flat_map(|p| p.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        }
    }

    use super::*;

    fn frame(show: impl Fn(&mut Sidebar)) -> (Renderer, u32, u32) {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let (w, h) = (1100u32, 720u32);
        let mut buf = Renderer::new(w, h);
        let mut sb = Sidebar::new();
        show(&mut sb);
        crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &crate::model::FileModel::new(), &sb, &crate::toolbar::Toolbar::new(), &crate::view::ContentView::new());
        matte_sidebar(&mut buf, &theme, &mut font, &mut icons, &sb);
        (buf, w, h)
    }

    #[test]
    fn the_sidebar_background_is_transparent_and_the_rest_of_the_window_opaque() {
        crate::layout::reset_sidebar_w();
        let (buf, w, _h) = frame(|_| {});
        let at = |x: u32, y: u32| buf.pixels()[(y * w + x) as usize];
        let sw = crate::layout::sidebar_w();
        // empty sidebar below the last row, and a gap between sections: alpha 0 (premultiplied colour 0)
        assert_eq!(at(sw - 12, 700 - 20), 0, "sidebar background below its rows is fully transparent");
        assert_eq!(at(2, 30), 0, "the sidebar's top-left is transparent");
        // the content area, toolbar, title bar and status bar are opaque
        for (x, y) in [(sw + 40, 100), (sw + 40, 40), (300, 5), (300, 715), (sw, 400)] {
            assert_eq!(at(x, y) >> 24, 0xFF, "({x},{y}) is opaque");
        }
    }

    #[test]
    fn text_icons_and_the_selection_pill_keep_their_alpha_on_the_transparent_sidebar() {
        crate::layout::reset_sidebar_w();
        let (buf, w, _h) = frame(|sb| sb.select_home());
        let sw = crate::layout::sidebar_w();
        let region_px: Vec<u32> = (28..28 + 600u32).flat_map(|y| (0..sw).map(move |x| (x, y))).map(|(x, y)| buf.pixels()[(y * w + x) as usize]).collect();
        let opaque = region_px.iter().filter(|p| *p >> 24 == 0xFF).count();
        let partial = region_px.iter().filter(|p| { let a = *p >> 24; a > 0 && a < 255 }).count();
        let clear = region_px.iter().filter(|p| *p >> 24 == 0).count();
        assert!(opaque > 500, "the selection pill and glyph cores are opaque ({opaque})");
        assert!(partial > 50, "anti-aliased edges keep partial alpha ({partial})");
        assert!(clear > region_px.len() / 2, "most of the sidebar is transparent ({clear} of {})", region_px.len());
        // premultiplied: no colour channel exceeds alpha
        for p in &region_px {
            let a = p >> 24;
            assert!(((p >> 16) & 0xFF) <= a && ((p >> 8) & 0xFF) <= a && (p & 0xFF) <= a);
        }
        // Acrylic selection is the accent wash at the shared 18% alpha, not an opaque slab.
        let sel = sankasi_toolkit::render::rgb_to_u32(sankasi_toolkit::anim::mix(
            [0, 0, 0],
            Theme::dark().accent,
            sankasi_toolkit::vibrancy::ACRYLIC_SELECTION_ALPHA,
        ));
        let row_y = 28 + 24 + 12 + 18;
        let expected_alpha = (sankasi_toolkit::vibrancy::ACRYLIC_SELECTION_ALPHA * 255.0).round() as u32;
        assert_eq!(buf.pixels()[(row_y * w + sw - 24) as usize], (expected_alpha << 24) | sel, "selection pill uses the acrylic accent wash");
    }

    #[test]
    fn the_region_follows_the_dragged_width_and_the_window_height() {
        crate::layout::reset_sidebar_w();
        assert_eq!(region(1100, 720), (0, 28, 232, 664, 0));
        crate::layout::set_sidebar_w(300);
        assert_eq!(region(1100, 900), (0, 28, 300, 844, 0));
        crate::layout::reset_sidebar_w();
    }
}

/// BL3562: matte the Quick Look card region like the sidebar: `paint` renders the
/// full frame (the overlay included) on black and on white; the per-pixel difference
/// is the coverage, the black pass the premultiplied colour. The compositor's
/// material.popover glass shows through the declared blur-behind region there.
pub fn matte_overlay(buf: &mut Renderer, rect: (i32, i32, u32, u32), mut paint: impl FnMut([u8; 3]) -> (Vec<u32>, u32, u32)) {
    let (rx, ry, rw, rh) = rect;
    if rw == 0 || rh == 0 {
        return;
    }
    let ((black, rpw, _), (white, _, _)) = crate::controls::with_preserved_hits(|| {
        let black = paint([0, 0, 0]);
        let white = paint([255, 255, 255]);
        (black, white)
    });
    let (pw, _ph) = buf.size_px();
    let ox = buf.px(rx);
    let oy = buf.px(ry);
    let end_x = buf.px(rx + rw as i32).min(pw as i32);
    let end_y = buf.px(ry + rh as i32);
    let px = buf.pixels_mut();
    for p in px.iter_mut() {
        *p |= 0xFF00_0000;
    }
    for row in oy..end_y {
        for col in ox..end_x {
            let i = (row as u32 * rpw + col as u32) as usize;
            let (b, wh) = (black[i], white[i]);
            let ch = |v: u32, s: u32| (v >> s) & 0xFF;
            let a = (0..3).map(|k| 255 - (ch(wh, 16 - 8 * k) as i32 - ch(b, 16 - 8 * k) as i32)).sum::<i32>() / 3;
            let a = a.clamp(0, 255) as u32;
            let c = |s: u32| ch(b, s).min(a);
            px[(row as u32 * pw + col as u32) as usize] = (a << 24) | (c(16) << 16) | (c(8) << 8) | c(0);
        }
    }
}
