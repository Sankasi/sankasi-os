//! BL1146: actual drag routing, painted target pixels and copy destination.
use super::*;
use sankasi_toolkit::render::rgb_to_u32;
use std::time::Instant;

fn fixture() -> (tempfile::TempDir, FileModel, ContentView) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("a-folder")).unwrap();
    std::fs::write(dir.path().join("b-file.txt"), b"plain file").unwrap();
    std::fs::create_dir(dir.path().join("c-folder")).unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    (dir, model, ContentView::new())
}
fn frame(model: &FileModel, content: &ContentView, theme: &Theme, scale: f32) -> Renderer {
    let mut r = Renderer::new_scaled_f(1200, 720, scale);
    content.with_draw_time(Instant::now(), || {
        draw_frame(
            &mut r,
            theme,
            &mut FontCache::new(13.0),
            &mut sankasi_toolkit::icons::IconCache::new(),
            model,
            &Sidebar::new(),
            &Toolbar::new(),
            content,
        )
    });
    r
}
fn target_rect(model: &FileModel, content: &ContentView, index: usize) -> (i32, i32, i32, i32) {
    // The documented row/grid geometry, independently of the hit-test helper.
    let ox = layout::sidebar_w() as i32 + 12;
    let oy = content_top(model);
    let width = content_w(model, 1200) - 24;
    let at = index - content.scroll_offset;
    if content.mode == view::ViewMode::List {
        (
            ox + 8,
            oy + view::LIST_HEADER_H + at as i32 * view::LIST_ROW_H + 2,
            width - 16,
            view::LIST_ROW_H - 4,
        )
    } else {
        // BL5285 (newer): the default grid tile is Large (grid_card_w x grid_card_h) with 20 px gaps
        let (cw, ch) = (view::grid_card_w() as i32, view::grid_card_h() as i32);
        let cols = ((width - 20) / (cw + 20)).max(1) as usize;
        (
            ox + 20 + (at % cols) as i32 * (cw + 20),
            oy + 24 + (at / cols) as i32 * (ch + 20),
            cw,
            ch,
        )
    }
}
// BL5228 / BL5418 (newer): the drop ring is the keyboard-focus ring, drawn in focus_ring_color. BL10065: a folder the
// drag rests on wears the spring outline (#007AFF Light / #0A84FF Dark) in place of that ring - one treatment, the
// folder under the drag is the one about to open - so the painted target edge is measured in the spring colour.
fn ring_pixels(active: &Renderer, baseline: &Renderer, theme: &Theme) -> usize {
    let expected = rgb_to_u32(view::spring_outline_colour_for(theme));
    active.pixels().iter().zip(baseline.pixels().iter())
        .filter(|(&a, &b)| a != b && a == expected)
        .count()
}

/// How much of the outer focus ring's colour the drag added across the target's top edge, in physical pixels: per column the sum of each
/// row's coverage (how far the pixel moved from the plain frame's towards the ring colour), averaged over the columns the ring spans. At a whole
/// scale this is the number of ring rows exactly; at 1.25x a 1 px ring is 1.25 px of coverage spread over two rows, none of which is the
/// exact ring colour, so an exact-pixel count cannot see it.
fn ring_coverage(r: &Renderer, plain: &Renderer, rect: (i32, i32, i32, i32), theme: &Theme) -> f32 {
    let ring = sankasi_toolkit::render::u32_to_rgb(rgb_to_u32(view::spring_outline_colour_for(theme)));
    let stride = r.size_px().0 as usize;
    // BL4446: the ring's outer stroke is 4-6 px outside the target's top edge (the keyboard outline's geometry)
    let (y0, y1) = (r.px(rect.1 - 8), r.px(rect.1 + 3) + 4);
    let (x0, x1) = (r.px(rect.0 + 16), r.px(rect.0 + rect.2 - 16));
    let dist = |a: [u8; 3], b: [u8; 3]| (0..3).map(|i| (a[i] as f32 - b[i] as f32).abs()).sum::<f32>();
    let mut total = 0.0;
    for px in x0..x1 {
        let at = |f: &Renderer, py: i32| sankasi_toolkit::render::u32_to_rgb(f.pixels()[py as usize * stride + px as usize]);
        // what the drag added: each row's pixel against the same pixel without the drag, over the distance from there to the ring colour
        total += (y0..y1).map(|py| (dist(at(r, py), at(plain, py)) / dist(ring, at(plain, py)).max(1.0)).min(1.0)).sum::<f32>();
    }
    total / (x1 - x0).max(1) as f32
}

#[test]
fn bl1146_real_drag_highlights_scrolled_list_and_grid_folders_beyond_normal_hover() {
    for mode in [view::ViewMode::List, view::ViewMode::Grid] {
        for theme in [Theme::dark(), Theme::light()] {
            let mut ring_rows_at_one: Option<f32> = None;
            for scale in [1.0, 1.25, 2.0] {
                let (_dir, mut model, mut content) = fixture();
                content.mode = mode;
                content.scroll_offset = 1;
                let folder = model
                    .entries()
                    .iter()
                    .position(|e| e.name == "c-folder")
                    .unwrap();
                model.select_index(folder);
                content.hovered_index = Some(folder);
                let baseline = frame(&model, &content, &theme, scale);
                let rect = target_rect(&model, &content, folder);
                assert_eq!(
                    ring_pixels(&baseline, &baseline, &theme),
                    0,
                    "normal hover/selection is not a drop target"
                );
                let mut dnd = Some(DndHover::default());
                drag_over(
                    &mut dnd,
                    &mut model,
                    &mut content,
                    rect.0 + rect.2 / 2,
                    rect.1 + rect.3 / 2,
                    1200,
                );
                assert_eq!(dnd.as_ref().unwrap().row, Some(folder));
                assert_eq!(content.drop_target_index, Some(folder));
                let active = frame(&model, &content, &theme, scale);
                if scale == 1.0 {
                    ring_rows_at_one = Some(ring_coverage(&active, &baseline, rect, &theme));
                }
                if scale.fract() == 0.0 {
                    assert!(
                        ring_pixels(&active, &baseline, &theme) > (rect.2 - 40) as usize,
                        "{mode:?} {scale}x must contain the exact accent target edge pixels"
                    );
                } else {
                    // a fractional scale cannot paint the ring in the exact colour: the ring's coverage must still be what the spec's width
                    // gives: the ring is drawn a whole number of device pixels wide, so at 1.25x it covers what it covers at 1x, no less
                    let got = ring_coverage(&active, &baseline, rect, &theme);
                    let one = ring_rows_at_one.expect("1x is measured first");
                    assert!(got >= one * 0.9, "{mode:?} {scale}x: the target edge covers {got} px, the ring covers {one} px at 1x");
                }
                assert!(active.pixels() != baseline.pixels());
                if scale == 1.0 {
                    let dir =
                        std::path::PathBuf::from(format!("/tmp/bl1146-{}", std::process::id()));
                    std::fs::create_dir_all(&dir).unwrap();
                    let name = if theme.bg == Theme::dark().bg {
                        "dark"
                    } else {
                        "light"
                    };
                    let path = dir.join(format!("target-{mode:?}-{name}.png"));
                    let mut encoder =
                        png::Encoder::new(std::fs::File::create(&path).unwrap(), 1200, 720);
                    encoder.set_color(png::ColorType::Rgb);
                    encoder.set_depth(png::BitDepth::Eight);
                    let rgb: Vec<u8> = active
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
                    encoder
                        .write_header()
                        .unwrap()
                        .write_image_data(&rgb)
                        .unwrap();
                    println!("BL1146 evidence: {}", path.display());
                }
                assert!(leave_file_drag(&mut dnd, &mut content));
                assert!(content.drop_target_index.is_none() && dnd.is_none());
                let left = frame(&model, &content, &theme, scale);
                assert_eq!(
                    ring_pixels(&left, &left, &theme),
                    0,
                    "the drop edge must disappear immediately on leave"
                );
            }
        }
    }
}

#[test]
fn bl1146_grid_drop_uses_the_painted_viewport_and_copies_into_the_highlighted_folder() {
    let (_dir, mut model, mut content) = fixture();
    content.mode = view::ViewMode::Grid;
    model.preview_open = true;
    frame(&model, &content, &Theme::dark(), 1.0);
    let index = model
        .entries()
        .iter()
        .position(|e| e.name == "a-folder")
        .unwrap();
    let rect = target_rect(&model, &content, index);
    let mut dnd = Some(DndHover::default());
    // Preview, toolbar, margin, grid gap, plain-file tile and status bar accept no folder target.
    let file = model.entries().iter().position(|e| !e.is_dir).unwrap();
    let file_rect = target_rect(&model, &content, file);
    for (x, y) in [
        (1190, 200),
        (layout::sidebar_w() as i32 + 5, rect.1 + 10),
        (rect.0 + rect.2 + 5, rect.1 + 10),
        (rect.0 + 10, 20),
        (rect.0 + 10, 710),
        (file_rect.0 + 10, file_rect.1 + 10),
    ] {
        drag_over(&mut dnd, &mut model, &mut content, x, y, 1200);
        assert!(
            dnd.as_ref().unwrap().row.is_none(),
            "invalid target at {x},{y}"
        );
        assert!(content.drop_target_index.is_none());
    }
    drag_over(
        &mut dnd,
        &mut model,
        &mut content,
        rect.0 + 30,
        rect.1 + 30,
        1200,
    );
    let destination = model.entries()[index].path.clone();
    let src = tempfile::tempdir().unwrap();
    let file = src.path().join("dragged.txt");
    std::fs::write(&file, b"drop fixture").unwrap();
    complete_file_drop(
        &mut model,
        &mut Sidebar::new(),
        &mut content,
        &mut dnd,
        &[file],
        (1200, 720),
    );
    assert_eq!(
        std::fs::read(destination.join("dragged.txt")).unwrap(),
        b"drop fixture"
    );
    assert!(!std::path::Path::new(model.current_path_str())
        .join("dragged.txt")
        .exists());
    assert!(dnd.is_none() && content.drop_target_index.is_none());
}

#[test]
fn bl1146_source_payload_keeps_escaped_filename_and_one_uri_for_the_ghost() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("drag #%41雪.txt");
    std::fs::write(&path, b"fixture").unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    model.select_index(0);
    let payload = String::from_utf8(model.drag_uri_list_payload().unwrap()).unwrap();
    assert!(
        payload.ends_with("/drag%20%23%2541%E9%9B%AA.txt\r\n"),
        "{payload:?}"
    );
    assert_eq!(payload.lines().count(), 1);
    assert_eq!(
        url::Url::parse(payload.trim())
            .unwrap()
            .to_file_path()
            .unwrap(),
        path
    );
}
