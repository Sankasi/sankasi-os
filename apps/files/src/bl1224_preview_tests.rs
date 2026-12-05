//! Responsive preview sizing must keep the directory usable after a resize.
use super::*;

#[test]
fn bl1224_preview_yields_to_directory_when_narrow_and_returns_after_resize() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("quarterly-report.txt"), "Revenue report\n").unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    model.select_index(0);
    let sidebar = Sidebar::new();
    let toolbar = Toolbar::new();
    let mut content = ContentView::new();
    content.columns.reset(dir.path(), false, Some("quarterly-report.txt"));
    assert_eq!(content.columns.selected_entry().unwrap().name, "quarterly-report.txt");
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    layout::set_unified(false);
    for sidebar_width in [200, 320] {
        layout::set_sidebar_w(sidebar_width);
        for mode in [view::ViewMode::List, view::ViewMode::Grid, view::ViewMode::Column] {
            content.mode = mode;
            for theme in [Theme::dark(), Theme::light()] {
                for scale in [1.0, 1.25, 2.0] {
                    // Cross the exact fit boundary in both directions, then restore a wide window.
                    for width in [960, 600, sidebar_width as u32 + 523, sidebar_width as u32 + 524, 1280] {
                        let mut font = FontCache::new(13.0);
                        model.preview_open = false;
                        let mut closed = Renderer::new_scaled_f(width, 400, scale);
                        draw_frame(&mut closed, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);
                        model.preview_open = true;
                        let mut requested = Renderer::new_scaled_f(width, 400, scale);
                        draw_frame(&mut requested, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);
                        let should_show = width >= sidebar_width as u32 + 524;
                        let close = controls::all().into_iter().find(|h| h.act == controls::Act::PreviewClose);
                        assert_eq!(close.is_some(), should_show,
                            "width={width}, sidebar={sidebar_width}, mode={mode:?}: preview must leave 240 px of padded directory content");
                        if let Some(close) = close {
                            assert!(close.x >= width as i32 - layout::inspector_w() as i32);
                            assert_eq!(controls::at(close.x + close.w / 2, close.y + close.h / 2), Some(controls::Act::PreviewClose));
                            assert!(closed.pixels() != requested.pixels(), "visible preview must actually render");
                        } else {
                            // statvfs and mounted-volume status can change between frames.
                            // Compare every directory pixel, excluding the live status bar.
                            let stride = closed.size_px().0 as usize;
                            let start = closed.px(layout::top_h()) as usize * stride;
                            let end = closed.px(400 - 28) as usize * stride;
                            let difference = closed.pixels()[start..end].iter()
                                .zip(&requested.pixels()[start..end]).position(|(a, b)| a != b);
                            assert!(difference.is_none(), "hidden preview must leave all directory pixels unchanged: width={width}, sidebar={sidebar_width}, mode={mode:?}, scale={scale}, first pixel={difference:?}");
                        }
                        assert!(model.preview_open, "resizing must preserve the person's preview preference");
                    }
                }
            }
        }
    }
    layout::reset_sidebar_w();
    layout::set_window_w(0);
}

#[test]
fn bl1224_hidden_preview_does_not_intercept_directory_clicks() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("report.txt"), "report\n").unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    model.preview_open = true;
    let mut sidebar = Sidebar::new();
    let mut toolbar = Toolbar::new();
    let mut content = ContentView::new();
    layout::set_unified(false);
    // this test is about the preview's 200 px-sidebar fit rule; BL1712's icon strip would change the fit, so pin 200
    layout::set_sidebar_w(200);
    for width in [600, 960, 600] {
        // BL1263 keeps the selection when the same folder is reopened, so every pass starts from a fresh model.
        model = FileModel::new();
        model.navigate_to(dir.path().to_str().unwrap());
        model.preview_open = true;
        let mut buf = Renderer::new(width, 400);
        draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(),
                   &model, &sidebar, &toolbar, &content);
        let row_y = content_top(&model) + view::LIST_HEADER_H + view::LIST_ROW_H / 2;
        let changed = dispatch_click(&mut model, &mut sidebar, &mut toolbar, &mut content,
                                     width as i32 - 48, row_y, (width, 400), false);
        assert_eq!(changed, width == 600, "only a visible preview may intercept the right side of a directory row");
        assert_eq!(model.selected_index(), if width == 600 { Some(0) } else { None });
    }
    layout::set_window_w(0);
}
