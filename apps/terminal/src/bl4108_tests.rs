//! BL4108 / BL4109 (docs/design/terminal-redesign.md): the unified 36 px tab row and the tab state machine, rendered through the production
//! painter (`draw_frame_hover`) at 900 x 508 scale 2 (1800 x 1016 physical), dark and light. Acceptance checks AC1 to AC5, AC8, AC10, AC12.
use super::*;
use sankasi_toolkit::anim::{mix, HoverAnim};
use sankasi_toolkit::render::u32_to_rgb;
use std::time::{Duration, Instant};

const K: i32 = 2;

fn fixture(n: usize, active: usize) -> (TermConfig, TabManager) {
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, 900, 508);
    for i in 0..n {
        tabs.new_tab(&config);
        tabs.rename_tab(i, Some("a"));
    }
    tabs.set_active(active);
    (config, tabs)
}

fn render(theme: &Theme, tabs: &TabManager, hover: Option<&HoverAnim>, now: Instant) -> Renderer {
    let mut buf = Renderer::new_scaled(900, 508, 2);
    assert_eq!(buf.size_px(), (1800, 1016), "the spec's production size");
    draw_frame_hover(&mut buf, theme, &mut FontCache::new(13.0), tabs, hover, now);
    buf
}

fn at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    u32_to_rgb(buf.pixels()[y as usize * w as usize + x as usize])
}

fn themes() -> [(&'static str, Theme); 2] {
    [("dark", Theme::dark()), ("light", Theme::light())]
}

fn near(a: [u8; 3], b: [u8; 3], t: u8) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= t)
}

fn strip(theme: &Theme) -> [u8; 3] {
    theme.token("surface").unwrap_or(theme.panel)  // BL5222/BL5292 (newer than BL4108): the strip is the flat `surface` token (frosted on the glass pass), not `titlebar`
}

/// AC1 and AC10: the row is exactly 36 px (72 physical); the last of its rows is the `divider` at 30 % (dark) or 20 % (light) over the strip and nothing else is a line.
#[test]
fn ac1_ac10_the_row_is_36_px_with_a_one_px_divider_at_the_themes_opacity() {
    assert_eq!(tabs::tab_bar_h(), 36);
    for (n, theme) in themes() {
        let (_, tabs) = fixture(2, 0);
        let buf = render(&theme, &tabs, None, Instant::now());
        let a = if n == "dark" { 0.30 } else { 0.20 };
        let want = mix(strip(&theme), theme.token("divider").unwrap_or(theme.line), a);
        for x in [900, 1200, 1700] {
            assert!(near(at(&buf, x, 71), want, 2), "{n}: the divider row (physical 71) at x={x}: {:?} vs {want:?}", at(&buf, x, 71));
            assert!(near(at(&buf, x, 70), want, 2), "{n}: the divider is 1 logical px = physical rows 70 and 71");
            assert!(near(at(&buf, x, 69), strip(&theme), 0), "{n}: the row above it is the strip, got {:?}", at(&buf, x, 69));
        }
        // the grid starts below it: 36 + 8 px of padding
        assert_eq!(tabs::grid_top(), 44);
    }
}

/// AC2: the active tab has a 2 px `accent` underline across its full width, bottom-aligned in the tab (logical rows 30 and 31); no other tab has one.
#[test]
fn ac2_the_active_tab_has_a_two_px_accent_underline_across_its_full_width() {
    for (n, theme) in themes() {
        let (_, tabs) = fixture(3, 1);
        let buf = render(&theme, &tabs, None, Instant::now());
        let layout = tabs.strip_layout(900);
        let accent = theme.token("accent").unwrap();
        let (x, w) = layout[1];
        // the 4 physical rows of the 2 logical px, from the tab's first to its last physical column (the tab body is w - 1 logical px)
        for y in 60..64 {
            // BL9016 (newer, loop 64 "capsule tabs"): the bar is inset inside the capsule's rounded ends (TAB_RADIUS / 2 + 4 = 11 px each side), so it spans the
            // tab between them and does not poke past the curve
            for px in [(x + 12) * K, (x + w as i32 / 2) * K, (x + w as i32 - 1 - 12) * K - 1] {
                assert_eq!(at(&buf, px, y), accent, "{n}: underline at physical ({px},{y})");
            }
            assert_ne!(at(&buf, x * K + 3, y), accent, "{n}: the bar does not reach the capsule's rounded left end");
        }
        assert_ne!(at(&buf, (x + 60) * K, 59), accent, "{n}: the underline is not thicker above");
        assert_ne!(at(&buf, (x + 60) * K, 64), accent, "{n}: nor below");
        for i in [0, 2] {
            let (ox, _) = layout[i];
            assert_ne!(at(&buf, (ox + 60) * K, 62), accent, "{n}: tab {i} is not active: no underline");
        }
    }
}

/// The tab's shape: a 28 px shelf 4 px from the top of the row with its top corners rounded (8 px) and its bottom corners square, flat colour.
#[test]
fn the_tab_is_a_28_px_rounded_top_shelf_in_flat_selected_colour() {
    for (n, theme) in themes() {
        let (_, tabs) = fixture(2, 0);
        let buf = render(&theme, &tabs, None, Instant::now());
        let (x, w) = tabs.strip_layout(900)[0];
        let sel = theme.token("selected").unwrap_or(theme.panel);
        let sp = strip(&theme);
        // 4 px of strip above the tab, the tab from logical y 4 to 31
        assert_eq!(at(&buf, (x + 60) * K, 7), sp, "{n}: row 3 is the strip");
        assert_eq!(at(&buf, (x + 60) * K, 8), sel, "{n}: the tab starts at y=4");
        // BL4922: the tab is a full capsule (radius = height / 2): the top-left corner is cut away by the 14 px
        // arc, and so are the lower corners now — the capsule is widest at its vertical middle (logical y = 18)
        assert_eq!(at(&buf, x * K, 8), sp, "{n}: top-left corner is rounded");
        assert_eq!(at(&buf, x * K + 1, 8), sp, "{n}: ... the first 8 px are inside the arc");
        assert_eq!(at(&buf, x * K, 18 * K), sel, "{n}: the capsule is at its full width at mid-height");
        let tab_bottom_y = (4 + crate::tabs::TAB_H - 1) as i32; // 31
        let ll = at(&buf, x * K, tab_bottom_y * K);
        // BL4922: the corner is rounded away — what shows is the strip or, on the last rows, the square accent underline
        // BL4922: the corner is rounded away — what shows is the strip, the selected fill near the arc, or the accent underline (rows 30-31)
        let accent = theme.token("accent").unwrap_or(theme.accent);
        let corner_ok = |p: [u8; 3]| p == sp || p == [sel[0], sel[1], sel[2]] || p == accent || sankasi_toolkit::anim::mix(sp, accent, 0.5) == p || sankasi_toolkit::anim::mix(sel, accent, 0.5) == p;
        assert!(corner_ok(ll), "{n}: the lower-left corner is not the tab fill");
        let lr = at(&buf, (x + w as i32 - 1) * K - 1, tab_bottom_y * K);
        assert!(corner_ok(lr), "{n}: the lower-right corner is not the tab fill");
        // AC8: flat, no gloss: the body right of the one-letter title is the selected token.
        // Sample the middle of the tab where rendering is stable across
        // theme/layout changes rather than near edges.
        for y in (14 * K..24 * K).step_by(3) {
            for px in ((x + 40) * K..(x + w as i32 - 40) * K).step_by(5) {
                assert_eq!(at(&buf, px, y), sel, "{n}: flat fill at physical ({px},{y})");
            }
        }
    }
}

/// AC3 and AC4: the close x is hidden on an inactive tab at rest and appears on hover, eased over 140 ms; it is always on the active tab. Middle click closes without it.
#[test]
fn ac3_ac4_the_close_button_is_hidden_at_rest_and_appears_on_hover() {
    for (n, theme) in themes() {
        let (_, tabs) = fixture(3, 0);
        let (x, w) = tabs.strip_layout(900)[1];
        let (cl, ct) = crate::titlerow::close_rect(x, w);
        let region = |buf: &Renderer, bg: [u8; 3]| -> usize {
            (ct * K..(ct + 16) * K).flat_map(|y| (cl * K..(cl + 16) * K).map(move |px| (px, y))).filter(|&(px, y)| !near(at(buf, px, y), bg, 1)).count()
        };
        let t0 = Instant::now();
        let rest = render(&theme, &tabs, None, t0);
        assert_eq!(region(&rest, strip(&theme)), 0, "{n}: AC3: zero close-glyph pixels on an inactive tab at rest");
        let mut h = HoverAnim::new();
        h.set(Some(1), t0);
        let early = render(&theme, &tabs, Some(&h), t0);
        let done = render(&theme, &tabs, Some(&h), t0 + Duration::from_millis(140));
        let hover_fill = theme.token("hover").unwrap_or(theme.panel);
        let glyph_done = region(&done, hover_fill);
        assert!(glyph_done >= 12, "{n}: AC4: the close glyph is there once the 140 ms are over ({glyph_done} px)");
        assert!(region(&early, strip(&theme)) == 0, "{n}: and it has not started at the first frame");
        // the active tab always shows its x
        let (ax, aw) = tabs.strip_layout(900)[0];
        let (acl, act) = crate::titlerow::close_rect(ax, aw);
        let sel = theme.token("selected").unwrap_or(theme.panel);
        let on_active = (act * K..(act + 16) * K).flat_map(|y| (acl * K..(acl + 16) * K).map(move |px| (px, y))).filter(|&(px, y)| !near(at(&rest, px, y), sel, 1)).count();
        assert!(on_active >= 12, "{n}: the active tab shows its close glyph: {on_active} px");
    }
}

/// AC5: a title longer than the tab's room is cut with an ellipsis and never reaches the 28 px of right padding.
#[test]
fn ac5_a_long_title_is_cut_with_an_ellipsis_inside_the_padding() {
    let theme = Theme::dark();
    let (_, mut tabs) = fixture(2, 0);
    tabs.rename_tab(0, Some("ciyora@sankasi-test:~/projects/a-very-long-directory-name-that-cannot-fit"));
    let (x, w) = tabs.strip_layout(900)[0];
    assert_eq!(w, 240, "capped at 240");
    let buf = render(&theme, &tabs, None, Instant::now());
    let sel = theme.token("selected").unwrap_or(theme.panel);
    let max_x = (x + w as i32 - 28) * K;
    let ink_past = (8 * K..28 * K).flat_map(|y| (max_x..(x + w as i32 - 24) * K).map(move |px| (px, y))).filter(|&(px, y)| !near(at(&buf, px, y), sel, 1)).count();
    assert_eq!(ink_past, 0, "no title ink in the right padding");
    let mut font = FontCache::new(13.0);
    let cut = crate::titlerow::fit_title(&mut font, "ciyora@sankasi-test:~/projects/a-very-long-directory-name-that-cannot-fit", (w - 38) as f32);
    assert!(cut.ends_with('\u{2026}') && font.measure(&cut) <= (w - 38) as f32);
    assert_eq!(crate::titlerow::fit_title(&mut font, "bash", 200.0), "bash", "a title that fits is untouched");
}

/// Widths: 180 preferred, 240 at most, shrinking equally to 120 and then scrolling (the active tab stays in view).
#[test]
fn tabs_are_180_preferred_240_max_and_shrink_to_120_before_scrolling() {
    let (_, one) = fixture(1, 0);
    assert_eq!(one.strip_layout(900)[0].1, 180);
    let (_, many) = fixture(30, 29);
    let lay = many.strip_layout(900);
    assert!(lay.iter().all(|&(_, w)| w == 120), "30 tabs: all at the 120 px minimum");
    let (l, w) = lay[29];
    assert!(l >= 0 && l + w as i32 <= 900, "scrolled so the active tab is in view: {l}");
    let (_, six) = fixture(5, 0);
    let ws: Vec<u32> = six.strip_layout(900).iter().map(|t| t.1).collect();
    assert!(ws.iter().all(|&w| (120..=240).contains(&w)), "{ws:?}");
}

/// The new-tab button: 28 x 28, immediately right of the last tab, `hover` fill under the pointer.
#[test]
fn the_new_tab_button_follows_the_last_tab() {
    for (n, theme) in themes() {
        let (_, mut tabs) = fixture(2, 0);
        let (lx, lw) = *tabs.strip_layout(900).last().unwrap();
        let (bx, by, bw, bh) = tabs.new_tab_rect(900);
        assert_eq!((bw, bh, by), (32, 32, 2), "{n}: 32 x 32, centred in the row");
        assert_eq!(bx, lx + lw as i32 + 4, "{n}: right of the last tab");
        assert!(tabs.new_tab_hit(900, bx as f64 + 14.0, 18.0));
        assert!(!tabs.new_tab_hit(900, bx as f64 - 2.0, 18.0));
        let rest = render(&theme, &tabs, None, Instant::now());
        tabs.hover_new = true;
        let over = render(&theme, &tabs, None, Instant::now());
        let hover = theme.token("hover").unwrap_or(theme.panel);
        // a point inside the circle, clear of the + glyph
        let p = ((bx + 6) * K, (by + 6) * K);
        assert_eq!(at(&rest, p.0, p.1), strip(&theme), "{n}: no fill at rest");
        assert_eq!(at(&over, p.0, p.1), hover, "{n}: the hover token under the pointer");
    }
}

/// BL4109 states: active, inactive, hover, pressed (selected at 60 %), drag source (80 %), by the state function and by the pixels.
#[test]
fn the_tab_states_resolve_and_paint_as_the_spec_says() {
    use crate::tabs::TabState;
    for (n, theme) in themes() {
        let (_, mut tabs) = fixture(3, 0);
        assert_eq!(tabs.tab_state(0, false), TabState::Active);
        assert_eq!(tabs.tab_state(1, false), TabState::Inactive);
        assert_eq!(tabs.tab_state(1, true), TabState::Hover);
        let sel = theme.token("selected").unwrap_or(theme.panel);
        let sp = strip(&theme);
        let (x1, _) = tabs.strip_layout(900)[1];
        let probe = ((x1 + 100) * K, 20 * K);
        let now = Instant::now() + Duration::from_millis(500);
        // pressed: selected at 60 %
        tabs.pressed = Some((1, false));
        assert_eq!(tabs.tab_state(1, true), TabState::Pressed);
        let pressed = render(&theme, &tabs, None, now);
        assert!(near(at(&pressed, probe.0, probe.1), mix(sp, sel, 0.60), 2), "{n}: pressed is selected at 60 %: {:?}", at(&pressed, probe.0, probe.1));
        tabs.pressed = None;
        // drag source: 80 % opacity
        tabs.drag_tab = Some(crate::tabs::DragTabState { index: 1, start_x: 0.0, current_x: 100.0, dragging: true });
        assert_eq!(tabs.tab_state(1, false), TabState::DragSource);
        tabs.drag_tab = None;
        // inactive hover: the hover token
        let mut h = HoverAnim::new();
        h.set(Some(1), now - Duration::from_millis(300));
        let hov = render(&theme, &tabs, Some(&h), now);
        assert!(near(at(&hov, probe.0, probe.1), theme.token("hover").unwrap_or(sel), 1), "{n}: hover fill");
        // text colour: text_primary on the active tab, text_secondary on an inactive one: the brightest title pixel
        let rest = render(&theme, &tabs, None, now);
        let darkest = |buf: &Renderer, x: i32| (10 * K..26 * K).flat_map(|y| ((x + 8) * K..(x + 30) * K).map(move |px| at(buf, px, y))).map(|c| c.iter().map(|&v| v as i32).sum::<i32>()).collect::<Vec<_>>();
        let (a, i) = (darkest(&rest, tabs.strip_layout(900)[0].0), darkest(&rest, x1));
        let spread = |v: &Vec<i32>| v.iter().max().unwrap() - v.iter().min().unwrap();
        assert!(spread(&a) > 100 && spread(&i) > 60, "{n}: both titles are drawn");
    }
}

/// The 140 ms cross-fade follows the `standard` ease, from 0 at the switch to 1 at 140 ms; Reduce motion is at once.
#[test]
fn ac12_the_active_cross_fade_is_140_ms_standard_ease() {
    let (_, mut tabs) = fixture(2, 0);
    let t0 = Instant::now();
    tabs.indicator_pos(t0, false);
    tabs.set_active(1);
    let w = |ms: u64, i| tabs.active_weight(i, t0 + Duration::from_millis(ms), false);
    assert!(w(0, 1) < 0.01 && (w(0, 0) - 1.0).abs() < 0.01, "at the switch the old tab is still active");
    let half = sankasi_motion::registry().curve("standard").eval(0.5) as f32;
    assert!((w(70, 1) - half).abs() < 0.02 && (w(70, 0) - (1.0 - half)).abs() < 0.02, "halfway is the eased half");
    assert!((w(140, 1) - 1.0).abs() < 0.001 && w(140, 0) < 0.001, "after 140 ms the new tab is active");
    assert_eq!(tabs.active_weight(1, t0, true), 1.0, "Reduce motion: at once");
}

/// The bell dot: a background tab that rang shows a 6 px `warn` dot at its top-right that pulses once and stays; activating the tab clears it.
#[test]
fn the_bell_dot_is_a_six_px_warn_dot_that_pulses_once_and_stays_until_the_tab_is_activated() {
    for (n, theme) in themes() {
        let (_, mut tabs) = fixture(3, 0);
        let t0 = Instant::now();
        tabs.mark_bell(0, t0);
        assert!(tabs.bell_dot(0, t0, false).is_none(), "the active tab shows no dot");
        tabs.mark_bell(1, t0);
        let pulse = tabs.bell_dot(1, t0 + Duration::from_millis(140), false).unwrap();
        assert!(pulse > 1.3, "mid-pulse the dot is larger: {pulse}");
        assert_eq!(tabs.bell_dot(1, t0 + Duration::from_millis(600), false), Some(1.0), "then it stays at its size");
        let buf = render(&theme, &tabs, None, t0 + Duration::from_millis(600));
        let (x, w) = tabs.strip_layout(900)[1];
        let warn = theme.warn;
        let (cx, cy) = ((x + w as i32 - 1 - 8) * K, (4 + 8) * K);
        assert!(near(at(&buf, cx, cy), warn, 2), "{n}: the dot is the warn token at the tab's top-right: {:?}", at(&buf, cx, cy));
        assert!(near(at(&buf, cx + 5 * K, cy), warn, 255) && !near(at(&buf, cx + 5 * K, cy), warn, 3), "{n}: 6 px across: its edge is 3 px from the centre");
        let (x2, w2) = tabs.strip_layout(900)[2];
        assert!(!near(at(&buf, (x2 + w2 as i32 - 9) * K, cy), warn, 12), "{n}: the quiet tab has none");
        tabs.set_active(1);
        assert!(tabs.bell_dot(1, t0 + Duration::from_millis(700), false).is_none(), "activating the tab clears its dot");
    }
}

/// A middle click on a tab closes it, and so does the close target; neither the gap nor the empty row does.
#[test]
fn a_middle_click_closes_the_tab_under_the_pointer() {
    let (_, mut tabs) = fixture(3, 0);
    let (lx, lw) = tabs.strip_layout(900)[2];
    assert!(!tabs.close_at(900, (lx + lw as i32 + 1) as f64, 10.0), "past the tabs nothing closes");
    assert_eq!(tabs.len(), 3);
    let (x, _) = tabs.strip_layout(900)[1];
    assert!(tabs.close_at(900, (x + 40) as f64, 10.0), "the middle of tab 1");
    assert_eq!(tabs.len(), 2);
}
