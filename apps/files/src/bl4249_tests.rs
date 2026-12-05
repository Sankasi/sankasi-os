//! BL4249: dismissing the recovery pill mid-scroll. The pill's reserved height shrinks over DISMISSAL_MS while the content below slides up rigidly;
//! the scroll offset and the selection never change. Through the live path: `Act::DismissToast` starts the dismissal, the content is painted at each
//! frame's content top (`header + strips + pill_height`), and the painted rows are the same rows, only moved.
use super::*;
use crate::{controls::{self, Act}, recovery_bar::{pill_height, DISMISSAL_MS, PILL_HEIGHT}, toolbar::Toolbar};
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use std::time::Duration;

const TOP: i32 = 80; // header + strips above the pill

fn fixture() -> (tempfile::TempDir, FileModel, ContentView) {
    let root = tempfile::tempdir().unwrap();
    for n in 0..120 {
        std::fs::write(root.path().join(format!("file-{n:03}.txt")), vec![b'x'; n + 1]).unwrap();
    }
    let mut m = FileModel::new();
    m.navigate_to(root.path().to_str().unwrap());
    m.select_index(30);
    let mut v = ContentView::new();
    v.sync_location(&m);
    v.scroll_offset = 20;
    (root, m, v)
}

fn paint(v: &ContentView, m: &FileModel, theme: &Theme, y_off: i32) -> Renderer {
    let mut out = Renderer::new(800, 600);
    out.clear(theme.bg);
    let at = std::time::Instant::now() + Duration::from_secs(30); // selection easing settled
    v.with_draw_time(at, || {
        v.draw(&mut out, theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(),
            0, y_off, 800, 400, m.entries(), m.search_query_text(), m.current_path_str(), m.selected_index(), None)
    });
    out
}

#[test]
fn bl4249_dismissal_mid_scroll_keeps_scroll_offset_and_selection_and_slides_the_content_up() {
    let (_root, mut m, mut v) = fixture();
    let mut toolbar = Toolbar::new();
    let theme = Theme::dark();
    let sel = m.selected_index();
    assert_eq!(sel, Some(30));

    // the person clicks the pill's x: the live action starts the dismissal (before BL4249 the Trash pill vanished at once, no animation)
    controls::perform(&Act::DismissToast, &mut m, &mut toolbar, &mut v);
    let start = v.recovery_dismiss_start.get().expect("the dismiss x starts the 140 ms dismissal");

    let full = paint(&v, &m, &theme, TOP + PILL_HEIGHT);
    let mut last_h = i32::MAX;
    for ms in [0u64, 20, 40, 70, 100, 140, 200] {
        let p = v.recovery_progress(start + Duration::from_millis(ms));
        let h = pill_height(false, p);
        // the reserved height follows the dismissal: 32 px -> 0 px, never growing, exactly 0 once DISMISSAL_MS has run
        let expect = (PILL_HEIGHT as f32 * (1.0 - (ms as f32 / DISMISSAL_MS as f32).min(1.0))).round() as i32;
        assert_eq!(h, expect, "{ms} ms: reserved height");
        assert!(h <= last_h, "{ms} ms: the pill's height only shrinks");
        last_h = h;
        if ms >= DISMISSAL_MS { assert_eq!(h, 0, "{ms} ms: dismissed"); }

        // the content is painted at this frame's content top; same rows, same pixels, only moved up by (PILL_HEIGHT - h)
        let frame = paint(&v, &m, &theme, TOP + h);
        let (w, _) = frame.size();
        let shift = (PILL_HEIGHT - h) as usize;
        let (a, b) = (full.pixels(), frame.pixels());
        let w = w as usize;
        let mut differing = 0;
        for y in (TOP + PILL_HEIGHT) as usize..(TOP + PILL_HEIGHT) as usize + 300 {
            let (ra, rb) = (&a[y * w..(y + 1) * w], &b[(y - shift) * w..(y - shift + 1) * w]);
            if ra != rb { differing += 1; }
        }
        assert_eq!(differing, 0, "{ms} ms: the rows moved without changing ({differing} rows differ)");

        assert_eq!(v.scroll_offset, 20, "{ms} ms: scroll offset must not change");
        assert_eq!(m.selected_index(), sel, "{ms} ms: selection must not change");
    }
    assert_eq!(last_h, 0);
}
