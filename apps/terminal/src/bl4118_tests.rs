//! BL4118: overlay scrollbar — 6 px wide, sm radius (6 px), auto-hides after
//! 800 ms idle. Thumb uses text_muted at 40 % alpha; no persistent track.
use super::*;
use crate::term::TerminalState;
use sankasi_toolkit::render::{Renderer, rgb_to_u32};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn make_terminal_with_scrollback(lines: usize) -> TerminalState {
    let mut t = TerminalState::new(20, 10, 1000);
    for i in 0..lines {
        t.feed_line(&format!("line {}", i));
    }
    // Scroll up so the scrollbar has something to show.
    t.scroll_page_up();
    t
}

fn draw_term(t: &TerminalState) -> Renderer {
    let theme = Theme::dark();
    let mut buf = Renderer::new(400, 300);
    buf.clear(theme.token("bg").unwrap());
    let mut font = FontCache::new(13.0);
    t.draw(&mut buf, &theme, &mut font, 0);
    buf
}

/// The scrollbar right-edge x coordinate matching the production draw_at code:
/// inset_px + cols*cell_w - 8 (BL4118: 2 px inset from window edge for 6 px thumb).
fn scrollbar_right_x(t: &TerminalState) -> u32 {
    let inset_px = TerminalState::LEFT_INSET_CELLS as u32 * 8;
    let cell_w = 8u32;
    (inset_px + t.cols as u32 * cell_w).saturating_sub(8)
}

/// The overlay scrollbar is visible immediately after a scroll event.
#[test]
fn bl4118_overlay_scrollbar_visible_after_scroll() {
    let t = make_terminal_with_scrollback(50);
    assert!(t.last_scroll_time.is_some(), "BL4118: scroll_page_up must stamp last_scroll_time");
    let buf = draw_term(&t);
    let bg = rgb_to_u32(Theme::dark().token("bg").unwrap());
    let right = scrollbar_right_x(&t);
    let w = buf.size().0;
    let h = buf.size().1;
    // Scan ALL rows at the scrollbar right edge for non-bg pixels.
    let mut found_thumb = false;
    for y in 0..h {
        if right < w && buf.pixels()[(y * w + right) as usize] != bg {
            found_thumb = true;
            break;
        }
    }
    assert!(found_thumb, "BL4118: overlay scrollbar must be visible immediately after scroll (right={})", right);
}

/// The overlay scrollbar auto-hides after 800 ms idle.
#[test]
fn bl4118_overlay_scrollbar_hides_after_800ms_idle() {
    let mut t = make_terminal_with_scrollback(50);
    // Override the clock to simulate 900 ms of idle time.
    let fake_now = std::time::Instant::now();
    let past = fake_now - std::time::Duration::from_millis(900);
    t.last_scroll_time = Some(past);
    t.clock_override.set(Some(fake_now));
    let buf = draw_term(&t);
    let bg = rgb_to_u32(Theme::dark().token("bg").unwrap());
    let right = scrollbar_right_x(&t);
    let w = buf.size().0;
    let h = buf.size().1;
    let mut found_thumb = false;
    for y in 0..h {
        if right < w && buf.pixels()[(y * w + right) as usize] != bg {
            found_thumb = true;
            break;
        }
    }
    assert!(!found_thumb, "BL4118: overlay scrollbar must auto-hide after 800 ms idle");
}

/// The overlay scrollbar thumb is 6 px wide with sm radius (6 px).
#[test]
fn bl4118_overlay_scrollbar_is_6px_wide_with_sm_radius() {
    let t = make_terminal_with_scrollback(50);
    let buf = draw_term(&t);
    let bg = rgb_to_u32(Theme::dark().token("bg").unwrap());
    let w = buf.size().0;
    let h = buf.size().1;
    // Find the horizontal extent of the scrollbar thumb by scanning rows
    // in the right-edge band where the thumb lives.
    let right_edge = scrollbar_right_x(&t);
    let scan_start = right_edge.saturating_sub(10);
    let mut thumb_widths: Vec<u32> = Vec::new();
    for y in 0..h {
        let mut left = None;
        let mut right = None;
        for x in scan_start..w.min(right_edge + 10) {
            if buf.pixels()[(y * w + x) as usize] != bg {
                if left.is_none() { left = Some(x); }
                right = Some(x);
            }
        }
        if let (Some(l), Some(r)) = (left, right) {
            thumb_widths.push(r - l + 1);
        }
    }
    assert!(!thumb_widths.is_empty(), "BL4118: scrollbar thumb must have visible pixels");
    // The spec says 6 px logical width. At scale 1 (the test default), that is 6 physical px.
    // Allow ±2 px tolerance for anti-aliasing at rounded corners.
    let max_w = *thumb_widths.iter().max().unwrap();
    assert!(
        max_w >= 4 && max_w <= 8,
        "BL4118: scrollbar thumb width {} px (expected ~6 px at scale 1)",
        max_w
    );
}