//! The real list paints every visible column and hides optional metadata in priority order.
use super::*;

#[test]
fn bl1224_live_columns_keep_names_beside_icons_and_paint_every_metadata_cell() {
    let directory = tempfile::tempdir().unwrap();
    let file = std::fs::File::create(directory.path().join("Quarterly-report.txt")).unwrap();
    file.set_len(1_234_567).unwrap();
    let mut model = FileModel::new();
    model.navigate_to(directory.path().to_str().unwrap());
    assert_eq!(model.entries().len(), 1);
    let left = 16;
    for width in [256u32, 400, 760, 1688] {
        for theme in [Theme::dark(), Theme::light()] {
            for scale in [1.0, 1.25, 2.0] {
                controls::clear();
                let content = ContentView::new();
                content.set_sort_key(model::SortKey::Date);
                let mut frame = Renderer::new_scaled_f(width + 32, 120, scale);
                frame.clear(theme.bg);
                content.draw(
                    &mut frame,
                    &theme,
                    &mut FontCache::new(13.0),
                    &mut sankasi_toolkit::icons::IconCache::new(),
                    left,
                    0,
                    width,
                    120,
                    model.entries(),
                    "",
                    directory.path().to_str().unwrap(),
                    None,
                    None,
                );
                let headers: Vec<_> = controls::all()
                    .into_iter()
                    .filter(|hit| matches!(hit.act, controls::Act::Sort(_)))
                    .collect();
                // BL3806: packed-cell layout — use list_columns to determine actual column count
                // and last visible sort key at this width, rather than hardcoded thresholds.
                let (_, size_x, type_x, mod_x, end) = view::list_columns(left, width as i32);
                let has_size = size_x != end;
                let has_type = type_x != end && type_x != size_x;
                let has_date = mod_x != end && mod_x != type_x;
                let expected_cols = 1 + (has_size as usize) + (has_type as usize) + (has_date as usize);
                assert_eq!(headers.len(), expected_cols, "width={width}: expected {expected_cols} columns");
                let expected_last = if has_date { model::SortKey::Date }
                    else if has_type { model::SortKey::Type }
                    else if has_size { model::SortKey::Size }
                    else { model::SortKey::Name };
                assert_eq!(headers.last().unwrap().act, controls::Act::Sort(expected_last),
                    "width={width}: last sort header mismatch");
                assert!(headers[0].x <= left + 60,
                    "{width}: the actual Name header must stay beside the row icon, not start partway across the list");
                let stride = frame.size_px().0;
                let background = sankasi_toolkit::render::rgb_to_u32(theme.bg);
                for hit in &headers {
                    assert!(
                        hit.w >= 24,
                        "{width}: every real sort target retains usable width: {:?} {}",
                        hit.act,
                        hit.w
                    );
                    assert_eq!(
                        controls::at(hit.x + hit.w / 2, hit.y + hit.h / 2),
                        Some(hit.act.clone()),
                        "{width}: each column retains its own real sort action"
                    );
                    // Hit rectangles begin four pixels before their text cell.
                    // Check actual glyph pixels, excluding row dividers and icons.
                    for (top, bottom) in [(hit.y + 8, hit.y + 22), (view::LIST_HEADER_H + 10, view::LIST_HEADER_H + 28)] {
                        let mut ink = 0;
                        for y in frame.px(top)..frame.px(bottom) {
                            for x in frame.px(hit.x + 4)..frame.px(hit.x + hit.w - 4) {
                                ink += usize::from(
                                    frame.pixels()[(y as u32 * stride + x as u32) as usize]
                                        != background,
                                );
                            }
                        }
                        assert!(ink > 4,
                            "{width} scale={scale}: {:?} must paint actual {} glyphs ({ink} pixels)",
                            hit.act, if top == hit.y + 8 { "header" } else { "file metadata" });
                    }
                }
            }
        }
    }
}
