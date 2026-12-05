//! BL1773: a scheme-less `www.` link in the terminal: detection stops before the sentence's full stop, the hover underline
//! (1 px, accent) covers exactly the link's cells, Ctrl+click asks the system handler for the https URL, and a plain click
//! does not open it and goes on to select text.
use super::*;
use std::time::Instant;

const TEXT: &[u8] = b"see www.example.org/path.";

fn rig() -> (TabManager, f64, f64, u32, u32) {
    let cfg = TermConfig { width: 1040, height: 760, ..Default::default() };
    let mut t = TabManager::new_with_size(&cfg, 1040, 760);
    t.new_tab(&cfg);
    t.set_window(1040, 760);
    t.active_tab_mut().state.feed_bytes(TEXT);
    let (cw, ch) = (t.active().unwrap().state.cell_w, t.active().unwrap().state.cell_h);
    let y = tabs::grid_top() as f64 + ch as f64 / 2.0;
    let x_of = |col: f64| (TerminalState::LEFT_INSET_CELLS as f64 + col + 0.5) * cw as f64;
    (t, x_of(8.0), y, cw, ch)
}

fn rendered(t: &TabManager, theme: &Theme) -> Renderer {
    let mut r = Renderer::new_scaled_f(1040, 760, 1.0);
    draw_frame_hover(&mut r, theme, &mut FontCache::new(13.), t, None, Instant::now());
    r
}

#[test]
fn bl1773_detection_excludes_the_trailing_period_and_the_words_before_it() {
    let (t, _, _, _, _) = rig();
    let s = &t.active().unwrap().state;
    // "see " is 4 cells, the link 20 cells (www.example.org/path), then the full stop
    assert_eq!(s.url_at(0, 4).as_deref(), Some("www.example.org/path"));
    assert_eq!(s.url_at(0, 23).as_deref(), Some("www.example.org/path"));
    assert!(s.url_at(0, 24).is_none(), "the trailing period is not part of the link");
    assert!(s.url_at(0, 2).is_none(), "plain words are not links");
    assert!(s.url_at(0, 3).is_none(), "the space before the link is not either");
}

#[test]
fn bl1773_hover_underline_is_one_accent_pixel_row_over_exactly_the_link_cells() {
    let (mut t, x, y, cw, ch) = rig();
    let theme = Theme::dark();
    urls::hover(&mut t, (1040, 760), x, y);
    assert_eq!(t.active().unwrap().state.hovered_url, Some((0, 4, 24)));
    urls::settle_hover(&mut t); // BL3496: the underline fades in over 140 ms; this reads the finished one
    let r = rendered(&t, &theme);
    let accent = sankasi_toolkit::render::rgb_to_u32(theme.accent);
    let width = r.size_px().0;
    let row = tabs::grid_top() + ch - 2;
    let at = |col: u32, dy: u32| r.pixels()[((row + dy) * width + (TerminalState::LEFT_INSET_CELLS as u32 + col) * cw + cw / 2) as usize];
    for col in 4..24 {
        assert_eq!(at(col, 0), accent, "cell {col} is underlined");
    }
    // not under the words before it, the full stop after it, nor on a second pixel row
    for col in [0, 1, 2, 3, 24, 27] {
        assert_ne!(at(col, 0), accent, "cell {col} must not be underlined");
    }
    assert_ne!(at(10, 1), accent, "the underline is 1 px");
    // without the hover there is no underline
    urls::clear(&mut t);
    let cold = rendered(&t, &theme);
    assert_ne!(cold.pixels()[(row * width + (TerminalState::LEFT_INSET_CELLS as u32 + 10) * cw + cw / 2) as usize], accent);
}

#[test]
fn bl1773_ctrl_click_opens_https_and_a_plain_click_does_not() {
    let (t, x, y, _, _) = rig();
    let mut asked = Vec::new();
    assert!(urls::press(&t, (1040, 760), x, y, 0x110, true, true, |u| asked.push(u.to_string())));
    assert_eq!(asked, ["https://www.example.org/path"]);
    // a plain click, or a right click, never opens it
    assert!(!urls::press(&t, (1040, 760), x, y, 0x110, true, false, |_| panic!("a plain click must not open a link")));
    assert!(!urls::press(&t, (1040, 760), x, y, 0x111, true, true, |_| panic!("only the left button opens a link")));
    // the request reaches the system handler as one literal argument
    let cmd = urls::open_command(std::ffi::OsStr::new("xdg-open"), "www.example.org/path");
    let args: Vec<_> = cmd.get_args().collect();
    assert_eq!(args, ["https://www.example.org/path"]);
}

#[test]
fn bl1773_a_plain_double_click_on_the_link_selects_text_instead_of_opening_it() {
    let (mut t, x, y, cw, _) = rig();
    // the pointer path: Ctrl is up, so `press` declines and the click goes to the selection logic
    assert!(!urls::press(&t, (1040, 760), x, y, 0x110, true, false, |_| panic!("opened")));
    let s = &mut t.active_tab_mut().state;
    let col = ((x / cw as f64) as usize).saturating_sub(TerminalState::LEFT_INSET_CELLS as usize);
    assert_eq!(s.note_click(0, col), 1);
    assert_eq!(s.note_click(0, col), 2);
    let word = s.select_word_at(0, col);
    assert!(!word.is_empty() && "www.example.org/path".contains(word.trim()), "double click selected {word:?}");
}
