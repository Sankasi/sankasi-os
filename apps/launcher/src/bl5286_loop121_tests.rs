//! BL5286 (defect/01-desktop, loop #121 of the design review 2026-12-17-2046): the four launcher-grid defects the
//! reviewer named on `01-desktop.png` — "Long application names crowd neighbouring cells; Terminal has no caption.
//! Glossy icon tiles, freeform Firefox/GIMP artwork and flat symbols lack a coherent optical scale. The lone final
//! icon leaves the lower grid unbalanced." — pinned on the shipped painter's own pixels.
//!
//! The reviewed build (g0fd5855) carries the same painter as main, so every case below is a live defect: the tests
//! render `draw_frame_with_opacity` with the capture's app list and read the grid the painter recorded
//! (`last_frame_grid`), then measure the frame's pixels.

use super::*;
use sankasi_ui::theme::Theme;

const W: u32 = 1280;
const H: u32 = 800;

fn app(i: usize, name: &str, generic: Option<&str>) -> AppEntry {
    AppEntry {
        app_id: format!("app{i:02}"),
        name: name.into(),
        generic_name: generic.map(|g| g.to_string()),
        icon_png: None,
        instance_count: 0,
        update_count: 0,
    }
}

/// The capture's list: 22 installed apps in the order the grid showed them, Terminal last on a row of its own.
fn capture_apps() -> Vec<AppEntry> {
    let names = [
        "App Store",
        "Calendar",
        "Camera",
        "Clock",
        "Document Viewer",
        "Eye of GNOME",
        "Files",
        "Firefox ESR",
        "GNU Image Manipulation Program",
        "Htop",
        "Image Viewer",
        "ImageMagick q16",
        "Logs Viewer",
        "Maps",
        "Music",
        "NVIDIA X Server Settings",
        "Photos",
        "Settings",
        "System Monitor",
        "Text Editor",
        "Weather",
        "Terminal",
    ];
    names.iter().enumerate().map(|(i, n)| app(i, n, None)).collect()
}

/// A Terminal whose discovery handed back an empty GenericName (the capture machine's shape): the name must still
/// reach the tile.
fn terminal_with_empty_generic() -> AppEntry {
    AppEntry {
        app_id: "sankasi-terminal".into(),
        name: "Terminal".into(),
        generic_name: Some(String::new()),
        icon_png: None,
        instance_count: 4,
        update_count: 0,
    }
}

fn rgb(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = buf.size();
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32) as usize * w as usize + x as usize])
}

/// How many pixels of a rectangle differ from the card's own colour.
fn ink(buf: &Renderer, card: [u8; 3], x0: i32, y0: i32, w: u32, h: u32) -> usize {
    let mut n = 0;
    for y in y0..y0 + h as i32 {
        for x in x0..x0 + w as i32 {
            let c = rgb(buf, x, y);
            if (0..3).any(|k| (c[k] as i32 - card[k] as i32).abs() > 24) {
                n += 1;
            }
        }
    }
    n
}

/// One settled frame plus the grid the shipped painter recorded for it.
fn frame(theme: &Theme, apps: &[AppEntry], page: usize) -> (Renderer, FrameGrid) {
    GRID_PAGE.with(|p| p.set(page));
    let uses = std::collections::HashMap::new();
    let mut buf = Renderer::new(W, H);
    let mut last_h = 0;
    for _ in 0..60 {
        draw_frame_with_opacity(&mut buf, theme, apps, "", 0, FocusRegion::Results, CategoryFilter::All, 1.0, &uses, false);
        let h = last_frame_grid().map_or(0, |g| g.card_h);
        if h > 0 && h == last_h {
            break;
        }
        last_h = h;
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let grid = last_frame_grid().expect("the shipped painter records the grid it laid out");
    (buf, grid)
}

/// The capture's first defect: a tile with an empty GenericName lost its caption entirely ("Terminal has no
/// caption"). Every tile the painter draws shows its name, whatever shape discovery handed back.
#[test]
fn bl5286_every_tile_keeps_its_caption_even_with_an_empty_generic_name() {
    for theme in [Theme::dark(), Theme::light()] {
        let look = if theme.dark { "dark" } else { "light" };
        let card = launcher_card_body(theme.dark);
        let apps = capture_apps();
        let (buf, grid) = frame(&theme, &apps, 0);
        for &(i, tx, ty) in &grid.tiles {
            let caption_top = ty + 12 + 48 + 4;
            let name_ink = ink(&buf, card, tx, caption_top, 72, 16);
            assert!(
                name_ink > 20,
                "{look}: tile {i} ({}) shows no caption — {name_ink} px of ink in its band {caption_top}..{}",
                apps[i].name,
                caption_top + 16
            );
        }
        // and the empty-GenericName Terminal itself, on a grid of its own
        let solo = vec![terminal_with_empty_generic()];
        let (buf, grid) = frame(&theme, &solo, 0);
        let &(i, tx, ty) = grid.tiles.first().expect("the Terminal tile is drawn");
        let caption_top = ty + 12 + 48 + 4;
        let name_ink = ink(&buf, card, tx, caption_top, 72, 16);
        assert!(
            name_ink > 20,
            "{look}: a Terminal with an empty GenericName shows no caption — {name_ink} px of ink; the tile must fall back to its Name"
        );
    }
}

/// "Long application names crowd neighbouring cells": a long name wraps at word boundaries inside its own tile —
/// every whole word of the name on a line that fits the tile's label width, no line cut with an ellipsis while the
/// name still fits the tile's caption band, and the caption stack inside the tile's own 88 px.
#[test]
fn bl5286_long_names_wrap_inside_their_tile_and_never_crowd_a_neighbour() {
    for theme in [Theme::dark(), Theme::light()] {
        let look = if theme.dark { "dark" } else { "light" };
        let card = launcher_card_body(theme.dark);
        let font = sankasi_toolkit::text::FontCache::with_weight(11.0, 600);
        let max_label_w = 72u32.saturating_sub(8) as f32;
        for long in [
            "GNU Image Manipulation Program",
            "NVIDIA X Server Settings",
            "ImageMagick q16",
        ] {
            let lines = tile_label_lines(long, &font, max_label_w);
            assert_eq!(lines.join(" "), long, "{look}: {long:?} wrapped into fragments — every whole word must survive");
            assert!(lines.len() <= 4, "{look}: {long:?} took {} lines", lines.len());
            for (k, l) in lines.iter().enumerate() {
                assert!(
                    font.measure(l) <= max_label_w,
                    "{look}: line {} of {long:?} measures {} px, over the tile's {} px label width",
                    k + 1,
                    font.measure(l),
                    max_label_w
                );
                assert!(!l.contains('\u{2026}'), "{look}: {long:?} line {} is cut ({l:?})", k + 1);
            }
        }
        // on the shipped pixels: the caption stack of the two long-named tiles stays inside the tile's own band
        let apps = capture_apps();
        let (buf, grid) = frame(&theme, &apps, 0);
        for &(i, tx, ty) in &grid.tiles {
            let caption_top = ty + 12 + 48 + 4;
            let caption_bottom = ty + 88;
            // nothing of this tile's caption may land in the next row's band (the row below starts at ty + 88)
            let below = ink(&buf, card, tx, caption_bottom, 72, 12);
            let own = ink(&buf, card, tx, caption_top, 72, (caption_bottom - caption_top) as u32);
            assert!(own > 20, "{look}: tile {i} ({}) has no caption ink", apps[i].name);
            assert!(
                below == 0 || grid.tiles.iter().any(|&(_, nx, ny)| ny == caption_bottom && nx == tx),
                "{look}: tile {i} ({}) paints {below} px of caption into the neighbouring row",
                apps[i].name
            );
        }
    }
}

/// "The lone final icon leaves the lower grid unbalanced": walking the painter's page cut (bl5286_page_slice) over the
/// pages of a list, no page holds a single tile (except a list of one) and every tile is drawn exactly once.
#[test]
fn bl5286_no_page_ends_in_a_lone_tile() {
    let cols = 5usize;
    for per_page in [cols, cols * 4, cols * 8] {
        for n in [0usize, 1, per_page, per_page + 1, per_page + 2, 2 * per_page - 1, 2 * per_page + 1, 3 * per_page + 1, 5 * per_page + 3] {
            let mut seen: Vec<usize> = Vec::new();
            let mut page = 0;
            loop {
                let (start, end) = bl5286_page_slice(n, per_page, cols, page);
                assert!(start <= end, "n={n}, per_page={per_page}, page {page}: empty slice");
                seen.extend(start..end);
                assert!(
                    end - start >= 2 || n <= per_page || n == 0,
                    "n={n}, per_page={per_page}: page {page} holds {} tile(s) — the lone final icon",
                    end - start
                );
                page += 1;
                assert!(page < 64, "n={n}, per_page={per_page}: the page walk never covers the list");
                if end >= n || end <= start {
                    break;
                }
            }
            assert_eq!(seen.len(), n, "n={n}, per_page={per_page}: the pages drew {} of {} tiles", seen.len(), n);
            let mut uniq = seen.clone();
            uniq.sort_unstable();
            uniq.dedup();
            assert_eq!(uniq.len(), seen.len(), "n={n}, per_page={per_page}: a tile is drawn twice");
        }
    }
}

/// "Glossy icon tiles, freeform Firefox/GIMP artwork and flat symbols lack a coherent optical scale": the shipped
/// painter scales a cached PNG into the tile's optical box — the icon slot (48 px, or 40 px for a recent tile) less
/// its 8 px safe inset — centred in the slot, one scale for both axes, nearest-neighbour.
#[test]
fn bl5286_cached_artwork_is_scaled_into_the_optical_box() {
    let src = include_str!("main.rs");
    let site = src.find("let mut rendered_cached_icon = false;").expect("the shipped painter's icon path");
    let body = &src[site..site + 6000];
    assert!(body.contains("let art_box = (tile_icon_size as i32 - 8).max(8);"), "artwork must fill the icon slot less its 8 px inset");
    assert!(body.contains("let scale = art_box as f32 / src_w.max(src_h) as f32;"), "one scale for both axes keeps the artwork's aspect");
    assert!(body.contains("let dx0 = tx + icon_offset_x + (tile_icon_size as i32 - dw as i32) / 2;"), "the scaled artwork is centred in the slot");
    assert!(body.contains("(py as f32 / scale) as u32"), "nearest-neighbour sampling");
}
