//! BL9028 (defect/settings-sidebar-scroll): the Settings sidebar list scrolls like System Settings' - wheel, keyboard focus and selection scroll into
//! view, a thin overlay scrollbar shown only while scrolling, the search field pinned - rendered through the shipped `paint_unified` at the shipped
//! 900 x 508 @ 2x (and 1280 x 800 @ 1x, where the list fits).
use super::*;
use sankasi_toolkit::focus::{FocusAction, FocusManager, KEY_DOWN, KEY_UP};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

struct Win {
    buf: Renderer,
    scratch: Renderer,
    theme: Theme,
    state: SettingsState,
    fm: FocusManager,
    h: u32,
}

impl Win {
    fn new(w: u32, h: u32, s: f32, dark: bool) -> Self {
        layout::set_unified(true);
        layout::sidebar_scroll_reset();
        layout::sidebar_note_view_h(0);
        let mut win = Win {
            buf: Renderer::new_scaled_f(w, h, s),
            scratch: Renderer::new_scaled_f(w, h - layout::ROW_H as u32, s),
            theme: if dark { Theme::dark() } else { Theme::light() },
            state: SettingsState::new(),
            fm: FocusManager::new(),
            h,
        };
        win.frame(); // the first frame tells the list its viewport
        win
    }
    /// One shipped frame; returns the sidebar's text runs (text, x, y, w, h) in the sidebar layer's coordinates.
    fn frame(&mut self) -> Vec<(String, i32, i32, i32, i32)> {
        sankasi_toolkit::text::text_run_log_start();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        paint_unified(&mut self.buf, &mut self.scratch, &self.theme, &mut font, &mut icons, &self.state, &mut self.fm, None, std::time::Instant::now());
        crate::focusnav::sync(&mut self.fm, &self.state, self.buf.size());
        sankasi_toolkit::text::text_run_log_take().into_iter().filter(|b| b.1 < 240 && !b.0.is_empty()).collect()
    }
    fn view(&self) -> i32 {
        (self.h - layout::ROW_H as u32) as i32
    }
    fn n(&self) -> usize {
        self.state.panel_labels().len()
    }
    fn label(&self, i: usize) -> String {
        self.state.panel_labels()[i].to_string()
    }
    /// The row's label box, wholly inside the viewport (so the row is fully visible).
    fn row_visible(&mut self, i: usize) -> bool {
        let label = self.label(i);
        let view = self.view();
        let runs = self.frame();
        runs.iter().any(|b| b.0 == label && b.2 >= 0 && b.2 + b.4 <= view)
    }
}

impl Drop for Win {
    fn drop(&mut self) {
        layout::set_unified(false);
        layout::sidebar_scroll_reset();
    }
}

/// The list is longer than the 508 px window shows, and the last row is NOT visible before anything scrolls.
#[test]
fn bl9028_the_sidebar_has_more_rows_than_the_shipped_window_shows() {
    let mut w = Win::new(900, 508, 2.0, true);
    assert!(layout::sidebar_max_scroll(w.n()) > 0, "the list overflows the viewport ({} rows, view {})", w.n(), w.view());
    let last = w.n() - 1;
    assert!(!w.row_visible(last), "the last row starts below the window");
}

/// Wheel: scrolling reaches the last row, fully visible, and the list stops there (no further); scrolling back reaches the first row.
#[test]
fn bl9028_the_wheel_reaches_the_last_row_and_back() {
    for dark in [true, false] {
        let mut w = Win::new(900, 508, 2.0, dark);
        let (n, last) = (w.n(), w.n() - 1);
        let now = std::time::Instant::now();
        let mut notches = 0;
        while layout::sidebar_scroll_by(45, n, now) {
            notches += 1;
            assert!(notches < 100);
        }
        assert!(notches >= 1);
        assert!(w.row_visible(last), "dark={dark}: after scrolling to the end the last row ({}) is fully visible", w.label(last));
        assert_eq!(layout::sidebar_scroll(), layout::sidebar_max_scroll(n), "the list stops at its end");
        // the clip: the last row has the list's 8 px end margin under it
        let label = w.label(last);
        let view = w.view();
        let runs = w.frame();
        let b = runs.iter().find(|b| b.0 == label).unwrap();
        assert!(view - (b.2 + b.4) >= 8, "the last row clears the window's bottom edge ({} vs {view})", b.2 + b.4);
        while layout::sidebar_scroll_by(-45, n, now) {}
        assert!(w.row_visible(0), "dark={dark}: back at the top the first row is visible");
        assert_eq!(layout::sidebar_scroll(), 0);
    }
}

/// Keyboard: Down from the first row walks the focus through every row; each focused row is fully visible after its frame, and the last row is reached.
#[test]
fn bl9028_arrow_keys_reach_the_last_row_and_the_focused_row_is_always_fully_visible() {
    let mut w = Win::new(900, 508, 2.0, true);
    let n = w.n();
    w.fm.focus_key("panel-0");
    w.fm.focus_visible = true;
    w.frame();
    let mut reached = 0usize;
    for step in 0..n + 2 {
        let focused = w.fm.focused_key().and_then(|k| k.strip_prefix("panel-").and_then(|s| s.parse::<usize>().ok())).expect("the focus is on a sidebar row");
        reached = reached.max(focused);
        assert!(w.row_visible(focused), "step {step}: focused row {focused} ({}) is fully visible", w.label(focused));
        // the ring is where the row is: the registered rect follows the scroll
        let key = format!("panel-{focused}");
        let rect = w.fm.accessible_nodes().into_iter().find(|nd| w.fm.target_key(nd.0) == key).map(|nd| nd.3).expect("the row is registered");
        assert!(rect.y >= 0.0 && rect.y + rect.h <= w.view() as f32, "step {step}: the registered rect {rect:?} is inside the viewport");
        if focused + 1 == n { break; }
        assert!(matches!(w.fm.handle_key(KEY_DOWN, &Default::default()), FocusAction::Moved(_)), "Down moves the focus (step {step})");
    }
    assert_eq!(reached, n - 1, "the arrow keys reach the last row ({})", w.label(n - 1));
    // and back up to the first row
    for _ in 0..n - 1 {
        w.fm.handle_key(KEY_UP, &Default::default());
        w.frame();
    }
    let focused = w.fm.focused_key().unwrap().to_string();
    assert_eq!(focused, "panel-0");
    assert!(w.row_visible(0));
}

/// Selection: whichever pane is selected (the first, the middle, the last), its row is fully visible after the frame; selecting by the wheel-reached
/// row is a click that lands on the row under the pointer.
#[test]
fn bl9028_the_selected_row_is_always_fully_visible_and_a_click_hits_the_row_under_the_pointer() {
    let mut w = Win::new(900, 508, 2.0, true);
    let n = w.n();
    for i in [n - 1, 0, n / 2, n - 2, 1, n - 1] {
        w.state.set_active_panel(i);
        assert!(w.row_visible(i), "selected row {i} ({}) is fully visible", w.label(i));
    }
    // scrolled to the end: a click at the last row's centre selects the last row, not the one the same y hits at offset 0
    let now = std::time::Instant::now();
    while layout::sidebar_scroll_by(45, n, now) {}
    w.state.set_active_panel(0);
    layout::sidebar_scroll_by(10_000, n, now);
    let y = layout::sidebar_top() + (n as i32 - 1) * layout::SB_ROW_H + layout::SB_ROW_H / 2 - layout::sidebar_scroll(); // BL10003: the shared row geometry, was 36
    assert_eq!(sidebar_row_at(100, y, n), Some(n - 1));
    w.state.handle_click(100, y);
    assert_eq!(w.state.active_panel_index(), n - 1, "the click selected the row under the pointer");
}

/// The search field stays pinned: the title row's search box does not move or lose its ink whatever the offset, and a list that fits does not scroll.
#[test]
fn bl9028_the_search_field_is_pinned_and_a_list_that_fits_does_not_scroll() {
    let mut w = Win::new(900, 508, 2.0, true);
    let n = w.n();
    let field_px = |win: &Win| {
        let (fx, fy, fw, fh) = layout::search_field();
        let mut v = Vec::new();
        for y in win.buf.px(fy)..win.buf.px(fy + fh) { for x in win.buf.px(fx)..win.buf.px(fx + fw) { v.push(win.buf.pixels()[(y as u32 * win.buf.size_px().0 + x as u32) as usize]); } }
        v
    };
    let top = field_px(&w);
    layout::sidebar_scroll_by(10_000, n, std::time::Instant::now());
    w.frame();
    assert_eq!(field_px(&w), top, "scrolling the list leaves the search field exactly as it was");
    // a window tall enough for every row: no scroll at all
    let tall = Win::new(1280, 1000, 1.0, true);
    assert_eq!(layout::sidebar_max_scroll(tall.n()), 0, "{} rows fit in 1000 px", tall.n());
    assert!(!layout::sidebar_scroll_by(100, tall.n(), std::time::Instant::now()));
}

/// The overlay scrollbar: absent at rest, a thin thumb at the sidebar's right edge while scrolling, fading out after, and always inside the sidebar.
#[test]
fn bl9028_the_overlay_scrollbar_shows_only_while_scrolling() {
    let mut w = Win::new(900, 508, 2.0, true);
    let n = w.n();
    let t0 = std::time::Instant::now();
    assert_eq!(layout::sidebar_bar_opacity(t0), 0.0, "no scrollbar at rest");
    layout::sidebar_scroll_by(45, n, t0);
    assert_eq!(layout::sidebar_bar_opacity(t0), 1.0, "shown while scrolling");
    let mid = t0 + std::time::Duration::from_millis((layout::SB_BAR_HOLD_MS + layout::SB_BAR_FADE_MS / 2) as u64);
    let o = layout::sidebar_bar_opacity(mid);
    assert!(o > 0.0 && o < 1.0, "fading after the hold: {o}");
    assert_eq!(layout::sidebar_bar_opacity(t0 + std::time::Duration::from_millis(5000)), 0.0, "gone after the fade");
    assert!(layout::sidebar_bar_animating(t0) && !layout::sidebar_bar_animating(t0 + std::time::Duration::from_millis(5000)));
    // pixels: the thumb column differs between "scrolling" and "at rest"
    let col_x = w.buf.px(layout::sidebar_w() - 5) as u32;
    let sample = |win: &Win| -> Vec<u32> { (win.buf.px(layout::ROW_H + 8) as u32..win.buf.px(win.h as i32 - 8) as u32).map(|y| win.buf.pixels()[(y * win.buf.size_px().0 + col_x) as usize]).collect() };
    layout::sidebar_scroll_by(0, n, std::time::Instant::now());
    w.frame();
    let shown = sample(&w);
    layout::sidebar_scroll_reset_bar_for_test();
    w.frame();
    let rest = sample(&w);
    let differing = shown.iter().zip(&rest).filter(|(a, b)| a != b).count();
    assert!(differing as i32 >= w.buf.px(24), "the thumb is at least 24 px tall ({differing} px differ)");
    assert!((differing as i32) < w.buf.px(w.view()), "and it is shorter than the viewport ({differing} px)");
    // thin: 12 px further in from the edge nothing differs
    let inner_x = col_x - w.buf.px(12) as u32;
    let col = |win: &Win| -> Vec<u32> { (win.buf.px(layout::ROW_H + 8) as u32..win.buf.px(win.h as i32 - 8) as u32).map(|y| win.buf.pixels()[(y * win.buf.size_px().0 + inner_x) as usize]).collect() };
    layout::sidebar_scroll_by(0, n, std::time::Instant::now());
    w.frame();
    let shown_in = col(&w);
    layout::sidebar_scroll_reset_bar_for_test();
    w.frame();
    assert_eq!(shown_in, col(&w), "the bar is thin: nothing differs 12 px in from the edge");
}
