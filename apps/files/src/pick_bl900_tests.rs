use super::*;

#[test]
fn bl900_actual_picker_sheet_has_glass_background_and_opaque_selection_ink() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("example.txt"), "picker fixture").unwrap();
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let mut model = FileModel::new();
            model.navigate_to(&directory.path().to_string_lossy());
            model.select_index(0);
            let sidebar = Sidebar::new();
            let toolbar = Toolbar::new();
            let content = ContentView::new();
            let st = PickState::new(Request {
                mode: "open".into(),
                parent_window: "wayland:live-capability".into(),
                modal: true,
                ..Default::default()
            });
            let mut font = FontCache::new(13.0);
            let mut icons = sankasi_toolkit::icons::IconCache::new();
            let mut frame = Renderer::new_scaled_f(880, 600, scale);
            render_picker(
                &mut frame, &theme, &mut font, &mut icons, &st, &model, &sidebar, &toolbar,
                &content, true,
            );
            let pixel = frame.pixels()
                [(frame.px(430) as u32 * frame.size_px().0 + frame.px(820) as u32) as usize];
            assert!(
                (203..=205).contains(&(pixel >> 24)),
                "empty picker content must retain its glass coverage at scale={scale}: {pixel:08x}"
            );
            let selected =
                sankasi_toolkit::render::rgb_to_u32(theme.token("selected").unwrap()) | 0xff00_0000;
            assert!(
                frame.pixels().iter().filter(|&&p| p == selected).count() > 20,
                "the actual selected file row remains opaque"
            );
            let foreground = sankasi_toolkit::render::rgb_to_u32(theme.fg) | 0xff00_0000;
            assert!(
                frame.pixels().contains(&foreground),
                "picker glyph ink remains opaque"
            );
            for &p in frame.pixels() {
                let alpha = p >> 24;
                assert!(
                    ((p >> 16) & 255) <= alpha && ((p >> 8) & 255) <= alpha && (p & 255) <= alpha,
                    "ARGB must remain premultiplied: {p:08x}"
                );
            }
            render_picker(
                &mut frame, &theme, &mut font, &mut icons, &st, &model, &sidebar, &toolbar,
                &content, false,
            );
            let mut expected = Renderer::new_scaled_f(880, 600, scale);
            let mut body = Renderer::new_scaled_f(880, 600 - BAR_H, scale);
            crate::draw_frame(
                &mut body, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content,
            );
            expected.pixels_mut()[..body.pixels().len()].copy_from_slice(body.pixels());
            let bar = bar_layout(880, 600, false, false);
            draw_bar(&mut expected, &theme, &mut font, &st, &bar, 880);
            assert_eq!(
                frame.pixels(),
                expected.pixels(),
                "unparented/reduced-transparency fallback must keep the normal Files frame exactly"
            );
        }
    }
}
