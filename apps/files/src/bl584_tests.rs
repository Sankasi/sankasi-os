use super::*;
fn pixel(image: &Renderer, x: i32, y: i32) -> u32 {
    image.pixels()[(image.px(y) as u32 * image.size_px().0 + image.px(x) as u32) as usize]
}
#[test]
fn bl584_actual_files_window_and_sidebar_keep_their_roles_and_glass_tint() {
    layout::reset_sidebar_w();
    for mut theme in [
        Theme::dark(),
        Theme::light(),
        Theme::named("obsidian-black"),
        Theme::named("sankasi-silver"),
    ] {
        theme.x.insert("window".into(), [41, 61, 81]);
        theme.x.insert("sidebar".into(), [24, 44, 64]);
        for scale in [1.0, 1.25, 2.0] {
            let mut image = Renderer::new_scaled_f(1200, 800, scale);
            draw_frame(
                &mut image,
                &theme,
                &mut FontCache::new(13.0),
                &mut sankasi_toolkit::icons::IconCache::new(),
                &FileModel::new(),
                &Sidebar::new(),
                &Toolbar::new(),
                &ContentView::new(),
            );
            assert_eq!(
                pixel(&image, 1100, 771),
                sankasi_toolkit::render::rgb_to_u32([41, 61, 81]),
                "window role must not fall back to desktop at {scale}"
            );
            assert_eq!(
                pixel(&image, 2, 770),
                sankasi_toolkit::render::rgb_to_u32([24, 44, 64]),
                "sidebar tint must settle to sidebar role at {scale}"
            );
            assert_ne!(
                pixel(&image, 2, 28),
                pixel(&image, 2, 770),
                "preserve the real sidebar gradient"
            );
        }
    }
}

#[test]
fn bl584_actual_column_browser_uses_the_selected_role() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("a.txt"), "role fixture").unwrap();
    let mut browser = columns::ColumnBrowser::new();
    browser.reset(directory.path(), false, None);
    browser.cols[0].selected = Some(0);
    let mut theme = Theme::dark();
    theme.x.insert("selected".into(), [37, 61, 97]);
    for scale in [1.0, 1.25, 2.0] {
        let mut image = Renderer::new_scaled_f(300, 80, scale);
        image.clear(theme.panel);
        browser.draw(
            &mut image,
            &theme,
            &mut FontCache::new(13.0),
            &mut sankasi_toolkit::icons::IconCache::new(),
            0,
            0,
            300,
            80,
        );
        assert_eq!(
            pixel(&image, 180, 15),
            sankasi_toolkit::render::rgb_to_u32([37, 61, 97]),
            "column selection must be opaque selected role at {scale}"
        );
    }
}
