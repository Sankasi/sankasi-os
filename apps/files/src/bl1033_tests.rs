//! BL1033: real empty-directory navigation and independently checked illustration/copy pixels.
use super::*;
use sankasi_toolkit::render::{rgb_to_u32, Renderer};

#[test]
fn bl1033_empty_directory_paints_centered_folder_and_required_copy() {
    let dir = tempfile::tempdir().unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    assert_eq!(model.current_path_str(), dir.path().to_str().unwrap());
    assert!(model.entries().is_empty());
    assert!(model.error_message.is_none());

    for (theme_name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        for mode in [
            view::ViewMode::List,
            view::ViewMode::Grid,
            view::ViewMode::Column,
        ] {
            for scale in [1.0, 1.25, 2.0] {
                let (x, y, width, height) = (36, 24, 400, 300);
                let (cx, cy) = (x + width / 2, y + height / 2);
                let mut frame = Renderer::new_scaled_f(480, 360, scale);
                frame.clear(theme.bg);
                let mut font = FontCache::new(13.0);
                let mut content = ContentView::new();
                content.mode = mode;
                controls::clear();
                content.draw(
                    &mut frame,
                    &theme,
                    &mut font,
                    &mut sankasi_toolkit::icons::IconCache::new(),
                    x,
                    y,
                    width as u32,
                    height as u32,
                    model.entries(),
                    model.search_query_text(),
                    model.current_path_str(),
                    None,
                    model.error_message.as_deref(),
                );

                // This region ends above both text rows and the action: text alone
                // cannot satisfy the illustration assertion.
                let stride = frame.size_px().0 as usize;
                let bg = rgb_to_u32(theme.bg);
                let mut ink = Vec::new();
                for py in frame.px(cy - 50)..frame.px(cy - 2) {
                    for px in frame.px(cx - 24)..frame.px(cx + 24) {
                        if frame.pixels()[py as usize * stride + px as usize] != bg {
                            ink.push((px, py));
                        }
                    }
                }
                assert!(
                    ink.len() > (200.0 * scale * scale) as usize,
                    "{theme_name} {mode:?} {scale}x: missing folder illustration"
                );
                let left = ink.iter().map(|p| p.0).min().unwrap();
                let right = ink.iter().map(|p| p.0).max().unwrap() + 1;
                assert!(
                    ((left + right) / 2 - frame.px(cx)).abs() <= 1,
                    "illustration must be centered within the offset content pane"
                );

                // Rasterize the required words independently and compare the entire
                // title row, including its centering and clear background.
                let mut expected = Renderer::new_scaled_f(480, 360, scale);
                expected.clear(theme.bg);
                let title = "No items"; // BL4252 (low-screens-5of5.md section 2)
                let tx = cx - (font.measure(title) / 2.0) as i32;
                let baseline = cy + 10 + font.ascent().round() as i32;
                sankasi_toolkit::text::draw_text_baseline(
                    &mut expected,
                    &mut font,
                    tx,
                    baseline,
                    title,
                    theme.fg,
                );
                let mut title_ink = 0;
                for py in frame.px(cy + 10)..frame.px(cy + 30) {
                    for px in frame.px(x)..frame.px(x + width) {
                        let i = py as usize * stride + px as usize;
                        assert_eq!(frame.pixels()[i], expected.pixels()[i],
                            "{theme_name} {mode:?} {scale}x: paint the exact centered empty-folder title");
                        title_ink += usize::from(expected.pixels()[i] != bg);
                    }
                }
                assert!(
                    title_ink > 40,
                    "the title comparison must contain actual glyph ink"
                );
                assert_eq!(controls::at(cx, cy + 76), Some(controls::Act::NewFolder));
                if mode == view::ViewMode::List && (scale == 1.0 || scale == 2.0) {
                    if let Ok(dir) = std::env::var("SANKASI_REVIEW_PNG_DIR") {
                        std::fs::create_dir_all(&dir).unwrap();
                        let path = std::path::Path::new(&dir)
                            .join(format!("bl1033-{theme_name}-{scale}x.png"));
                        let file = std::fs::File::create(&path).unwrap();
                        let (w, h) = frame.size_px();
                        let mut encoder = png::Encoder::new(file, w, h);
                        encoder.set_color(png::ColorType::Rgb);
                        encoder.set_depth(png::BitDepth::Eight);
                        let mut writer = encoder.write_header().unwrap();
                        let rgb: Vec<u8> = frame
                            .pixels()
                            .iter()
                            .flat_map(|p| {
                                [
                                    ((p >> 16) & 255) as u8,
                                    ((p >> 8) & 255) as u8,
                                    (p & 255) as u8,
                                ]
                            })
                            .collect();
                        writer.write_image_data(&rgb).unwrap();
                        println!("BL1033 render: {}", path.display());
                    }
                }
            }
        }
    }
}
