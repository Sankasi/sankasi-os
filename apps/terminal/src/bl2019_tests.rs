//! BL2019: one Terminal control band. In the unified title row the tab strip, New tab and both split controls are the one 36 px band (BL4108) at
//! the top of the window and no second band exists; the split actions stay in the command palette and on their shortcuts. Painted through
//! the production strip painters at the unified geometry (28 px, tabs starting after the compositor's buttons).
use super::*;

const W: u32 = 900;
const BAR_H: u32 = 36;
const INSET: u32 = 72;

fn render(theme: &Theme, tab_count: usize) -> (Renderer, TabManager) {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    while tabs.len() < tab_count {
        tabs.new_tab(&config);
    }
    let mut buf = Renderer::new(W, 120);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    let strip = theme.token("titlebar").unwrap_or(theme.panel);
    buf.fill_rect(0, 0, W, BAR_H, strip);
    let mut font = FontCache::new(13.0);
    draw_tab_strip(&mut buf, theme, &mut font, &tabs, strip, None, std::time::Instant::now(), INSET, BAR_H);
    draw_strip_buttons_in(&mut buf, theme, &mut font, &tabs, strip, BAR_H);
    (buf, tabs)
}

fn ink_in(buf: &Renderer, bg: [u8; 3], r: (i32, i32, u32, u32)) -> usize {
    let (w, _) = buf.size();
    let bg = sankasi_toolkit::render::rgb_to_u32(bg);
    let mut n = 0;
    for y in r.1..r.1 + r.3 as i32 {
        for x in r.0..r.0 + r.2 as i32 {
            n += usize::from(buf.pixels()[y as usize * w as usize + x as usize] != bg);
        }
    }
    n
}

#[test]
fn bl2019_tabs_new_tab_and_both_splits_are_one_band_and_there_is_no_second_one() {
    let theme = Theme::dark();
    let strip = theme.token("titlebar").unwrap_or(theme.panel);
    let (buf, tabs) = render(&theme, 2);
    // one band: the unified row, 36 px (BL4108); the old layout had the compositor's bar and a 36 px strip under it
    assert_eq!(tabs::control_bands(true), vec![(0, 36)]);
    assert_eq!(tabs::control_bands(false).len(), 2);
    assert!(tabs::wants_unified_titlebar(true, true), "asked for whenever the compositor offers it");
    assert!(!tabs::wants_unified_titlebar(false, true) && !tabs::wants_unified_titlebar(true, false), "else the old layout");
    // the three controls and the tabs all live in that band
    let buttons = [tabs::StripButton::Split, tabs::StripButton::SplitStacked];
    let tab_area_end = W - tabs::strip_group_reserve(W);
    for b in buttons {
        let (x, y, w, h) = tabs::strip_button_rect_in(W, b, BAR_H);
        // BL2412: buttons are 22 × 22, vertically centred in the bar band.
        let expected_y = ((BAR_H as i32).saturating_sub(tabs::STRIP_BTN as i32)) / 2;
        assert_eq!((y, h), (expected_y, tabs::STRIP_BTN), "{b:?} is in the band");
        assert!(x as u32 >= tab_area_end - 4 && (x as u32 + w) <= W, "{b:?} is in the right-hand group, clear of the tabs");
        assert!(ink_in(&buf, strip, (x, y, w, h)) > 10, "{b:?} is painted");
    }
    // BL4108: the new-tab button follows the last tab, 28 x 28, centred in the band
    let (nx, ny, nw, nh) = tabs.new_tab_rect(W);
    assert_eq!((nw, nh, ny), (32, 32, 2), "the + button is in the band");
    assert!(ink_in(&buf, strip, (nx, ny, nw, nh)) > 10, "the + button is painted");
    let first = tabs::tab_bar_hit_in(INSET as f64 + 10.0, 10.0, tabs.len(), INSET, BAR_H);
    assert_eq!(first, Some((0, false)), "the first tab is in the same band, clear of the compositor's buttons");
    assert!(ink_in(&buf, strip, (INSET as i32, 0, tabs::TAB_W, BAR_H)) > 100, "the tabs are painted");
    // and nothing is painted in a second control band under it: the rows below the strip are the grid background
    let bg = theme.token("bg").unwrap_or(theme.bg);
    assert_eq!(ink_in(&buf, bg, (0, BAR_H as i32 + 1, W, 36 - 1)), 0, "no second band below the strip");
    // BL2412: hit testing: buttons are 22 × 22, vertically centred in the bar band.
    for b in buttons {
        let (x, y, w, h) = tabs::strip_button_rect_in(W, b, BAR_H);
        let expected_y = ((BAR_H as i32).saturating_sub(tabs::STRIP_BTN as i32)) / 2;
        assert!(x >= 0 && y == expected_y && h == tabs::STRIP_BTN && w == tabs::STRIP_BTN,
            "{b:?}: expected ({expected_y}, 22, 22), got ({y}, {h}, {w})");
    }
}

#[test]
fn bl2019_the_split_actions_remain_in_the_command_palette_and_on_their_shortcuts() {
    // the palette (the menu of commands) lists both, with their shortcuts
    let entries: Vec<(&str, &str)> = crate::palette::ENTRIES.iter().map(|e| (e.id, e.shortcut)).collect();
    assert!(entries.contains(&("split_vertical", "Ctrl+Shift+E")) && entries.contains(&("split_horizontal", "Ctrl+Shift+O")), "{entries:?}");
    // the keymap resolves the shortcuts to the split actions
    let km = crate::keymap::Keymap::defaults();
    assert_eq!(km.resolve(18, true, true, false), Some("split_vertical"));
    assert_eq!(km.resolve(24, true, true, false), Some("split_horizontal"));
    // and the actions split the active tab, with the strip buttons doing the same
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    strip_button_action(&mut tabs, &config, tabs::StripButton::Split);
    assert_eq!(tabs.active_pane_count(), 2, "Split vertical");
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    strip_button_action(&mut tabs, &config, tabs::StripButton::SplitStacked);
    assert_eq!(tabs.active_pane_count(), 2, "Split horizontal");
}
