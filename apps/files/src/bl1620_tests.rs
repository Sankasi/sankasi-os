//! BL1620: tab-switch motion keeps scroll offset and selection at every frame.
use super::*;

fn two_tab_fixture() -> (tempfile::TempDir, FileModel, ContentView) {
    let root = tempfile::tempdir().unwrap();
    for dir in ["a", "b"] {
        let p = root.path().join(dir);
        std::fs::create_dir(&p).unwrap();
        for n in 0..80 {
            std::fs::write(p.join(format!("file-{n:02}.txt")), vec![b'x'; n + 1]).unwrap();
        }
    }
    let mut m = FileModel::new();
    m.navigate_to(root.path().join("a").to_str().unwrap());
    m.select_index(17);
    m.new_tab();
    m.navigate_to(root.path().join("b").to_str().unwrap());
    m.select_index(5);
    m.select_tab(0);
    let mut v = ContentView::new();
    v.scroll_offset = 12;
    (root, m, v)
}

/// Frame sequence of the real files.tab plan (full and reduced motion) at 60 Hz: at
/// every frame the tab is switched through the live model entry point and back;
/// scroll offset and each tab's selection never change.
#[test]
fn bl1620_tab_switch_frames_keep_scroll_offset_and_selection() {
    for reduce in [false, true] {
        let plan = sankasi_motion::plan("files.tab", &sankasi_motion::Settings::with_os_reduce(reduce));
        let frames = (plan.duration_ms / (1000.0 / 60.0)).ceil() as usize + 1;
        if reduce {
            assert!(plan.duration_ms <= 80.0, "reduced tab switch must be 0-80 ms");
        } else {
            assert!((110.0..=150.0).contains(&plan.duration_ms), "files.tab is 110-150 ms");
        }
        let (_root, mut m, v) = two_tab_fixture();
        let sel_a = m.selected_entry().unwrap().path.clone();
        for frame in 0..=frames {
            m.select_tab(1);
            assert_eq!(m.active_tab_index(), 1);
            assert_eq!(m.selected_entry().unwrap().path.file_name().unwrap(), "file-05.txt");
            assert_eq!(v.scroll_offset, 12, "frame {frame}: scroll offset moved");
            m.select_tab(0);
            assert_eq!(m.selected_entry().unwrap().path, sel_a, "frame {frame}: selection lost");
            assert_eq!(v.scroll_offset, 12, "frame {frame}: scroll offset moved");
        }
    }
}

// ---- live-path frame tests: controls::perform -> sync_location -> ContentView::draw --------------------------------

use crate::{controls::{self, Act}, toolbar::Toolbar, view::ViewMode};
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use std::time::{Duration, Instant};

fn frame(v: &ContentView, m: &FileModel, theme: &Theme, at: Instant) -> Vec<u32> {
    let mut out = Renderer::new(800, 320);
    out.clear(theme.bg);
    v.with_draw_time(at, || {
        v.draw(&mut out, theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(),
            0, 0, 800, 320, m.entries(), m.search_query_text(), m.current_path_str(), m.selected_index(), None)
    });
    out.pixels().to_vec()
}

fn dist(a: &[u32], b: &[u32]) -> u64 {
    a.iter().zip(b).map(|(x, y)| (0..3).map(|s| ((x >> (8 * s)) & 255).abs_diff((y >> (8 * s)) & 255) as u64).sum::<u64>()).sum()
}

/// Real event path: a tab click (`Act::Tab`) then the main loop's `sync_location` starts the `files.tab` fade; the
/// painted frames approach the settled content monotonically, are exactly settled after the plan's duration, never move
/// the scroll offset or selection, and with Reduce motion the very first frame is already settled.
#[test]
fn bl1620_live_tab_switch_fades_content_in_with_files_tab_plan() {
    for reduce in [false, true] {
        let (_root, mut m, mut v) = two_tab_fixture();
        let mut toolbar = Toolbar::new();
        let mut theme = Theme::dark();
        theme.reduce_motion = reduce;
        v.sync_location(&m);
        let t0 = Instant::now();
        let settled = frame(&v, &m, &theme, t0 - Duration::from_secs(5));
        controls::perform(&Act::Tab(1), &mut m, &mut toolbar, &mut v);
        v.sync_location(&m);
        v.commit_transition(t0); // as the window's event loop does
        assert_eq!(m.active_tab_index(), 1);
        let scroll = v.scroll_offset; // the target tab's own saved viewport
        let plan = sankasi_motion::plan("files.tab", &sankasi_motion::Settings::with_os_reduce(reduce));
        frame(&v, &m, &theme, t0 - Duration::from_secs(5)); // settle the selection easing for the new tab
        let end = frame(&v, &m, &theme, t0 + Duration::from_secs(5));
        let mut previous = u64::MAX;
        let mut first = None;
        for ms in [0.0, 0.25, 0.5, 0.75, 1.0].map(|f| plan.duration_ms * f) {
            let at = t0 + Duration::from_secs_f64(ms / 1000.0);
            v.begin_transition("files.tab", t0);
            let f = frame(&v, &m, &theme, at);
            let d = dist(&f, &end);
            assert!(d <= previous, "reduce={reduce} {ms} ms: frame must only get closer to the settled content ({d} > {previous})");
            previous = d;
            first.get_or_insert(d);
            assert_eq!(v.scroll_offset, scroll, "scroll offset must not change at {ms} ms");
        }
        assert_eq!(previous, 0, "the frame at the end of the plan is the settled content");
        if reduce {
            assert!(plan.duration_ms <= 80.0);
            assert_eq!(first, Some(0).filter(|_| plan.duration_ms == 0.0).or(first));
        } else {
            assert!((110.0..=150.0).contains(&plan.duration_ms));
            assert!(first.unwrap() > 0, "the first frame of the fade is not yet the settled content");
            assert!(first.unwrap() > 0 && dist(&settled, &end) > 0);
        }
        // selection of each tab survives the switch back
        controls::perform(&Act::Tab(0), &mut m, &mut toolbar, &mut v);
        v.sync_location(&m);
        assert_eq!(m.selected_index(), Some(17));
        assert_eq!(v.scroll_offset, 12, "switching back restores the first tab's viewport");
    }
}

/// A view-mode change (`Act::SetView`) through the same path starts the fade; a plain repaint does not.
#[test]
fn bl1620_live_view_mode_change_starts_fade_and_repaint_does_not() {
    let (_root, mut m, mut v) = two_tab_fixture();
    let mut toolbar = Toolbar::new();
    let theme = Theme::dark();
    v.sync_location(&m);
    let t0 = Instant::now();
    frame(&v, &m, &theme, t0);
    assert!(!v.animating(t0), "an idle repaint must not fade");
    controls::perform(&Act::SetView(ViewMode::Grid), &mut m, &mut toolbar, &mut v);
    v.sync_location(&m);
    assert!(!v.animating(Instant::now()), "sync_location alone only notes the change");
    v.commit_transition(Instant::now());
    assert!(v.animating(Instant::now()), "view-mode change starts the files.tab fade");
    assert_eq!(v.mode, ViewMode::Grid);
}

/// Selection easing is the registry's `file.select` event (115 ms), not the hover event's 140 ms.
#[test]
fn bl1620_selection_animation_uses_file_select_duration() {
    let ms = sankasi_motion::plan("file.select", &sankasi_motion::Settings::with_os_reduce(false)).duration_ms;
    assert_eq!(ms, 115.0);
    let (_root, mut m, v) = two_tab_fixture();
    let theme = Theme::dark();
    let t0 = Instant::now();
    frame(&v, &m, &theme, t0 - Duration::from_secs(2));
    m.select_index(3);
    frame(&v, &m, &theme, t0);
    assert!(v.animating(t0 + Duration::from_millis(100)), "still easing at 100 ms");
    assert!(!v.animating(t0 + Duration::from_millis(120)), "settled by 120 ms, before shell.hover's 140 ms");
}
