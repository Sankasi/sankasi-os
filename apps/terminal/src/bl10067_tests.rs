//! BL10067 (astra1217/terminal-output-follow, P1): the explicit route back to live output.
//!
//! The row's Test, on the shipped path: *stream output while reading older lines; the viewport remains
//! anchored and activation returns to live output.*
//!
//! Two things had to be true before that could be measured, and neither was:
//!
//! - the shipped PTY path (`Tab::poll_output` → the VT parser) never took the anchor BL2210's hold
//!   lives behind, so arriving output simply drifted the view down through the history and
//!   `scroll_held` was never set — BL2210's indicator could not appear in a real Terminal at all;
//! - the indicator only showed while output had been held back, so a reader who scrolled and waited
//!   had no route back. The row asks for it whenever the view is above the bottom.
//!
//! `Tab::feed_output` is the poll loop's own body (`feed_parser_output`), so these tests drive the
//! shipped path, not a parallel one.

use crate::config::TermConfig;
use crate::follow;
use crate::tabs::{self, TabManager};
use crate::term::TerminalState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// The active tab's terminal state.
fn state(tabs: &TabManager) -> &TerminalState {
    &tabs.active().unwrap().state
}

/// A tab on the shipped profile with `lines` lines of output already in the scrollback (at least four
/// screens' worth, so a page up lands inside the history).
fn loaded(lines: usize) -> TabManager {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    let rows = state(&tabs).rows;
    for i in 0..lines.max(rows * 4) {
        tabs.active_tab_mut().feed_output(format!("line {i:04}\r\n").as_bytes());
    }
    tabs
}

/// The line at the top of the view, read from the scrollback (the tests scroll into it).
fn top_line(st: &TerminalState) -> Option<String> {
    st.scrollback
        .get(st.scrollback_len().saturating_sub(st.scroll_offset))
        .map(|l| l.text())
}

/// A row of the live grid as text, trailing blanks removed.
fn grid_row(st: &TerminalState, row: usize) -> String {
    st.grid
        .get(row)
        .map(|r| r.iter().map(|c| c.ch).collect::<String>())
        .unwrap_or_default()
        .trim_end()
        .to_string()
}

/// The row's Test: stream output while reading older lines. The viewport stays anchored on the lines
/// being read, the button is there, and activating it returns to live output.
#[test]
fn bl10067_output_streams_while_older_lines_are_read_the_view_stays_and_the_button_returns_to_live() {
    let config = TermConfig::default();
    assert!(
        !config.scroll_on_output,
        "BL10067: the shipped profile preserves what is being read until it is activated"
    );
    let mut tabs = loaded(0);
    let rows = state(&tabs).rows;

    // reading older lines
    tabs.active_tab_mut().state.scroll_page_up();
    let at = state(&tabs).scroll_offset;
    assert!(at > 0, "the view is above the bottom: offset {at}");
    let reading = top_line(state(&tabs));
    assert!(reading.is_some(), "the view is inside the scrollback");
    let origin = state(&tabs).view_origin();
    assert!(
        state(&tabs).jump_to_bottom_visible(),
        "the route back to live output shows while the view is above the bottom"
    );

    // ... and output streams in while those lines are read
    let mut streamed = String::new();
    for i in 0..rows * 3 {
        streamed = format!("stream {i:04}");
        tabs.active_tab_mut().feed_output(format!("{streamed}\r\n").as_bytes());
    }
    let st = state(&tabs);
    assert_eq!(
        top_line(st).as_deref(),
        reading.as_deref(),
        "the viewport remains anchored: the line being read is still at the top of the view"
    );
    assert_eq!(
        st.view_origin(),
        origin,
        "the view did not drift down through the history: it is still anchored on the lines being read"
    );
    assert!(st.scroll_held, "the output arrived while the view was held");
    assert!(st.jump_to_bottom_visible(), "and the button is still there");

    // activation returns to live output
    tabs.active_tab_mut().state.jump_to_bottom();
    let st = state(&tabs);
    assert_eq!(st.scroll_offset, 0, "back at the live screen");
    assert_eq!(st.view_origin(), st.scrollback_len(), "the live screen is what is shown");
    assert!(!st.jump_to_bottom_visible(), "and the button is gone once there");
    // the live screen is the newest output: the bottom of the view, not the blank row the cursor is on
    let last = (0..st.rows).rev().map(|r| grid_row(st, r)).find(|s| !s.is_empty());
    assert_eq!(
        last.as_deref(),
        Some(streamed.as_str()),
        "activation returns to the live output, the newest line"
    );
}

/// BL2210's option is kept: a profile that asks to follow output still goes back to the live screen, and
/// then there is nothing to route back from.
#[test]
fn bl10067_a_profile_that_asks_to_follow_output_still_goes_back_to_live() {
    let mut config = TermConfig::default();
    config.scroll_on_output = true;
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    let rows = state(&tabs).rows;
    for i in 0..rows * 4 {
        tabs.active_tab_mut().feed_output(format!("line {i:04}\r\n").as_bytes());
    }
    tabs.active_tab_mut().state.scroll_page_up();
    assert!(state(&tabs).scroll_offset > 0);
    for i in 0..rows {
        tabs.active_tab_mut().feed_output(format!("stream {i:04}\r\n").as_bytes());
    }
    let st = state(&tabs);
    assert_eq!(st.scroll_offset, 0, "the profile asked to follow, so output takes the view back");
    assert!(!st.scroll_held);
    assert!(!st.jump_to_bottom_visible());
}

/// The button that is drawn: 28 pt high, 12 pt in from the canvas's lower-right corner, its 12 pt label on
/// the solid #F5F5F7 (Light) / #282828 (Dark) body — and gone again at the live screen.
#[test]
fn bl10067_the_drawn_button_is_28_pt_high_12_pt_in_on_the_solid_spec_body_in_both_themes() {
    let (w, h) = (900u32, 600u32);
    let config = TermConfig::default();
    let mut tabs = loaded(0);

    for dark in [false, true] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let look = if dark { "Dark" } else { "Light" };
        let spec = if dark { [0x28, 0x28, 0x28] } else { [0xF5, 0xF5, 0xF7] };
        assert_eq!(follow::fill(&theme), spec, "the row's solid body in {look}");

        // above the bottom: the button is painted at the row's geometry
        tabs.active_tab_mut().state.scroll_page_up();
        assert!(state(&tabs).jump_to_bottom_visible(), "{look}: the view is above the bottom");
        let r = follow::rect(w, h - tabs::STATUS_H);
        let mut buf = Renderer::new(w, h);
        let mut font = FontCache::with_family(config.font_size, &config.font_family);
        crate::draw_frame(&mut buf, &theme, &mut font, &tabs);
        let (bw, bh) = buf.size_px();
        assert_eq!((bw, bh), (w, h), "the frame is measured at 1x");
        let at = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32 * bw + x as u32) as usize]);
        let near = |c: [u8; 3]| (0..3).all(|k| c[k].abs_diff(spec[k]) <= 2);
        let (rx, ry, rw, rh) = r;
        assert_eq!(rh, 28, "{look}: 28 pt high");
        assert_eq!(w as i32 - (rx + rw), follow::INSET, "{look}: 12 pt in from the right edge");
        assert_eq!(
            (h - tabs::STATUS_H) as i32 - (ry + rh),
            follow::INSET,
            "{look}: 12 pt in from the bottom edge"
        );

        // the body is the solid spec colour on every one of the button's 28 rows (the 6 px corners cut
        // the top and bottom rows' ends, so each row is measured for having body in it, not for being full)
        for y in ry..ry + rh {
            let x = (rx..rx + rw).find(|&x| near(at(x, y)));
            assert!(
                x.is_some(),
                "{look}: the solid body reaches row {y} of the button (wanted {spec:?} anywhere on it)"
            );
        }
        // the body reaches the button's left and right edges, and the label's ink is the only thing off it
        let area = (rw * rh) as i64;
        let mid = ry + rh / 2;
        assert!(near(at(rx, mid)), "{look}: the body reaches the button's left edge");
        assert!(near(at(rx + rw - 1, mid)), "{look}: the body reaches the button's right edge");
        let mut body = 0i64;
        let mut ink = 0i64;
        for y in ry..ry + rh {
            for x in rx..rx + rw {
                let c = at(x, y);
                if near(c) {
                    body += 1;
                } else if (0..3).any(|k| c[k].abs_diff(spec[k]) > 24) {
                    ink += 1;
                }
            }
        }
        assert!(ink > 20, "{look}: the 12 pt label is painted on the body (got {ink} ink pixels)");
        assert!(
            body * 2 > area,
            "{look}: the body is solid over the button ({body} of {area} px, {ink} of it label ink)"
        );

        // at the live screen the button is gone
        tabs.active_tab_mut().state.jump_to_bottom();
        let mut live = Renderer::new(w, h);
        let mut font2 = FontCache::with_family(config.font_size, &config.font_family);
        crate::draw_frame(&mut live, &theme, &mut font2, &tabs);
        let mut solid = 0;
        for y in ry..ry + rh {
            for x in rx..rx + rw {
                let c = sankasi_toolkit::render::u32_to_rgb(live.pixels()[(y as u32 * bw + x as u32) as usize]);
                if near(c) {
                    solid += 1;
                }
            }
        }
        assert!(
            (solid as i64) * 2 < area,
            "{look}: at the live screen the button is not painted there ({} of {area} px)",
            solid
        );
        // put the view back above the bottom for the next appearance
        tabs.active_tab_mut().state.scroll_page_up();
    }
}