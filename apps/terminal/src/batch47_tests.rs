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

/// BL5292 loop #74: the frame's wash as the presented frame shows it — the frame clear (the root clear is the key in a glass pass) mixed toward the
/// Obsidian tint at the body wash's share of logical row `y` (scale `k`).
fn wash_px(theme: &Theme, y: i32, bottom: i32) -> [u8; 3] {
    let canvas = sankasi_toolkit::window_focus::canvas(theme.token("bg").unwrap_or(theme.bg), theme);
    crate::term::TerminalState::lay_wash(canvas, y, crate::tabs::grid_top() as i32, bottom)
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
    // BL5292 loop #78: the wash covers the CARD rect — from under the strip to the card's bottom edge — and stops there; the owner's
    // clear-gutter design (BL9041, design card-glass §2.1) stays clear glass in the bottom 12 px. The dense end of the gradient wash
    // reaches the card's bottom edge (logical 495 of the 900 x 508 window).
    let bottom = crate::TERMINAL_CARD_BOTTOM; // the gradient's reference bottom (BL5292 loop #74)
    for ly in [h as i32 - 60, h as i32 - 30] {
        assert_eq!(at(&buf, w as i32 / 2, ly), wash_px(&theme, ly / 2, bottom), "logical row {} is the body's glass to the card's bottom edge", ly / 2);
    }
    // the gutter row above the enclosure's bottom shadow: the owner's clear glass, not the wash
    assert_eq!(at(&buf, w as i32 / 2, h as i32 - 12), canvas, "logical row 502 is the owner's clear gutter (BL9041, design §2.1)");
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
        // BL5292 loop #74: an empty cell is the frame's wash at its own row (the body is glass, not a black inset): the frame clear mixed
        // toward the Obsidian tint at the body wash's share of that row
        assert_eq!(cell, wash_px(&theme, 600 / 2, crate::TERMINAL_CARD_BOTTOM), "dark={}: an empty cell is the body wash at its row, {cell:?}", theme.dark);
    }
}
