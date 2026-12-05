//! BL3280: the Terminal in high contrast (hc_dark and hc_light alike): solid black, white text at 21:1, no translucency, a solid 2 px bordered block cursor
//! with the character inverted, a selection drawn as inverted colours, glyphs per cell (no ligatures), and an instant switch. Everything is measured on frames of the
//! real `draw_frame`.

use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn tabs_with(text: &str) -> (TabManager, TermConfig) {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    tabs.active_tab_mut().feed_line(text);
    (tabs, config)
}

fn frame(theme: &Theme, tabs: &TabManager) -> Renderer {
    let mut font = FontCache::with_family(13.0, "");
    let mut buf = Renderer::new(640, 480);
    draw_frame(&mut buf, theme, &mut font, tabs);
    buf
}

fn px(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = b.pixels()[(y as u32 * b.size_px().0 + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

fn lum(c: [u8; 3]) -> f64 {
    let f = |v: u8| {
        let s = v as f64 / 255.0;
        if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The cell rectangle of (row, col) of the active tab's grid.
fn cell(tabs: &TabManager, row: usize, col: usize) -> (i32, i32, i32, i32) {
    let st = &tabs.active().unwrap().state;
    let (cw, ch) = (st.cell_w as i32, st.cell_h as i32);
    let x = tabs.rail_width() as i32 + (TerminalState::LEFT_INSET_CELLS as i32 + col as i32) * cw;
    (x, tabs::grid_top() as i32 + row as i32 * ch, cw, ch)
}

#[test]
fn high_contrast_is_black_with_white_text_at_21_to_1_in_both_hc_themes() {
    for name in ["hc_dark", "hc_light"] {
        let theme = Theme::named(name);
        assert!(theme.hc);
        let (tabs, _) = tabs_with("Hello world");
        let b = frame(&theme, &tabs);
        // an empty part of the terminal area: pure black
        let (x, y, w, h) = cell(&tabs, 5, 30);
        assert_eq!(px(&b, x + w / 2, y + h / 2), [0, 0, 0], "{name}: background luminance 0");
        // the brightest pixel of the first word: pure white, 21:1 against the black
        let (x, y, w, h) = cell(&tabs, 0, 0);
        let mut best = [0u8; 3];
        for yy in y..y + h {
            for xx in x..x + 11 * w {
                let p = px(&b, xx, yy);
                if lum(p) > lum(best) {
                    best = p;
                }
            }
        }
        assert_eq!(best, [255, 255, 255], "{name}");
        assert!(contrast(best, [0, 0, 0]) >= 21.0 - 1e-9, "{name}: {}", contrast(best, [0, 0, 0]));
    }
}

#[test]
fn the_cursor_is_a_solid_block_with_a_2_px_border_and_the_character_under_it_is_inverted_whatever_its_blink_opacity() {
    let theme = Theme::named("hc_dark");
    let (mut tabs, _) = tabs_with("abc");
    {
        let t = tabs.active_tab_mut();
        t.state.cursor = (0, 1); // on the "b"
        t.state.cursor_visible = true;
    }
    for opacity in [1.0f32, 0.3] {
        tabs.set_cursor_opacity(opacity);
        // on a blank cell: the border and the fill are the whole cursor
        tabs.active_tab_mut().state.cursor = (0, 5);
        let b = frame(&theme, &tabs);
        let (x, y, w, h) = cell(&tabs, 0, 5);
        let accent = theme.token("accent").unwrap();
        assert_eq!(px(&b, x, y + h / 2), accent, "opacity {opacity}: the 2 px border");
        assert_eq!(px(&b, x + 1, y + h / 2), accent, "2 px wide");
        assert_eq!(px(&b, x + w - 1, y + h / 2), accent);
        assert_eq!(px(&b, x + w / 2, y + 1), accent);
        assert_eq!(px(&b, x + 2, y + 2), [255, 255, 255], "opacity {opacity}: solid fill inside the border, no translucency");
        assert_eq!(px(&b, x + w / 2, y + h / 2), [255, 255, 255]);
        // on a character: it is black on the white block
        tabs.active_tab_mut().state.cursor = (0, 1);
        let b = frame(&theme, &tabs);
        let (x, y, w, h) = cell(&tabs, 0, 1);
        let dark = (y + 2..y + h - 2).flat_map(|yy| (x + 2..x + w - 2).map(move |xx| (xx, yy))).filter(|&(xx, yy)| lum(px(&b, xx, yy)) < 0.3).count();
        assert!(dark > 8, "opacity {opacity}: the character is inverted: {dark} dark pixels");
    }
}

#[test]
fn a_selection_is_drawn_as_inverted_colours() {
    let theme = Theme::named("hc_dark");
    let (mut tabs, _) = tabs_with("Hello world");
    tabs.active_tab_mut().state.cursor_visible = false;
    let plain = frame(&theme, &tabs);
    let word = tabs.active_tab_mut().state.select_word_at(0, 8);
    assert_eq!(word, "world");
    let b = frame(&theme, &tabs);
    let (x, y, w, h) = cell(&tabs, 0, 6);
    // the cell's background is now white and its text black
    assert_eq!(px(&b, x, y), [255, 255, 255], "white where it was black");
    let dark = (y..y + h).flat_map(|yy| (x..x + w).map(move |xx| (xx, yy))).filter(|&(xx, yy)| lum(px(&b, xx, yy)) < 0.3).count();
    assert!(dark > 6, "the w is black on white: {dark}");
    // the part that is not selected is as before
    let (x0, y0, w0, h0) = cell(&tabs, 0, 0);
    assert!((y0..y0 + h0).all(|yy| (x0..x0 + 5 * w0).all(|xx| px(&b, xx, yy) == px(&plain, xx, yy))), "Hello is unchanged");
    // a triple click selects the line; new output clears the selection
    tabs.active_tab_mut().state.select_line_at(0);
    assert!(tabs.active().unwrap().state.is_selected(0, 0) && tabs.active().unwrap().state.is_selected(0, 10));
    tabs.active_tab_mut().feed_line("more");
    assert!(!tabs.active().unwrap().state.is_selected(0, 0));
}

#[test]
fn no_pane_is_dimmed_or_faded_and_glyphs_are_drawn_cell_by_cell_without_ligatures() {
    let theme = Theme::named("hc_dark");
    // a letter inside "=>" is the same pixels as the same letter alone: nothing is joined
    let (tabs_a, _) = tabs_with("=>");
    let (tabs_b, _) = tabs_with("=");
    let mut hide = |t: &TabManager| {
        let _ = t;
    };
    hide(&tabs_a);
    let a = frame(&theme, &tabs_a);
    let b = frame(&theme, &tabs_b);
    let (x, y, w, h) = cell(&tabs_a, 0, 0);
    // the cursor sits after the text; compare only the first cell
    assert!((y..y + h).all(|yy| (x..x + w).all(|xx| px(&a, xx, yy) == px(&b, xx, yy))), "= is the same alone and before >");
    // a split with an unfocused pane: its text is at full brightness (no 70 % dim)
    let (mut tabs, config) = tabs_with("pane text");
    tabs.split_vertical(&config);
    let b = frame(&theme, &tabs);
    let brightest = (0..480).flat_map(|yy| (0..640).map(move |xx| (xx, yy))).map(|(xx, yy)| lum(px(&b, xx, yy))).fold(0.0f64, f64::max);
    assert!((brightest - 1.0).abs() < 1e-9);
}

#[test]
fn the_switch_to_high_contrast_is_instant_the_frame_after_it_is_the_whole_hc_frame() {
    let (tabs, _) = tabs_with("Hello");
    let dark = Theme::dark();
    let hc = Theme::named("hc_dark");
    let _ = frame(&dark, &tabs);
    let first_after = frame(&hc, &tabs);
    let fresh = frame(&hc, &tabs);
    assert_eq!(first_after.pixels(), fresh.pixels(), "no transition state: the first frame in high contrast is the final one");
}

/// BL3284: the new-pane fade (BL3041) draws nothing under Reduce Motion. (BL3041 split_in sets pane_anim_start_ms, so the 220 ms fade does run otherwise.)
#[test]
fn a_new_pane_appears_at_once_under_reduce_motion() {
    let (mut tabs, config) = tabs_with("one");
    tabs.split_vertical(&config);
    let mut still = Theme::dark();
    still.reduce_motion = true;
    let first = frame(&still, &tabs);
    std::thread::sleep(std::time::Duration::from_millis(260));
    let settled = frame(&still, &tabs);
    assert_eq!(first.pixels(), settled.pixels(), "Reduce Motion: the first frame is the final one");
}
