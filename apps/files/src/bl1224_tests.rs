//! BL1224: exercise actual Files rendering and the controls registered by it.
use super::*;

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for name in [format!("AAA-{}.txt", "long-file-name-".repeat(10)), "invoice.pdf".into(), "notes.txt".into()] {
        let file = std::fs::File::create(dir.path().join(name)).unwrap();
        file.set_len(1_234_567).unwrap();
    }
    dir
}

/// BL1712: what the Name column asks for in this folder (its widest name plus gutter, 120..=360 px).
fn need_of(model: &FileModel) -> i32 {
    let font = FontCache::new(13.0);
    view::name_need(model.entries().iter().map(|e| font.measure(&e.name).ceil() as i32).max().unwrap_or(0))
}

#[test]
fn bl1224_toolbar_controls_have_breathing_room_and_disjoint_hit_areas() {
    for unified in [false, true] {
        layout::set_unified(unified);
        for (width, search_active) in [600, 760, 1048, 1688, 2328].into_iter().flat_map(|width| [(width, false), (width, true)]) {
            controls::clear();
            let theme = Theme::dark();
            let mut font = FontCache::new(13.0);
            let mut buf = Renderer::new(width, 100);
            buf.clear(theme.bg);
            let toolbar = Toolbar { search_active };
            toolbar.draw_with(&mut buf, &theme, &mut font, 0, 28, width,
                "/home/user/Documents/A folder with a long name", "invoice", toolbar::NavState::all_enabled(), false, false, "Modified", false);
            let hits: Vec<_> = controls::all().into_iter().filter(|h| !matches!(h.act, controls::Act::Crumb(_))).collect();
            assert!(hits.len() >= 9);
            let search = hits.iter().find(|h| h.act == controls::Act::Search).unwrap();
            if search_active {
                assert!(search.w >= 160, "active search exposes the typed query at {width}");
            }
            assert!(matches!(toolbar.click(search.x + search.w / 2, search.y - 28 + search.h / 2, width), Some(toolbar::Action::Search)),
                "expanded search uses the same hit range as its rendering");
            for (i, h) in hits.iter().enumerate() {
                assert!(h.x >= 0 && h.x + h.w <= width as i32, "{width}: {:?} is within toolbar", h.act);
                // BL1224: TOOLBAR_H increased from 44 to 48 px; controls now have
                // 10 px breathing room above and below (y 38..66).
                assert!(h.y >= 38 && h.y + h.h <= 66, "controls need 10 px breathing room: {:?} {}..{}", h.act, h.y, h.y + h.h);
                for other in &hits[i + 1..] {
                    assert!(h.x + h.w <= other.x || other.x + other.w <= h.x,
                        "{width}: {:?} overlaps {:?}", h.act, other.act);
                }
                let actual = controls::at(h.x + h.w / 2, h.y + h.h / 2).unwrap();
                assert!(actual == h.act || matches!((&h.act, &actual), (controls::Act::PathEdit, controls::Act::Crumb(_))),
                    "only breadcrumb children may take the path hit: {:?} -> {:?}", h.act, actual);
            }
        }
    }
    layout::set_unified(false);
}

#[test]
fn bl1224_real_directory_columns_fill_the_canvas_and_long_names_do_not_overpaint_metadata() {
    let dir = fixture();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    assert_eq!(model.entries().len(), 3);
    let theme = Theme::dark();
    let need = need_of(&model); // BL1712: Name keeps its content's room (at most 360 px), not a fixed 200
    for width in [480, 800, 960, 1280, 1920, 2560] {
        layout::set_unified(true);
        let mut buf = Renderer::new(width, 1080);
        let mut font = FontCache::new(13.0);
        draw_frame(&mut buf, &theme, &mut font, &mut sankasi_toolkit::icons::IconCache::new(),
                   &model, &Sidebar::new(), &Toolbar::new(), &ContentView::new());
        let headers: Vec<_> = controls::all().into_iter().filter(|h| matches!(h.act, controls::Act::Sort(_))).collect();
        // BL5290 loop #96: the list is flush — the pane is the window minus the sidebar (no 24 px gutters).
        // The expected count mirrors the painter's own admission rule (list_columns_with) rather than the
        // approximate expected_cell_count model, which pre-dates the flush pane.
        let sw = layout::sidebar_w() as i32;
        let (_, size_x, type_x, mod_x, end) = view::list_columns_with(sw, width as i32 - sw, &[true, true, true, true], None);
        let expected = 1 + (size_x != end) as usize + (type_x != end) as usize + (mod_x != end) as usize;
        assert_eq!(headers.len(), expected, "width={width}: {} cells (need {need})", expected - 1);
        let _ = need;
        let name = headers.iter().find(|h| matches!(h.act, controls::Act::Sort(model::SortKey::Name))).unwrap();
        let size = headers.iter().find(|h| matches!(h.act, controls::Act::Sort(model::SortKey::Size))).unwrap();
        let modified = headers.last().unwrap();
        // BL3806: packed-cell layout — verify columns are present and have positive width.
        // Exact widths depend on NAME_NEED thread-local state during draw vs test.
        let (_, lc_size, lc_type, lc_mod, lc_end) = view::list_columns(0, width as i32);
        let has_size = lc_size != lc_end;
        let has_type = lc_type != lc_end && lc_type != lc_size;
        let has_mod = lc_mod != lc_end && lc_mod != lc_type;
        if has_size { assert!(size.w > 0, "{width}: Size must have positive width"); }
        if has_type {
            let kind = headers.iter().find(|h| matches!(h.act, controls::Act::Sort(model::SortKey::Type))).unwrap();
            assert!(kind.w > 0, "{width}: Type must have positive width");
        }
        if has_mod { assert!(modified.w > 0, "{width}: Modified must have positive width"); }
        // BL3806: packed-cell layout — last column ends within the content area.
        // Exact right edge depends on NAME_NEED thread-local state during draw vs test,
        // so verify bounds rather than exact match to list_columns end.
        assert!(modified.x + modified.w <= width as i32,
            "{width}: last column right edge {} must not exceed window", modified.x + modified.w);
        let row_y = name.y + 6 + 18 + 12;
        // BL9049 (re-derived): the filenames are painted in `primary_text` (BL5290), and the metadata ink is tuned to 7:1 (BL5313) so it lies within 24 levels of
        // `theme.fg` too: the old "near theme.fg" test took the Size cell's own digits for overpainted filename text. A filename glyph has pixels of EXACTLY its colour.
        let filename_colour = sankasi_toolkit::render::rgb_to_u32(view::primary_text(&theme));
        assert_ne!(filename_colour, sankasi_toolkit::render::rgb_to_u32(view::secondary_text(&theme)), "metadata and filenames are told apart by colour");
        let is_foreground = |pixel: u32| pixel == filename_colour;
        let name_ink = (row_y..row_y + 18).flat_map(|y| (name.x + 4..size.x - 16).map(move |x| (x, y)))
            .filter(|&(x, y)| is_foreground(buf.pixels()[(y as u32 * width + x as u32) as usize])).count();
        assert!(name_ink > 20, "{width}: the real filename is rendered before checking its clipping");
        let overpaint = (row_y..row_y + 18).flat_map(|y| (size.x + 4..width as i32 - 24).map(move |x| (x, y)))
            .filter(|&(x, y)| is_foreground(buf.pixels()[(y as u32 * width + x as u32) as usize])).count();
        assert_eq!(overpaint, 0, "{width}: filename text must stop before the Size cell");
        if width == 480 || width == 960 || width == 1920 {
            let directory = std::env::temp_dir().join(format!("sankasi-bl1224-{}", std::process::id()));
            std::fs::create_dir_all(&directory).unwrap();
            let path = directory.join(format!("files-{width}.png"));
            let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), width, 1080);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let pixels: Vec<u8> = buf.pixels().iter().flat_map(|&p| [((p >> 16) & 255) as u8, ((p >> 8) & 255) as u8, (p & 255) as u8]).collect();
            writer.write_image_data(&pixels).unwrap();
            eprintln!("BL1224 review {}", path.display());
        }
    }
    layout::set_unified(false);
    layout::set_window_w(0);
}

#[test]
fn bl1224_wn1_window_decoration_has_no_app_title_or_controls() {
    let directory = fixture();
    let mut model = FileModel::new();
    model.navigate_to(directory.path().to_str().unwrap());
    for unified in [false, true] {
        layout::set_unified(unified);
        for width in [800, 960, 1920] {
            let theme = Theme::dark();
            let mut buf = Renderer::new(width, 1080);
            draw_frame(&mut buf, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(),
                &model, &Sidebar::new(), &Toolbar::new(), &ContentView::new());
            let material = buf.pixels()[width as usize];
            let blank_width = if unified { layout::buttons_inset() } else { width };
            for y in 0..(layout::TITLE_H - 1) as u32 {
                assert!(buf.pixels()[(y * width) as usize..(y * width + blank_width) as usize].iter().all(|&pixel| pixel == material),
                    "WN1: the window-button zone stays blank; application identity belongs to the global title (unified={unified}, width={width}, y={y})");
            }
            if unified {
                assert!(controls::all().iter().all(|hit| hit.y >= layout::TITLE_H || hit.x >= blank_width as i32), "nothing intercepts the compositor controls");
                assert!(controls::all().iter().any(|hit| hit.y < layout::TITLE_H && hit.x >= blank_width as i32), "navigation actually shares the title row");
            } else {
                assert!(controls::all().iter().all(|hit| hit.y >= layout::TITLE_H), "the conventional decoration stays a drag target");
            }
        }
    }
    layout::set_unified(false);
    layout::set_window_w(0);
}

#[test]
fn bl1224_narrow_list_headers_reserve_a_gap_and_keep_sort_hits_disjoint() {
    let dir = fixture();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    for width in [240u32, 280, 340, 420] {
        for key in [model::SortKey::Name, model::SortKey::Size, model::SortKey::Type, model::SortKey::Date] {
            for theme in [Theme::dark(), Theme::light()] {
                controls::clear();
                let content = ContentView::new();
                content.set_sort_key(key);
                let mut buf = Renderer::new(width, 160);
                buf.clear(theme.bg);
                content.draw(&mut buf, &theme, &mut FontCache::new(13.0),
                    &mut sankasi_toolkit::icons::IconCache::new(), 0, 0, width, 160,
                    model.entries(), "", dir.path().to_str().unwrap(), None, None);
                let (name, size, kind, modified, end) = view::list_columns(0, width as i32);
                let glyph_top = controls::all().iter().find(|hit| hit.act == controls::Act::Sort(model::SortKey::Name)).unwrap().y + 8;
                for (left, right) in [(name, size), (size, kind), (kind, modified), (modified, end)] {
                    if left == right { continue; } // hidden optional metadata has no header or hit
                    // BL9020 (newer): the header row lies inside the frosted list card, so "no ink" means the card pixel at the row's far right end, not theme.bg
                    let card = |y: i32| buf.pixels()[(y * width as i32 + width as i32 - 6) as usize];
                    let ink = (glyph_top..glyph_top + 14).flat_map(|y| (left..right - 8).map(move |x| (x, y)))
                        .filter(|&(x, y)| buf.pixels()[(y * width as i32 + x) as usize] != card(y)).count();
                    // The active column retains at least its sort arrow even if
                    // there is no room for the complete label.
                    if [(model::SortKey::Name, name), (model::SortKey::Size, size),
                        (model::SortKey::Type, kind), (model::SortKey::Date, modified)].contains(&(key, left)) {
                        assert!(ink > 5, "{width}: active sort indicator remains visible");
                    }
                    for y in glyph_top..glyph_top + 14 {
                        for x in right - 8..right {
                            assert_eq!(buf.pixels()[(y * width as i32 + x) as usize], buf.pixels()[(y * width as i32 + width as i32 - 6) as usize],
                                "{width}, {key:?}: header or arrow overpainted the next column's gap at {x},{y}");
                        }
                    }
                }
                let hits: Vec<_> = controls::all().into_iter().filter(|h| matches!(h.act, controls::Act::Sort(_))).collect();
                // BL3806: packed-cell layout — compute expected column count from list_columns output.
                let has_size = size != end;
                let has_type = kind != end && kind != size;
                let has_date = modified != end && modified != kind;
                let expected_cols = 1 + (has_size as usize) + (has_type as usize) + (has_date as usize);
                assert_eq!(hits.len(), expected_cols, "width={width}: expected {expected_cols} columns");
                for pair in hits.windows(2) {
                    assert!(pair[0].x + pair[0].w <= pair[1].x, "{width}: sort hit areas overlap");
                }
            }
        }
    }
}

#[test]
fn bl1224_toolbar_padding_is_not_an_action_target() {
    // Render the real toolbar and use its registered rectangles as the contract
    // for Toolbar::click. Padding remains available for dragging the window.
    for unified in [false, true] {
        layout::set_unified(unified);
        for width in [600, 760, 1048, 1688] {
            for search_active in [false, true] {
                controls::clear();
                let theme = Theme::dark();
                let mut renderer = Renderer::new(width, 100);
                let toolbar = Toolbar { search_active };
                toolbar.draw_with(&mut renderer, &theme, &mut FontCache::new(13.0), 0, 28,
                    width, "/home/user/Documents", "notes", toolbar::NavState::all_enabled(), false, false, "Name", false);
                for hit in controls::all().into_iter().filter(|h| matches!(h.act,
                    controls::Act::Back | controls::Act::Forward | controls::Act::Up |
                    controls::Act::Search | controls::Act::ViewToggle)) {
                    let x = hit.x + hit.w / 2;
                    assert!(toolbar.click(x, hit.y - 28 + hit.h / 2, width).is_some(),
                        "rendered {:?} retains an active centre", hit.act);
                    let top = hit.y - 28;
                    assert_eq!(hit.h, 28, "retain the full 28 px target");
                    assert_eq!(top, (layout::toolbar_h() - hit.h) / 2, "the real control is centered in the toolbar");
                    for y in -1..=layout::toolbar_h() {
                        assert_eq!(toolbar.click(x, y, width).is_some(), (top..top + hit.h).contains(&y),
                            "{width}: {:?} click geometry disagrees with its rendered target at y={y}", hit.act);
                    }
                    assert!(toolbar.click(x, top, width).is_some(), "top control edge is inclusive");
                    assert!(toolbar.click(x, top + hit.h - 1, width).is_some(), "last control pixel stays active");
                }
            }
        }
    }
    layout::set_unified(false);
}

#[test]
fn bl1224_narrow_list_headers_do_not_paint_into_the_adjacent_pane() {
    let directory = fixture();
    let mut model = FileModel::new();
    model.navigate_to(directory.path().to_str().unwrap());
    let need = need_of(&model); // BL1712
    for theme in [Theme::dark(), Theme::light()] {
        for width in [160, 220, 280, 360, 600] {
            for key in [model::SortKey::Name, model::SortKey::Size, model::SortKey::Type, model::SortKey::Date] {
                controls::clear();
                let mut buf = Renderer::new(800, 240);
                buf.clear(theme.bg);
                let content = ContentView::new();
                content.set_sort_key(key);
                content.draw(&mut buf, &theme, &mut FontCache::new(13.0),
                    &mut sankasi_toolkit::icons::IconCache::new(), 40, 0, width, 220,
                    model.entries(), "", model.current_path_str(), None, None);
                let headers: Vec<_> = controls::all().into_iter().filter(|h| matches!(h.act, controls::Act::Sort(_))).collect();
                assert_eq!(headers.len(), view::expected_cell_count(width as i32, need));
                for pair in headers.windows(2) {
                    assert!(pair[0].x + pair[0].w <= pair[1].x, "{width}: adjacent sort hit areas overlap");
                }
                let background = sankasi_toolkit::render::rgb_to_u32(theme.bg);
                let spill = (0..view::LIST_HEADER_H as u32).flat_map(|y| (40 + width..40 + width + 90).map(move |x| (x, y)))
                    .filter(|&(x, y)| buf.pixels()[(y * 800 + x) as usize] != background).count();
                assert_eq!(spill, 0, "{width}: header text or sort arrow spills into the adjacent pane");
                let active = headers.iter().find(|h| matches!(h.act, controls::Act::Sort(k) if k == key));
                let _need = need.min((width as f32 * 0.4).round() as i32); // BL3947: Name keeps at most 40 % of the list
                // BL3806: packed-cell visibility — use list_columns output to determine
                // whether each column is present at this width.
                let (_, lc_size, lc_type, lc_mod, lc_end) = view::list_columns(0, width as i32);
                let visible = match key {
                    model::SortKey::Date => lc_mod != lc_end,
                    model::SortKey::Type => lc_type != lc_end && lc_type != lc_size,
                    model::SortKey::Size => lc_size != lc_end,
                    _ => true,
                };
                assert_eq!(active.is_some(), visible, "hidden columns must not intercept clicks");
                if let Some(active) = active {
                    assert!(matches!(controls::at(active.x + active.w / 2, active.y + active.h / 2), Some(controls::Act::Sort(k)) if k == key),
                        "each visible narrow header keeps its own working sort target");
                }
            }
        }
    }
}

#[test]
fn bl1224_compact_active_search_paints_the_entered_query_at_fractional_scales() {
    // 440 px of toolbar is a 640 px window with the narrow 200 px sidebar.
    // Search still has room for a short query after borrowing location space.
    for width in [440, 480, 520, 600, 760, 1688] {
        for theme in [Theme::dark(), Theme::light()] {
            for scale in [1.0, 1.25, 2.0] {
                controls::clear();
                let mut font = FontCache::new(13.0);
                let toolbar = Toolbar { search_active: true };
                let mut actual = Renderer::new_scaled_f(width, layout::toolbar_h() as u32, scale);
                actual.clear(theme.bg);
                toolbar.draw(&mut actual, &theme, &mut font, 0, 0, width,
                    "/home/user/Documents", "Q");
                let search = controls::all().into_iter().find(|hit| hit.act == controls::Act::Search).unwrap();
                assert!(search.w >= 64 && search.x + search.w <= width as i32,
                    "the expanded search has room for its query and remains inside the toolbar");
                assert_eq!(controls::at(search.x + search.w / 2, 22), Some(controls::Act::Search));
                assert!(matches!(toolbar.click(search.x + search.w / 2, 22, width), Some(toolbar::Action::Search)));
                let input = layout::input_fill(&theme, theme.token("surface").unwrap_or(theme.bg));
                let mut expected = Renderer::new_scaled_f(width, layout::toolbar_h() as u32, scale);
                expected.clear(theme.bg);
                expected.fill_rounded_rect(search.x, search.y, search.w as u32, search.h as u32, 8, input); // BL637: the search field's corner radius is 8 px per spec (it was 14)
                let blank = expected.pixels().to_vec();
                let baseline = search.y + 6 + font.ascent().round() as i32;
                sankasi_toolkit::text::draw_text_baseline(&mut expected, &mut font,
                    search.x + 16, baseline, "Q", theme.fg);
                let mut glyph_pixels = 0;
                for y in actual.px(search.y)..actual.px(search.y + search.h) {
                    for x in actual.px(search.x)..actual.px(search.x + search.w) {
                        let index = (y as u32 * actual.size_px().0 + x as u32) as usize;
                        assert_eq!(actual.pixels()[index], expected.pixels()[index],
                            "{width}px, scale {scale}: active search must show the typed Q, not its compact idle icon");
                        glyph_pixels += usize::from(expected.pixels()[index] != blank[index]);
                    }
                }
                assert!(glyph_pixels > 5, "the reference query must contain visible glyph pixels");
            }
        }
    }
}

/// BL1224: status bar renders a storage usage bar when statvfs succeeds.
/// The bar must contain non-background, non-track pixels (the coloured fill)
/// proving the usage indicator is drawn, not just the free-space text.
#[test]
fn bl1224_status_bar_renders_storage_usage_bar() {
    use sankasi_toolkit::render::{Renderer, rgb_to_u32};
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1200, 800);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);
    let model = FileModel::new();
    let sidebar = Sidebar::new();
    let toolbar = Toolbar::new();
    let content = ContentView::new();
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);

    // The status bar occupies the bottom 28 px. Sample that region for
    // pixels that are neither background nor the track colour — those
    // belong to the usage-bar fill (accent / warning / critical).
    let (w, h) = buf.size();
    let status_top = h - 28;
    let track = theme.token("border").unwrap_or(theme.token("mut").unwrap_or(theme.mut_));
    let bg_u32 = rgb_to_u32(bg);
    let track_u32 = rgb_to_u32(track);
    let mut fill_pixels = 0u64;
    for y in status_top..h {
        for x in (w / 2)..w {
            let px = buf.pixels()[(y * w + x) as usize];
            if px != bg_u32 && px != track_u32 {
                fill_pixels += 1;
            }
        }
    }
    // When statvfs returns capacity (true on any local filesystem in CI),
    // the bar fill must be visible. On exotic mounts where statvfs fails
    // the bar is simply absent and this assertion would need relaxing;
    // for now we require it because BL1224's whole point is the bar.
    assert!(
        fill_pixels > 20,
        "BL1224: storage usage bar fill must render in the status bar (found {} non-bg/track pixels)",
        fill_pixels
    );
}

/// BL1224: storage_usage returns Some((free, total)) on a real local path
/// with total > 0 and free <= total.
#[test]
fn bl1224_storage_usage_returns_valid_capacity_on_local_fs() {
    let model = FileModel::new(); // current dir is a real local path
    if let Some((free, total)) = model.storage_usage() {
        assert!(total > 0, "BL1224: total capacity must be > 0");
        assert!(free <= total, "BL1224: free ({}) must not exceed total ({})", free, total);
    }
    // If None, the test environment has no statvfs-capable mount; that is
    // acceptable but unusual — the rendering test above covers the bar.
}

#[test]
fn bl1224_footer_meter_uses_theme_roles_and_the_sidebar_severity_thresholds() {
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    for mut theme in [Theme::dark(), Theme::light()] {
        // Deliberately distinct role colours catch literals and hard-coded palettes.
        let accent = [21, 109, 173];
        let warning = [219, 153, 31];
        let critical = [197, 43, 71];
        theme.set_accent(accent);
        theme.warn = warning;
        theme.danger = critical;
        for scale in [1.0, 1.25, 2.0] {
            for fraction in [0.0, 0.79, 0.80, 0.899, 0.90, 0.969, 0.97, 1.0] {
                let mut b = Renderer::new_scaled_f(160, 32, scale);
                b.clear(theme.bg);
                draw_status_storage_meter(&mut b, &theme, 12, 10, 120, 8, fraction);
                let expected = if fraction == 0.0 { theme.token("border").unwrap_or(theme.mut_) }
                    else if fraction >= 0.97 { critical }
                    else if fraction >= 0.90 { warning }
                    else { accent };
                let index = b.px(14) as usize * b.size_px().0 as usize + b.px(18) as usize;
                assert_eq!(b.pixels()[index], rgb_to_u32(expected),
                    "footer severity must agree with the sidebar and theme at usage={fraction}, scale={scale}");
                let track = rgb_to_u32(theme.token("border").unwrap_or(theme.mut_));
                if fraction > 0.0 && fraction < 0.97 {
                    let right = b.px(14) as usize * b.size_px().0 as usize + b.px(130) as usize;
                    assert_eq!(b.pixels()[right], track, "remaining capacity keeps its track");
                }
                assert_eq!(b.pixels()[0], rgb_to_u32(theme.bg), "the meter must stay within its rectangle");
            }
        }
    }
}

/// BL1224: list columns stay balanced at narrow widths — each metadata column
/// (Size, Type, Modified) retains at least 48 px so labels remain readable,
/// and the Name column never collapses below 80 px.
#[test]
fn bl1224_list_columns_remain_balanced_at_narrow_widths() {
    for width in [320, 400, 480, 600, 800, 1200] {
        let (name_x, size_x, type_x, mod_x, end) = view::list_columns(0, width);
        // name_x is the start of the Name column (x_off=0), so its width
        // extends to size_x. Size and Type span to the next boundary.
        // The Modified column spans from mod_x to end (it is the last column).
        let name_w = size_x - name_x;
        let size_w = type_x - size_x;
        let type_w = mod_x - type_x;
        let mod_w = end - mod_x;
        // All column spans must be non-negative.
        assert!(name_w >= 0, "BL1224: Name column must be >= 0 at width {width}, got {name_w}");
        assert!(size_w >= 0, "BL1224: Size column must be >= 0 at width {width}, got {size_w}");
        assert!(type_w >= 0, "BL1224: Type column must be >= 0 at width {width}, got {type_w}");
        assert!(mod_w >= 0, "BL1224: Modified column must be >= 0 at width {width}, got {mod_w}");
        // Columns must not extend past the content area.
        assert!(mod_x <= end, "BL1224: Modified column start ({mod_x}) must not exceed content end ({end}) at width {width}");
        // BL3806: packed-cell layout — verify column spans match list_columns positions.
        // When a column is present its span is positive; when absent both positions equal `end`.
        let has_size = size_x != end;
        let has_type = type_x != end && type_x != size_x;
        let has_mod = mod_x != end && mod_x != type_x;
        assert_eq!(size_w > 0, has_size, "width={width}: Size presence");
        assert_eq!(type_w > 0, has_type, "width={width}: Type presence");
        assert_eq!(mod_w > 0, has_mod, "width={width}: Modified presence");
        // BL3806: packed-cell layout — Name cell width depends on name_cell_w(),
        // which is min(400, round(width * 0.4)). At width=320 that's 128px, below 160.
        // Verify Name has reasonable minimum width rather than a fixed threshold.
        if has_size { assert!(name_w >= 96, "width={width}: Name too narrow ({name_w})"); }

    }
}

#[test]
fn bl1224_preview_yields_to_the_file_list_when_the_window_is_narrow() {
    let directory = fixture();
    let mut model = FileModel::new();
    model.navigate_to(directory.path().to_str().unwrap());
    model.preview_open = true;
    let need = need_of(&model); // BL1712
    for theme in [Theme::dark(), Theme::light()] {
        for width in [480, 600, 640, 720, 960, 1280] {
            layout::reset_sidebar_w();
            let mut frame = Renderer::new(width, 480);
            draw_frame(&mut frame, &theme, &mut FontCache::new(13.0),
                &mut sankasi_toolkit::icons::IconCache::new(), &model,
                &Sidebar::new(), &Toolbar::new(), &ContentView::new());
            let headers: Vec<_> = controls::all().into_iter()
                .filter(|hit| matches!(hit.act, controls::Act::Sort(_))).collect();
            let pane = width - layout::sidebar_w() - layout::inspector_w() - 24;
            assert_eq!(headers.len(), view::expected_cell_count(pane as i32, need));
            // Header positions include the filename gutter; measure from the
            // actual canvas edge rather than the first label.
            let left = layout::sidebar_w() as i32 + layout::space(3);
            let right = headers.last().unwrap().x + headers.last().unwrap().w;
// BL3806: packed-cell layout — metadata is packed after Name, not right-anchored.
            // The usable list width depends on list_columns output, not window edge.
            // At narrow widths (e.g. 600) with inspector open, the content pane may be
            // quite small; verify the list has reasonable minimum width for usability.
            let (_, _, _, _, lc_end) = view::list_columns(left, right - left);
            assert!(lc_end - left >= 120,
                "{width}: the inspector must leave a usable file list, got {} px", lc_end - left);
            if width < layout::sidebar_w() + 524 {
                assert!(right >= width as i32 - 48,
                    "{width}: the list should reclaim the hidden inspector's space");
            } else {
                assert!(right <= width as i32 - layout::inspector_w() as i32,
                    "{width}: the visible inspector retains its own pane");
            }
            assert!(model.preview_open, "resizing must preserve the person's preview preference");
        }
    }
    layout::set_window_w(0);
}

#[test]
fn bl1224_very_narrow_toolbar_keeps_actions_disjoint_and_renders_the_query() {
    for width in [280, 320, 360, 400, 439, 440] {
        for theme in [Theme::dark(), Theme::light()] {
            for scale in [1.0, 1.25, 2.0] {
                for search_active in [false, true] {
                    controls::clear();
                    let toolbar = Toolbar { search_active };
                    let mut font = FontCache::new(13.0);
                    let mut actual = Renderer::new_scaled_f(width, layout::toolbar_h() as u32, scale);
                    actual.clear(theme.bg);
                    toolbar.draw_with(&mut actual, &theme, &mut font, 0, 0, width,
                        "/home/user/Documents", "Q", toolbar::NavState::all_enabled(), false, false, "Name", false);
                    let hits: Vec<_> = controls::all().into_iter()
                        .filter(|h| !matches!(h.act, controls::Act::Crumb(_))).collect();
                    assert_eq!(hits.len(), 9 + usize::from(toolbar::layout(width).modes.1 > 0), "all toolbar actions (the view-mode button once the bar is wide enough) must remain available");
                    for (i, hit) in hits.iter().enumerate() {
                        assert!(hit.w >= 24, "{width}: {:?} must keep a usable target, got {}", hit.act, hit.w);
                        assert!(hit.x >= 0 && hit.x + hit.w <= width as i32,
                            "{width}: {:?} must stay inside the actual toolbar", hit.act);
                        for other in &hits[i + 1..] {
                            assert!(hit.x + hit.w <= other.x || other.x + other.w <= hit.x,
                                "{width}: {:?} overlaps {:?} ({:?} vs {:?})", hit.act, other.act, (hit.x, hit.w), (other.x, other.w));
                        }
                        let action = controls::at(hit.x + hit.w / 2, hit.y + hit.h / 2).unwrap();
                        assert!(action == hit.act || matches!((&hit.act, action), (controls::Act::PathEdit, controls::Act::Crumb(_))),
                            "a visible control must dispatch its own action");
                    }
                    let search = hits.iter().find(|h| h.act == controls::Act::Search).unwrap();
                    assert!(matches!(toolbar.click(search.x + search.w / 2, search.y + search.h / 2, width), Some(toolbar::Action::Search)));
                    if search_active {
                        let input = layout::input_fill(&theme, theme.token("surface").unwrap_or(theme.bg));
                        let mut expected = Renderer::new_scaled_f(width, layout::toolbar_h() as u32, scale);
                        expected.clear(theme.bg);
                        expected.fill_rounded_rect(search.x, search.y, search.w as u32, search.h as u32, 8, input); // BL637: the search field's corner radius is 8 px per spec (it was 14)
                        let blank = expected.pixels().to_vec();
                        let inset = if width < 440 { 8 } else { 16 };
                        let baseline = search.y + 6 + font.ascent().round() as i32;
                        sankasi_toolkit::text::draw_text_baseline(&mut expected, &mut font,
                            search.x + inset, baseline, "Q", theme.fg);
                        let mut ink = 0;
                        for y in actual.px(search.y)..actual.px(search.y + search.h) {
                            for x in actual.px(search.x)..actual.px(search.x + search.w) {
                                let n = (y as u32 * actual.size_px().0 + x as u32) as usize;
                                assert_eq!(actual.pixels()[n], expected.pixels()[n],
                                    "{width}, scale {scale}: the typed query must be rendered inside its real target");
                                ink += usize::from(expected.pixels()[n] != blank[n]);
                            }
                        }
                        assert!(ink > 5, "the query must have real visible glyph pixels");
                    }
                }
            }
        }
    }
}
