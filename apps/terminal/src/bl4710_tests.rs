//! BL4710 (design loop 6, loop-20261206-1622 and -pc4): the Terminal's active
//! states — the active tab's accent underline, the block cursor, the shell
//! prompt (OSC 133 A marks) and the split controls — read clearly in light
//! and dark themes, rendered through the production painters.

use super::*;
use sankasi_toolkit::render::u32_to_rgb;
use std::time::Instant;

const K: i32 = 2;

fn at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    u32_to_rgb(buf.pixels()[y as usize * w as usize + x as usize])
}

fn near(a: [u8; 3], b: [u8; 3], t: u8) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= t)
}

fn themes() -> [(&'static str, Theme); 2] {
    [("dark", Theme::dark()), ("light", Theme::light())]
}

/// BL4710: the block cursor is the theme's own accent in both themes, and it
/// disappears when the view is scrolled off the live screen.
#[test]
fn bl4710_cursor_is_the_theme_accent_in_light_and_dark_and_hides_when_scrolled() {
    for (n, theme) in themes() {
        let accent = theme.token("accent").unwrap();
        let mut font = FontCache::new(13.0);
        let mut s = TerminalState::new(20, 5, 100);
        s.cursor_visible = true;
        let mut buf = Renderer::new(400, 200);
        buf.clear(theme.token("bg").unwrap());
        s.draw(&mut buf, &theme, &mut font, 0);
        let inset = (TerminalState::LEFT_INSET_CELLS as u32 * s.cell_w) as i32;
        let w = buf.size().0;
        let px = |b: &Renderer, x: i32, y: i32| u32_to_rgb(b.pixels()[y as usize * w as usize + x as usize]);
        assert!(near(px(&buf, inset + 4, 9), accent, 8), "{n}: block cursor is the accent, got {:?} want {:?}", px(&buf, inset + 4, 9), accent);
        // scrolled up: the cursor is not painted (it belongs to the live screen)
        s.scroll_offset = 3;
        let mut buf2 = Renderer::new(400, 200);
        buf2.clear(theme.token("bg").unwrap());
        s.draw(&mut buf2, &theme, &mut font, 0);
        assert!(
            !near(px(&buf2, inset + 4, 9), accent, 8),
            "{n}: no cursor pixel while scrolled off the live screen"
        );
    }
}

/// BL4710: the active tab carries the 2 px accent underline in both themes and
/// the inactive tab carries none.
#[test]
fn bl4710_active_tab_underline_in_light_and_dark() {
    for (n, theme) in themes() {
        let config = TermConfig::default();
        let mut tabs = TabManager::new_with_size(&config, 900, 508);
        for i in 0..3 {
            tabs.new_tab(&config);
            tabs.rename_tab(i, Some("a"));
        }
        tabs.set_active(1);
        let mut buf = Renderer::new_scaled(900, 508, 2);
        draw_frame_hover(&mut buf, &theme, &mut FontCache::new(13.0), &tabs, None, Instant::now());
        let accent = theme.token("accent").unwrap();
        let layout = tabs.strip_layout(900);
        let (x, w) = layout[1];
        assert!(near(at(&buf, (x + w as i32 / 2) * K, 62), accent, 2), "{n}: underline on the active tab", );
        let (ox, _) = layout[0];
        assert!(!near(at(&buf, (ox + 60) * K, 62), accent, 2), "{n}: none on the inactive tab");
    }
}

/// BL4710: the split controls show their accent focus ring under the pointer in
/// both themes; the button body stays the hover fill.
#[test]
fn bl4710_split_control_focus_ring_in_light_and_dark() {
    for (n, theme) in themes() {
        let config = TermConfig::default();
        let mut tabs = TabManager::new_with_size(&config, 900, 508);
        tabs.new_tab(&config);
        tabs.hover_strip = Some(tabs::StripButton::Split);
        let mut buf = Renderer::new_scaled(900, 508, 2);
        draw_frame_hover(&mut buf, &theme, &mut FontCache::new(13.0), &tabs, None, Instant::now());
        let accent = theme.token("accent").unwrap();
        let (x, y, bw, bh) = tabs::strip_button_rect(900, tabs::StripButton::Split);
        // the ring is a 2 px accent border around the button: sample its left edge
        assert!(
            near(at(&buf, (x - 1) * K, (y + bh as i32 / 2) * K), accent, 60),
            "{n}: accent focus ring left of the split button, got {:?}",
            at(&buf, (x - 1) * K, (y + bh as i32 / 2) * K)
        );
        assert!(
            near(at(&buf, (x + bw as i32) * K + 1, (y + bh as i32 / 2) * K), accent, 60),
            "{n}: and on its right edge"
        );
        // the body of the button is the hover fill, not the accent
        assert!(
            !near(at(&buf, (x + bw as i32 / 2) * K, (y + bh as i32 / 2) * K), accent, 20),
            "{n}: the split glyph area is not flooded with accent"
        );
    }
}

/// BL4710: the prompt is unmistakable — OSC 133 A marks land and scroll-to-
/// prompt walks between them, in either direction, and back to live.
#[test]
fn bl4710_prompt_marks_scroll_to_previous_and_next() {
    let mut t = TerminalState::new(40, 6, 200);
    t.feed_text("ciyora@sankasi:~$ ");
    t.feed_bytes(b"\x1b]133;A\x07");
    for i in 0..10 {
        t.feed_line(&format!("output line {i}"));
    }
    t.feed_bytes(b"\x1b]133;A\x07");
    assert_eq!(t.prompt_marks.len(), 2, "both prompts are marked");
    assert!(t.scroll_to_previous_prompt(), "scrolls back to the earlier prompt");
    assert!(t.scroll_offset > 0);
    // the earlier mark now sits at the viewport top, so the next search must
    // move one past it (BL2320 semantics: a mark at the top is "here") — nudge
    // down a line and the next prompt is found, landing on the live screen.
    t.scroll_offset = t.scroll_offset.saturating_sub(1);
    assert!(t.scroll_to_next_prompt(), "forward to the later prompt");
    assert_eq!(t.scroll_offset, 0, "the later prompt is the live screen");
    assert!(!t.scroll_to_next_prompt(), "nothing after the last mark");
}
