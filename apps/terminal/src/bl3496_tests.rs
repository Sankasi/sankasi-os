//! BL3496: OSC 8 hyperlinks: the text is a link in the `text_link` colour, underlined while the pointer is on it (the underline fades in over `fast`,
//! 140 ms), a click opens the address with the default handler, and a malformed sequence leaves the text plain and crashes nothing.
use crate::config::TermConfig;
use crate::tabs::TabManager;
use crate::term::TerminalState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::theme::Theme;
use std::time::{Duration, Instant};

const LINK: &str = "\x1b]8;;https://example.com\x1b\\HERE\x1b]8;;\x1b\\";

fn state_with(text: &str) -> TerminalState {
    let mut s = TerminalState::new(40, 6, 100);
    s.feed_bytes(text.as_bytes());
    s
}

fn row_text(s: &TerminalState, row: usize) -> String {
    s.grid[row].iter().map(|c| c.ch).collect::<String>().trim_end().to_string()
}

fn draw(s: &TerminalState, theme: &Theme) -> Renderer {
    let mut buf = Renderer::new(500, 120);
    let mut font = FontCache::new(13.0);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    s.draw_at(&mut buf, theme, &mut font, 0, 0);
    s.draw_url_underline_at(&mut buf, theme, 0, 0);
    buf
}

fn link_colour(theme: &Theme) -> [u8; 3] {
    theme.token("text_link").or_else(|| theme.token("text_action")).or_else(|| theme.token("accent")).unwrap_or(theme.accent)
}

fn near_count(b: &Renderer, rect: (i32, i32, i32, i32), c: [u8; 3], tol: i32) -> usize {
    let w = b.size_px().0 as i32;
    let mut n = 0;
    for y in rect.1..rect.1 + rect.3 {
        for x in rect.0..rect.0 + rect.2 {
            let p = b.pixels()[(y * w + x) as usize];
            let q = [(p >> 16) as u8, (p >> 8) as u8, p as u8];
            if (0..3).map(|i| (q[i] as i32 - c[i] as i32).abs()).sum::<i32>() <= tol {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn the_link_text_is_a_link_and_the_text_around_it_is_not() {
    let s = state_with(&format!("see {LINK} now"));
    assert_eq!(row_text(&s, 0), "see HERE now", "the escape sequences are not text");
    let urls: Vec<_> = s.grid[0].iter().map(|c| c.hyperlink_url.as_deref().map(str::to_string)).collect();
    assert_eq!(urls[4].as_deref(), Some("https://example.com"));
    assert_eq!(urls[7].as_deref(), Some("https://example.com"));
    assert!(urls[3].is_none() && urls[8].is_none(), "only the four letters");
}

#[test]
fn link_text_is_the_text_link_colour_and_has_no_underline_until_the_pointer_is_on_it() {
    let theme = Theme::dark();
    let s = state_with(&format!("see {LINK} now"));
    let b = draw(&s, &theme);
    let (cw, ch) = (s.cell_w as i32, s.cell_h as i32);
    let left = TerminalState::LEFT_INSET_CELLS as i32 * cw;
    let link_cells = (left + 4 * cw, 0, 4 * cw, ch);
    let plain_cells = (left, 0, 3 * cw, ch);
    let colour = link_colour(&theme);
    assert!(near_count(&b, link_cells, colour, 0) > 5, "the letters of the link are in the link colour");
    assert_eq!(near_count(&b, plain_cells, colour, 0), 0, "and the plain text is not");
    // no underline row under the link while nothing hovers it
    let under = (left + 4 * cw, ch - 2, 4 * cw, 1);
    assert_eq!(near_count(&b, under, theme.token("accent_underline").or_else(|| theme.token("accent")).unwrap_or(theme.accent), 0), 0);
}

#[test]
fn the_underline_fades_in_over_140ms_on_hover() {
    let theme = Theme::dark();
    let mut s = state_with(&format!("see {LINK} now"));
    let (cw, ch) = (s.cell_w as i32, s.cell_h as i32);
    let left = TerminalState::LEFT_INSET_CELLS as i32 * cw;
    s.update_hovered_url(0, 5);
    assert!(s.hovered_url.is_some());
    let t0 = Instant::now();
    let probe = |s: &TerminalState, ms: u64| {
        s.clock_override.set(Some(t0 + Duration::from_millis(ms)));
        let b = draw(s, &theme);
        let w = b.size_px().0 as i32;
        let uy = ch - crate::urls::URL_UNDERLINE_OFFSET_PX as i32;
        let p = b.pixels()[(uy * w + left + 5 * cw) as usize];
        [(p >> 16) as u8, (p >> 8) as u8, p as u8]
    };
    let bg = theme.token("bg").unwrap_or(theme.bg);
    let accent = theme.token("accent_underline").or_else(|| theme.token("accent")).unwrap_or(theme.accent);
    s.clock_override.set(Some(t0));
    let _ = draw(&s, &theme); // the frame that notices the hover
    assert_eq!(probe(&s, 0), bg, "nothing at the first instant");
    let mid = probe(&s, 70);
    assert!(mid != bg && mid != accent, "part way at 70 ms: {mid:?}");
    assert_eq!(probe(&s, 140), accent, "full at 140 ms");
    assert!(s.url_underline_animating(t0 + Duration::from_millis(100)));
    assert!(!s.url_underline_animating(t0 + Duration::from_millis(150)));
    let mut reduced = Theme::dark();
    reduced.reduce_motion = true;
    s.clock_override.set(Some(t0));
    let b = draw(&s, &reduced);
    let w = b.size_px().0 as i32;
    let p = b.pixels()[((ch - crate::urls::URL_UNDERLINE_OFFSET_PX as i32) * w + left + 5 * cw) as usize];
    assert_eq!([(p >> 16) as u8, (p >> 8) as u8, p as u8], accent, "Reduce Motion: there at once");
}

fn click(tabs: &TabManager, x: f64, y: f64, button: u32, ctrl: bool) -> Vec<String> {
    let opened = std::cell::RefCell::new(Vec::new());
    crate::urls::press_link(tabs, (800, 600), x, y, button, true, ctrl, |l| opened.borrow_mut().push(l.describe()));
    opened.into_inner()
}

#[test]
fn a_click_on_the_link_opens_its_address_and_a_click_elsewhere_does_not() {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    tabs.active_tab_mut().state.feed_bytes(format!("see {LINK} now and https://plain.example/x").as_bytes());
    let st = &tabs.active().unwrap().state;
    let (cw, ch) = (st.cell_w as f64, st.cell_h as f64);
    let rect = tabs.pane_rects_in((800, 600))[0];
    let x0 = rect.0 as f64 + TerminalState::LEFT_INSET_CELLS as f64 * cw;
    let y0 = rect.1 as f64 + ch / 2.0;
    assert_eq!(click(&tabs, x0 + 5.5 * cw, y0, 0x110, false), ["https://example.com"], "a plain click opens the OSC 8 link");
    assert_eq!(click(&tabs, x0 + 1.5 * cw, y0, 0x110, false), Vec::<String>::new(), "a click on plain text opens nothing");
    assert_eq!(click(&tabs, x0 + 25.0 * cw, y0, 0x110, false), Vec::<String>::new(), "a bare URL in the text still needs Ctrl");
    assert_eq!(click(&tabs, x0 + 25.0 * cw, y0, 0x110, true), ["https://plain.example/x"]);
    assert_eq!(click(&tabs, x0 + 5.5 * cw, y0, 0x112, false), ["https://example.com"], "middle click too");
}

#[test]
fn a_link_with_a_refused_scheme_is_never_opened() {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    tabs.active_tab_mut().state.feed_bytes(b"\x1b]8;;javascript:alert(1)\x1b\\BAD\x1b]8;;\x1b\\");
    let st = &tabs.active().unwrap().state;
    let (cw, ch) = (st.cell_w as f64, st.cell_h as f64);
    let rect = tabs.pane_rects_in((800, 600))[0];
    let x = rect.0 as f64 + (TerminalState::LEFT_INSET_CELLS as f64 + 1.5) * cw;
    assert!(click(&tabs, x, rect.1 as f64 + ch / 2.0, 0x110, false).is_empty());
}

#[test]
fn malformed_sequences_leave_the_text_plain_and_crash_nothing() {
    for (bytes, shown) in [
        (&b"\x1b]8;https://example.com\x1b\\plain\x1b]8;;\x1b\\"[..], "plain"),            // no parameters field
        (&b"\x1b]8;;ht tp://x\x1b\\spaced\x1b]8;;\x1b\\"[..], "spaced"),                  // whitespace in the address
        (&b"\x1b]8;;\x07empty"[..], "empty"),                                              // ends nothing
        (&b"\x1b]8;;https://ok\x1b\\a\x1b]8\x1b\\b"[..], "ab"),                             // a cut-off second sequence
        (&b"\x1b]8;;\xff\xfe\x1b\\bytes"[..], "bytes"),                                    // not UTF-8
        (&b"\x1b]8;;no-scheme\x1b\\text\x1b]8;;\x1b\\"[..], "text"),                       // no scheme
    ] {
        let s = state_with(&String::from_utf8_lossy(bytes));
        let line = row_text(&s, 0);
        assert!(line.contains(shown), "{bytes:?} shows {shown:?}: {line:?}");
        for cell in s.grid[0].iter().filter(|c| shown.contains(c.ch) && c.ch != ' ') {
            assert!(cell.hyperlink_url.is_none() || bytes.starts_with(b"\x1b]8;;https://ok"), "{bytes:?}: {:?} must not be a link", cell.ch);
        }
        let theme = Theme::dark();
        let _ = draw(&s, &theme); // draws without a panic
    }
    // a very long address is no link either, and does not run away
    let long = format!("\x1b]8;;https://x/{}\x1b\\L\x1b]8;;\x1b\\", "a".repeat(5000));
    let s = state_with(&long);
    assert!(s.grid[0][0].hyperlink_url.as_deref().map_or(true, |u| u.len() <= 2048), "a runaway address is never kept whole");
}
