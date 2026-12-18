//! BL5061 (loop20/files-artwork-widths, review 1110 proposal 6): the Documents
//! sidebar place carries its own colourful folder artwork (folder-documents-color,
//! the same icon the file list uses for the folder) instead of an emerald tile that
//! rendered like the Home tile at 20 px; the restore-session offer sits directly
//! on the toolbar band with no inset accent pill face; and the toolbar band and
//! sidebar depth stay correct at wide (1280) and snapped half-screen (640) widths.

use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use crate::view::ContentView;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// Draw the whole Files frame at `w` (the shell layout::set_window_w + draw_frame path).
fn frame(w: u32, model: &crate::model::FileModel) -> Renderer {
    let theme = Theme::dark();
    let mut buf = Renderer::new(w, 800);
    buf.clear(theme.bg);
    crate::controls::clear();
    crate::layout::set_window_w(w);
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    crate::draw_frame(
        &mut buf,
        &theme,
        &mut font,
        &mut icons,
        model,
        &Sidebar::new(),
        &Toolbar::new(),
        &ContentView::new(),
    );
    crate::layout::set_window_w(0);
    buf
}

/// BL5061: the Documents sidebar row shows the colourful folder-documents-color
/// artwork - visibly painted, and different from the Home tile.
#[test]
fn bl5061_documents_sidebar_row_has_its_own_colourful_artwork() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(300, 400);
    buf.clear(theme.panel);
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    assert!(
        icons.has("folder-documents-color"),
        "the theme resolves folder-documents-color"
    );
    crate::sidebar::draw_sidebar_row_with_icon(
        &mut buf, &mut font, &mut icons, &theme, 0, 0, 300, "Documents",
        crate::sidebar::icon_name_for_place("Documents"), theme.fg, false, theme.line,
    );
    let mut home = Renderer::new(300, 400);
    home.clear(theme.panel);
    crate::sidebar::draw_sidebar_row_with_icon(
        &mut home, &mut font, &mut icons, &theme, 0, 0, 300, "Home",
        crate::sidebar::icon_name_for_place("Home"), theme.fg, false, theme.line,
    );
    // the tile slot (x 16..40, y 16..40 physical) is painted in both rows and
    // the Documents artwork differs from the Home tile across the slot
    let (w, _) = buf.size_px();
    let mut diff = 0usize;
    for y in 16..40 {
        for x in 16..40 {
            let a = u32_to_rgb(buf.pixels()[(y * w + x) as usize]);
            let b = u32_to_rgb(home.pixels()[(y * w + x) as usize]);
            if a != b {
                diff += 1;
            }
        }
    }
    assert!(diff > 40, "Documents artwork differs from the Home tile ({diff} px differ)");
}

/// BL5061: at wide (1280) and snapped half-screen (640) widths the toolbar band
/// and the sidebar both keep their depth: the toolbar band is painted its band
/// colour across the content width, the sidebar divider separates sidebar from
/// canvas, and the sidebar icon column carries artwork in both passes.
#[test]
fn bl5061_toolbar_and_sidebar_depth_at_wide_and_snapped_widths() {
    let theme = Theme::dark();
    for (w, label) in [(1280u32, "wide"), (640, "snapped half-screen")] {
        let buf = frame(w, &crate::model::FileModel::new());
        let (pw, _) = buf.size_px();
        let at = |x: u32, y: u32| u32_to_rgb(buf.pixels()[(y * pw + x) as usize]);
        // BL10000 (files/body-not-solid-light-unreadable, P0): the toolbar band is the owner's solid body — one
        // surface with the list body and the footer band in every path — so the body token, not layout::band_bg's
        // theme surface, is the colour the band carries.
        let band = crate::view::body_fill(&theme);
        let top = crate::layout::sidebar_top() as u32;
        // the toolbar band is painted its band colour: most of the band rect
        // (controls carve out a minority) matches band_bg
        let (tb_x, tb_y, tb_w, tb_h) = crate::layout::toolbar_rect(w);
        let total = (tb_w as usize) * (tb_h as usize);
        let matched = (0..tb_h)
            .map(|dy| tb_y as u32 + dy)
            .map(|y| {
                (0..tb_w)
                    .filter(|&dx| {
                        let x = tb_x as u32 + dx;
                        u32_to_rgb(buf.pixels()[(y * pw + x) as usize]) == band
                    })
                    .count()
            })
            .sum::<usize>();
        assert!(matched * 2 > total, "{label}: the toolbar band carries the body colour ({matched}/{total} px)");
        // the sidebar divider separates sidebar from canvas at the sidebar edge
        let sw = crate::layout::sidebar_w();
        let divider_y = top + 100;
        let border = theme.token("border").unwrap_or([52, 49, 47]);
        // the divider is real ink between the sidebar's backing and the canvas:
        // neither plain background, nor the raw border, but a border mix over it
        let px = at(sw, divider_y);
        // BL5408 (newer than BL5061): no divider stroke; the 8 px clear gutter separates the cards, so the edge pixel is never the raw border either.
        assert!(px != border, "{label}: no border-coloured divider stroke at the sidebar edge (got {px:?})");
        // the sidebar's icon strip still paints artwork: some ink in the icon column
        let ink: usize = (0..200)
            .filter(|&dy| {
                let y = top + 24 + dy;
                let p = at(sw / 2, y);
                p != theme.panel && p != theme.bg
            })
            .count();
        assert!(ink > 0, "{label}: the sidebar paints content");
    }
}

/// BL5061: at the snapped half-screen width the sidebar collapses to the icon
/// strip (BL1712) and the session offer still fits its band (BL4458), with no
/// pill face anywhere on the band (BL5061 chrome simplification).
#[test]
fn bl5061_snapped_width_keeps_the_collapsed_sidebar_and_a_quiet_session_offer() {
    let theme = Theme::dark();
    crate::layout::set_window_w(640);
    assert!(crate::layout::collapsed(), "640 is a half-screen tile: the sidebar collapses");
    assert_eq!(crate::layout::sidebar_w(), crate::layout::COLLAPSED_W);
    crate::layout::set_window_w(0);
    // the session offer on the band: every sampled face pixel is the band colour
    // (no inset accent pill), at wide and snapped widths alike
    for (w, label) in [(900u32, "wide"), (500, "snapped")] {
        let mut buf = Renderer::new(w, 80);
        buf.clear(theme.bg);
        crate::controls::clear();
        crate::banner::draw_session(&mut buf, &theme, &mut FontCache::new(13.0), 0, 20, w, 1);
        let (pw, _) = buf.size_px();
        let band = crate::layout::band_bg(&theme);
        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
        let pill = sankasi_toolkit::anim::mix(band, accent, 0.12);
        let pill_hits: usize = (4..(w as i32 - 4)).step_by(8)
            .filter(|&x| {
                let p = u32_to_rgb(buf.pixels()[(38 * pw + x as u32) as usize]);
                p == pill
            })
            .count();
        assert_eq!(pill_hits, 0, "{label}: no accent pill face on the session band");
    }
}
