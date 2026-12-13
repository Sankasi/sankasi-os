//! BL1263: real controls/filesystem navigation and deterministic native frames.
use super::*;
use crate::{
    controls::{self, Act},
    model::SortKey,
    view::ViewMode,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

fn fixture() -> (tempfile::TempDir, FileModel, ContentView, Toolbar) {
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
    let mut v = ContentView::new();
    v.scroll_offset = 12;
    v.sync_location(&m);
    (root, m, v, Toolbar::new())
}
fn top(m: &FileModel, v: &ContentView) -> PathBuf {
    m.entries()[v.scroll_offset].path.clone()
}
fn selected(m: &FileModel) -> PathBuf {
    m.selected_entry().unwrap().path.clone()
}
fn paint(v: &ContentView, m: &FileModel, theme: &Theme, now: Instant) -> Renderer {
    paint_on(v, m, theme, now, theme.bg)
}
fn paint_on(
    v: &ContentView,
    m: &FileModel,
    theme: &Theme,
    now: Instant,
    backdrop: [u8; 3],
) -> Renderer {
    let mut out = Renderer::new(800, 320);
    out.clear(backdrop);
    v.set_sort_key(m.sort_key());
    v.with_draw_time(now, || {
        v.draw(
            &mut out,
            theme,
            &mut FontCache::new(13.0),
            &mut sankasi_toolkit::icons::IconCache::new(),
            0,
            0,
            800,
            320,
            m.entries(),
            m.search_query_text(),
            m.current_path_str(),
            m.selected_index(),
            None,
        )
    });
    out
}
fn dump(frame: &Renderer, name: &str) {
    let Some(dir) = std::env::var_os("SANKASI_BL1263_EVIDENCE") else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let mut bytes = Vec::new();
    for p in frame.pixels() {
        bytes.extend_from_slice(&[
            ((p >> 16) & 255) as u8,
            ((p >> 8) & 255) as u8,
            (p & 255) as u8,
            255,
        ]);
    }
    let path = PathBuf::from(dir).join(format!("{name}.png"));
    let f = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(f, 800, 320);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&bytes).unwrap();
}
#[test]
fn bl1263_sort_refresh_and_view_actions_keep_file_identity_and_top_anchor() {
    let (root, mut m, mut v, mut toolbar) = fixture();
    let now = Instant::now();
    let theme = Theme::dark();
    dump(&paint(&v, &m, &theme, now), "before-sort");
    let anchor = top(&m, &v);
    let keep = selected(&m);
    controls::perform(&Act::Sort(SortKey::Size), &mut m, &mut toolbar, &mut v);
    assert_eq!(selected(&m), keep);
    assert_eq!(top(&m, &v), anchor);
    assert_ne!(m.selected_index(), Some(17));
    dump(&paint(&v, &m, &theme, now), "sorted");
    assert!(
        !v.animating(now),
        "reordered indices must not fade a different file"
    );
    controls::perform(&Act::SortCycle, &mut m, &mut toolbar, &mut v);
    assert_eq!(selected(&m), keep);
    assert_eq!(top(&m, &v), anchor);
    std::fs::write(root.path().join("a/00-added.txt"), b"new").unwrap();
    m.refresh();
    v.sync_location(&m);
    assert_eq!(selected(&m), keep);
    assert_eq!(top(&m, &v), anchor);
    controls::perform(&Act::ViewToggle, &mut m, &mut toolbar, &mut v);
    assert_eq!(v.mode, ViewMode::Grid);
    assert_eq!(selected(&m), keep);
    assert_eq!(top(&m, &v), anchor);
    // BL5285 (newer): Large 200x138 cards fit only about three in the 320 px frame, so the retained selection (item 17) is probed in a taller frame
    let grid = {
        let mut out = Renderer::new(800, 900);
        out.clear(theme.bg);
        v.set_sort_key(m.sort_key());
        v.with_draw_time(now, || {
            v.draw(&mut out, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, 0, 800, 900,
                m.entries(), m.search_query_text(), m.current_path_str(), m.selected_index(), None)
        });
        out
    };
    let selected_ink = sankasi_toolkit::render::rgb_to_u32(theme.token("selected").unwrap());
    assert!(
        grid.pixels().iter().filter(|p| **p == selected_ink).count() > 1000,
        "the retained grid selection must actually paint its selected surface"
    );
    dump(&grid, "grid");
    handle_key(&mut m, &mut v, &mut toolbar, 2, false, true, false);
    assert_eq!(v.mode, ViewMode::List);
    assert_eq!(selected(&m), keep);
    assert_eq!(top(&m, &v), anchor);
    dump(&paint(&v, &m, &theme, now), "list-restored");
    controls::perform(&Act::ViewColumns, &mut m, &mut toolbar, &mut v);
    assert_eq!(v.mode, ViewMode::Column);
    assert_eq!(v.columns.selected_entry().unwrap().path, keep);
    assert_eq!(selected(&m), keep);
    assert_eq!(top(&m, &v), anchor);
    controls::perform(&Act::ViewColumns, &mut m, &mut toolbar, &mut v);
    assert_eq!(v.mode, ViewMode::List);
    assert_eq!(selected(&m), keep);
    assert_eq!(top(&m, &v), anchor);
    std::fs::remove_file(&keep).unwrap();
    m.refresh();
    v.sync_location(&m);
    assert_eq!(
        m.selected_index(),
        None,
        "deleted file must not silently select its neighbour"
    );
    assert_eq!(top(&m, &v), anchor);
}
#[test]
fn bl1263_navigation_and_stable_tab_ids_restore_independent_contexts() {
    let (root, mut m, mut v, mut tb) = fixture();
    paint(&v, &m, &Theme::dark(), Instant::now());
    let a = top(&m, &v);
    let chosen = selected(&m);
    controls::perform(
        &Act::Crumb(root.path().join("b").to_string_lossy().into()),
        &mut m,
        &mut tb,
        &mut v,
    );
    assert_eq!(v.scroll_offset, 0);
    assert_eq!(m.selected_index(), None);
    m.select_index(7);
    v.scroll_offset = 9;
    v.sync_location(&m);
    let b = top(&m, &v);
    let chosen_b = selected(&m);
    controls::perform(&Act::Back, &mut m, &mut tb, &mut v);
    assert_eq!(top(&m, &v), a);
    assert_eq!(selected(&m), chosen);
    controls::perform(&Act::Forward, &mut m, &mut tb, &mut v);
    assert_eq!(top(&m, &v), b);
    assert_eq!(selected(&m), chosen_b);
    controls::perform(&Act::Back, &mut m, &mut tb, &mut v);
    controls::perform(&Act::TabNew, &mut m, &mut tb, &mut v);
    let id = m.active_tab_id();
    assert_eq!(v.scroll_offset, 0);
    m.select_index(35);
    v.scroll_offset = 30;
    v.sync_location(&m);
    let new_top = top(&m, &v);
    let new_selected = selected(&m);
    controls::perform(&Act::Tab(0), &mut m, &mut tb, &mut v);
    assert_eq!(top(&m, &v), a);
    assert_eq!(selected(&m), chosen);
    controls::perform(&Act::TabClose(0), &mut m, &mut tb, &mut v);
    assert_eq!(m.active_tab_id(), id);
    assert_eq!(top(&m, &v), new_top);
    assert_eq!(selected(&m), new_selected);
}
#[test]
fn bl1263_wheel_input_is_bounded_and_keyboard_selection_is_revealed() {
    let (_root, mut m, mut v, mut tb) = fixture();
    paint(&v, &m, &Theme::dark(), Instant::now());
    let keep = selected(&m);
    assert!(!v.scroll_at(-10, 100, 4.0, m.entries().len()));
    assert!(v.scroll_at(300, 100, 4.0, m.entries().len()));
    v.sync_location(&m);
    assert_eq!(v.scroll_offset, 24);
    assert_eq!(selected(&m), keep);
    assert!(v.scroll_at(300, 100, 10000.0, m.entries().len()));
    assert!(v.scroll_offset < 80);
    assert!(!v.scroll_at(300, 100, 10000.0, m.entries().len()));
    v.sync_location(&m);
    v.scroll_offset = 0;
    v.sync_location(&m);
    handle_key(&mut m, &mut v, &mut tb, 107, false, false, false); // End
    let index = m.selected_index().unwrap();
    assert!(index >= v.scroll_offset);
    assert!(index < v.scroll_offset + 12);
    m.set_search("file-0");
    m.select_index(1);
    v.sync_location(&m);
    let keep = selected(&m);
    controls::perform(&Act::Sort(SortKey::Size), &mut m, &mut tb, &mut v);
    assert_eq!(selected(&m), keep);
    assert_eq!(m.entries().len(), 10);
    // A smaller directory must not leave the viewport on one stranded last row.
    for n in 3..80 {
        std::fs::remove_file(_root.path().join("a").join(format!("file-{n:02}.txt"))).unwrap();
    }
    m.refresh();
    v.sync_location(&m);
    assert_eq!(m.entries().len(), 3);
    assert_eq!(v.scroll_offset, 0);
    assert_eq!(selected(&m), keep);
}
#[test]
fn bl1263_actual_row_animation_uses_brief_easing_and_live_reduced_motion() {
    let (_root, mut m, mut v, _) = fixture();
    m.select_index(1);
    v.scroll_offset = 0;
    v.sync_location(&m);
    let plan = sankasi_motion::plan(
        "shell.hover",
        &sankasi_motion::Settings::with_os_reduce(false),
    );
    assert!(
        plan.duration_ms > 0.0 && plan.duration_ms <= 150.0,
        "Files feedback must stay brief"
    );
    for mut theme in [Theme::dark(), Theme::light()] {
        let mut v = ContentView::new();
        let t = Instant::now();
        paint(&v, &m, &theme, t - Duration::from_secs(1));
        v.hovered_index = Some(2);
        let mut previous = None;
        for fraction in [0.0, 0.25, 0.5, 1.0] {
            let now = t + Duration::from_secs_f64(plan.duration_ms * fraction / 1000.0);
            let frame = paint(&v, &m, &theme, now);
            // A contrast matte exposes sub-8-bit washes in the light theme;
            // the exported frame still uses the actual theme background.
            let matte = paint_on(&v, &m, &theme, now, [0; 3]);
            let y = view::LIST_HEADER_H + 2 * view::LIST_ROW_H + 2;
            let probe = ((y + 10) as usize) * 800 + 780;
            let mut reference = Renderer::new(800, 320);
            // BL5290 (newer): the row sits on the frosted card, so the wash lands on the card pixel of an un-hovered frame, not on the bare matte
            let plain = paint_on(&ContentView::new(), &m, &theme, now, [0; 3]);
            reference.clear(sankasi_toolkit::render::u32_to_rgb(plain.pixels()[probe]));
            sankasi_toolkit::controls::draw_hover_row(
                &mut reference,
                &theme,
                8,
                y,
                784,
                view::LIST_ROW_H - 4,
                plan.curve.eval(fraction) as f32,
            );
            assert!(
                crate::px_near(matte.pixels()[probe], reference.pixels()[probe], 2),
                "actual eased hover at {fraction}"
            );
            if let Some(before) = previous {
                assert_ne!(
                    matte.pixels()[probe],
                    before,
                    "sampled animation must advance"
                );
            }
            previous = Some(matte.pixels()[probe]);
            println!(
                "BL1263 motion dark={} ms={} eased={} matte_pixel={} animating={}",
                theme.dark,
                fraction * plan.duration_ms,
                plan.curve.eval(fraction),
                matte.pixels()[probe],
                v.animating(now)
            );
            dump(
                &frame,
                &format!(
                    "hover-{}-{:03}",
                    if theme.dark { "dark" } else { "light" },
                    (fraction * plan.duration_ms).round() as u64
                ),
            );
            assert_eq!(v.animating(now), fraction < 1.0);
        }
        v.hovered_index = Some(3);
        theme.reduce_motion = true;
        let instant = paint(&v, &m, &theme, t + Duration::from_secs(1));
        let mut normal = theme.clone();
        normal.reduce_motion = false;
        let mut endpoint = ContentView::new();
        endpoint.hovered_index = Some(3);
        let reference = paint(&endpoint, &m, &normal, t + Duration::from_secs(1));
        assert!(
            instant.pixels() == reference.pixels(),
            "reduced motion must paint the real full endpoint on its first frame"
        );
        assert!(
            !v.animating(t + Duration::from_secs(1)),
            "reduced mode has no unfinished fade"
        );
        let later = paint(&v, &m, &theme, t + Duration::from_secs(2));
        assert!(instant.pixels() == later.pixels());
        theme.reduce_motion = false;
        let resumed = paint(&v, &m, &theme, t + Duration::from_secs(2));
        assert!(
            resumed.pixels() == later.pixels(),
            "turning motion back on must not replay feedback"
        );
        dump(
            &instant,
            &format!("reduced-{}", if theme.dark { "dark" } else { "light" }),
        );
    }
}

#[test]
fn bl1263_virtual_locations_participate_in_back_forward_and_tab_history() {
    let (root, mut m, mut v, mut tb) = fixture();
    for n in 0..30 {
        let name = format!("file-{n:02}.txt");
        let path = root.path().join("a").join(&name);
        crate::recent::add_starred(&format!("file://{}", path.display()), &name).unwrap();
    }
    paint(&v, &m, &Theme::dark(), Instant::now());
    let a = top(&m, &v);
    let chosen = selected(&m);
    controls::perform(
        &Act::Place("sankasi://starred".into(), "Starred".into()),
        &mut m,
        &mut tb,
        &mut v,
    );
    assert_eq!(m.entries().len(), 30);
    assert_eq!(v.scroll_offset, 0);
    m.select_index(9);
    v.scroll_offset = 6;
    v.sync_location(&m);
    let star = selected(&m);
    let anchor = top(&m, &v);
    controls::perform(&Act::Back, &mut m, &mut tb, &mut v);
    assert_eq!(selected(&m), chosen);
    assert_eq!(top(&m, &v), a);
    controls::perform(&Act::Forward, &mut m, &mut tb, &mut v);
    assert_eq!(selected(&m), star);
    assert_eq!(top(&m, &v), anchor);
    assert!(m.directory_error.is_none());
    controls::perform(&Act::ViewColumns, &mut m, &mut tb, &mut v);
    assert_eq!(v.columns.selected_entry().unwrap().path, star);
    controls::perform(&Act::ViewColumns, &mut m, &mut tb, &mut v);
    controls::perform(&Act::TabNew, &mut m, &mut tb, &mut v);
    controls::perform(&Act::Tab(0), &mut m, &mut tb, &mut v);
    assert_eq!(selected(&m), star);
    assert_eq!(top(&m, &v), anchor);
    assert!(m.directory_error.is_none());
}

#[test]
fn bl1263_select_all_survives_sort_and_folder_return_without_leaking_to_destination() {
    let (root, mut m, mut v, mut tb) = fixture();
    let anchor = top(&m, &v);
    m.select_all();
    v.sync_location(&m);
    assert_eq!(
        top(&m, &v),
        anchor,
        "Select All must not scroll to its bookkeeping index"
    );
    controls::perform(&Act::SortCycle, &mut m, &mut tb, &mut v);
    assert!(m.is_select_all_active());
    controls::perform(
        &Act::Crumb(root.path().join("b").to_string_lossy().into()),
        &mut m,
        &mut tb,
        &mut v,
    );
    assert!(!m.is_select_all_active());
    controls::perform(&Act::Back, &mut m, &mut tb, &mut v);
    assert!(m.is_select_all_active());
    assert!(m.selected_index().is_some());
}
