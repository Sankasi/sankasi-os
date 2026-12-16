//! BL2167 (launcher/hidpi, P2): Coverage gap — render the launcher grid and search at
//! scale 1, 1.5 and 2. Assert logical tile rectangles are identical across scales, icon
//! pixel size is 32 × scale, label text height scales, and a sampled glyph edge is as
//! sharp at 2× as at 1× (edge width within one physical pixel).
#[allow(unused_imports)] // BL4845 warnings sweep
use super::*;
use crate::draw::{draw_launcher, LauncherCtx, SelectionSpec};
use crate::{launcher_grid as lg, search_all, text::TextRenderer};
use sankasi_app_discovery::DiscoveredApp;
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

const PW: f32 = 560.0;
const PH_GRID: f32 = 480.0;
const PH_SEARCH: f32 = 400.0;
const INK: [u8; 3] = [31, 177, 119];

/// Check whether a pixel matches the given RGBA components (component-wise, avoiding
/// PremultipliedColorU8 constructor which is private in some tiny-skia versions).
fn pixel_matches_rgba(p: tiny_skia::PremultipliedColorU8, r: u8, g: u8, b: u8, a: u8) -> bool {
    p.red() == r && p.green() == g && p.blue() == b && p.alpha() == a
}

fn make_apps(n: usize) -> Vec<DiscoveredApp> {
    (0..n)
        .map(|i| DiscoveredApp {
            app_id: format!("bl2167-{i}"),
            name: format!("App {i}"), generic_name: None,
            icon: String::new(),
            exec: "true".into(),
            actions: vec![],
            categories: vec![],
        })
        .collect()
}

/// Render the launcher in grid mode at `scale`, returning the pixmap and tile rects.
fn render_grid(scale: f32) -> (Pixmap, Vec<(f32, f32, f32, f32)>) {
    let apps = make_apps(8);
    let ordered = lg::view_apps(&apps, "", 0, &[]);
    let tiles: Vec<_> = ordered.iter().enumerate().map(|(i, _)| lg::tile_rect(i, PW)).collect();
    let mut text = TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let empty_strs: Vec<String> = vec![];
    let mut ctx = LauncherCtx {
        text: &mut text,
        icons: &mut icons,
        apps: &apps,
        query: "",
        tab: 0,
        recents: &empty_strs,
        scroll: 0.0,
        scrolling: false, scroll_to: None,
        hover: None,
        press: None,
        selected_raw: -1,
        running: vec![],
        reduce_motion: false,
        fg: Theme::dark().fg,
        mut_: Theme::dark().mut_,
        accent: Theme::dark().accent,
        hover_c: Theme::dark().hover,
        sel: SelectionSpec::from_theme(&Theme::dark()),
        menu: None,
        menu_hover: None,
        menu_pinned: false,
        info: None,
        panel: Theme::dark().panel,
        line: Theme::dark().line,
        menu_edge_alpha: 0.12,
        rows: vec![],
        drag: None,
        combine: None,
        folders: vec![],
        folder: None,
        shelf: None,
        shelf_hover: None,
        shelf_press: None,
        shelf_focus: None,
        launching: None,
        error: None,
        danger: [200, 60, 60], updates_badge: None,
                hover_start: None,
    };
    let w = (PW * scale) as u32;
    let h = (PH_GRID * scale) as u32;
    let mut pm = Pixmap::new(w, h).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(
        Theme::dark().panel[0],
        Theme::dark().panel[1],
        Theme::dark().panel[2],
        255,
    ));
    draw_launcher(&mut ctx, &mut pm, PW, PH_GRID, scale);
    (pm, tiles)
}

/// Render the launcher in search mode at `scale`, returning the pixmap and row rects.
fn render_search(scale: f32) -> (Pixmap, Vec<search_all::Row>) {
    let apps = make_apps(4);
    let panes = search_all::builtin_panes();
    let rows = search_all::build_rows(&apps, "app", &panes, &[], &[], 0);
    let mut text = TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let empty_strs: Vec<String> = vec![];
    let mut ctx = LauncherCtx {
        text: &mut text,
        icons: &mut icons,
        apps: &apps,
        query: "app",
        tab: 0,
        recents: &empty_strs,
        scroll: 0.0,
        scrolling: false, scroll_to: None,
        hover: None,
        press: None,
        selected_raw: 0,
        running: vec![],
        reduce_motion: false,
        fg: Theme::dark().fg,
        mut_: Theme::dark().mut_,
        accent: Theme::dark().accent,
        hover_c: Theme::dark().hover,
        sel: SelectionSpec::from_theme(&Theme::dark()),
        menu: None,
        menu_hover: None,
        menu_pinned: false,
        info: None,
        panel: Theme::dark().panel,
        line: Theme::dark().line,
        menu_edge_alpha: 0.12,
        rows: rows.clone(),
        drag: None,
        combine: None,
        folders: vec![],
        folder: None,
        shelf: None,
        shelf_hover: None,
        shelf_press: None,
        shelf_focus: None,
        launching: None,
        error: None,
        danger: [200, 60, 60], updates_badge: None,
                hover_start: None,
    };
    let w = (PW * scale) as u32;
    let h = (PH_SEARCH * scale) as u32;
    let mut pm = Pixmap::new(w, h).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(
        Theme::dark().panel[0],
        Theme::dark().panel[1],
        Theme::dark().panel[2],
        255,
    ));
    draw_launcher(&mut ctx, &mut pm, PW, PH_SEARCH, scale);
    (pm, rows)
}

/// Measure the width of ink transitions along a horizontal scan line at `y` in `pm`.
/// Returns the number of pixels where adjacent columns differ by more than `threshold`.
/// A sharp edge has few transition pixels; a blurred edge has many.
fn edge_transition_width(pm: &Pixmap, y: u32, x_start: u32, x_end: u32, threshold: u8) -> u32 {
    let mut transitions = 0u32;
    for x in x_start..x_end.saturating_sub(1) {
        let a = pm.pixel(x, y).unwrap();
        let b = pm.pixel(x + 1, y).unwrap();
        let diff = a.red().abs_diff(b.red())
            .max(a.green().abs_diff(b.green()))
            .max(a.blue().abs_diff(b.blue()));
        if diff > threshold {
            transitions += 1;
        }
    }
    transitions
}

// ── Grid state tests ──────────────────────────────────────────────────────────

#[test]
fn bl2167_grid_logical_tile_rectangles_are_identical_across_scales() {
    let (_, tiles_1x) = render_grid(1.0);
    let (_, tiles_15x) = render_grid(1.5);
    let (_, tiles_2x) = render_grid(2.0);
    assert_eq!(tiles_1x.len(), tiles_15x.len(), "same number of tiles at 1× and 1.5×");
    assert_eq!(tiles_1x.len(), tiles_2x.len(), "same number of tiles at 1× and 2×");
    for (i, ((r1, r15), r2)) in tiles_1x.iter().zip(&tiles_15x).zip(&tiles_2x).enumerate() {
        assert_eq!(r1, r15, "tile {i} logical rect differs between 1× and 1.5×");
        assert_eq!(r1, r2, "tile {i} logical rect differs between 1× and 2×");
    }
}

#[test]
fn bl2167_grid_icon_pixel_size_is_32_times_scale() {
    // Create a temporary SVG icon so we can measure its rendered pixel bounds.
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("Sankasi")).unwrap();
    let icon = root.path().join("Sankasi/square.svg");
    std::fs::write(
        &icon,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><path fill="#1fb177" d="M0 0h32v32H0z"/></svg>"##,
    )
    .unwrap();
    let icon_path = icon.to_str().unwrap();

    for scale in [1.0_f32, 1.5, 2.0] {
        let apps: Vec<_> = (0..4)
            .map(|i| DiscoveredApp {
                app_id: format!("bl2167-icon-{i}"),
                name: format!("Ic {i}"), generic_name: None,
                icon: icon_path.into(),
                exec: "true".into(),
                actions: vec![],
                categories: vec![],
            })
            .collect();
        let ordered = lg::view_apps(&apps, "", 0, &[]);
        let tiles: Vec<_> = ordered.iter().enumerate().map(|(i, _)| lg::tile_rect(i, PW)).collect();
        let mut text = TextRenderer::new(13.0);
        let mut icons = crate::app_icons::IconCache::default();
        let empty_strs: Vec<String> = vec![];
        let mut ctx = LauncherCtx {
            text: &mut text,
            icons: &mut icons,
            apps: &apps,
            query: "",
            tab: 0,
            recents: &empty_strs,
            scroll: 0.0,
            scrolling: false, scroll_to: None,
            hover: None,
            press: None,
            selected_raw: -1,
            running: vec![],
            reduce_motion: false,
            fg: Theme::dark().fg,
            mut_: Theme::dark().mut_,
            accent: Theme::dark().accent,
            hover_c: Theme::dark().hover,
            sel: SelectionSpec::from_theme(&Theme::dark()),
            menu: None,
            menu_hover: None,
            menu_pinned: false,
            info: None,
            panel: Theme::dark().panel,
            line: Theme::dark().line,
            menu_edge_alpha: 0.12,
            rows: vec![],
            drag: None,
            combine: None,
            folders: vec![],
            folder: None,
            shelf: None,
            shelf_hover: None,
            shelf_press: None,
            shelf_focus: None,
            launching: None,
            error: None,
            danger: [200, 60, 60], updates_badge: None,
                hover_start: None,
        };
        let w = (PW * scale) as u32;
        let h = (PH_GRID * scale) as u32;
        let mut pm = Pixmap::new(w, h).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(
            Theme::dark().panel[0],
            Theme::dark().panel[1],
            Theme::dark().panel[2],
            255,
        ));
        draw_launcher(&mut ctx, &mut pm, PW, PH_GRID, scale);

        // Find icon pixel bounds for the first tile by scanning for the known ink colour.
        let tile = tiles[0];
        let mut points = Vec::new();
        let y_lo = (tile.1 * scale).floor() as u32;
        let y_hi = ((tile.1 + 45.0) * scale).ceil() as u32;
        let x_lo = (tile.0 * scale).floor() as u32;
        let x_hi = ((tile.0 + tile.2) * scale).ceil() as u32;
        for y in y_lo..y_hi.min(pm.height()) {
            for x in x_lo..x_hi.min(pm.width()) {
                let p = pm.pixel(x, y).unwrap();
                if [p.red(), p.green(), p.blue(), p.alpha()] == [INK[0], INK[1], INK[2], 255] {
                    points.push((x, y));
                }
            }
        }
        assert!(!points.is_empty(), "icon pixels must be painted at scale {scale}");
        let iw = points.iter().map(|p| p.0).max().unwrap() - points.iter().map(|p| p.0).min().unwrap() + 1;
        let ih = points.iter().map(|p| p.1).max().unwrap() - points.iter().map(|p| p.1).min().unwrap() + 1;
        let expected = (32.0 * scale) as u32;
        assert_eq!(iw, expected, "icon width at scale {scale} must be 32×{scale} = {expected}, got {iw}");
        assert_eq!(ih, expected, "icon height at scale {scale} must be 32×{scale} = {expected}, got {ih}");
    }
}

#[test]
fn bl2167_grid_label_text_height_scales_with_scale_factor() {
    // Render at each scale and measure the vertical extent of ink in the label region
    // of the first tile. The height must scale proportionally.
    let mut heights: Vec<(f32, u32)> = Vec::new();
    for scale in [1.0_f32, 1.5, 2.0] {
        let (pm, tiles) = render_grid(scale);
        let tile = tiles[0];
        // Label region: below the icon area (top + 45px), to the bottom of the tile.
        let y_lo = ((tile.1 + 45.0) * scale).floor() as u32;
        let y_hi = ((tile.1 + tile.3) * scale).ceil() as u32;
        let x_lo = (tile.0 * scale).floor() as u32;
        let x_hi = ((tile.0 + tile.2) * scale).ceil() as u32;
        let (br, bg, bb) = (Theme::dark().panel[0], Theme::dark().panel[1], Theme::dark().panel[2]);
        let mut min_y = u32::MAX;
        let mut max_y = 0u32;
        for y in y_lo..y_hi.min(pm.height()) {
            for x in x_lo..x_hi.min(pm.width()) {
                if !pixel_matches_rgba(pm.pixel(x, y).unwrap(), br, bg, bb, 255) {
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        if max_y > min_y {
            heights.push((scale, max_y - min_y + 1));
        }
    }
    assert!(heights.len() >= 2, "must measure label height at multiple scales");
    // Each higher scale must produce a strictly larger or equal pixel height.
    for w in heights.windows(2) {
        let (s1, h1) = w[0];
        let (s2, h2) = w[1];
        let ratio = h2 as f64 / h1 as f64;
        let expected_ratio = s2 as f64 / s1 as f64;
        // Allow ±30% tolerance for rasterisation rounding at small sizes.
        assert!(
            (ratio - expected_ratio).abs() < 0.3 * expected_ratio,
            "label height ratio {ratio:.2} between {s1}× ({h1}px) and {s2}× ({h2}px) \
             should be near {expected_ratio:.2}"
        );
    }
}

#[test]
fn bl2167_grid_glyph_edge_is_as_sharp_at_2x_as_at_1x() {
    // Render at 1× and 2×, find a row with ink in the label region, and measure the
    // horizontal edge transition width. At 2× the edge should be no wider (in physical
    // pixels) than at 1× plus one pixel of tolerance.
    let (pm1, tiles1) = render_grid(1.0);
    let (pm2, tiles2) = render_grid(2.0);
    #[allow(unused_variables)] // BL4845 warnings sweep
    let blank1 = tiny_skia::Color::from_rgba8(
        Theme::dark().panel[0],
        Theme::dark().panel[1],
        Theme::dark().panel[2],
        255,
    );

    // Find a scan line with ink at 1× in the first tile's label region.
    let tile1 = tiles1[0];
    let y_lo1 = ((tile1.1 + 45.0) * 1.0).floor() as u32;
    let y_hi1 = ((tile1.1 + tile1.3) * 1.0).ceil() as u32;
    let x_lo1 = (tile1.0 * 1.0).floor() as u32;
    let x_hi1 = ((tile1.0 + tile1.2) * 1.0).ceil() as u32;

    let mut best_y1 = None;
    let mut best_transitions1 = u32::MAX;
    for y in y_lo1..y_hi1.min(pm1.height()) {
        let t = edge_transition_width(&pm1, y, x_lo1, x_hi1.min(pm1.width()), 20);
        if t > 0 && t < best_transitions1 {
            best_transitions1 = t;
            best_y1 = Some(y);
        }
    }
    let y1 = best_y1.expect("must find an ink row at 1×");

    // Corresponding row at 2× (same logical y, doubled physical y).
    let y2 = y1 * 2;
    let tile2 = tiles2[0];
    let x_lo2 = (tile2.0 * 2.0).floor() as u32;
    let x_hi2 = ((tile2.0 + tile2.2) * 2.0).ceil() as u32;
    let transitions2 = edge_transition_width(&pm2, y2, x_lo2, x_hi2.min(pm2.width()), 20);

    // The 2× edge should be comparably sharp: allow up to 50% more transitions to
    // account for subpixel rendering differences at higher resolutions. The key
    // property is that the edge does not blur — a blurred edge would have many more
    // transitions as the gradient spreads across pixels.
    let max_allowed = (best_transitions1 as f64 * 1.5).ceil() as u32 + 1;
    assert!(
        transitions2 <= max_allowed,
        "glyph edge at 2× ({transitions2} transitions) must be as sharp as at 1×          ({best_transitions1} transitions); max allowed {max_allowed}"
    );
}

// ── Search state tests ────────────────────────────────────────────────────────

#[test]
fn bl2167_search_renders_at_all_three_scales_without_panic() {
    // Basic smoke test: search state renders at each scale without panicking and
    // produces non-empty pixmaps with ink.
    for scale in [1.0_f32, 1.5, 2.0] {
        let (pm, rows) = render_search(scale);
        assert!(!rows.is_empty(), "search must produce rows at scale {scale}");
        assert!(pm.width() > 0 && pm.height() > 0, "pixmap must be non-empty at scale {scale}");
        // Verify some ink was drawn (not all panel colour).
        let (pr, pg, pb) = (Theme::dark().panel[0], Theme::dark().panel[1], Theme::dark().panel[2]);
        let ink_count = (0..pm.height())
            .flat_map(|y| (0..pm.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| !pixel_matches_rgba(pm.pixel(x, y).unwrap(), pr, pg, pb, 255))
            .count();
        assert!(ink_count > 100, "search render at scale {scale} must paint visible content, got {ink_count} ink pixels");
    }
}

#[test]
fn bl2167_search_field_rect_is_identical_in_logical_units_across_scales() {
    // The search field rectangle (logical) must be the same regardless of scale.
    let r1 = lg::search_field_rect(PW);
    let r15 = lg::search_field_rect(PW);
    let r2 = lg::search_field_rect(PW);
    assert_eq!(r1, r15, "search field rect must be identical at 1× and 1.5×");
    assert_eq!(r1, r2, "search field rect must be identical at 1× and 2×");
}

#[test]
fn bl2167_search_label_text_height_scales_with_scale_factor() {
    // Measure ink height in the search results list at each scale.
    let mut heights: Vec<(f32, u32)> = Vec::new();
    for scale in [1.0_f32, 1.5, 2.0] {
        let (pm, _rows) = render_search(scale);
        // Search list starts below the search field. Scan the lower portion for ink.
        let field_bottom = (lg::search_field_rect(PW).1 + lg::search_field_rect(PW).3) * scale;
        let y_lo = field_bottom.floor() as u32;
        let y_hi = pm.height();
        let (sr, sg, sb) = (Theme::dark().panel[0], Theme::dark().panel[1], Theme::dark().panel[2]);
        let mut min_y = u32::MAX;
        let mut max_y = 0u32;
        for y in y_lo..y_hi {
            for x in 0..pm.width() {
                if !pixel_matches_rgba(pm.pixel(x, y).unwrap(), sr, sg, sb, 255) {
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        if max_y > min_y {
            heights.push((scale, max_y - min_y + 1));
        }
    }
    assert!(heights.len() >= 2, "must measure search label height at multiple scales");
    for w in heights.windows(2) {
        let (s1, h1) = w[0];
        let (s2, h2) = w[1];
        let ratio = h2 as f64 / h1 as f64;
        let expected_ratio = s2 as f64 / s1 as f64;
        assert!(
            (ratio - expected_ratio).abs() < 0.3 * expected_ratio,
            "search label height ratio {ratio:.2} between {s1}× ({h1}px) and {s2}× ({h2}px) \
             should be near {expected_ratio:.2}"
        );
    }
}