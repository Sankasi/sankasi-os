//! BL1034: a real zero-match folder search renders its term and a magnifying glass.
use super::*;

#[test]
fn bl1034_no_results_paints_query_and_magnifying_glass_in_all_views() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("report.txt"), "fixture").unwrap();
    let mut model = model::FileModel::new();
    model.navigate_to(folder.path().to_str().unwrap());
    assert_eq!(model.entries().len(), 1);
    for query in ["holiday snaps", "été 2026"] {
        model.set_search(query);
        assert!(
            model.entries().is_empty(),
            "fixture search must have no matches"
        );
        for theme in [Theme::dark(), Theme::light()] {
            for mode in [
                view::ViewMode::List,
                view::ViewMode::Grid,
                view::ViewMode::Column,
            ] {
                for scale in [1.0, 1.25, 2.0] {
                    let mut frame = Renderer::new_scaled_f(460, 360, scale);
                    frame.clear(theme.bg);
                    let mut font = FontCache::new(13.0);
                    let mut content = view::ContentView::new();
                    content.mode = mode;
                    controls::clear();
                    let (x, y, width, height) = (30, 20, 400, 300);
                    content.draw(
                        &mut frame,
                        &theme,
                        &mut font,
                        &mut sankasi_toolkit::icons::IconCache::new(),
                        x,
                        y,
                        width,
                        height,
                        model.entries(),
                        model.search_query_text(),
                        model.current_path_str(),
                        None,
                        None,
                    );
                    if query == "holiday snaps" && mode == view::ViewMode::List && scale == 1.0 {
                        let (fw, fh) = frame.size_px();
                        let image = image::RgbImage::from_fn(fw, fh, |px, py| {
                            image::Rgb(sankasi_toolkit::render::u32_to_rgb(
                                frame.pixels()[(py * fw + px) as usize],
                            ))
                        });
                        image
                            .save(
                                std::env::temp_dir()
                                    .join(format!("sankasi-bl1034-dark-{}.png", theme.dark)),
                            )
                            .unwrap();
                    }
                    let (cx, cy) = (230, 170);
                    // Compare the complete required sentence's glyphs, not a state helper or source string.
                    let title = format!("No results for '{query}'");
                    let mut expected = Renderer::new_scaled_f(460, 360, scale);
                    expected.clear(theme.bg);
                    let tx = cx - (font.measure(&title) / 2.0) as i32;
                    let baseline = cy + 10 + font.ascent().round() as i32;
                    sankasi_toolkit::text::draw_text_baseline(
                        &mut expected,
                        &mut font,
                        tx,
                        baseline,
                        &title,
                        theme.fg,
                    );
                    let (fw, _) = frame.size_px();
                    let mut ink = 0;
                    for py in ((cy + 9) as f32 * scale) as u32..((cy + 30) as f32 * scale) as u32 {
                        for px in
                            (x as f32 * scale) as u32..((x + width as i32) as f32 * scale) as u32
                        {
                            let offset = (py * fw + px) as usize;
                            assert_eq!(
                                frame.pixels()[offset],
                                expected.pixels()[offset],
                                "{query}, {mode:?}, scale={scale}: title pixel {px},{py}"
                            );
                            ink += usize::from(
                                expected.pixels()[offset]
                                    != sankasi_toolkit::render::rgb_to_u32(theme.bg),
                            );
                        }
                    }
                    assert!(ink > 30, "required copy must paint visible glyphs");
                    let sample = |lx: i32, ly: i32| {
                        let px = ((lx as f32 + 0.5) * scale) as u32;
                        let py = ((ly as f32 + 0.5) * scale) as u32;
                        frame.pixels()[(py * fw + px) as usize]
                    };
                    // BL4236: the shipped draw paints the magnifier with the crate
                    // protocol's ICON_COLOUR_TOKEN (text_muted, BL2821), not "mut".
                    let muted = sankasi_toolkit::render::rgb_to_u32(
                        theme.token(sankasi_files_empty_folder::ICON_COLOUR_TOKEN)
                            .unwrap_or(theme.mut_),
                    );
                    assert_eq!(
                        sample(cx - 4, cy - 30),
                        sankasi_toolkit::render::rgb_to_u32(theme.bg),
                        "magnifier has a hollow lens"
                    );
                    for (dx, dy) in [(-4, -44), (-18, -30), (10, -30), (-4, -16), (18, -8)] {
                        assert_eq!(
                            sample(cx + dx, cy + dy),
                            muted,
                            "{query}: lens ring and diagonal handle at {dx},{dy}"
                        );
                    }
                    assert_eq!(controls::at(cx, cy + 76), Some(controls::Act::ClearSearch));
                }
            }
        }
        model.set_search("");
        assert_eq!(
            model.entries().len(),
            1,
            "clearing search restores the real file"
        );
    }
}
