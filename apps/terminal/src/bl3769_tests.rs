//! BL3769 (docs/design/terminal-redesign.md 2): the process icon, the drag source's shadow and ghost outline, the overflow chevron menu (AC13),
//! wheel scrolling of an overflowing row and the 400 ms tooltip, rendered through the production painter at 900 x 508 scale 2.
use super::*;
use sankasi_toolkit::anim::mix;
use sankasi_toolkit::render::u32_to_rgb;
use std::time::{Duration, Instant};

const K: i32 = 2;

fn fixture(n: usize, active: usize) -> TabManager {
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, 900, 508);
    for i in 0..n {
        tabs.new_tab(&config);
        tabs.rename_tab(i, Some(&format!("tab {i}")));
    }
    tabs.set_active(active);
    tabs
}

fn render(theme: &Theme, tabs: &TabManager, now: Instant) -> Renderer {
    let mut buf = Renderer::new_scaled(900, 508, 2);
    draw_frame_hover(&mut buf, theme, &mut FontCache::new(13.0), tabs, None, now);
    buf
}

fn at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    u32_to_rgb(buf.pixels()[y as usize * w as usize + x as usize])
}

fn near(a: [u8; 3], b: [u8; 3], t: u8) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= t)
}

fn strip(theme: &Theme) -> [u8; 3] {
    theme.token("surface").unwrap_or(theme.panel)  // BL5222/BL5292 (newer than BL4108): the strip is the flat `surface` token (frosted on the glass pass), not `titlebar`
}

/// The 14 px icon sits 10 px in, centred, 6 px before the title: a folder in the `folders` hue (emerald) at an idle prompt, the terminal glyph in
/// the `terminal` hue (cyan) while a program runs; the title starts 6 px after it.
#[test]
fn each_tab_has_a_14_px_hued_process_icon_six_px_before_its_title() {
    for (n, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut tabs = fixture(2, 0);
        tabs.active_tab_mut().state.program_title = None;
        let (x, _) = tabs.strip_layout(900)[0];
        let sel = theme.token("selected").unwrap_or(theme.panel);
        let hue_near = |buf: &Renderer, hue: &str, left: i32| -> usize {
            let (top, bottom) = theme.icon_hue(hue).unwrap();
            (11 * K..25 * K).flat_map(|y| (left * K..(left + 14) * K).map(move |px| (px, y))).filter(|&(px, y)| near(at(buf, px, y), top, 10) || near(at(buf, px, y), bottom, 10)).count()
        };
        let idle = render(&theme, &tabs, Instant::now() + Duration::from_millis(500));
        assert!(hue_near(&idle, "emerald", x + 10) >= 8, "{n}: an idle shell shows the emerald folder");
        assert_eq!(hue_near(&idle, "cyan", x + 10), 0, "{n}: and not the terminal glyph");
        // a running program: the terminal glyph, cyan
        tabs.active_tab_mut().state.program_title = Some("vim".into());
        let busy = render(&theme, &tabs, Instant::now() + Duration::from_millis(500));
        assert!(hue_near(&busy, "cyan", x + 10) >= 8, "{n}: a tab running a program shows the cyan terminal glyph");
        // the 6 px between the icon and the title are empty
        let gap_ink = (8 * K..28 * K).flat_map(|y| ((x + 24) * K..(x + 30) * K).map(move |px| (px, y))).filter(|&(px, y)| !near(at(&busy, px, y), sel, 1)).count();
        assert_eq!(gap_ink, 0, "{n}: 6 px of space between the icon and the title");
        let title_ink = (8 * K..28 * K).flat_map(|y| ((x + 30) * K..(x + 70) * K).map(move |px| (px, y))).filter(|&(px, y)| !near(at(&busy, px, y), sel, 20)).count();
        assert!(title_ink > 10, "{n}: the title starts at the icon + 20 px");
    }
}

/// A dragged tab is lifted: 80 % of its fill, an e3 shadow under it, and a ghost outline marks the slot it would land in.
#[test]
fn a_dragged_tab_is_translucent_with_a_shadow_and_a_ghost_outline_at_the_drop_target() {
    let theme = Theme::light();
    let mut tabs = fixture(3, 0);
    let layout = tabs.strip_layout(900);
    let (x0, w0) = layout[0];
    // drag tab 0 to the middle of tab 2
    let (x2, w2) = layout[2];
    let start = (x0 + 40) as f64;
    let end = (x2 + w2 as i32 / 2) as f64;
    tabs.drag_tab = Some(crate::tabs::DragTabState { index: 0, start_x: start, current_x: end, dragging: true });
    let buf = render(&theme, &tabs, Instant::now() + Duration::from_millis(500));
    let shift = (end - start) as i32;
    let sel = theme.token("selected").unwrap_or(theme.panel);
    let sp = strip(&theme);
    // 80 % opacity: the dragged body is the strip mixed 80 % toward `selected`
    let body = at(&buf, (x0 + shift + w0 as i32 - 40) * K, 27 * K);
    // the e3 shadow has three layers under the translucent tab: 0.95 x 0.92 x 0.88 of the strip shows through
    let lit = [0, 1, 2].map(|c| (sp[c] as f32 * 0.95 * 0.92 * 0.88).round() as u8);
    assert!(near(body, mix(lit, sel, 0.8), 4), "80 % of the selected fill over the shadowed strip: {body:?} vs {:?}", mix(lit, sel, 0.8));
    // the e3 shadow: just under the dragged tab the strip is darker than itself elsewhere
    let under = at(&buf, (x0 + shift + w0 as i32 / 2) * K, 33 * K);
    assert!(under.iter().map(|&v| v as u32).sum::<u32>() < sp.iter().map(|&v| v as u32).sum::<u32>(), "a shadow under the lifted tab: {under:?} vs {sp:?}");
    // the ghost outline at the drop target (tab 2's slot): its left edge column is the accent at half strength over the strip
    let accent = theme.token("accent").unwrap();
    // BL4922: the capsule is widest at mid-height (logical y = 18); sample the outline edge there
    let edge = at(&buf, x2 * K, 18 * K);
    assert!(near(edge, mix(sp, accent, 0.5), 8), "ghost outline at the target slot edge: {edge:?}");
    // the slot the tab came from is left empty (no fill, no underline of its own)
    assert!(near(at(&buf, (x0 + 60) * K, 29 * K), sp, 2) || near(at(&buf, (x0 + 60) * K, 29 * K), strip(&theme), 40), "the source slot is vacated");
}

/// AC13: the chevron button appears when the tabs at their 120 px minimum do not fit the row, and not before; its menu lists every tab with an accent dot on the active one.
#[test]
fn ac13_the_overflow_chevron_appears_exactly_when_the_tabs_do_not_fit_at_minimum_width() {
    let mut first_overflow = None;
    for n in 1..40 {
        let tabs = fixture(n, n - 1);
        let over = tabs.strip_overflowing(900);
        if over && first_overflow.is_none() {
            first_overflow = Some(n);
        }
        assert_eq!(over, first_overflow.is_some_and(|k| n >= k), "{n} tabs: overflow is monotone in the tab count");
        if !over {
            assert!(tabs.strip_layout(900).iter().all(|&(l, w)| l >= 0 && l + w as i32 <= 900), "{n} tabs fit without scrolling");
        }
    }
    let k = first_overflow.expect("40 tabs overflow a 900 px row");
    assert!((5..=8).contains(&k), "at 120 px each, 900 px holds about six tabs: first overflow at {k}");
    assert!(!fixture(k - 1, 0).strip_overflowing(900) && fixture(k, 0).strip_overflowing(900));
    for (n, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let few = fixture(3, 0);
        let many = fixture(30, 29);
        let (cx, cy, cw, ch) = many.chevron_rect(900);
        assert_eq!((cw, ch, cy), (28, 28, 4));
        let ink_at = |buf: &Renderer, tabs: &TabManager| -> usize {
            let (cx, cy, cw, ch) = tabs.chevron_rect(900);
            (cy * K..(cy + ch as i32) * K).flat_map(|y| (cx * K..(cx + cw as i32) * K).map(move |px| (px, y))).filter(|&(px, y)| !near(at(buf, px, y), strip(&theme), 1)).count()
        };
        let now = Instant::now() + Duration::from_millis(500);
        assert!(ink_at(&render(&theme, &many, now), &many) >= 10, "{n}: the chevron is drawn when overflowing");
        assert_eq!(ink_at(&render(&theme, &few, now), &few), 0, "{n}: and not when the tabs fit");
        assert!(many.chevron_hit(900, (cx + 14) as f64, 18.0) && !few.chevron_hit(900, (cx + 14) as f64, 18.0));
        // the new-tab button stays on the row, clear of the chevron
        let (nx, _, nw, _) = many.new_tab_rect(900);
        assert!(nx + nw as i32 <= cx, "{n}: the + button is left of the chevron: {nx} {cx}");
    }
}

#[test]
fn the_overflow_menu_lists_every_tab_with_an_accent_dot_on_the_active_one_and_clicks_switch() {
    for (n, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut tabs = fixture(30, 4);
        tabs.overflow_open = true;
        let (px, py, pw, ph) = tabs.overflow_rect(900);
        assert_eq!(ph, 30 * 28 + 8, "{n}: a 28 px row per tab");
        assert!(px >= 0 && px + pw as i32 <= 900 && py == 36);
        let buf = render(&theme, &tabs, Instant::now() + Duration::from_millis(500));
        let accent = theme.token("accent").unwrap();
        let dot_y = py + 4 + 4 * 28 + 14;
        assert!(near(at(&buf, (px + 16) * K, dot_y * K), accent, 6), "{n}: the accent dot on the active tab's row: {:?}", at(&buf, (px + 16) * K, dot_y * K));
        let other_y = py + 4 + 5 * 28 + 14;
        assert!(!near(at(&buf, (px + 16) * K, other_y * K), accent, 30), "{n}: and only there");
        assert_eq!(tabs.overflow_hit(900, (px + 100) as f64, (py + 4 + 7 * 28 + 10) as f64), Some(7), "{n}: a click on row 7 picks tab 7");
        assert_eq!(tabs.overflow_hit(900, (px - 5) as f64, (py + 20) as f64), None);
        tabs.overflow_open = false;
        assert_eq!(tabs.overflow_hit(900, (px + 100) as f64, (py + 20) as f64), None, "closed: no rows");
    }
}

/// The wheel scrolls an overflowing row sideways and stops at both ends; a fitting row does not scroll; another active tab takes the view back.
#[test]
fn the_wheel_scrolls_an_overflowing_row_and_stops_at_its_ends() {
    let mut tabs = fixture(30, 29);
    let first = |t: &TabManager| t.strip_layout(900)[0].0;
    assert!(first(&tabs) < 0, "the last tab is active: the row is scrolled to it");
    let before = first(&tabs);
    assert!(tabs.scroll_strip(900, -200.0));
    assert_eq!(first(&tabs), before + 200, "a wheel to the left brings earlier tabs back");
    assert!(tabs.scroll_strip(900, -100000.0));
    assert_eq!(first(&tabs), tabs::strip_inset() as i32, "the row stops at its start");
    assert!(!tabs.scroll_strip(900, -50.0), "nothing moves past the start");
    assert!(tabs.scroll_strip(900, 100000.0));
    let end = first(&tabs);
    assert!(!tabs.scroll_strip(900, 50.0) && first(&tabs) == end, "and at its end");
    tabs.set_active(0);
    assert_eq!(first(&tabs), tabs::strip_inset() as i32, "another active tab takes the view back to itself");
    let mut few = fixture(3, 0);
    assert!(!few.scroll_strip(900, 80.0), "a row that fits does not scroll");
    // tabs under the new-tab button and the chevron are not hit
    few = fixture(30, 0);
    let (cx, _, _, _) = few.chevron_rect(900);
    assert!(few.strip_hit(900, (cx + 10) as f64, 10.0).is_none(), "the chevron's room is not a tab");
}

/// The tooltip: the full title and the working directory under the tab after the pointer has rested on it for 400 ms; moving to another tab restarts the wait.
#[test]
fn the_tab_tooltip_shows_after_400_ms_with_the_title_and_the_cwd() {
    let theme = Theme::dark();
    let mut tabs = fixture(3, 0);
    tabs.rename_tab(1, Some("a long tab name that the 180 px tab cuts short with an ellipsis"));
    tabs.active_tab_mut().cwd = "/home/robin/projects".into();
    let t0 = Instant::now();
    tabs.track_tooltip(Some(1), t0);
    assert!(tabs.tooltip_pending(t0) && tabs.tooltip_tab(t0 + Duration::from_millis(399)).is_none());
    assert_eq!(tabs.tooltip_tab(t0 + Duration::from_millis(400)), Some(1), "at 400 ms");
    assert!(!tabs.tooltip_pending(t0 + Duration::from_millis(400)));
    tabs.track_tooltip(Some(1), t0 + Duration::from_millis(300));
    assert_eq!(tabs.tooltip_tab(t0 + Duration::from_millis(400)), Some(1), "staying on the tab keeps the wait going");
    tabs.track_tooltip(Some(2), t0 + Duration::from_millis(450));
    assert!(tabs.tooltip_tab(t0 + Duration::from_millis(500)).is_none(), "another tab restarts it");
    tabs.track_tooltip(None, t0 + Duration::from_millis(460));
    assert!(tabs.tooltip.is_none(), "off the tabs: gone");
    // painted: a panel under the tab with ink in it
    tabs.track_tooltip(Some(1), t0);
    let (x, w) = tabs.strip_layout(900)[1];
    let none = render(&theme, &tabs, t0 + Duration::from_millis(100));
    let shown = render(&theme, &tabs, t0 + Duration::from_millis(500));
    let region = |b: &Renderer| (40 * K..76 * K).flat_map(|y| ((x + 10) * K..(x + w as i32 - 10) * K).map(move |px| at(b, px, y))).collect::<Vec<_>>();
    assert_ne!(region(&none), region(&shown), "the tooltip is drawn under the tab at 400 ms and not before");
    let panel = theme.token("menu").or_else(|| theme.token("overlay")).unwrap_or(theme.panel);
    assert!(region(&shown).iter().any(|c| near(*c, panel, 1)), "on the popover panel");
}
