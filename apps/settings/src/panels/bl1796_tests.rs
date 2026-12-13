//! BL1796 / BL1789: the Keyboard pane's layout chips are a group as wide as the shortcut groups, key badges are padded, the
//! instructions are words with the shared check marker, and the pane's bottom edge fades where content continues and ends
//! 16 px or more clear of the frame at the end. Drawn through the real pane in the real state.
use super::*;
use crate::state::SettingsState;

const FRAME_H: u32 = 600;

fn state() -> SettingsState {
    let mut s = SettingsState::new();
    s.jump_to_panel(SettingsState::panel_from_env(Some("Keyboard")).unwrap());
    s
}

fn draw(state: &SettingsState) -> Renderer {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1040, FRAME_H);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    state.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, 700);
    buf
}

fn layout() -> keyboard::KeyboardLayout {
    keyboard::KEYBOARD_LAYOUT.with(|l| l.borrow().clone())
}

#[test]
fn bl1796_chips_group_matches_the_shortcut_groups_and_badges_and_instructions_are_proper() {
    let s = state();
    // BL9005 (BL5524): the shortcut groups lie below the first 600 px: draw the pane tall so their badges are painted
    {
        let theme = Theme::dark();
        let mut tall = Renderer::new(1040, 6000);
        tall.clear(theme.token("bg").unwrap_or(theme.bg));
        s.draw_active_panel(&mut tall, &theme, &mut FontCache::new(13.0), 272, 16, 700);
    }
    let l = layout();
    let chips = l.chips.expect("a chips group is drawn");
    assert!(!l.groups.is_empty());
    for g in &l.groups {
        assert_eq!(chips.2, g.2, "chips group width equals a shortcut group's width");
        assert_eq!(chips.0, g.0, "and starts at the same x");
    }
    assert!(!l.badges.is_empty(), "badges: groups {:?}", l.groups);
    for (i, (_, _, w, h, text_w, text_h)) in l.badges.iter().enumerate() {
        assert!(*w >= text_w + 16, "badge {i}: at least 8 px each side ({w} for text {text_w})");
        assert!(*h >= text_h + 12, "badge {i}: at least 6 px above and below ({h} for text {text_h})");
    }
    // 4 px at least between neighbours on a row
    for a in &l.badges {
        for b in &l.badges {
            if a.1 == b.1 && b.0 > a.0 {
                assert!(b.0 - (a.0 + a.2) >= 4, "badges closer than 4 px: {a:?} {b:?}");
            }
        }
    }
    assert!(!l.instructions.is_empty() && l.instructions.iter().all(|t| !t.trim().is_empty() && t.chars().filter(|c| c.is_alphabetic()).count() > 8), "{:?}", l.instructions);
}

#[test]
fn bl1789_scrolled_to_the_middle_the_bottom_edge_fades_and_the_scrollbar_shows_only_while_scrolling() {
    let s = state();
    draw(&s);
    let max = s.max_scroll();
    assert!(max > 100, "the Keyboard pane is longer than the frame ({max})");
    // BL3989 (design uplift plan item 10, "visible scroll indicator"): the scrollbar is always shown when content overflows, at rest too
    assert!(s.scrollbar_shown(), "the scrollbar is visible at rest when the content overflows");
    s.scroll_by(max / 2);
    draw(&s);
    // BL4388 supersedes BL1789's fade: content continues below with no veil over it; the scrollbar is the cue
    assert!(s.has_more_below(), "content continues below");
    assert!(s.edge_fade().is_none(), "BL4388: no fade over the content at the bottom edge");
    assert!(s.scrollbar_shown(), "the scrollbar shows while scrolling");
}

#[test]
fn bl1789_scrolled_to_the_end_the_last_row_clears_the_edge_and_nothing_fades() {
    let s = state();
    draw(&s);
    s.scroll_by(s.max_scroll());
    draw(&s);
    assert!(s.edge_fade().is_none(), "no fade at the end");
    assert!(FRAME_H as i32 - crate::panels::content_bottom() >= 16, "the last row ends at least 16 px above the frame edge: {}", FRAME_H as i32 - crate::panels::content_bottom());
}

/// BL4388: nothing veils content at the bottom of the scroll view. The same pane at the same scroll offset drawn in a short and a tall frame has
/// the same pixels in the content column down to the short frame's footer band: no fade darkens the rows above it.
#[test]
fn bl4388_rows_above_the_footer_are_drawn_whole_with_no_fade() {
    let theme = Theme::dark();
    let render = |s: &SettingsState, h: u32| {
        let mut buf = Renderer::new(1040, h);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        s.draw_active_panel(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 700);
        buf
    };
    let short = state();
    let short_buf = render(&short, FRAME_H);
    assert!(short.has_more_below(), "the Keyboard pane continues below a 600 px frame");
    let tall = state();
    let tall_buf = render(&tall, 1600);
    let band_top = FRAME_H as i32 - crate::panels::links_ui::FOOTER_H;
    let mut differ = 0;
    let blank_px = { let mut b = Renderer::new(1040, FRAME_H); b.clear(theme.token("bg").unwrap_or(theme.bg)); b.pixels()[0] };
    for y in (band_top - 48)..(band_top - 4) { // BL9005 (BL5194): the footer paints its own 4 px shadow just above the band
        for x in 272..(272 + 700) {
            let at = |b: &Renderer| b.pixels()[(y as u32 * b.size().0 + x as u32) as usize];
            // BL9005 (BL5153/BL5180, later than BL4388): a row that would end inside the footer inset is skipped whole, leaving the clear pane
            // background; what must never appear is a veil or a half-drawn row, i.e. a pixel that is neither the tall frame's nor the background
            if at(&short_buf) != at(&tall_buf) && at(&short_buf) != blank_px {
                differ += 1;
            }
        }
    }
    assert_eq!(differ, 0, "the 48 px above the footer band are the same as in a frame with room: {differ} px differ");
    assert!(short.edge_fade().is_none());
}
