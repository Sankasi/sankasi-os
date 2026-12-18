//! Review 2026-11-27-0516: actual maximized/tiled Files buffers, with and without inspector.
use super::*;
use sankasi_toolkit::render::rgb_to_u32;

struct Scene {
    frame: Renderer,
    hits: Vec<controls::Hit>,
    content_left: i32,
    content_right: i32,
}

fn render(width: u32, preview: bool, scale: f32, theme: &Theme) -> Scene {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("Review0516-report.txt"),
        b"real directory fixture\n",
    )
    .unwrap();
    let mut model = FileModel::new();
    model.navigate_to(directory.path().to_str().unwrap());
    assert_eq!(model.entries().len(), 1);
    model.select_index(0);
    model.set_sort_key(model::SortKey::Date);
    model.preview_open = preview;
    layout::reset_sidebar_w();
    layout::set_window_w(width);
    let mut frame = Renderer::new_scaled_f(width, 1080, scale);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    icons.set_scale(frame.scale());
    draw_frame(
        &mut frame,
        theme,
        &mut FontCache::new(13.0),
        &mut icons,
        &model,
        &Sidebar::new(),
        &Toolbar::new(),
        &ContentView::new(),
    );
    // BL5290 loop #96 (review 2026-12-16-2145 item 9): the list is flush with the window — it starts at the
    // sidebar's right edge and runs to the window's right edge (no 12 px side gutters, no inspector gap beyond
    // the inspector itself).
    Scene {
        frame,
        hits: controls::all(),
        content_left: layout::sidebar_w() as i32,
        content_right: width as i32
            - if preview {
                layout::inspector_w() as i32
            } else {
                0
            },
    }
}

fn header(scene: &Scene, key: model::SortKey) -> &controls::Hit {
    scene
        .hits
        .iter()
        .find(|hit| hit.act == controls::Act::Sort(key))
        .expect("real column sort target")
}

/// Pixels in the box that differ from its most common (backdrop) pixel: any rendered glyph, anti-aliased or solid.
fn ink_pixels(scene: &Scene, left: i32, right: i32, top: i32, bottom: i32) -> usize {
    assert!(left < right && top < bottom);
    let (stride, _) = scene.frame.size_px();
    let mut seen = std::collections::HashMap::new();
    for y in scene.frame.px(top)..scene.frame.px(bottom) {
        for x in scene.frame.px(left)..scene.frame.px(right) {
            *seen.entry(scene.frame.pixels()[(y as u32 * stride + x as u32) as usize]).or_insert(0usize) += 1;
        }
    }
    let total: usize = seen.values().sum();
    total - seen.values().copied().max().unwrap_or(0)
}

fn glyph_pixels(
    scene: &Scene,
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
    colour: [u8; 3],
) -> usize {
    assert!(left < right && top < bottom);
    let (stride, height) = scene.frame.size_px();
    assert!(scene.frame.px(right) <= stride as i32 && scene.frame.px(bottom) <= height as i32);
    (scene.frame.px(top)..scene.frame.px(bottom))
        .flat_map(|y| (scene.frame.px(left)..scene.frame.px(right)).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            crate::px_near(scene.frame.pixels()[(y as u32 * stride + x as u32) as usize], rgb_to_u32(colour), 24)
        })
        .count()
}

#[test]
fn bl1224_review0516_full_windows_keep_filenames_next_to_icons() {
    for width in [1920, 1280, 960] {
        for preview in [false, true] {
            for theme in [Theme::dark(), Theme::light()] {
                for scale in [1.0, 1.25, 2.0] {
                    let scene = render(width, preview, scale, &theme);
                    let name = header(&scene, model::SortKey::Name);
                    let icon_right = scene.content_left + 16 + 24;
                    let name_start = name.x + 4; // hit target starts four pixels before its actual label
                    assert_eq!(name_start - icon_right, 8,
                        "width={width}, preview={preview}, scale={scale}: filename must follow the real 24px icon with an 8px gap");
                    assert!(glyph_pixels(&scene, name_start, name_start + 96,
                        name.y + name.h + 12, name.y + name.h + 30, crate::view::primary_text(&theme)) > 5, // BL5290: filenames are primary_text, not theme.fg
                        "width={width}, preview={preview}, scale={scale}: actual filename glyphs must render next to the icon");
                    if scale == 1.0 && theme.dark {
                        if let Ok(dir) = std::env::var("SANKASI_BL1224_REVIEW0516_DIR") {
                            write_scene(&scene, std::path::Path::new(&dir), width, preview);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn bl1224_review0516_metadata_remains_readable_in_maximized_and_tiled_windows() {
    for width in [1920, 1280, 960] {
        for preview in [false, true] {
            for theme in [Theme::dark(), Theme::light()] {
                for scale in [1.0, 1.25, 2.0] {
                    let scene = render(width, preview, scale, &theme);
                    // BL1362 supersedes always-visible Modified in a narrow inspector layout.
                    let pane_width = scene.content_right - scene.content_left;
                    // BL3806: packed-cell layout — use list_columns to determine which columns
                    // are actually present at this pane width, rather than hardcoded thresholds.
                    let (_, _size_x, type_x, mod_x, end) = view::list_columns(scene.content_left, pane_width);
                    let has_date = mod_x != end;
                    let has_type = type_x != mod_x && type_x != end;
                    let key = if has_date { model::SortKey::Date }
                        else if has_type { model::SortKey::Type } else { model::SortKey::Size };
                    for (optional, visible) in [(model::SortKey::Date, has_date),
                        (model::SortKey::Type, has_type)] {
                        assert_eq!(scene.hits.iter().any(|h| h.act == controls::Act::Sort(optional)), visible,
                            "width={width}, preview={preview}: {:?} visibility mismatch", optional);
                    }
                    let metadata = header(&scene, key);
                    let required = FontCache::new(13.0).measure(match key {model::SortKey::Date=>"Modified",model::SortKey::Type=>"Type",_=>"Size"}).ceil() as i32 + 21;
                    assert!(metadata.w >= required,
                        "width={width}, preview={preview}: Modified label and sort arrow need {required}px, got {}", metadata.w);
                    assert!(metadata.x >= scene.content_left && metadata.x + metadata.w <= scene.content_right,
                        "Modified must stay inside the list, clear of the inspector and window edge");
                    assert!(
                        glyph_pixels(
                            &scene,
                            metadata.x + 4,
                            metadata.x + metadata.w - 4,
                            metadata.y + 6,
                            metadata.y + 20,
                            if key == model::SortKey::Date {theme.fg} else {theme.token("mut").unwrap_or(theme.mut_)}
                        ) > 5,
                        "Visible metadata header glyphs must be visible"
                    );
                    let (l, r, t, b) = (metadata.x + 4, metadata.x + metadata.w - 4, metadata.y + metadata.h + 12, metadata.y + metadata.h + 30);
                    // Real cell text, not an exact-ink count: at scale 1 the number of fully solid pixels depends on the
                    // digits of the clock ("Today, 10:21"), so it flips with the minute. Count every pixel that is not the
                    // backdrop instead (the backdrop is the most common pixel of the cell).
                    assert!(
                        ink_pixels(&scene, l, r, t, b) > 20,
                        "width={width}, preview={preview}, scale={scale}: actual metadata glyphs must be visible"
                    );
                }
            }
        }
    }
}

fn write_scene(scene: &Scene, dir: &std::path::Path, width: u32, preview: bool) {
    std::fs::create_dir_all(dir).unwrap();
    let label = match width {1920=>"maximized",1280=>"1280",_=>"tiled"};
    let path = dir.join(format!(
        "{label}{}.png",
        if preview { "-preview" } else { "" }
    ));
    let (w, h) = scene.frame.size_px();
    let mut bytes = Vec::with_capacity((w * h * 3) as usize);
    for &pixel in scene.frame.pixels() {
        bytes.extend_from_slice(&sankasi_toolkit::render::u32_to_rgb(pixel));
    }
    let mut png = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
    png.set_color(png::ColorType::Rgb);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()
        .unwrap()
        .write_image_data(&bytes)
        .unwrap();
}
