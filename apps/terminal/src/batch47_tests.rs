//! Verification batch 47 (A4): render checks of the Terminal redesign rows (BL4110-BL4119) at 900 x 508 scale 2.
use super::*;
use std::time::{Duration, Instant};

fn fixture(n: usize) -> TabManager {
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, 900, 508);
    for i in 0..n {
        tabs.new_tab(&config);
        tabs.rename_tab(i, Some(&format!("tab {i}")));
    }
    tabs.set_active(n - 1);
    tabs
}

fn at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[y as usize * w as usize + x as usize])
}

/// The tab row's painter owns the 36 px row: tooltips and popovers are overlays (draw_overlays). With a tooltip due, 30 tabs and the overflow menu open, `draw_bar` must paint
/// nothing below its row.
#[test]
fn bl4110_the_row_painter_paints_nothing_below_its_row() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut tabs = fixture(30);
        let t0 = Instant::now();
        tabs.track_tooltip(Some(3), t0);
        tabs.overflow_open = true;
        let mut buf = Renderer::new_scaled(900, 508, 2);
        let clear = [1, 2, 3];
        buf.clear(clear);
        titlerow::draw_bar(&mut buf, &theme, &tabs, None, t0 + Duration::from_millis(600), theme.token("titlebar").unwrap_or(theme.panel));
        let (w, h) = buf.size_px();
        let stray = (72..h as i32).flat_map(|y| (0..w as i32).map(move |x| (x, y))).filter(|&(x, y)| at(&buf, x, y) != clear).count();
        assert_eq!(stray, 0, "dark={}: {stray} px painted below the row by the row painter", theme.dark);
    }
}

/// One chevron: the overflow button's ink is the 14 px icon alone, not the icon plus a hand-drawn 10 px v on top of it (BL4111).
#[test]
fn bl4111_the_overflow_chevron_is_drawn_once() {
    let theme = Theme::dark();
    let tabs = fixture(30);
    let fill = theme.token("titlebar").unwrap_or(theme.panel);
    let mut with_bar = Renderer::new_scaled(900, 508, 2);
    with_bar.clear(fill);
    titlerow::draw_bar(&mut with_bar, &theme, &tabs, None, Instant::now() + Duration::from_secs(1), fill);
    let (cx, cy, cw, ch) = tabs.chevron_rect(900);
    let ink = |b: &Renderer| (cy * 2..(cy + ch as i32) * 2).flat_map(|y| (cx * 2..(cx + cw as i32) * 2).map(move |x| (x, y))).filter(|&(x, y)| at(b, x, y) != fill).count();
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    icons.set_scale(2);
    let secondary = theme.token("text_secondary").unwrap_or(theme.mut_);
    let icon = icons.get("chevron-down", 14, secondary).expect("the icon theme has chevron-down");
    let mut only_icon = Renderer::new_scaled(900, 508, 2);
    only_icon.clear(fill);
    sankasi_toolkit::icons::blit_icon(&mut only_icon, &icon, cx + (cw as i32 - 14) / 2, cy + (ch as i32 - 14) / 2);
    let (a, b) = (ink(&with_bar), ink(&only_icon));
    assert!(a as f32 <= b as f32 * 1.15, "the chevron button has {a} ink px, the icon alone {b}: a second glyph is drawn over it");
}

/// BL4113: the footer is gone: with the status strip removed the grid reaches the bottom of the window and the last rows of the frame are the canvas, not a strip.
#[test]
fn bl4113_the_bottom_rows_of_the_frame_are_the_canvas() {
    let theme = Theme::dark();
    let tabs = fixture(2);
    let mut buf = Renderer::new_scaled(900, 508, 2);
    draw_frame_hover(&mut buf, &theme, &mut FontCache::new(13.0), &tabs, None, Instant::now() + Duration::from_secs(1));
    let (w, h) = buf.size_px();
    let canvas = sankasi_toolkit::window_focus::canvas(theme.token("bg").unwrap_or(theme.bg), &theme);
    let body = crate::term::TerminalState::body_solid(&theme);
    // BL9810: the bottom 12 px gutter is the canvas; above it sits the SOLID body card
    for y in [h as i32 - 1, h as i32 - 12] {
        assert_eq!(at(&buf, w as i32 / 2, y), canvas, "row {y} from the top is the canvas gutter");
    }
    assert_eq!(at(&buf, w as i32 / 2, h as i32 - 30), body, "row -30 is the solid body card");
}

/// BL4117 vs addendum 4: the grid's default background (ANSI slot 0) and the canvas around it are one colour: no visible rectangle where the grid stops (the left padding is the canvas fill, the
/// cells are the palette's BG).
#[test]
fn bl4117_the_palette_background_is_the_canvas_colour() {
    for theme in [Theme::dark(), Theme::light()] {
        let tabs = fixture(2);
        let mut buf = Renderer::new_scaled(900, 508, 2);
        draw_frame_hover(&mut buf, &theme, &mut FontCache::new(13.0), &tabs, None, Instant::now() + Duration::from_secs(1));
        let cell = at(&buf, 600, 600);
        // BL9810: an empty cell is the SOLID body colour; the gutter beside it stays the canvas
        assert_eq!(cell, crate::term::TerminalState::body_solid(&theme), "dark={}: an empty cell is the solid body", theme.dark);
    }
}
