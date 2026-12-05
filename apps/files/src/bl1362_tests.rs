//! BL1362: actual list cells must prioritize a readable filename over optional metadata.
use super::*;

#[test]
fn bl1362_readable_names_and_priority_metadata_at_window_widths() {
    let directory = tempfile::tempdir().unwrap();
    let filename = "Quarterly budget report.txt";
    std::fs::write(directory.path().join(filename), b"actual file metadata").unwrap();
    let mut model = FileModel::new();
    model.navigate_to(directory.path().to_str().unwrap());
    for window in [960, 1280, 1920] {
        layout::set_window_w(window);
        for sidebar_override in [None, Some(320)] {
            layout::reset_sidebar_w();
            if let Some(width) = sidebar_override {
                layout::set_sidebar_w(width);
            }
            let sidebar = layout::sidebar_w() as i32 + 12;
            for preview in [false, true] {
                let inspector = if preview {
                    layout::inspector_w() as i32
                } else {
                    0
                };
                let width = window as i32 - sidebar - inspector - 12;
                let (name, size, kind, modified, end) = view::list_columns(sidebar, width);
                assert_eq!(name, sidebar + 48, "Name must follow its icon");
                // BL3806: packed-cell layout — Name cell width comes from list_columns output.
                // Verify it is close to name_cell_w for this content width (±8 px tolerance
                // for rounding differences between the test's width and list_columns' internal value).
                let actual_name_w = size - name;
                let expected_name_w = view::name_cell_w(width);
                assert!(
                    (actual_name_w - expected_name_w).abs() <= 8,
                    "{window}, preview={preview}: Name cell {actual_name_w} must be within 8px of name_cell_w({width})={expected_name_w}"
                );
                // Metadata columns are packed: Size=90, Type=140, Modified=170 when present.
                // BL4248 (design, low-screens-5of5.md section 1, newer than the fixed 90 / 140 / 170): each shown cell keeps at least its minimum, the remainder is shared in proportion
                view::assert_bl4248_shares(size, kind, modified, end, &format!("{window}, preview={preview}"));
                assert!(kind == end || kind - size >= 90, "Size keeps at least its minimum when present");
                assert!(modified == end || modified - kind >= 140, "Type keeps at least its minimum when present");
                assert!(modified == end || end - modified >= 170, "Modified keeps at least its minimum when present");
                // BL4219: the trailing inset is space(2) = 8 px (it was 16)
                assert_eq!(end, window as i32 - inspector - 20);
                for theme in [Theme::dark(), Theme::light()] {
                    for scale in [1.0, 1.25, 2.0] {
                        let font = FontCache::new(13.0);
                        // BL3806: packed-cell layout — Name cell width comes from list_columns,
                        // not a fixed value. fit_cell_text may truncate at narrow widths.
                        let name_cell_width = size - name - 16;
                        let fitted = view::fit_cell_text(&font, filename, name_cell_width);
                        assert!(!fitted.is_empty(), "Name cell must show some text at width {window}");
                        let mut frame = Renderer::new_scaled_f(window, 180, scale);
                        frame.clear(theme.bg);
                        controls::clear();
                        ContentView::new().draw(
                            &mut frame,
                            &theme,
                            &mut FontCache::new(13.0),
                            &mut sankasi_toolkit::icons::IconCache::new(),
                            sidebar,
                            0,
                            width as u32,
                            180,
                            model.entries(),
                            "",
                            directory.path().to_str().unwrap(),
                            None,
                            None,
                        );
                        let hits: Vec<_> = controls::all()
                            .into_iter()
                            .filter(|h| matches!(h.act, controls::Act::Sort(_)))
                            .collect();
                        for (key, left, right) in [
                            (model::SortKey::Name, name, size),
                            (model::SortKey::Size, size, kind),
                            (model::SortKey::Type, kind, modified),
                            (model::SortKey::Date, modified, end),
                        ] {
                            let hit = hits.iter().find(|h| h.act == controls::Act::Sort(key));
                            assert_eq!(
                                hit.is_some(),
                                right > left,
                                "{window} preview={preview}: {key:?} visibility"
                            );
                            if let Some(hit) = hit {
                                // BL1712: the Name cell is at most NAME_CAP (360) px wide
                                let cell_w = if key == model::SortKey::Name { (right - left).min(view::name_cell_w(width as i32)) } else { right - left }; // BL3947: 40 % of the list too
                                assert_eq!((hit.x + 4, hit.w), (left, cell_w));
                                assert_eq!(
                                    controls::at(hit.x + hit.w / 2, hit.y + hit.h / 2),
                                    Some(hit.act.clone())
                                );
                                let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
                                for (top, bottom) in [
                                    (hit.y + 6, hit.y + hit.h - 2),
                                    (
                                        view::LIST_HEADER_H + 4,
                                        view::LIST_HEADER_H + view::LIST_ROW_H - 2,
                                    ),
                                ] {
                                    let ink = (frame.px(top)..frame.px(bottom))
                                        .flat_map(|y| {
                                            (frame.px(left)..frame.px(right - 16))
                                                .map(move |x| (x, y))
                                        })
                                        .filter(|&(x, y)| {
                                            frame.pixels()
                                                [(y as u32 * frame.size_px().0 + x as u32) as usize]
                                                != bg
                                        })
                                        .count();
                                    assert!(
                                        ink > 5,
                                        "{key:?}: header and real row text must render"
                                    );
                                }
                            }
                        }
                        for pair in hits.windows(2) {
                            assert!(pair[0].x + pair[0].w <= pair[1].x);
                        }
                    }
                }
            }
        }
    }
    layout::set_window_w(0);
    layout::reset_sidebar_w();
}

#[test]
fn bl1362_metadata_hides_modified_then_type_without_compressing_cells() {
    // Exact thresholds, including narrow preview panes and below supported window sizes.
    for width in 0..2000 {
        let (name, size, kind, modified, end) = view::list_columns(0, width);
        // BL3728 / BL4016: the packed columns: the room after the Name cell (40 % of the list, at most 400) and the 8 px gap decides each cell: Size 90, Type 230, Modified 400
        let available = end - (name + view::name_cell_w(width) + view::NAME_META_GAP);
        assert_eq!(name, 48.min(width / 3));
        assert_eq!(size < end, available >= 90, "Size at {width}");
        assert_eq!(kind < end, available >= 230, "Type at {width}");
        assert_eq!(end, (width - 8).max(name), "BL4219: the trailing inset is 8 px (never left of the Name start)");
        assert_eq!(modified < end, available >= 400, "Modified at {width}");
        if available >= 230 && available < 400 { assert_eq!(modified - kind, end - kind); }
        assert!(
            0 <= name
                && name <= size
                && size <= kind
                && kind <= modified
                && modified <= end
                && end <= width
        );
        if available < 90 {
            assert_eq!(size, end, "tiny panes keep Name instead of squeezing Size");
        }
    }
}
