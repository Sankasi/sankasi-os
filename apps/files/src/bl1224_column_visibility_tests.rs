//! Real directory rows expose readable metadata in BL1362 priority order.
use super::*;

#[test]
fn bl1224_real_directory_keeps_names_by_icons_and_visible_metadata_clickable() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("invoice.txt"), b"real file content").unwrap();
    let mut model = FileModel::new();
    model.navigate_to(directory.path().to_str().unwrap());
    assert_eq!(model.entries().len(), 1);
    // BL1712: Name keeps its content's room ("invoice.txt", at most 360 px) before optional cells are admitted
    let need = view::name_need(FontCache::new(13.0).measure("invoice.txt").ceil() as i32);
    for width in [320, 400, 600, 1000, 1688] {
        for theme in [Theme::dark(), Theme::light()] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let mut content = ContentView::new();
                // BL4248 (the columns appear left to right from minimums 90 / 140 / 170 after the Name cell): the LAST visible optional column is the one whose header is clicked
                let (_, size_x, type_x, mod_x, end) = view::list_columns(0, width as i32);
                let optional_key = if mod_x < end { model::SortKey::Date } else if type_x < end { model::SortKey::Type } else if size_x < end { model::SortKey::Size } else { continue };
                content.set_sort_key(optional_key);
                let mut frame = Renderer::new_scaled_f(width, 160, scale);
                frame.clear(theme.bg);
                controls::clear();
                content.draw(
                    &mut frame,
                    &theme,
                    &mut FontCache::new(13.0),
                    &mut sankasi_toolkit::icons::IconCache::new(),
                    0,
                    0,
                    width,
                    160,
                    model.entries(),
                    "",
                    directory.path().to_str().unwrap(),
                    None,
                    None,
                );
                let hits = controls::all();
                let name = hits
                    .iter()
                    .find(|h| h.act == controls::Act::Sort(model::SortKey::Name))
                    .unwrap();
                // BL1362: check the last visible metadata column, never a hidden target.
                assert_eq!(hits.iter().filter(|h| matches!(h.act, controls::Act::Sort(_))).count(),
                    view::expected_cell_count(width as i32, need));
                let date = hits
                    .iter()
                    .find(|h| h.act == controls::Act::Sort(optional_key))
                    .unwrap();
                assert!(
                    (40..=48).contains(&name.x),
                    "width={width}: the name must start beside the 24 px file icon, got {}",
                    name.x
                );
                assert!(
                    date.w >= 48,
                    "width={width}: Modified needs a usable column, got {}",
                    date.w
                );
                let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
                let ink = |left: i32, right: i32, top: i32, bottom: i32| {
                    (frame.px(top)..frame.px(bottom))
                        .flat_map(|y| (frame.px(left)..frame.px(right)).map(move |x| (x, y)))
                        .filter(|&(x, y)| {
                            frame.pixels()[(y as u32 * frame.size_px().0 + x as u32) as usize] != bg
                        })
                        .count()
                };
                let header_text_y = date.y + 8;
                let row_text_y = view::LIST_HEADER_H + 10;
                assert!(ink(date.x + 4, date.x + date.w - 8, header_text_y, header_text_y + 14) > 5,
                    "width={width}, scale={scale}: Modified header and active arrow must be visible");
                assert!(
                    ink(date.x + 4, date.x + date.w - 8, row_text_y, row_text_y + 20) > 10,
                    "width={width}, scale={scale}: the real file modification date must render"
                );
                assert!(
                    ink(name.x + 4, name.x + name.w - 8, row_text_y, row_text_y + 20) > 10,
                    "width={width}, scale={scale}: the actual filename must render beside its icon"
                );
                let action = controls::at(date.x + date.w / 2, date.y + date.h / 2).unwrap();
                assert_eq!(action, controls::Act::Sort(optional_key));
                model.set_sort_key(model::SortKey::Name);
                controls::perform(&action, &mut model, &mut Toolbar::new(), &mut content);
                assert_eq!(
                    model.sort_key(),
                    optional_key,
                    "the visible Modified target must actually sort the directory"
                );
            }
        }
    }
}
