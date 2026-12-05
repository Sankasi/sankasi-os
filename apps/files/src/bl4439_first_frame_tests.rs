//! BL4439 (the test machine, design apps review 05:03, 04-sankasi-files.png: "blank capture, 1/5"): opening Files reaches its interface at once. Its
//! very first frame, drawn while the folder is still being listed in the background, already shows the toolbar, the sidebar and either the
//! rows or the "Loading" state; and the main loop paints that frame on its first pass without waiting for an event.
use super::*;

#[test]
fn bl4439_the_first_frame_while_the_folder_still_lists_is_the_files_interface() {
    let dir = std::env::temp_dir().join(format!("sk-bl4439-{}", std::process::id()));
    for i in 0..400 {
        std::fs::create_dir_all(dir.join(format!("folder-{i:03}"))).unwrap();
    }
    let theme = Theme::dark();
    let (w, h) = (960u32, 484u32);
    layout::reset_sidebar_w();
    let mut model = FileModel::new();
    // as at launch: the listing runs in the background and the first frame is drawn before it is done
    model.set_async_listing(true);
    model.navigate_to(dir.to_str().unwrap());
    let mut img = Renderer::new(w, h);
    draw_frame(&mut img, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), &model, &Sidebar::new(), &Toolbar::new(), &ContentView::new());
    let px = img.pixels();
    // the frame is not one flat surface: the toolbar row, the sidebar and the content each carry ink
    let distinct = |x0: u32, y0: u32, x1: u32, y1: u32| {
        let mut s = std::collections::HashSet::new();
        for y in y0..y1 {
            for x in x0..x1 {
                s.insert(px[(y * w + x) as usize]);
            }
        }
        s.len()
    };
    let sb = layout::sidebar_w() as u32;
    assert!(distinct(sb, 0, w, (layout::sidebar_top() + layout::toolbar_h()) as u32) > 8, "the toolbar (path, search, view controls) is drawn in the first frame");
    assert!(distinct(0, 60, sb, h - 40) > 8, "the sidebar is drawn in the first frame");
    assert!(distinct(sb, 60, w, h) > 4, "the content shows rows or the Loading state in the first frame");
    assert!(model.is_loading() || !model.entries().is_empty(), "the folder is either listed or explicitly loading");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bl4439_the_main_loop_paints_its_first_pass_without_waiting_for_an_event() {
    let src = include_str!("main.rs");
    assert!(src.contains("let mut first_frame = true;"), "the loop knows its first pass");
    assert!(src.contains("let mut needs_redraw = std::mem::take(&mut first_frame) ||"), "the first pass always paints");
    assert!(src.contains("if transfer_changed || network_changed || first_frame { window.wait_events_or_fds(&a11y_fds, 0) }"),
        "the first wait does not block: the frame goes out before any input");
}
