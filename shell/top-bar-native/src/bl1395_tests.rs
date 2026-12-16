//! BL1395: match full production launcher pixels against independently shaped
//! 13 px Inter, inferring the baseline from the best matching raster position.
use super::*;
use crate::{launcher_grid as lg, text::TextRenderer};
use sankasi_ui::theme::Theme;
const INK: [u8; 3] = [31, 177, 119];
const NAMES: [&str; 7] = [
    "Agp",
    "Agp utilities with a very long descriptive name",
    "AgpSettingsWithoutSpaces",
    "Agp\nmulti\tline",
    "Cafe\u{301} applications",
    "中文应用程序与设置",
    "مصمم الرسومات والتطبيقات",
];
#[derive(Clone, Copy, Debug)]
enum Mode {
    Grid,
    Folder,
    Drag,
    Recent,
}
#[derive(Clone)]
struct Tile {
    rect: (f32, f32, f32, f32),
    label: String,
    max_width: f32,
}

fn render(theme: &Theme, scale: f32, mode: Mode, blank: bool, icon: &str) -> (Pixmap, Vec<Tile>) {
    let apps: Vec<_> = NAMES
        .iter()
        .enumerate()
        .map(|(i, label)| sankasi_app_discovery::DiscoveredApp {
            app_id: format!("bl1395-{i}"),
            name: if blank {
                String::new()
            } else {
                label.to_string()
            },
            generic_name: None,
            icon: icon.into(),
            exec: "true".into(),
            actions: vec![],
            categories: vec![],
        })
        .collect();
    let ordered = lg::view_apps(&apps, "", 0, &[]);
    let mut tiles: Vec<_> = ordered
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let r = lg::tile_rect(i, 584.0);
            Tile {
                rect: r,
                label: a.name.clone(),
                max_width: r.2 - 2.0,
            }
        })
        .collect();
    let members: Vec<_> = apps
        .iter()
        .map(|a| (a.name.clone(), a.icon.clone(), a.app_id.clone()))
        .collect();
    let mut text = TextRenderer::new(19.0); // caller metrics must not leak into labels
    let mut icons = crate::app_icons::IconCache::default();
    let empty = [];
    let mut ctx = LauncherCtx {
        text: &mut text,
        icons: &mut icons,
        apps: if matches!(mode, Mode::Folder | Mode::Recent) {
            &empty
        } else {
            &apps
        },
        query: "",
        tab: 0,
        recents: &[],
        scroll: 0.0,
        scrolling: false, scroll_to: None,
        hover: None,
        press: None,
        selected_raw: -1,
        running: vec![],
        reduce_motion: true,
        fg: theme.fg,
        mut_: theme.mut_,
        accent: theme.accent,
        hover_c: theme.hover,
        sel: SelectionSpec::from_theme(theme),
        menu: None,
        menu_hover: None,
        menu_pinned: false,
        info: None,
        menu_edge_alpha: 0.12,
        panel: theme.panel,
        line: theme.line,
        rows: vec![],
        drag: None,
        combine: None,
        folders: vec![],
        folder: None,
        shelf: None,
        shelf_hover: None,
        shelf_press: None, shelf_focus: None, launching: None, error: None, danger: [200, 60, 60], updates_badge: None,
        hover_start: None,
    };
    match mode {
        Mode::Grid => {}
        Mode::Drag => {
            let r = tiles[0].rect;
            tiles[0].rect = (300.0 - r.2 / 2.0, 330.0 - r.3 / 2.0, r.2, r.3);
            ctx.drag = Some((0, 300.0, 330.0));
        }
        Mode::Folder => {
            let panel = lg::folder_panel_rect(584.0, 480.0, members.len());
            tiles = members
                .iter()
                .enumerate()
                .map(|(i, (name, ..))| {
                    let r = lg::folder_member_rect(i, panel);
                    Tile {
                        rect: r,
                        label: name.clone(),
                        max_width: 74.0,
                    }
                })
                .collect();
            ctx.folder = Some(FolderView {
                name: "Tools".into(),
                members,
                t: 1.0,
                origin: (280.0, 200.0),
                rename: None,
                hover: None,
                press: None,
                drag: None,
                motion: None,
                fade: 1.0,
            });
        }
        Mode::Recent => {
            let (x, w, gap) = lg::columns(584.0);
            let rects: Vec<_> = (0..7)
                .map(|i| (x + i as f32 * (w + gap), 300.0, w, 64.0))
                .collect();
            tiles = members
                .iter()
                .zip(&rects)
                .map(|((name, ..), &r)| Tile {
                    rect: r,
                    label: name.clone(),
                    max_width: r.2 - 6.0,
                })
                .collect();
            ctx.shelf = Some((
                lg::Shelf {
                    divider_y: 266.0,
                    header_y: 274.0,
                    tiles: rects,
                    clear: (452.0, 272.0, 104.0, 22.0),
                },
                members,
            ));
        }
    }
    let mut pm = Pixmap::new((584.0 * scale) as u32, (480.0 * scale) as u32).unwrap();
    pm.fill(skia_color(theme.panel, 1.0));
    draw_launcher(&mut ctx, &mut pm, 584.0, 480.0, scale);
    (pm, tiles)
}

fn fitted(text: &mut TextRenderer, input: &str, width: f32) -> String {
    let input = input.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.measure_width(&input) <= width {
        return input;
    }
    // BL9015 (newer): a name too long for its line is shortened in the MIDDLE (head, an ellipsis, tail). Independent oracle: the longest head+tail that fits.
    let chars: Vec<char> = input.chars().collect();
    (2..chars.len())
        .rev()
        .map(|keep| {
            let (head, tail) = (keep - keep / 2, keep / 2);
            format!("{}…{}", chars[..head].iter().collect::<String>().trim_end(), chars[chars.len() - tail..].iter().collect::<String>().trim_start())
        })
        .find(|s| text.measure_width(s) <= width)
        .unwrap_or_else(|| "…".into())
}
/// The compact Recent tiles keep one line with a plain end ellipsis (`fit_one_line_label`); independent oracle: the longest prefix that fits.
fn fitted_end(text: &mut TextRenderer, input: &str, width: f32) -> String {
    let input = input.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.measure_width(&input) <= width {
        return input;
    }
    input.char_indices().map(|(i, _)| format!("{}…", input[..i].trim_end())).filter(|s| text.measure_width(s) <= width).last().unwrap_or_else(|| "…".into())
}
fn icon_bounds(pm: &Pixmap, r: (f32, f32, f32, f32), scale: f32) -> (u32, u32, u32, u32) {
    let mut points = Vec::new();
    for y in (r.1 * scale).floor() as u32..((r.1 + 45.0) * scale).ceil() as u32 {
        for x in (r.0 * scale).floor() as u32..((r.0 + r.2) * scale).ceil() as u32 {
            let p = pm.pixel(x, y).unwrap();
            if [p.red(), p.green(), p.blue(), p.alpha()] == [INK[0], INK[1], INK[2], 255] {
                points.push((x, y));
            }
        }
    }
    assert!(!points.is_empty(), "real icon pixels must be painted");
    (
        points.iter().map(|p| p.0).min().unwrap(),
        points.iter().map(|p| p.1).min().unwrap(),
        points.iter().map(|p| p.0).max().unwrap() + 1,
        points.iter().map(|p| p.1).max().unwrap() + 1,
    )
}

#[test]
fn bl1395_full_launcher_has_13px_labels_on_shared_baselines() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("Sankasi")).unwrap();
    let icon = root.path().join("Sankasi/square.svg");
    std::fs::write(&icon,r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><path fill="#1fb177" d="M0 0h32v32H0z"/></svg>"##).unwrap();
    let mut measurements = Vec::new();
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            for mode in [Mode::Grid, Mode::Folder, Mode::Drag, Mode::Recent] {
                let (actual, tiles) = render(&theme, scale, mode, false, icon.to_str().unwrap());
                let (blank, _) = render(&theme, scale, mode, true, icon.to_str().unwrap());
                let mut oracle = TextRenderer::new(13.0);
                let mut row_baselines = std::collections::BTreeMap::new();
                for tile in &tiles {
                    let bounds = icon_bounds(&actual, tile.rect, scale);
                    assert_eq!(
                        (bounds.2 - bounds.0, bounds.3 - bounds.1),
                        ((32.0 * scale) as u32, (32.0 * scale) as u32),
                        "actual icons remain 32 logical px"
                    );
                    let shown = if matches!(mode, Mode::Recent) { fitted_end(&mut oracle, &tile.label, tile.max_width) } else { fitted(&mut oracle, &tile.label, tile.max_width) };
                    assert!(!shown.contains(['\n', '\r', '\t']));
                    let normalized = tile.label.split_whitespace().collect::<Vec<_>>().join(" ");
                    if oracle.measure_width(&normalized) > tile.max_width {
                        assert!(shown.contains('…'));
                    }
                    let buffer = oracle.shape_line(&shown);
                    let advance = buffer
                        .layout_runs()
                        .map(|r| r.line_w)
                        .fold(0.0_f32, f32::max);
                    let center = (bounds.0 + bounds.2) as f32 / 2.0;
                    let ox = (center - advance * scale / 2.0).round() as i32;
                    // 8 px icon/text gap, body 13/18, baseline centred in its 18 px box.
                    // Icon bounds are measured above; tolerate their fractional rounding.
                    let baseline = (bounds.3 as f32 + 20.9 * scale).round() as i32;
                    let x0 = (tile.rect.0 * scale).floor() as u32;
                    let x1 = ((tile.rect.0 + tile.rect.2) * scale).ceil() as u32;
                    let y0 = bounds.3 + (4.0 * scale) as u32;
                    let y1 = ((tile.rect.1 + tile.rect.3) * scale).ceil() as u32;
                    let mut ink_pixels = 0;
                    for y in y0..y1 {
                        for x in x0..x1 {
                            let a = actual.pixel(x, y).unwrap();
                            let b = blank.pixel(x, y).unwrap();
                            if a.red()
                                .abs_diff(b.red())
                                .max(a.green().abs_diff(b.green()))
                                .max(a.blue().abs_diff(b.blue()))
                                > 2
                            {
                                ink_pixels += 1;
                            }
                        }
                    }
                    assert!(ink_pixels > 10, "every label must paint readable glyph ink");
                    // BL1705 supersedes the one-line rule for the grid, folder and drag tiles: a name that needs two lines
                    // (or a smaller size to keep a long word whole) is laid out by `wrap_tile_label` and checked by the BL1705
                    // tests. Everything that still renders as one body-size line, and the Recent tiles, keep the exact glyph
                    // comparison below.
                    if !matches!(mode, Mode::Recent) {
                        let saved = oracle.metrics;
                        let cell = std::cell::RefCell::new(&mut oracle);
                        let (lines, size) = lg::wrap_tile_label(&normalized, tile.max_width, &|sz, t| {
                            let mut o = cell.borrow_mut();
                            o.metrics = cosmic_text::Metrics::new(sz, 18.0);
                            o.measure_width(t)
                        });
                        drop(cell);
                        oracle.metrics = saved;
                        if lines.len() > 1 || size != lg::LABEL_SIZE || lines.iter().any(|l| l.contains('…')) {
                            assert!(lines.len() <= 2, "{:?}: at most two lines", tile.label);
                            continue;
                        }
                    }
                    let mut best = (u8::MAX, 0);
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let mut expected = blank.clone();
                            oracle.draw_buffer_scaled(
                                &mut expected,
                                &buffer,
                                ox + dx,
                                baseline + dy,
                                theme.fg,
                                scale,
                            );
                            let mut error = 0;
                            for y in y0..y1 {
                                for x in x0..x1 {
                                    let a = actual.pixel(x, y).unwrap();
                                    let b = expected.pixel(x, y).unwrap();
                                    for delta in [
                                        a.red().abs_diff(b.red()),
                                        a.green().abs_diff(b.green()),
                                        a.blue().abs_diff(b.blue()),
                                        a.alpha().abs_diff(b.alpha()),
                                    ] {
                                        error = error.max(delta);
                                    }
                                }
                            }
                            if error < best.0 {
                                best = (error, baseline + dy);
                            }
                        }
                    }
                    assert!(best.0<=2,"{mode:?} dark={} scale={scale}, label={:?}: real glyphs differ from one-line 13 px rendering (max error {}), expected {:?}",theme.dark,tile.label,best.0,shown);
                    if let Some(previous) = row_baselines.insert(bounds.1, best.1) {
                        assert_eq!(
                            best.1, previous,
                            "row labels must have one measured baseline"
                        );
                    }
                    measurements.push(serde_json::json!({"dark":theme.dark,"scale":scale,"mode":format!("{mode:?}"),"label":tile.label,"shown":shown,"baseline":best.1,"icon_box":[bounds.0,bounds.1,bounds.2,bounds.3],"max_pixel_error":best.0,"ink_pixels":ink_pixels}));
                }
                if let Ok(dir) = std::env::var("BL1395_RENDER_DIR") {
                    std::fs::create_dir_all(&dir).unwrap();
                    if scale == 2.0 {
                        actual
                            .save_png(format!(
                                "{dir}/{}-{mode:?}-2x.png",
                                if theme.dark { "dark" } else { "light" }
                            ))
                            .unwrap();
                    }
                    std::fs::write(
                        format!("{dir}/measurements.json"),
                        serde_json::to_vec_pretty(&measurements).unwrap(),
                    )
                    .unwrap();
                }
            }
        }
    }
}
