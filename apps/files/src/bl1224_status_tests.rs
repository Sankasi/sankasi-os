//! A long folder error stays inside the status band (BL1224; the footer's storage indicator it used to keep clear of was removed by BL3948).
use super::*;

#[test]
fn bl1224_long_status_messages_do_not_overpaint_storage_at_any_window_width() {
    // (the name is kept: the rows and the backlog know it)
    layout::set_unified(false);
    layout::reset_sidebar_w();
    let mut model = FileModel::new();
    let sidebar = Sidebar::new();
    let toolbar = Toolbar::new();
    let content = ContentView::new();
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    for width in [600, 760, 960, 1200] {
        for theme in [Theme::dark(), Theme::light()] {
            for scale in [1.0, 1.25, 2.0] {
                let mut font = FontCache::new(13.0);
                let mut baseline = Renderer::new_scaled_f(width, 400, scale);
                baseline.clear(theme.bg);
                model.error_message = None;
                draw_frame(
                    &mut baseline,
                    &theme,
                    &mut font,
                    &mut icons,
                    &model,
                    &sidebar,
                    &toolbar,
                    &content,
                );
                let mut error = Renderer::new_scaled_f(width, 400, scale);
                error.clear(theme.bg);
                model.error_message = Some(format!(
                    "Unable to open {}: permission denied",
                    "Long folder name ".repeat(40)
                ));
                draw_frame(
                    &mut error, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content,
                );
                // BL3948 removed the storage indicator from the Files footer (the sidebar's Storage block shows it): there is no storage display to overpaint any more. What is left of this
                // test's point: a long folder error stays inside the status band, clear of the 16 px right margin, and does draw there.
                let stride = baseline.size_px().0;
                let mut changed_status = 0;
                for y in baseline.px(374)..baseline.px(398) {
                    for x in baseline.px(16)..baseline.px(width as i32) {
                        let i = (y as u32 * stride + x as u32) as usize;
                        if x >= baseline.px(width as i32 - 16) {
                            assert_eq!(error.pixels()[i], baseline.pixels()[i],
                                "width={width} scale={scale}: the folder error reaches into the right margin at {x},{y}");
                        } else {
                            changed_status +=
                                usize::from(error.pixels()[i] != baseline.pixels()[i]);
                        }
                    }
                }
                assert!(
                    changed_status > 20,
                    "the long error must actually render in the status area"
                );
            }
        }
    }
    layout::set_window_w(0);
}
