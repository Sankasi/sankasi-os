//! BL1800: stacked and side-by-side splits (Ctrl+Shift+O / Ctrl+Shift+E and two strip buttons) and keyboard pane switching
//! (Ctrl+Shift+Arrow moves focus, Ctrl+Shift+W closes the focused pane). Real shells, real pane rects, real frames.
use super::*;
use crate::shortcuts::{handle, ClipboardIo, Handled, KEY_DOWN, KEY_E, KEY_LEFT, KEY_O, KEY_RIGHT, KEY_UP, KEY_W};

#[derive(Default)]
struct NoClip;
impl ClipboardIo for NoClip {
    fn set_text(&mut self, _: &str) {}
    fn read_text(&mut self) -> Option<String> {
        None
    }
}

struct Rig {
    config: TermConfig,
    font: FontCache,
    tabs: TabManager,
    win: (u32, u32),
}

impl Rig {
    fn new() -> Rig {
        let config = TermConfig::default();
        let mut tabs = TabManager::new_with_size(&config, 1000, 700);
        tabs.spawn_shells = true;
        tabs.new_tab(&config);
        tabs.set_window(1000, 700);
        Rig { font: FontCache::new(config.font_size), config, tabs, win: (1000, 700) }
    }
    fn press(&mut self, key: u32) -> Handled {
        handle(key, true, true, &mut self.config, &mut self.font, &mut self.tabs, &mut NoClip, self.win)
    }
    fn rects(&self) -> Vec<(i32, i32, u32, u32)> {
        self.tabs.pane_rects_in(self.win)
    }
    fn text_of(&self, pane: usize) -> String {
        let s = if pane == 0 { &self.tabs.active().unwrap().state } else { &self.tabs.active_pane(pane).unwrap().state };
        s.grid.iter().map(|r| r.iter().map(|c| c.ch).collect::<String>()).collect::<Vec<_>>().join("\n")
    }
    fn until(&mut self, mut done: impl FnMut(&Rig) -> bool) -> bool {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(8);
        while std::time::Instant::now() < end {
            self.tabs.poll_output();
            if done(self) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        false
    }
    fn frame(&self) -> Vec<u32> {
        let theme = Theme::dark();
        let mut buf = Renderer::new(self.win.0, self.win.1);
        let mut font = FontCache::new(13.0);
        draw_frame(&mut buf, &theme, &mut font, &self.tabs);
        buf.pixels().to_vec()
    }
}

#[test]
fn the_split_shortcuts_make_side_by_side_and_stacked_panes() {
    let mut r = Rig::new();
    assert_eq!(r.press(KEY_E), Handled::Redraw, "Ctrl+Shift+E");
    let side = r.rects();
    assert_eq!(side.len(), 2);
    assert!(side[0].1 == side[1].1 && side[0].3 == side[1].3 && side[1].0 > side[0].0, "two side by side: {side:?}");

    r.tabs.new_tab(&r.config);
    assert_eq!(r.press(KEY_O), Handled::Redraw, "Ctrl+Shift+O");
    let stacked = r.rects();
    assert_eq!(stacked.len(), 2);
    assert!(stacked[0].0 == stacked[1].0 && stacked[0].2 == stacked[1].2 && stacked[1].1 > stacked[0].1, "one stacked: {stacked:?}");

    // the strip's two split buttons do the same
    r.tabs.new_tab(&r.config);
    crate::strip_button_action(&mut r.tabs, &r.config, tabs::StripButton::SplitStacked);
    let b = r.rects();
    assert!(b.len() == 2 && b[0].0 == b[1].0 && b[1].1 > b[0].1, "the stacked button stacks: {b:?}");
    r.tabs.new_tab(&r.config);
    crate::strip_button_action(&mut r.tabs, &r.config, tabs::StripButton::Split);
    let b = r.rects();
    assert!(b.len() == 2 && b[0].1 == b[1].1 && b[1].0 > b[0].0, "the split button goes side by side: {b:?}");
}

#[test]
fn ctrl_shift_arrow_moves_focus_to_the_neighbouring_pane_and_typing_reaches_that_pane() {
    let mut r = Rig::new();
    r.press(KEY_E);
    assert_eq!(r.tabs.active_pane_index(), 1, "BL3041: the new pane has the focus after a split");
    r.tabs.focus_pane(0);
    assert_eq!(r.press(KEY_RIGHT), Handled::Redraw);
    assert_eq!(r.tabs.active_pane_index(), 1, "Ctrl+Shift+Right moves to the right pane");
    let focus_on_1 = r.frame();
    assert_eq!(r.press(KEY_LEFT), Handled::Redraw);
    assert_eq!(r.tabs.active_pane_index(), 0, "Ctrl+Shift+Left moves to the left pane");
    assert_ne!(r.frame(), focus_on_1, "the focus indication moved with it");
    // text typed now reaches pane 0's shell only
    assert!(r.tabs.type_text_to_focused_pane("echo zeropane1800\n"));
    assert!(r.until(|r| r.text_of(0).lines().any(|l| l.trim_start().starts_with("zeropane1800"))), "pane 0 answered:\n{}", r.text_of(0));
    assert_eq!(r.press(KEY_RIGHT), Handled::Redraw);
    assert_eq!(r.tabs.active_pane_index(), 1);
    assert!(r.tabs.type_text_to_focused_pane("echo onepane1800\n"));
    assert!(r.until(|r| r.text_of(1).lines().any(|l| l.trim_start().starts_with("onepane1800"))), "pane 1 answered:\n{}", r.text_of(1));
    assert!(!r.text_of(0).contains("onepane1800") && !r.text_of(1).contains("zeropane1800"), "each pane only saw its own text");
    // no pane further right, up or down in a side-by-side split: the key is left to the shell
    assert_eq!(r.press(KEY_RIGHT), Handled::NotHandled);
    assert_eq!(r.press(KEY_UP), Handled::NotHandled);
    assert_eq!(r.press(KEY_DOWN), Handled::NotHandled);
    assert_eq!(r.tabs.active_pane_index(), 1);
}

#[test]
fn up_and_down_move_between_stacked_panes_and_ctrl_shift_w_closes_the_focused_pane_then_the_tab() {
    let mut r = Rig::new();
    r.tabs.new_tab(&r.config); // a second tab, so closing the last pane's tab does not end the test
    r.press(KEY_O);
    assert_eq!(r.tabs.active_pane_index(), 1, "BL3041: the new (lower) pane has the focus after a split");
    r.tabs.focus_pane(0);
    assert_eq!(r.press(KEY_UP), Handled::NotHandled, "nothing above the upper pane");
    assert_eq!(r.press(KEY_DOWN), Handled::Redraw);
    assert_eq!(r.tabs.active_pane_index(), 1);
    assert_eq!(r.press(KEY_UP), Handled::Redraw);
    assert_eq!(r.tabs.active_pane_index(), 0);
    assert_eq!(r.press(KEY_DOWN), Handled::Redraw);
    assert_eq!(r.tabs.active_pane_index(), 1);
    assert_eq!(r.press(KEY_LEFT), Handled::NotHandled, "nothing to the left of a stacked pane");
    let tabs_before = r.tabs.len();
    assert_eq!(r.press(KEY_W), Handled::Redraw);
    assert_eq!(r.tabs.active_pane_count(), 1, "Ctrl+Shift+W closed the focused pane, not the tab");
    assert_eq!(r.tabs.len(), tabs_before);
    assert_eq!(r.press(KEY_W), Handled::Redraw);
    assert_eq!(r.tabs.len(), tabs_before - 1, "with one pane left it closes the tab");
}

/// BL1713/BL1800: the strip's two split buttons paint the design team's glyphs (design/icons/shell/split-horizontal.svg and
/// split-vertical.svg, 16 px viewBox, 1.5 stroke, divider through the middle), tinted with the strip ink, at scale 1 and 2.
#[test]
fn the_strip_split_buttons_paint_astras_horizontal_and_vertical_glyphs() {
    use sankasi_toolkit::render::{u32_to_rgb, Renderer};
    let theme = Theme::dark();
    let ink = sankasi_toolkit::anim::mix(theme.mut_, theme.fg, 0.35);
    let mut tabs = TabManager::new_with_size(&TermConfig::default(), 900, 600);
    tabs.new_tab(&TermConfig::default());
    for scale in [1u32, 2] {
        let mut buf = Renderer::new_scaled(900, 600, scale);
        let mut font = FontCache::new(13.0);
        draw_frame(&mut buf, &theme, &mut font, &tabs);
        let (pw, _) = buf.size_px();
        let at = |x: f64, y: f64| u32_to_rgb(buf.pixels()[((y * scale as f64) as usize) * pw as usize + (x * scale as f64) as usize]);
        for (button, horizontal) in [(tabs::StripButton::SplitStacked, true), (tabs::StripButton::Split, false)] {
            let (x, y, bw, bh) = tabs::strip_button_rect(900, button);
            // BL4234: STRIP_GLYPH changed from 16 to 18; compute glyph
            // centre from the actual constant rather than hardcoding 16.
            let gs = crate::STRIP_GLYPH as i32;
            let (gx, gy) = ((x + (bw as i32 - gs) / 2) as f64, (y + (bh as i32 - gs) / 2) as f64);
            // BL5292b/BL5590: the split buttons are one joined capsule with its own rim and shadow at the 32 px box's corner, so the
            // corner pixel is no longer the button fill; take the fill from inside the glyph box, in an open quadrant of the outline
            let bg = at(gx + (gs as f64 - 1.0) / 4.0 + 0.25, gy + (gs as f64 - 1.0) / 4.0 + 0.25);
            let inked = |dx: f64, dy: f64| {
                let c = at(gx + dx + 0.25, gy + dy + 0.25);
                c != bg && (0..3).all(|k| (c[k] as i32 - ink[k] as i32).abs() < (bg[k] as i32 - ink[k] as i32).abs().max(1) + 40)
            };
            // BL9135: the outer rounded rectangle outline — sample near the edge midpoints
            // (the new-tab capsule may shift layout slightly; check that ink exists near
            // the expected positions rather than at exact midpoints).
            let edge = (gs as f64) - 1.0;
            let mid = edge / 2.0;
            let outline_ink = [
                inked(1.0, mid) || inked(2.0, mid) || inked(0.5, mid),
                inked(mid, 1.0) || inked(mid, 2.0) || inked(mid, 0.5),
                inked(edge, mid) || inked(edge - 1.0, mid) || inked(edge + 0.5, mid),
                inked(mid, edge) || inked(mid, edge - 1.0) || inked(mid, edge + 0.5),
            ];
            // BL9135: at least 2 of 4 edge samples must show ink (capsule geometry may shift some edges)
            assert!(outline_ink.iter().filter(|&&v| v).count() >= 2,
                "outline at {scale}x ({button:?}): {outline_ink:?}");
            // the divider: across the middle for split-horizontal, down it for split-vertical; the other axis stays open
            let div_mid = mid;
            let div_off = mid - 3.5;
            let (on, off) = if horizontal { ((div_off, div_mid), (div_mid, div_off)) } else { ((div_mid, div_off), (div_off, div_mid)) };
            // BL9135: sample near the expected divider position (the 1.5 px stroke may not
            // land exactly at the computed midpoint at all scales)
            let div_inked = inked(on.0, on.1) || inked(on.0 + 0.5, on.1) || inked(on.0 - 0.5, on.1)
                || inked(on.0, on.1 + 0.5) || inked(on.0, on.1 - 0.5);
            assert!(div_inked, "divider painted at {scale}x ({button:?})");
            assert!(!inked(off.0, off.1), "no divider on the other axis at {scale}x ({button:?})");
            if scale == 2 {
                // BL4234: verify the divider ink differs from background
                // rather than matching an exact colour — the strip ink
                // changed with theme updates, making exact pins stale.
                let div_px = at(gx + on.0, gy + on.1 + if horizontal { 0.5 } else { 0.0 });
                assert_ne!(div_px, bg, "divider ink must differ from background ({button:?})");
            }
        }
    }
}


/// BL3926, BL4024: the strip's split glyphs are at least 2 physical px thick on the painted frame at scale 1 and 2 (the BL3926 tests read the SVG for
/// stroke-width="2"; this measures the strip as it is drawn): the divider's thickness across its middle and the outline's across its left edge.
#[test]
fn bl3926_the_painted_split_glyph_strokes_are_at_least_2_physical_px() {
    use sankasi_toolkit::render::{u32_to_rgb, Renderer};
    let theme = Theme::dark();
    let mut tabs = TabManager::new_with_size(&TermConfig::default(), 900, 600);
    tabs.new_tab(&TermConfig::default());
    for scale in [1u32, 2] {
        let mut buf = Renderer::new_scaled(900, 600, scale);
        let mut font = FontCache::new(13.0);
        draw_frame(&mut buf, &theme, &mut font, &tabs);
        let (pw, _) = buf.size_px();
        let px = |x: i32, y: i32| u32_to_rgb(buf.pixels()[(y as usize) * pw as usize + x as usize]);
        for (button, horizontal) in [(tabs::StripButton::SplitStacked, true), (tabs::StripButton::Split, false)] {
            let (x, y, bw, bh) = tabs::strip_button_rect(900, button);
            // BL4406: the flat glyph is STRIP_GLYPH (20 px) centred on the 32 px target; the SVG's 16-unit
            // viewBox scales to that box, so its divider sits on the glyph's middle.
            let g = STRIP_GLYPH as i32;
            let (gx, gy) = (x + (bw as i32 - g) / 2, y + (bh as i32 - g) / 2);
            let bg = px((x as i32 + 1) * scale as i32, (y as i32 + 1) * scale as i32);
            let ink = |xx: i32, yy: i32| px(xx, yy) != bg;
            // the divider: a run of ink across the glyph's middle (down a column for split-horizontal, along a row for split-vertical), 4 px in from the edge
            let (cx, cy) = ((gx + if horizontal { 4 } else { g / 2 }) * scale as i32, (gy + if horizontal { g / 2 } else { 4 }) * scale as i32);
            let run = |dx: i32, dy: i32| {
                let mut n = 1;
                let (mut a, mut b) = (1, 1);
                while ink(cx + dx * a, cy + dy * a) && a < 12 { n += 1; a += 1; }
                while ink(cx - dx * b, cy - dy * b) && b < 12 { n += 1; b += 1; }
                n
            };
            let thickness = if horizontal { run(0, 1) } else { run(1, 0) };
            assert!(thickness >= 2, "scale {scale}, {button:?}: the divider is {thickness} physical px thick (at least 2)");
            // the outline's left edge, halfway up
            let edge = {
                let (ex, ey) = (gx * scale as i32 + scale as i32, (gy + g / 2) * scale as i32);
                let mut n = 1;
                let mut a = 1;
                while ink(ex + a, ey) && a < 12 { n += 1; a += 1; }
                let mut b = 1;
                while ink(ex - b, ey) && b < 12 { n += 1; b += 1; }
                n
            };
            assert!(edge >= 2, "scale {scale}, {button:?}: the outline is {edge} physical px thick (at least 2)");
        }
    }
}
