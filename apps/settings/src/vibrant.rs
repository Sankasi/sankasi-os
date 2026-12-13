//! BL859: the Settings sidebar as a vibrancy region. The compositor draws its frosted material under the window's own pixels in
//! the region, so the frame's sidebar background must be alpha 0 and only text, icons and the selection lie on it. The renderer
//! has no alpha channel, so the sidebar layer is drawn twice (over black and over white, with translucent washes as real alpha
//! blends) and `sankasi_toolkit::vibrancy::premultiplied_from_black_white` turns the pair into premultiplied ARGB.

use crate::SettingsState;
use sankasi_toolkit::focus::FocusManager;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// Width of the frosted sidebar region.
pub const SIDEBAR_W: u32 = 240;

/// Vibrancy is drawn unless the person asked for Reduce transparency.
pub fn allowed(theme: &Theme) -> bool {
    !theme.reduce_transparency && !theme.hc
}

/// The whole frame as premultiplied 0xAARRGGBB: `main` (the normally drawn opaque frame) with its sidebar columns replaced by
/// the two-pass transparent sidebar layer (focus ring included).
pub fn compose(
    main: &Renderer,
    theme: &Theme,
    font: &mut FontCache,
    icons: &mut IconCache,
    state: &SettingsState,
    hover: Option<&sankasi_toolkit::anim::HoverAnim>,
    now: std::time::Instant,
    focus: &FocusManager,
) -> Vec<u32> {
    let (_, lh) = main.size();
    let kf = main.scale_f();
    // with the unified title row the sidebar layer is drawn below it (ROW_H shorter) and the row's sidebar half separately
    let row = crate::layout::offset_y() as u32;
    let layer = |key: [u8; 3], font: &mut FontCache, icons: &mut IconCache| {
        let mut r = Renderer::new_scaled_f(SIDEBAR_W, lh - row, kf);
        r.clear(key);
        crate::note_keyboard_focus(focus);
        crate::draw_sidebar_layer(&mut r, theme, font, icons, state, hover, now, true);
        focus.draw_focus_ring(&mut r, theme);
        r.pixels().to_vec()
    };
    let row_layer = |key: [u8; 3], font: &mut FontCache| {
        let mut r = Renderer::new_scaled_f(SIDEBAR_W, row.max(1), kf);
        r.clear(key);
        crate::draw_title_row_sidebar(&mut r, theme, font, state, true);
        r.pixels().to_vec()
    };
    let black = layer([0, 0, 0], font, icons);
    let white = layer([255, 255, 255], font, icons);
    let side = sankasi_toolkit::vibrancy::premultiplied_from_black_white(&black, &white);
    let row_side = if row > 0 {
        sankasi_toolkit::vibrancy::premultiplied_from_black_white(
            &row_layer([0, 0, 0], font),
            &row_layer([255, 255, 255], font),
        )
    } else {
        Vec::new()
    };
    let (pw, ph) = main.size_px();
    let sw = (SIDEBAR_W as f32 * kf).round() as usize;
    let row_px = main.px(row as i32).max(0) as usize;
    let mut out: Vec<u32> = main
        .pixels()
        .iter()
        .map(|&p| 0xFF00_0000 | (p & 0x00FF_FFFF))
        .collect();
    for y in 0..ph as usize {
        for x in 0..sw.min(pw as usize) {
            let v = if y < row_px {
                row_side.get(y * sw + x)
            } else {
                side.get((y - row_px) * sw + x)
            };
            if let Some(&v) = v {
                out[y * pw as usize + x] = v;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_toolkit::render::u32_to_rgb;

    fn frame(hover: Option<&sankasi_toolkit::anim::HoverAnim>) -> (Theme, Vec<u32>, u32) {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut main = Renderer::new(1280, 800);
        let state = SettingsState::new();
        let mut fm = FocusManager::new();
        let now = std::time::Instant::now();
        crate::draw_frame_hover(
            &mut main, &theme, &mut font, &mut icons, &state, &mut fm, hover, now,
        );
        let argb = compose(
            &main, &theme, &mut font, &mut icons, &state, hover, now, &fm,
        );
        (theme, argb, 1280)
    }

    fn alpha(p: u32) -> u32 {
        p >> 24
    }

    #[test]
    fn sidebar_background_is_alpha_zero_and_content_is_opaque() {
        let (_, f, w) = frame(None);
        let at = |x: u32, y: u32| f[(y * w + x) as usize];
        assert_eq!(
            alpha(at(120, 780)),
            0,
            "empty sidebar area below the rows is transparent"
        );
        assert_eq!(alpha(at(225, 500)), 0, "so is the right of the row labels");
        assert_eq!(alpha(at(900, 400)), 255, "content is opaque");
        assert_eq!(alpha(at(400, 780)), 255);
    }

    #[test]
    fn text_icons_and_selection_lie_on_the_material() {
        let (theme, f, w) = frame(None);
        let at = |x: u32, y: u32| f[(y * w + x) as usize];
        // Acrylic uses the shared accent wash rather than an opaque selected-role slab.
        let solid = alpha(at(200, 70));
        assert_eq!(
            solid,
            (sankasi_toolkit::vibrancy::ACRYLIC_SELECTION_ALPHA * 255.0).round() as u32,
            "the selected row uses acrylic alpha"
        );
        let selected = sankasi_toolkit::anim::mix(
            [0, 0, 0],
            theme.accent,
            sankasi_toolkit::vibrancy::ACRYLIC_SELECTION_ALPHA,
        );
        let c = u32_to_rgb(at(200, 70));
        assert!(
            (0..3).all(|k| (c[k] as i32 - selected[k] as i32).abs() <= 2),
            "acrylic selection {c:?}"
        );
        assert_eq!(
            u32_to_rgb(at(13, 70)),
            sankasi_toolkit::controls::selection_indicator_color(&theme),
            "the marker remains visible beside the icon"
        );
        // some label ink is fully opaque and some antialiased edge is partly transparent
        let row: Vec<u32> = (40..140).map(|x| alpha(at(x, 106))).collect(); // the second row's label line
        assert!(row.contains(&255), "no opaque ink in the label row");
        assert!(
            row.iter().any(|&a| a > 0 && a < 255),
            "no antialiased text edge"
        );
        // the search field is a translucent wash (about 60 %)
        let field = alpha(at(120, 12));
        assert!((140..=165).contains(&field), "search field alpha {field}");
    }

    #[test]
    fn hairline_edge_is_drawn_and_reduce_transparency_disables_it() {
        let (_, f, w) = frame(None);
        let edge = alpha(f[(500 * w + 239) as usize]);
        assert!((90..=115).contains(&edge), "hairline alpha {edge}");
        let mut t = Theme::dark();
        t.reduce_transparency = true;
        assert!(!allowed(&t));
        assert!(allowed(&Theme::dark()));
    }

    /// BL4411: the whole window is glass: drawn with every root fill black and then white, the frame's page and sidebar backgrounds are alpha 0
    /// (the compositor's acrylic shows through), while text, icons and cards are opaque or antialiased over it, and the title row is part of it.
    /// With SANKASI_DUMP_GLASS=/path the premultiplied frame is written there (u32 LE, 1280 x 800) for the compositor's render check.
    #[test]
    fn bl4411_the_whole_window_is_glass() {
        // BL4418: SANKASI_DUMP_GLASS_THEME=light dumps the Daylight frame for the compositor's review renders
        let theme = if std::env::var("SANKASI_DUMP_GLASS_THEME").as_deref() == Ok("light") {
            Theme::light()
        } else {
            Theme::dark()
        };
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let state = SettingsState::new();
        let (mut black, mut white, mut scratch) = (
            Renderer::new(1280, 800),
            Renderer::new(1280, 800),
            Renderer::new(1, 1),
        );
        let now = std::time::Instant::now();
        // BL5042: the glass header band lives in the unified title row; draw the frame as the shipped
        // unified window does so the row's layer is measured.
        crate::layout::set_unified(true);
        let f = crate::glass_frame(
            &mut black,
            &mut white,
            &mut scratch,
            &theme,
            &mut font,
            &mut icons,
            &state,
            None,
            now,
            None,
        );
        crate::layout::set_unified(false);
        let at = |x: u32, y: u32| f[(y * 1280 + x) as usize];
        // empty page background: far right, under the content; empty sidebar below the rows; the row above the page
        // BL5042: the sidebar and the title row are now distinct translucent glass layers (the shared
        // window_focus::glass_tint backings), so they carry real alpha instead of the old full transparency;
        // only the page background stays the pure acrylic (alpha 0).
        // BL9005 (BL5085/BL5295): the page background is the faint content-plane backing (12 %), not a solid fill
        assert!(
            alpha(at(1250, 400)) <= 34,
            "the page background is transparent but for the faint content plane: {}", alpha(at(1250, 400))
        );
        assert!(
            alpha(at(120, 790)) > 0 && alpha(at(120, 790)) < 255,
            "the sidebar glass layer is translucent (BL5042), alpha {}",
            alpha(at(120, 790))
        );
        assert!(
            alpha(at(1100, 10)) > 0 && alpha(at(1100, 10)) < 255,
            "the title row glass band is translucent (BL5042), alpha {}",
            alpha(at(1100, 10))
        );
        // something is drawn: opaque ink and cards
        let opaque = f.iter().filter(|p| alpha(**p) == 255).count();
        let clear = f.iter().filter(|p| alpha(**p) <= 34).count(); // BL9005 (BL5085): the content plane carries a 12 % backing (alpha 30), still see-through
        assert!(opaque > 20_000, "ink and cards are drawn: {opaque}");
        // BL5042: the sidebar and title-row glass layers now carry the shared translucent backings,
        // so the fully clear share of the empty frame drops from over a third to about 29 %.
        assert!(
            clear > f.len() / 4,
            "most of the empty window is see-through: {clear} of {}",
            f.len()
        );
        // the root fill key is reset
        assert_eq!(sankasi_toolkit::window_focus::glass_key(), None);
        if let Ok(path) = std::env::var("SANKASI_DUMP_GLASS") {
            let bytes: Vec<u8> = f.iter().flat_map(|p| p.to_le_bytes()).collect();
            std::fs::write(path, bytes).unwrap();
        }
        // for contrast measurements: the same frame with its light ink taken out, and the halo's shadow where the ink was
        if let Ok(path) = std::env::var("SANKASI_DUMP_GLASS_NOINK") {
            let ha = sankasi_toolkit::vibrancy::halo_alpha(&f, 1280, 800, 1.0);
            let noink: Vec<u8> = f
                .iter()
                .zip(&ha)
                .flat_map(|(p, h)| {
                    let a = p >> 24;
                    let luma = if a == 0 {
                        0.0
                    } else {
                        (0.2126 * ((p >> 16) & 255) as f32
                            + 0.7152 * ((p >> 8) & 255) as f32
                            + 0.0722 * (p & 255) as f32)
                            * 255.0
                            / a as f32
                    };
                    let v = if a >= 128 && luma >= 0.82 * 255.0 {
                        (*h as u32) << 24
                    } else {
                        *p
                    };
                    v.to_le_bytes()
                })
                .collect();
            std::fs::write(path, noink).unwrap();
        }
    }
}
