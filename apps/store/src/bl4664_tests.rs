//! BL4664: the Store's fixed 28 px footer is reserved space - the home's scroll viewport ends
//! above it, the last row is exactly reachable, and an overlay scroll affordance shows while the
//! home moves. Painted through the production paths.
use super::*;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_ui::theme::Theme;

fn app(id: &str, summary: &str, cats: &[&str], origin: &str) -> crate::store_core::AppInfo {
    serde_json::from_value(serde_json::json!({
        "id": id, "name": id, "summary": summary, "pkgname": id,
        "origin": origin, "categories": {"category": cats},
    }))
    .unwrap()
}

/// Enough apps that both home rows are full and the content overflows a 772 px viewport.
fn fixture(n: usize) -> crate::state::StoreState {
    let mut s = crate::state::StoreState::new_for_test();
    s.discover_all = false;
    let apps = (0..n)
        .map(|i| {
            app(
                &format!("org.example.app{i}"),
                "A demo application for the layout tests",
                &["Utility"],
                if i % 2 == 0 { "sankasi-main" } else { "flathub" },
            )
        })
        .collect();
    s.catalog = crate::store_core::Catalog::new(apps);
    s
}

const WIN_W: u32 = 1200;
const WIN_H: u32 = 600;
const FOOTER_H: i32 = 28;

#[test]
fn home_max_scroll_reaches_the_last_row_above_the_footer() {
    let s = fixture(12);
    let max = s.home_max_scroll(WIN_W, WIN_H);
    assert!(max > 0, "a full catalogue must scroll at 800x600-ish viewports");
    // at max scroll the last curated row's cards (with their button area) sit fully inside the viewport
    crate::browse_model::set_home_scroll(max);
    // BL5598: the outcome collections are gone (the v3 categories replace them)
    let rows = 2;
    let (_, y, _, h) = crate::browse_model::home_card_rect(rows - 1, 0, WIN_W);
    let viewport_bottom = WIN_H as i32 - FOOTER_H;
    assert!(
        y + h <= viewport_bottom,
        "the last card row ends at {y}+{h}, past the viewport bottom {viewport_bottom}"
    );
    // the content bottom (with its closing margin) is exactly reachable, no phantom over-scroll
    crate::browse_model::set_home_scroll(0);
    let bottom = crate::browse_model::home_content_bottom(rows, WIN_W);
    assert!(bottom - max <= viewport_bottom && bottom - max > viewport_bottom - 40, "bottom {bottom} max {max} viewport {viewport_bottom}");
    crate::browse_model::set_home_scroll(0);
}

#[test]
fn at_max_scroll_no_home_pixel_is_painted_in_the_footer_band() {
    let theme = Theme::dark();
    let mut s = fixture(12);
    s.scroll_home(100_000, WIN_W, WIN_H);
    assert!(crate::browse_model::home_scroll() > 0, "the fixture must scroll");
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(WIN_W, WIN_H);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    // the browse view is drawn with the footer's height already reserved (h = win_h - 28),
    // exactly as draw_frame_at does before painting the status bar over the last band
    crate::ui_browse::draw(
        std::time::Instant::now(),
        &mut buf,
        &theme,
        &mut font,
        0,
        0,
        WIN_W,
        WIN_H - FOOTER_H as u32,
        &s,
    );
    // the reserved footer band: the buffer is WIN_H tall but the view was drawn with the
    // footer's height already taken (h = win_h - 28), so nothing the home paints may land
    // in the last 28 px - the status bar owns that band
    let bg = theme.token("bg").unwrap_or(theme.bg);
    let band_top = (WIN_H - FOOTER_H as u32) as usize;
    let (w, h) = buf.size_px();
    for y in band_top..h as usize {
        for x in (crate::browse_model::content_x() as usize..(crate::browse_model::content_x() + 400) as usize).step_by(4) {
            assert_eq!(
                u32_to_rgb(buf.pixels()[y * w as usize + x]),
                bg,
                "a home pixel leaked into the reserved footer band at y={y} x={x}"
            );
        }
    }
    // and the scrolled second row is fully inside the viewport, not cut by it
    let (_, y, _, ch) = crate::browse_model::home_card_rect(1, 0, WIN_W);
    assert!(y >= 0 && y + ch <= band_top as i32, "the last card row ends at {y}+{ch}, past the viewport {band_top}");
}

#[test]
fn the_scroll_affordance_appears_while_the_home_moves_and_tracks_the_offset() {
    let theme = Theme::dark();
    let mut s = fixture(12);
    // a first frame paints nothing (the home has not moved yet)
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(WIN_W, WIN_H);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    crate::ui_browse::draw(
        std::time::Instant::now(),
        &mut buf,
        &theme,
        &mut font,
        0,
        0,
        WIN_W,
        WIN_H - FOOTER_H as u32,
        &s,
    );
    let scrollbar_x = crate::browse_model::content_x() + crate::browse_model::main_w(WIN_W) - 8;
    // the thumb is `border` blended at 60% over the background; match that colour exactly so
    // card ink in the same column does not count
    let bg = theme.token("bg").unwrap_or(theme.bg);
    let border = theme.token("border").unwrap_or(theme.line);
    let thumb_c = sankasi_toolkit::anim::mix(bg, border, 0.6);
    let band = |buf: &Renderer| {
        let mut hit = 0;
        for y in 0..(WIN_H as i32 - FOOTER_H) {
            if u32_to_rgb(buf.pixels()[y as usize * WIN_W as usize + scrollbar_x as usize]) == thumb_c {
                hit += 1;
            }
        }
        hit
    };
    assert_eq!(band(&buf), 0, "no affordance before the home moves");
    let _ = bg;
    // scroll: the affordance shows and its thumb starts at the top
    let moved = s.scroll_home(120, WIN_W, WIN_H);
    assert!(moved);
    let mut buf = Renderer::new(WIN_W, WIN_H);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    crate::ui_browse::draw(
        std::time::Instant::now(),
        &mut buf,
        &theme,
        &mut font,
        0,
        0,
        WIN_W,
        WIN_H - FOOTER_H as u32,
        &s,
    );
    let hit = band(&buf);
assert!(hit >= 24, "the affordance thumb must render after a scroll, got {hit} px");
    // thumb near the top for a small scroll
    let first = (0..(WIN_H as i32 - FOOTER_H))
        .find(|&y| u32_to_rgb(buf.pixels()[y as usize * WIN_W as usize + scrollbar_x as usize]) == thumb_c)
        .unwrap();
    assert!(first < 200, "a small scroll puts the thumb near the top, first hit at {first}");
}
