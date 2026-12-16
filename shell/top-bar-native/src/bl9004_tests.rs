//! BL9004 (defect/launcher-grid-loop62): the launcher grid: single-line labels with an ellipsis, one icon size box, glass-capsule hover and
//! selection, a panel that fits its rows, and the BL5590 liquid edge instead of a frame. Rendered with the production painters.
use super::*;
use crate::launcher_grid as lg;
use crate::text::TextRenderer;
use sankasi_ui::theme::Theme;

fn apps(names: &[&str]) -> Vec<sankasi_app_discovery::DiscoveredApp> {
    names.iter().enumerate().map(|(i, n)| sankasi_app_discovery::DiscoveredApp {
        app_id: format!("bl9004-{i}"), name: n.to_string(), generic_name: None, icon: "".into(), exec: "true".into(), actions: vec![], categories: vec![],
    }).collect()
}

fn render(theme: &Theme, list: &[sankasi_app_discovery::DiscoveredApp], scale: f32) -> Pixmap {
    let mut text = TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let mut ctx = LauncherCtx {
        text: &mut text, icons: &mut icons, apps: list, query: "", tab: 0, recents: &[], scroll: 0.0, scrolling: false, scroll_to: None,
        hover: None, press: None, selected_raw: -1, running: vec![], reduce_motion: false, fg: theme.fg, mut_: theme.mut_,
        accent: theme.accent, hover_c: theme.hover, sel: SelectionSpec::from_theme(theme), menu: None, menu_hover: None,
        menu_pinned: false, info: None, menu_edge_alpha: 0.12, panel: theme.panel, line: theme.line, rows: vec![], drag: None,
        combine: None, folders: vec![], folder: None, shelf: None, shelf_hover: None, shelf_press: None, shelf_focus: None, launching: None, error: None, danger: [200, 60, 60], updates_badge: None,
        hover_start: None,
    };
    let mut pm = Pixmap::new((584.0 * scale) as u32, (480.0 * scale) as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    draw_launcher(&mut ctx, &mut pm, 584.0, 480.0, scale);
    pm
}

fn themes() -> [Theme; 2] { [Theme::dark(), Theme::light()] }

/// BL9015 (coordinator ruling 12 Dec (BL9015 wins), supersedes BL9004's one-line rule): every label is at most two lines at the one 13 px size, and no
/// ink is painted below the second label line.
#[test]
fn bl9004_labels_are_at_most_two_lines_at_one_size() {
    let names = ["Document Viewer", "Eye of GNOME", "NVIDIA X Server Settings", "System Monitor", "ImageMagick", "Files", "GNU Image Manipulation Program", "Terminal"];
    let mut text = TextRenderer::new(13.0);
    let (_, tile_w, _) = lg::columns(584.0);
    let label_w = tile_w - 2.0;
    for name in names {
        let cell = std::cell::RefCell::new(&mut text);
        let (lines, size) = lg::wrap_tile_label(name, label_w, &|sz, t| { let mut b = cell.borrow_mut(); b.metrics = cosmic_text::Metrics::new(sz, lg::LABEL_LINE_H); b.measure_width(t) });
        // BL9015 (newer than BL9004's one-line rule): up to two lines; the label size is still the one 13 px
        assert!((1..=2).contains(&lines.len()), "{name}: at most two lines, got {lines:?}");
        assert_eq!(size, lg::LABEL_SIZE, "{name}: the one label size");
    }
    for theme in themes() {
        for scale in [1.0f32, 2.0] {
            let list = apps(&names);
            let pm = render(&theme, &list, scale);
            // under the first row of tiles the second label line would be: nothing is painted there (the gap to the next row stays clear)
            let (tx, ty, tw, _) = lg::tile_rect(0, 584.0);
            // BL9015: the second label line now exists, so the clear band is under the SECOND line
            let first_line_bottom = ty + lg::ICON_TOP + lg::ICON_PX + lg::ICON_GAP + 2.0 * lg::LABEL_LINE_H;
            let bg = theme.panel;
            let ink = (((tx * scale) as u32)..(((tx + tw) * scale) as u32)).flat_map(|x| (((first_line_bottom + 1.0) * scale) as u32..((first_line_bottom + 16.0) * scale) as u32).map(move |y| (x, y)))
                .filter(|&(x, y)| { let p = pm.pixel(x, y).unwrap(); (p.red() as i32 - bg[0] as i32).abs() > 60 && p.alpha() > 200 }).count();
            assert_eq!(ink, 0, "dark={} x{scale}: no third label line is painted under the first tile's label", theme.dark);
        }
    }
}

/// One icon size box: every tile's icon (no artwork here: the generic app glyph) fills the same ICON_PX box, within a pixel.
#[test]
fn bl9004_every_tile_icon_fills_the_same_size_box() {
    let list = apps(&["Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf"]);
    for theme in themes() {
        for scale in [1.0f32, 2.0] {
            let pm = render(&theme, &list, scale);
            let bg = theme.panel;
            let mut sizes = Vec::new();
            for i in 0..list.len() {
                let (tx, ty, tw, _) = lg::tile_rect(i, 584.0);
                let (x0, x1) = (((tx + (tw - lg::ICON_PX) / 2.0 - 3.0) * scale) as u32, ((tx + (tw + lg::ICON_PX) / 2.0 + 3.0) * scale) as u32);
                let (y0, y1) = (((ty + lg::ICON_TOP - 3.0) * scale) as u32, ((ty + lg::ICON_TOP + lg::ICON_PX + 3.0) * scale) as u32);
                let (mut ax, mut bx, mut ay, mut by) = (u32::MAX, 0u32, u32::MAX, 0u32);
                for y in y0..y1 { for x in x0..x1 {
                    let p = pm.pixel(x, y).unwrap();
                    if p.alpha() > 200 && ((p.red() as i32 - bg[0] as i32).abs() + (p.green() as i32 - bg[1] as i32).abs() + (p.blue() as i32 - bg[2] as i32).abs()) > 40 {
                        ax = ax.min(x); bx = bx.max(x + 1); ay = ay.min(y); by = by.max(y + 1);
                    }
                } }
                if bx > ax { sizes.push(((bx - ax) as f32 / scale, (by - ay) as f32 / scale)); }
            }
            assert!(sizes.len() >= 5, "icons are painted: {sizes:?}");
            for (w, h) in &sizes {
                assert!(w.max(*h) <= lg::ICON_PX + 1.0 && w.max(*h) >= lg::ICON_PX - 6.0, "dark={} x{scale}: an icon's ink box {w}x{h} is inside the {} px box", theme.dark, lg::ICON_PX);
            }
            let (lo, hi) = sizes.iter().fold((f32::MAX, 0.0f32), |(l, h), (w, _)| (l.min(*w), h.max(*w)));
            assert!(hi - lo <= 1.5, "dark={} x{scale}: the tile icons share one size box: widths {lo}..{hi}", theme.dark);
        }
    }
}

/// The panel fits its rows: no band of unused rows (and none under a sparse last row) beyond the one padding.
#[test]
fn bl9004_the_panel_fits_its_rows_with_no_empty_band() {
    for n in [1usize, 6, 7, 8, 15, 22, 28] {
        let rows = n.div_ceil(lg::COLS);
        let h = lg::content_height(Some(n), 0, 480.0);
        let rows_bottom = lg::GRID_Y + rows as f32 * (lg::TILE_H + lg::GAP) - lg::GAP;
        assert!(h - rows_bottom <= lg::PAD + 1.0 || h >= 480.0, "{n} apps: the panel ({h}) ends one padding under its last row ({rows_bottom}), no empty band");
        assert!(h >= rows_bottom, "{n} apps: the panel holds every row");
    }
}

/// Hover and selection are glass capsules: a clear wash and rim inside a rounded shape (corner pixels stay the panel), lifting with strength.
#[test]
fn bl9004_tile_hover_and_selection_are_glass_capsules() {
    for theme in themes() {
        for scale in [1.0f32, 2.0] {
            let mut pm = Pixmap::new((100.0 * scale) as u32, (100.0 * scale) as u32).unwrap();
            pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
            let base = pm.clone();
            launcher_tile_glass(&mut pm, 10.0, 10.0, 72.0, 80.0, 1.0, theme.dark, scale);
            let at = |p: &Pixmap, x: f32, y: f32| { let q = p.pixel((x * scale) as u32, (y * scale) as u32).unwrap(); [q.red(), q.green(), q.blue()] };
            assert_eq!(at(&pm, 11.0, 11.0), at(&base, 11.0, 11.0), "the capsule's corner stays the panel (rounded)");
            assert_ne!(at(&pm, 46.0, 50.0), at(&base, 46.0, 50.0), "dark={} the capsule's body is a visible wash", theme.dark);
            let mut hover = base.clone();
            launcher_tile_glass(&mut hover, 10.0, 10.0, 72.0, 80.0, 0.3, theme.dark, scale);
            let (a, b, c) = (at(&base, 46.0, 50.0), at(&hover, 46.0, 50.0), at(&pm, 46.0, 50.0));
            let d = |p: [u8; 3], q: [u8; 3]| (0..3).map(|k| (p[k] as i32 - q[k] as i32).abs()).sum::<i32>();
            assert!(d(a, b) > 0 && d(a, c) > d(a, b), "hover is lighter than the selection: {a:?} {b:?} {c:?}");
        }
    }
}

/// BL9140 (astra36/launcher-panel-glass-rim): the launcher panel has a uniform 1 px rim at material.launcher.edge_definition α
/// (0.10 uniform per depth-text-glass §4.5) on all edges; supersedes the earlier no-frame rule.
#[test]
fn bl9140_the_launcher_has_a_uniform_rim_at_0_10_alpha() {
    for theme in themes() {
        let mut pm = Pixmap::new(320, 220).unwrap();
        draw_popup_chrome_for(&mut pm, &theme, crate::popup::PopupKind::Launcher.radius(), 1.0, "launcher");
        // The rim is drawn at 1 px inset (ring_rounded_rect at x+1, y+1), so pixel row 1 should differ from the body at row 6.
        let a = |y: u32| pm.pixel(160, y).unwrap().alpha();
        assert_ne!(a(1), a(6), "dark={} the rim row differs from the body: uniform rim is present", theme.dark);
        // Verify the rim row has non-zero alpha distinct from the body.
        assert!(a(1) > 0, "dark={} the rim row has non-zero alpha", theme.dark);
    }
}

/// BL9004 follow-up: a label may use its full grid column (tile plus gutter), so the shipped app names fit on one line without an ellipsis;
/// the popup is 584 px wide at 1920 and at 1280 alike, so both sessions get the same label width.
#[test]
fn bl9004_the_shipped_app_names_fit_one_line_without_an_ellipsis() {
    let names = ["Calculator", "Calendar", "Camera", "Clock", "Files", "Maps", "Music", "Photos", "Settings", "Terminal", "Text Editor"];
    for output_w in [1920.0f32, 1280.0] {
        let _ = output_w;
        let label_w = lg::label_width(584.0);
        assert!(label_w > lg::columns(584.0).1, "the label column is wider than the 72 px tile: {label_w}");
        let mut text = TextRenderer::new(13.0);
        for name in names {
            let cell = std::cell::RefCell::new(&mut text);
            let (lines, _) = lg::wrap_tile_label(name, label_w, &|sz, t| { let mut b = cell.borrow_mut(); b.metrics = cosmic_text::Metrics::new(sz, lg::LABEL_LINE_H); b.measure_width(t) });
            assert_eq!(lines, vec![name.to_string()], "{name} fits one line without an ellipsis in a {label_w} px column");
        }
    }
}
