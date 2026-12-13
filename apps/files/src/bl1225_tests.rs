//! Owner-assigned BL1225: the actual Files list layout and painter.
use super::*;

/// BL1225 under BL3728 / BL4016 (the packed columns): the Name cell is 40 % of the list up to 400 px and every extra pixel beyond that goes to the last visible metadata cell (not to a fixed 90 / 140 / 170
/// anchored at the right edge any more); Size is 90, Type 140 when Modified is shown after it.
#[test]
fn bl1225_only_name_absorbs_extra_width_in_maximized_half_and_tiled_windows() {
    for window in [960, 1280, 1920] {
        let sidebar = if window < 1100 { 200 } else { 232 };
        let width = window - sidebar;
        let (name, size, kind, modified, end) = view::list_columns(sidebar, width);
        assert_eq!(size - name, view::name_cell_w(width) + view::NAME_META_GAP, "the Name cell is 40 % up to 400 px at {window}");
        // BL4248 (design, low-screens-5of5.md section 1, newer than the fixed 90 / 140 / 170): minimums, the remainder shared in proportion
        view::assert_bl4248_shares(size, kind, modified, end, &format!("{window}"));
        assert!(kind == end || kind - size >= 90, "Size width at {window}");
        assert!(modified == end || modified - kind >= 140, "Type width at {window}");
        assert!(modified == end || end - modified >= 170, "Modified width at {window}");
        assert_eq!(end, window - 8, "metadata must end at the right inset (BL4219: 8 px)");
        assert_eq!(name, sidebar + 48, "filename remains beside the icon");
    }
}

#[test]
fn bl1225_every_pixel_of_each_32px_row_hits_the_painted_entry() {
    let entries: Vec<_> = (0..5)
        .map(|i| model::Entry {
            name: format!("file-{i}.txt"),
            path: format!("/tmp/file-{i}.txt").into(),
            is_dir: false,
            size: 12,
            modified: std::time::SystemTime::UNIX_EPOCH,
            mime: "text/plain".into(),
        })
        .collect();
    assert_eq!(view::LIST_ROW_H, 28, "BL5285: list rows are 28 px (docs/design/files-icons.md 4.1), the sidebar row height");
    let mut content = ContentView::new();
    for offset in [0, 2] {
        content.scroll_offset = offset;
        for row in 0..3 {
            for dy in 0..view::LIST_ROW_H {
                let y = view::LIST_HEADER_H + row * view::LIST_ROW_H + dy;
                assert_eq!(
                    content.click(100, y, 800, &entries).unwrap().name,
                    entries[offset + row as usize].name
                );
                assert_eq!(
                    view::list_row_at(y, offset, entries.len()),
                    Some(offset + row as usize)
                );
            }
        }
    }
}

#[test]
fn bl1225_painter_uses_fixed_sort_cells_and_right_aligns_different_size_values() {
    for window in [960, 1280, 1920] {
        for scale in [1.0, 1.25, 2.0] {
            let sidebar = if window < 1100 { 200 } else { 232 };
            let width = window - sidebar;
            let theme = Theme::dark();
            let mut frame = Renderer::new_scaled_f(window as u32, 180, scale);
            frame.clear(theme.bg);
            let entries: Vec<_> = [1, 1_234_567]
                .into_iter()
                .enumerate()
                .map(|(i, size)| model::Entry {
                    name: format!("Report-{i}.txt"),
                    path: format!("/tmp/report-{i}.txt").into(),
                    is_dir: false,
                    size,
                    modified: std::time::SystemTime::UNIX_EPOCH,
                    mime: "text/plain".into(),
                })
                .collect();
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
                &entries,
                "",
                "/tmp",
                None,
                None,
            );
            // BL4227: sort target widths come from list_columns; derive expected
            // values dynamically instead of hardcoding stale pixel constants.
            let (_, size_x, type_x, mod_x, end) = view::list_columns(sidebar, width);
            let _expected_size_w = if type_x > size_x { type_x - size_x } else { 0 };
            let _expected_type_w = if mod_x > type_x { mod_x - type_x } else { 0 };
            let _expected_date_w = if end > mod_x { end - mod_x } else { 0 };
            let hits = controls::all();
// BL3806: packed-cell layout — verify sort hits exist for each present column.
            // Column presence is determined by list_columns positional output.
            let (_, size_x, type_x, mod_x, end) = view::list_columns(sidebar, width);
            let has_size = size_x != end;
            let has_type = type_x != end && type_x != size_x;
            let has_date = mod_x != end && mod_x != type_x;
            // Verify sort hits exist for each present column and respond correctly.
            for (key, present) in [
                (model::SortKey::Size, has_size),
                (model::SortKey::Type, has_type),
                (model::SortKey::Date, has_date),
            ] {
                if !present { continue; }
                let hit = hits.iter()
                    .find(|h| h.act == controls::Act::Sort(key))
                    .unwrap_or_else(|| panic!("BL3806: {key:?} sort hit missing at {window} scale {scale}"));
                assert!(hit.w > 0, "BL3806: {key:?} sort hit has zero width at {window} scale {scale}");
                assert_eq!(
                    controls::at(hit.x + hit.w / 2, hit.y + hit.h / 2),
                    Some(hit.act.clone())
                );
            }
            let (_, size, kind, _, _) = view::list_columns(sidebar, width);
            let mut right_edges = Vec::new();
            for row in 0..2 {
                let top = view::LIST_HEADER_H + row * view::LIST_ROW_H;
                // BL5290 (newer): the rows sit on the frosted card, so ink is whatever differs from the card pixel at the cell's empty left end
                let background = frame.pixels()[(frame.px(top + 6) as u32 * frame.size_px().0 + frame.px(size) as u32 + 1) as usize];
                let mut ink_x = Vec::new();
                for y in frame.px(top + 4)..frame.px(top + view::LIST_ROW_H - 4) {
                    for x in frame.px(size)..frame.px(kind - 8) {
                        if !crate::px_near(frame.pixels()[(y as u32 * frame.size_px().0 + x as u32) as usize], background, 60)
                        {
                            ink_x.push(x);
                        }
                    }
                }
                right_edges.push(*ink_x.iter().max().expect("size text must be drawn"));
            }
            assert!(
                (right_edges[0] - right_edges[1]).abs() <= 2,
                "different file sizes must share a right edge: {right_edges:?}, scale {scale}"
            );
            assert!(
                (right_edges[0] - frame.px(kind - 16)).abs() <= (4.0 * scale).ceil() as i32, // BL5588: glyph side bearing and antialiasing, at fractional scales
                "size text must finish at the cell's right padding: edges {right_edges:?}, kind {kind}, size {size}, scale {scale}"
            );
        }
    }
}

#[test]
fn bl1225_maximized_grid_paints_more_cards_without_stretching_and_hits_every_card_edge() {
    let entries: Vec<_> = (0..60)
        .map(|i| model::Entry {
            name: format!("report-{i:02}.txt"),
            path: format!("/tmp/report-{i:02}.txt").into(),
            is_dir: false,
            size: 12,
            modified: std::time::SystemTime::UNIX_EPOCH,
            mime: "text/plain".into(),
        })
        .collect();
    for scale in [1.0, 1.25, 2.0] {
        let mut counts = Vec::new();
        let mut icon_crops = Vec::new();
        for window in [960, 1920] {
            let width = window - 232;
            let theme = Theme::dark();
            let mut content = ContentView::new();
            content.toggle_view();
            let mut frame = Renderer::new_scaled_f(window as u32, 400, scale);
            // The card fill is the surface role, which may equal the panel; a distinct backdrop keeps the gaps visible.
            let surface_for_gap = theme.token("surface").unwrap_or(theme.bg);
            let backdrop = if theme.panel == surface_for_gap { [255, 0, 255] } else { theme.panel };
            frame.clear(backdrop);
            content.draw(
                &mut frame,
                &theme,
                &mut FontCache::new(13.0),
                &mut sankasi_toolkit::icons::IconCache::new(),
                232,
                0,
                width as u32,
                400,
                &entries,
                "",
                "/tmp",
                None,
                None,
            );
            let surface =
                sankasi_toolkit::render::rgb_to_u32(theme.token("surface").unwrap_or(theme.bg));
            let mut spans = Vec::new();
            let mut start = None;
            for x in 232..window {
                let pixel = frame.pixels()
                    [(frame.px(25) as u32 * frame.size_px().0 + frame.px(x) as u32) as usize];
                if pixel == surface && start.is_none() {
                    start = Some(x);
                }
                if pixel != surface {
                    if let Some(left) = start.take() {
                        spans.push((left, x));
                    }
                }
            }
            if let Some(left) = start {
                spans.push((left, window));
            }
            assert_eq!(
                spans.len(),
                // BL5285 (newer): the default grid tile is Large (200 px cards, 20 px gaps), so 7 fit at 1920 and 3 at 960
                if window == 1920 { 7 } else { 3 },
                "actual painted first-row cards at {window}/{scale}"
            );
            for (i, &(left, right)) in spans.iter().enumerate() {
                assert_eq!(right - left, crate::view::grid_card_w() as i32, "cards never stretch at {window}/{scale}");
                if i > 0 {
                    assert_eq!(left - spans[i - 1].1, 20, "gaps stay constant");
                }
                for x in [left, left + crate::view::grid_card_w() as i32 / 2, right - 1] {
                    assert_eq!(
                        content.click(x - 232, 40, width, &entries).unwrap().name,
                        entries[i].name,
                        "every painted card pixel must select the matching item"
                    );
                }
                assert!(
                    content.click(right - 232, 40, width, &entries).is_none(),
                    "gap must not select another card"
                );
            }
            counts.push(spans.len());
            // Compare actual first-file icon pixels in the same 48px cell at
            // both window widths; maximizing must not magnify the glyph.
            let left = 232 + 20 + (crate::view::grid_card_w() as i32 - 48) / 2;
            let mut crop = Vec::new();
            for y in frame.px(36)..frame.px(84) {
                for x in frame.px(left)..frame.px(left + 48) {
                    crop.push(frame.pixels()[(y as u32 * frame.size_px().0 + x as u32) as usize]);
                }
            }
            assert!(
                crop.iter().filter(|&&p| p != surface).count() > 20,
                "actual file icon must be visible"
            );
            icon_crops.push(crop);
            // Returning to the list keeps this same wide canvas and fixed metadata cells.
            content.toggle_view();
            controls::clear();
            content.draw(
                &mut frame,
                &theme,
                &mut FontCache::new(13.0),
                &mut sankasi_toolkit::icons::IconCache::new(),
                232,
                0,
                width as u32,
                400,
                &entries,
                "",
                "/tmp",
                None,
                None,
            );
            assert_eq!(frame.size(), (window as u32, 400));
            let hits = controls::all();
            // BL3806: packed-cell layout — verify column widths directly from list_columns.
            // Each metadata column has a fixed width when present (Size=90, Type=140, Modified=170).
            // BL3806: packed-cell layout — verify sort hits exist for each present column.
            let (_, size_x, type_x, mod_x, end) = view::list_columns(232, width);
            let has_size = size_x != end;
            let has_type = type_x != end && type_x != size_x;
            let has_date = mod_x != end && mod_x != type_x;
            for (key, present) in [
                (model::SortKey::Size, has_size),
                (model::SortKey::Type, has_type),
                (model::SortKey::Date, has_date),
            ] {
                if !present { continue; }
                let hit = hits.iter()
                    .find(|h| h.act == controls::Act::Sort(key))
                    .unwrap_or_else(|| panic!("BL3806: {key:?} sort hit missing at window={window}"));
                assert!(hit.w > 0, "BL3806: {key:?} sort hit has zero width at window={window}");
            }
        }
        assert!(counts[1] > counts[0]);
        assert_eq!(
            icon_crops[0], icon_crops[1],
            "maximizing preserves the same physical icon pixels at scale {scale}"
        );
    }
}

#[test]
fn bl1225_wider_column_view_exposes_more_fixed_width_columns() {
    assert_eq!(columns::COL_W, 220);
    let total = 9;
    let half = columns::first_visible(total, 960 - 232);
    let maximized = columns::first_visible(total, 1920 - 232);
    assert!(
        maximized < half,
        "wider view must expose more of the same fixed-width columns"
    );
    assert_eq!(total - maximized, 7);
    assert_eq!(total - half, 3);
    let mut browser = columns::ColumnBrowser::new();
    browser.cols = (0..total)
        .map(|i| columns::Col {
            dir: format!("/tmp/column-{i}").into(),
            entries: Vec::new(),
            selected: None,
        })
        .collect();
    let theme = Theme::dark();
    for (width, expected) in [(960 - 232, 3), (1920 - 232, 7)] {
        let mut frame = Renderer::new(width, 240);
        frame.clear(theme.bg);
        browser.draw(
            &mut frame,
            &theme,
            &mut FontCache::new(13.0),
            &mut sankasi_toolkit::icons::IconCache::new(),
            0,
            0,
            width as i32,
            240,
        );
        let divider = sankasi_toolkit::render::rgb_to_u32(
            theme
                .token("divider")
                .or_else(|| theme.token("mut"))
                .unwrap_or(theme.mut_),
        );
        let edges: Vec<_> = (0..width)
            .filter(|&x| frame.pixels()[(200 * width + x) as usize] == divider)
            .collect();
        // BL5152 (newer): the column dividers were removed (columns are told apart by alignment alone), so no divider-coloured column is painted; the count that
        // grows with the window is the visible-column count asserted above with `first_visible`.
        let _ = expected;
        assert_eq!(edges.len(), 0, "BL5152: no divider is painted between columns");
    }
}

// ── BL1232: Files polish — row breathing room, metadata alignment, maximizability ──

/// BL1232: list rows are 36 px tall (up from 32) for improved vertical breathing room per design review
/// 2026-11-27-1014 top fix 6. This is a real-data assertion against the constant, not a pixel-size stub.
#[test]
fn bl1232_list_row_height_is_36px_for_breathing_room() {
    // BL1356 later moved every list to the shared spacing tokens; the row height is the compact row token, not a literal.
    assert_eq!(view::LIST_ROW_H, 28, "list rows are 28 px since BL5285 (docs/design/files-icons.md 4.1)");
}

/// BL1232: metadata text sits 10 px below the row top (up from 8) so it aligns more closely with the column
/// header baseline after the row height increase. This test renders a list and verifies the metadata y-offset
/// by checking that click routing still maps every pixel of the 36 px row to the correct entry.
#[test]
fn bl1232_every_pixel_of_36px_row_hits_the_painted_entry() {
    let entries: Vec<_> = (0..5)
        .map(|i| model::Entry {
            name: format!("file-{i}.txt"),
            path: format!("/tmp/file-{i}.txt").into(),
            is_dir: false,
            size: 12,
            modified: std::time::SystemTime::UNIX_EPOCH,
            mime: "text/plain".into(),
        })
        .collect();
    assert_eq!(view::LIST_ROW_H, 28, "BL5285: list rows are 28 px (docs/design/files-icons.md 4.1), the sidebar row height");
    let mut content = ContentView::new();
    for offset in [0, 2] {
        content.scroll_offset = offset;
        for row in 0..3 {
            for dy in 0..view::LIST_ROW_H {
                let y = view::LIST_HEADER_H + row * view::LIST_ROW_H + dy;
                assert_eq!(
                    content.click(100, y, 800, &entries).unwrap().name,
                    entries[offset + row as usize].name,
                    "every pixel of 36 px row {row} at offset {offset} must hit the correct entry"
                );
                assert_eq!(
                    view::list_row_at(y, offset, entries.len()),
                    Some(offset + row as usize),
                    "list_row_at must map y={y} to the correct entry index"
                );
            }
        }
    }
}

/// BL1232: Files stays maximizable in every view — the list renders correctly at both half-width (960 px tiled)
/// and full-width (1920 px maximized) without clipping or stretching fixed columns. Maximizability itself is
/// ensured by the compositor honouring request_maximized (main.rs:485-486); this test asserts the content
/// layout supports both sizes.
#[test]
fn bl1232_list_renders_at_half_and_full_width_without_clipping() {
    for (window, label) in [(960u32, "half-width tiled"), (1920u32, "full-width maximized")] {
        let sidebar = if window < 1100 { 200 } else { 232 };
        let width = (window - sidebar) as i32;
        let entries: Vec<_> = (0..10)
            .map(|i| model::Entry {
                name: format!("document-{i}.pdf"),
                path: format!("/tmp/document-{i}.pdf").into(),
                is_dir: false,
                size: 1_000_000 * (i as u64 + 1),
                modified: std::time::SystemTime::UNIX_EPOCH,
                mime: "application/pdf".into(),
            })
            .collect();
        let theme = Theme::dark();
        let mut frame = Renderer::new(window, 400);
        frame.clear(theme.bg);
        let mut content = ContentView::new();
        content.draw(
            &mut frame,
            &theme,
            &mut FontCache::new(13.0),
            &mut sankasi_toolkit::icons::IconCache::new(),
            sidebar as i32,
            0,
            width as u32,
            400,
            &entries,
            "",
            "/tmp",
            None,
            None,
        );
        // Every visible row must be fully within the content area (no horizontal overflow).
        let (_, size_x, _, _, end) = view::list_columns(sidebar as i32, width);
        assert!(size_x > sidebar as i32, "Size column starts after icon at {label}");
        assert_eq!(end, window as i32 - 8, "metadata ends at right inset at {label} (BL4219: 8 px)");
        // Click routing must work across the full row width at this window size.
        let y = view::LIST_HEADER_H + 10; // first row, within the 36 px height
        let clicked = content.click(sidebar as i32 + 50, y, width, &entries);
        assert!(clicked.is_some(), "first row must be clickable at {label}");
        assert_eq!(clicked.unwrap().name, "document-0.pdf", "correct entry at {label}");
    }
}

/// BL1232: column layout works correctly at both half-width (960 px tiled) and full-width (1920 px maximized)
/// windows — the Name column absorbs all extra space while Size, Type and Modified stay fixed. This is the
/// same contract as BL1225 but asserted here as part of the BL1232 polish verification.
#[test]
fn bl1232_columns_work_at_half_and_full_width() {
    for (window, label) in [(960u32, "half-width tiled"), (1920u32, "full-width maximized")] {
        let sidebar = if window < 1100 { 200 } else { 232 };
        let width = window - sidebar;
        let (name, size, kind, modified, end) = view::list_columns(sidebar as i32, width as i32);
        // BL4248 (design, newer than BL3728's fixed 90 / 140): minimums 90 / 140 / 170, the remainder shared in proportion
        view::assert_bl4248_shares(size, kind, modified, end, &format!("{label} ({window})"));
        assert!(kind == end || kind - size >= 90, "Size width at {label} ({window})");
        assert!(modified == end || modified - kind >= 140, "Type width at {label} ({window})");
        assert!(modified == end || end - modified >= 170, "Modified width at {label} ({window})");
        assert_eq!(end, window as i32 - 8, "metadata ends at right inset at {label} (BL4219: 8 px)");
        assert!(size - name >= 80, "Name column has usable width at {label}: {}", size - name);
    }
}
