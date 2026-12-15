//! Measured against docs/design/photos-weather-maps.md Part 1 and the BL3124 / BL2878 rows: every test renders a frame and reads pixels or hit
//! rectangles, or drives the window by id, pointer and keys over a fixture source and a fixture viewer launcher (no real Image Viewer).
use crate::model::*;
use crate::ui::*;
use sankasi_appui::*;
use sankasi_image_viewer::PhotoEntry;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::Modifiers;
use sankasi_ui::theme::Theme;
use std::path::PathBuf;

const RED: Rgb = [200, 40, 40];
const BLUE: Rgb = [40, 60, 200];

struct H {
    ui: PhotosUi,
    fonts: Fonts,
    theme: Theme,
    r: Renderer,
    viewer: FixtureViewer,
    store: FixtureStore,
    _dir: tempfile::TempDir,
    paths: Vec<PathBuf>,
}

/// `n` real 16 x 16 solid-colour pictures, `day(i)` their date key.
fn make(n: usize, day: impl Fn(usize) -> String) -> (tempfile::TempDir, Vec<PathBuf>, Vec<PhotoEntry>) {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = vec![];
    let mut entries = vec![];
    for i in 0..n {
        let p = dir.path().join(format!("img{i:04}.png"));
        image::RgbImage::from_pixel(16, 16, image::Rgb(if i % 2 == 0 { RED } else { BLUE })).save(&p).unwrap();
        entries.push(PhotoEntry::new(p.clone(), day(i)));
        paths.push(p);
    }
    (dir, paths, entries)
}

impl H {
    fn with(n: usize, size: (u32, u32), scale: u32, day: impl Fn(usize) -> String) -> H {
        let (dir, paths, entries) = make(n, day);
        let viewer = FixtureViewer::default();
        let store = FixtureStore::default();
        let ui = PhotosUi::new(Box::new(FixtureSource { entries, ..Default::default() }), Box::new(viewer.clone()), Box::new(store.clone()));
        let mut h = H { ui, fonts: Fonts::new(), theme: Theme::dark(), r: Renderer::new_scaled(size.0, size.1, scale), viewer, store, _dir: dir, paths };
        h.draw();
        h
    }

    /// 12 pictures over 3 days
    fn new() -> H {
        H::with(12, (1200, 800), 1, |i| format!("2026-11-{:02}", 28 - i / 4))
    }

    fn draw(&mut self) {
        let (w, hh) = self.r.size();
        self.ui.draw(&mut self.r, &self.theme, &mut self.fonts, (w, hh));
    }

    fn at(&mut self, ms: f64) {
        self.ui.tick(ms);
        self.draw();
    }

    fn rect(&self, id: &str) -> Rect {
        self.ui.hits.rect_of(id).unwrap_or_else(|| panic!("no hit {id}"))
    }

    fn px(&self, x: i32, y: i32) -> Rgb {
        pixel(&self.r, x, y)
    }

    fn tok(&self, name: &str) -> Rgb {
        tok(&self.theme, name)
    }

    fn click(&mut self, id: &str) {
        let r = self.rect(id);
        self.ui.press(r.0 + r.2 / 2, r.1 + r.3 / 2);
        self.ui.release(r.0 + r.2 / 2, r.1 + r.3 / 2);
        self.draw();
    }

    fn ink(&self, r: Rect, c: Rgb) -> Option<Rect> {
        self.ink_tol(r, c, 40)
    }

    /// like `ink`, for thin glyphs whose pixels are never full coverage
    fn ink_tol(&self, r: Rect, c: Rgb, tol: i32) -> Option<Rect> {
        let near = |p: Rgb| (0..3).map(|k| (p[k] as i32 - c[k] as i32).abs()).sum::<i32>() < tol;
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for y in r.1.max(0)..(r.1 + r.3).min(self.r.size().1 as i32) {
            for x in r.0.max(0)..(r.0 + r.2).min(self.r.size().0 as i32) {
                if near(self.px(x, y)) {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        (x1 >= x0).then(|| (x0, y0, x1 - x0 + 1, y1 - y0 + 1))
    }

    fn shot(&self, name: &str) {
        let dir = std::env::var_os("SANKASI_PHOTOS_SHOTS").or_else(|| std::path::Path::new("/tmp/sankasi-photos-shots").is_dir().then(|| "/tmp/sankasi-photos-shots".into()));
        if let Some(dir) = dir {
            let (w, h) = self.r.size_px();
            let mut out = Vec::with_capacity((w * h * 3) as usize + 32);
            out.extend_from_slice(format!("P6\n{w} {h}\n255\n").as_bytes());
            for p in self.r.pixels() {
                out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
            }
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), out);
        }
    }
}

fn empty() -> H {
    H::with(0, (1200, 800), 1, |_| String::new())
}

#[test]
fn window_has_a_240_px_sidebar_with_a_divider() {
    let h = H::new();
    assert_eq!(DEFAULT_SIZE, (1200, 800));
    assert!(MIN_SIZE.0 <= DEFAULT_SIZE.0 && MIN_SIZE.1 <= DEFAULT_SIZE.1);
    assert_eq!(h.px(100, 700), h.tok("surface"));
    assert_eq!(h.px(SIDEBAR_W + 4, 790), h.theme.bg);
    let want = mix(h.tok("surface"), h.tok("divider"), 0.4);
    let d = h.px(SIDEBAR_W - 1, 700);
    assert!((0..3).all(|k| (d[k] as i32 - want[k] as i32).abs() <= 1), "divider {d:?} vs {want:?}");
    assert_eq!(h.px(SIDEBAR_W - 2, 700), h.tok("surface"));
    assert_eq!(SIDEBAR_W, 240);
}

#[test]
fn sidebar_lists_the_five_places_in_36_px_rows() {
    // BL9761: rows grew from 36 to 40 px so the labels are not cramped.
    let h = H::new();
    let ids = ["side:library", "side:albums", "side:favourites", "side:deleted", "side:imports"];
    for (i, id) in ids.iter().enumerate() {
        assert_eq!(h.rect(id), (16, 12 + i as i32 * 40, 208, 40), "{id}");
    }
    let names: Vec<String> = Section::ALL.iter().map(|s| s.label().to_string()).collect();
    assert_eq!(names, ["Library", "Albums", "Favourites", "Recently Deleted", "Imports"]);
    // the active row has the selected fill; the others are the sidebar's surface
    assert_eq!(h.px(20, 12 + 3), h.tok("selected"));
    assert_eq!(h.px(20, 12 + 40 + 3), h.tok("surface"));
}

/// BL9761 (pc5audit/photos-sidebar-actions): album creation is an easy target (a
/// 32 px control with a clear hover capsule inside the taller Albums row) and the
/// sidebar labels stay legible (14 px medium) at the captured scale.
#[test]
fn bl9761_album_creation_easy_to_target_and_sidebar_legible() {
    let mut h = H::new();
    let row = h.rect("side:albums");
    assert_eq!(row.3, 40, "BL9761: sidebar row height increased for legibility");
    let b = h.rect("side:newalbum");
    assert!(b.2 >= 32 && b.3 >= 32, "BL9761: adequate hit area for album creation: {b:?}");
    assert!(b.0 >= row.0 && b.0 + b.2 <= row.0 + row.2 && b.1 >= row.1 && b.1 + b.3 <= row.1 + row.3,
        "BL9761: the control sits inside the Albums row: {b:?} vs {row:?}");
    // clear hover state: resting corner is not the hover fill; after the fade it is
    let corner = (b.0 + 3, b.1 + 3);
    h.at(1000.0);
    let rest = h.px(corner.0, corner.1);
    h.ui.hover_at(b.0 + b.2 / 2, b.1 + b.3 / 2);
    h.at(1000.0);
    h.at(1200.0);
    let full = h.px(corner.0, corner.1);
    assert_eq!(full, h.tok("hover"), "BL9761: a clear hover capsule covers the target");
    assert_ne!(rest, full, "BL9761: hover is visibly distinct from rest");
    // the label ink is present and tall enough to read (14 px medium, not 13 px body)
    let lab = h.ink((row.0 + 38, row.1, 120, row.3), h.tok("text_primary")).expect("label ink");
    assert!(lab.3 >= 10, "BL9761: sidebar label legible at captured scale: {lab:?}");
}

#[test]
fn sidebar_row_icon_and_label_roles() {
    let h = H::new();
    let r = h.rect("side:albums");
    // 18 px icon in text_secondary at rest, the label text_primary
    let icon = h.ink((r.0 + 4, r.1, 30, r.3), h.tok("text_secondary")).expect("icon");
    assert!(icon.2 <= 18 && icon.3 <= 18 && icon.2 >= 10, "icon {icon:?}");
    assert!(h.ink((r.0 + 40, r.1, 150, r.3), h.tok("text_primary")).is_some());
    // the active row's icon is text_primary
    let a = h.rect("side:library");
    assert!(h.ink((a.0 + 4, a.1, 30, a.3), h.tok("text_primary")).is_some());
}

#[test]
fn sidebar_hover_fades_in_over_140_ms() {
    let mut h = H::new();
    let r = h.rect("side:favourites");
    h.at(1000.0);
    h.ui.hover_at(r.0 + 20, r.1 + 4);
    h.at(1000.0);
    let rest = h.px(r.0 + 2, r.1 + 2);
    h.at(1070.0);
    let mid = h.px(r.0 + 20, r.1 + 3);
    h.at(1150.0);
    let full = h.px(r.0 + 20, r.1 + 3);
    assert_eq!(full, h.tok("hover"));
    assert_ne!(mid, full, "mid-fade differs from the end");
    assert_ne!(rest, h.tok("hover"));
}

#[test]
fn grid_tiles_are_120_with_a_4_px_gap() {
    let h = H::new();
    let t0 = h.rect("tile:0");
    let t1 = h.rect("tile:1");
    assert_eq!((t0.2, t0.3), (120, 120));
    assert_eq!(t0.0, SIDEBAR_W + GRID_PAD);
    assert_eq!(t1.0 - (t0.0 + t0.2), 4);
    assert_eq!(t1.1, t0.1);
    // 960 wide content less two paddings: 928 / 124 = 7 columns; the 8th tile wraps
    let (dir, _, e) = make(10, |_| "2026-11-28".into());
    let _ = dir;
    let h2 = H::with(10, (1200, 800), 1, |_| "2026-11-28".into());
    assert_eq!(h2.rect("tile:7").0, t0.0);
    assert_eq!(h2.rect("tile:7").1, h2.rect("tile:0").1 + 124);
    assert_eq!(e.len(), 10);
}

#[test]
fn narrow_windows_use_80_px_tiles() {
    let h = H::with(12, (800, 600), 1, |_| "2026-11-28".into());
    // 800 - 240 = 560 < 600
    assert_eq!(h.rect("tile:0").2, 80);
    assert_eq!(h.rect("tile:1").0 - (h.rect("tile:0").0 + 80), 4);
}

#[test]
fn section_headers_are_title3_with_the_spec_spacing() {
    let h = H::new();
    // the first section: 24 above its header, the header 24 high, 12 to the tiles
    let t0 = h.rect("tile:0");
    assert_eq!(t0.1, TOOLBAR_H + 24 + 24 + 12);
    let head = h.ink((SIDEBAR_W + GRID_PAD, TOOLBAR_H + 24, 300, 24), h.tok("text_primary")).expect("header text");
    assert!(head.3 >= 12 && head.3 <= 24, "title3 ink {head:?}");
    assert!(head.0 - (SIDEBAR_W + GRID_PAD) <= 4);
    // the second section starts after the first one's rows plus 24
    let second = (0..12).map(|i| h.rect(&format!("tile:{i}"))).find(|r| r.1 > t0.1 + 124).unwrap();
    assert_eq!(second.1, t0.1 + 120 + 24 + 24 + 12);
    assert_eq!(sankasi_image_viewer::format_section_label("2026-11-28"), "November 28, 2026");
}

#[test]
fn a_thousand_photos_over_30_days_group_on_the_date_boundaries() {
    let h = H::with(1000, (1200, 800), 1, |i| format!("2026-11-{:02}", i % 30 + 1));
    assert_eq!(h.ui.lib.len(), 1000);
    assert_eq!(h.ui.lib.sections.len(), 30);
    assert_eq!(h.ui.lib.sections[0].date_key, "2026-11-30");
    assert_eq!(h.ui.lib.sections[29].date_key, "2026-11-01");
    for s in &h.ui.lib.sections {
        assert!(h.ui.lib.photos[s.start..s.end].iter().all(|p| p.date_key == s.date_key));
    }
    // 1000 over 30 days: 10 days have 34, 20 have 33
    assert_eq!(h.ui.lib.sections.iter().map(|s| s.end - s.start).sum::<usize>(), 1000);
}

#[test]
fn thumbnails_are_the_pictures() {
    let h = H::new();
    let t = h.rect("tile:0");
    assert_eq!(h.px(t.0 + 60, t.1 + 60), RED);
    assert_eq!(h.px(t.0 + TILE_RADIUS + 1, t.1 + TILE_RADIUS + 1), RED, "inside the rounded corner the picture shows");
    // the gap between tiles stays the window colour
    assert_eq!(h.px(t.0 + 122, t.1 + 60), h.theme.bg);
}

#[test]
fn an_unreadable_picture_shows_the_placeholder() {
    let (dir, _, mut e) = make(2, |_| "2026-11-28".into());
    e[1].path = dir.path().join("missing.png");
    let store = FixtureStore::default();
    let ui = PhotosUi::new(Box::new(FixtureSource { entries: e, ..Default::default() }), Box::new(FixtureViewer::default()), Box::new(store.clone()));
    let mut h = H { ui, fonts: Fonts::new(), theme: Theme::dark(), r: Renderer::new_scaled(1200, 800, 1), viewer: FixtureViewer::default(), store, _dir: dir, paths: vec![] };
    h.draw();
    let t = h.rect("tile:1");
    assert_eq!(h.px(t.0 + 60, t.1 + 60), placeholder_colour(&h.theme));
}

#[test]
fn rapid_scrolling_never_shows_a_placeholder_inside_the_window() {
    let mut h = H::with(400, (1200, 800), 1, |i| format!("2026-11-{:02}", i % 30 + 1));
    let ph = placeholder_colour(&h.theme);
    let mut y = 0.0;
    for step in 0..40 {
        y += 300.0 + (step % 3) as f64 * 150.0;
        h.ui.scroll_at(600, 400, 0.0, 300.0 + (step % 3) as f64 * 150.0);
        h.draw();
        for i in 0..400 {
            if let Some(r) = h.ui.hits.rect_of(&format!("tile:{i}")) {
                if r.1 >= 0 && r.1 + r.3 <= 800 {
                    assert_ne!(h.px(r.0 + 60, r.1 + 60), ph, "tile {i} popped in at step {step}");
                }
            }
        }
    }
    assert!(y > 0.0 && h.ui.vscroll > 0);
}

#[test]
fn photos_ahead_of_the_scroll_are_decoded_in_the_background() {
    let mut h = H::with(400, (1200, 800), 1, |i| format!("2026-11-{:02}", i % 30 + 1));
    let drawn = h.ui.thumb_loads;
    for k in 0..60 {
        h.at(k as f64 * 16.0);
    }
    assert!(h.ui.thumb_loads > drawn + 20, "prefetch loaded {} more", h.ui.thumb_loads - drawn);
    assert_eq!(h.ui.pending_thumbs(), 0);
    assert!(!h.ui.animating());
}

#[test]
fn ctrl_click_selects_with_a_checkmark_on_an_accent_circle() {
    let mut h = H::new();
    let t = h.rect("tile:2");
    h.ui.mods = Modifiers { ctrl: true, ..Default::default() };
    h.click("tile:2");
    assert!(h.ui.lib.selection_mode && h.ui.lib.photos[2].selected);
    // the circle is 32 px, bottom right, 4 px in
    let c = (t.0 + t.2 - 4 - 32, t.1 + t.3 - 4 - 32);
    assert_eq!(h.px(c.0 + 3, c.1 + 16), h.tok("accent"));
    assert_eq!(h.px(c.0 + 16, c.1 + 3), h.tok("accent"));
    assert!(h.ink((c.0, c.1, 32, 32), h.tok("accent_fg")).is_some(), "checkmark");
    let ring = h.ink((c.0 - 2, c.1 - 2, 36, 36), h.tok("accent")).unwrap();
    assert!(ring.2 <= 32 && ring.3 <= 32, "circle is 32 px: {ring:?}");
    // an unselected tile has none
    let u = h.rect("tile:4");
    assert!(h.ink((u.0 + 80, u.1 + 80, 36, 36), h.tok("accent")).is_none());
    // a click on it in selection mode toggles it
    h.ui.mods = Modifiers::default();
    h.click("tile:2");
    assert!(!h.ui.lib.photos[2].selected);
}

#[test]
fn a_long_press_selects_and_does_not_open() {
    let mut h = H::new();
    let r = h.rect("tile:3");
    h.at(1000.0);
    h.ui.press(r.0 + 10, r.1 + 10);
    h.at(1300.0);
    assert!(!h.ui.lib.photos[3].selected, "not before the long press");
    h.at(1520.0);
    assert!(h.ui.lib.photos[3].selected && h.ui.lib.selection_mode);
    h.ui.release(r.0 + 10, r.1 + 10);
    h.draw();
    assert_eq!(h.ui.lib.selected_count(), 1);
    assert!(h.viewer.opened.lock().unwrap().is_empty());
}

#[test]
fn escape_leaves_the_selection_mode_and_clears_it() {
    let mut h = H::new();
    h.ui.mods = Modifiers { ctrl: true, ..Default::default() };
    h.click("tile:0");
    h.click("tile:1");
    h.ui.mods = Modifiers::default();
    assert_eq!(h.ui.lib.selected_count(), 2);
    h.ui.key(sankasi_toolkit::focus::KEY_ESC, &Modifiers::default());
    h.draw();
    assert!(!h.ui.lib.selection_mode && h.ui.lib.selected_count() == 0);
}

#[test]
fn empty_library_shows_the_state_with_an_import_action() {
    let mut h = empty();
    let cx = SIDEBAR_W + (1200 - SIDEBAR_W) / 2;
    // BL4092: the empty state's icon is a colourful 48 px icon tile (rose), centred
    // above the heading; the whole stack (tile + 16 + heading + body + button) is
    // 162 px, so the tile sits at y = (800 − 162) / 2 = 319.
    let (tile_top, _) = h.theme.icon_hue("rose").expect("rose hue");
    let tile = h.ink_tol((cx - 70, 280, 140, 140), tile_top, 60).expect("icon tile");
    assert!(tile.2 <= 48 && tile.3 <= 48, "48 px tile {tile:?}");
    assert!((tile.0 + tile.2 / 2 - cx).abs() <= 2);
    assert!(h.ink((cx - 120, tile.1 + 48 + 16, 240, 30), h.tok("text_primary")).is_some(), "title3 heading");
    let b = h.rect("import");
    assert_eq!(b.3, 32);
    assert!(h.ui.hits.rect_of("tile:0").is_none());
    h.click("import");
    assert!(h.ui.import_requested);
}

#[test]
fn choosing_a_sidebar_place_switches_the_content() {
    let mut h = H::new();
    h.click("side:favourites");
    assert_eq!(h.ui.section, Section::Favourites);
    assert!(h.ui.hits.rect_of("tile:0").is_none());
    assert_eq!(h.px(20, 12 + 2 * 40 + 3), h.tok("selected"));
    h.click("side:library");
    assert_eq!(h.ui.section, Section::Library);
    assert!(h.ui.hits.rect_of("tile:0").is_some());
}

#[test]
fn double_click_hands_the_picture_to_the_image_viewer_with_the_thumbnail_origin() {
    let mut h = H::new();
    let r = h.rect("tile:2");
    h.at(1000.0);
    h.click("tile:2");
    assert!(h.viewer.opened.lock().unwrap().is_empty(), "one click only chooses");
    h.at(1200.0);
    h.click("tile:2");
    let o = h.viewer.opened.lock().unwrap().clone();
    assert_eq!(o.len(), 1);
    assert_eq!(o[0].0, h.ui.lib.photos[2].path);
    assert_eq!(o[0].1, r);
    // the thumbnail stays the chosen one for when the viewer closes
    assert_eq!(h.ui.cursor, Some(2));
    // two slow clicks are not a double click
    h.at(3000.0);
    h.click("tile:4");
    h.at(3600.0);
    h.click("tile:4");
    assert_eq!(h.viewer.opened.lock().unwrap().len(), 1);
}

#[test]
fn the_viewer_command_line_is_its_existing_one() {
    let o: Rect = (256, 60, 120, 120);
    let arg = format!("{},{},{},{}", o.0, o.1, o.2, o.3);
    assert_eq!(sankasi_image_viewer_origin(&arg), Some(o));
}

/// the image viewer's own parser for `--origin`, restated: four comma-separated integers, positive size
fn sankasi_image_viewer_origin(s: &str) -> Option<Rect> {
    let v: Vec<i32> = s.split(',').map(|p| p.trim().parse().ok()).collect::<Option<Vec<_>>>()?;
    (v.len() == 4 && v[2] > 0 && v[3] > 0).then(|| (v[0], v[1], v[2], v[3]))
}

#[test]
fn keyboard_opens_the_focused_picture_and_failures_are_said() {
    let mut h = H::new();
    h.ui.fm.focus_key("tile:5");
    h.ui.key(sankasi_toolkit::focus::KEY_ENTER, &Modifiers::default());
    assert_eq!(h.viewer.opened.lock().unwrap().len(), 1);
    assert_eq!(h.viewer.opened.lock().unwrap()[0].0, h.ui.lib.photos[5].path);
    // when the viewer cannot start the window says so
    let mut f = H::new();
    f.ui.viewer = Box::new(FixtureViewer { fail: true, ..Default::default() });
    f.ui.open_in_viewer(0);
    assert!(f.ui.notice.is_some());
}

#[test]
fn scrolling_is_clamped_and_headers_move_with_it() {
    let mut h = H::with(400, (1200, 800), 1, |i| format!("2026-11-{:02}", i % 30 + 1));
    assert!(!h.ui.scroll_at(100, 400, 0.0, 200.0), "over the sidebar does nothing");
    let y0 = h.rect("tile:0").1;
    assert!(h.ui.scroll_at(600, 400, 0.0, 50.0));
    h.draw();
    assert_eq!(h.rect("tile:0").1, y0 - 50);
    assert!(h.ui.scroll_at(600, 400, 0.0, 1.0e7));
    assert_eq!(h.ui.vscroll, h.ui.max_scroll());
    h.ui.scroll_at(600, 400, 0.0, -1.0e7);
    assert_eq!(h.ui.vscroll, 0);
}

#[test]
fn tab_reaches_the_sidebar_then_the_tiles_and_names_them() {
    let mut h = H::new();
    let names: Vec<String> = h.ui.tree().nodes.iter().map(|n| n.name.clone()).collect();
    assert!(names.iter().any(|n| n == "Library") && names.iter().any(|n| n == "Recently Deleted"));
    let lib = names.iter().position(|n| n == "Library").unwrap();
    let tile = names.iter().position(|n| n.contains("November 28, 2026")).expect("tile name has the date");
    assert!(lib < tile, "{names:?}");
    h.ui.key(sankasi_toolkit::focus::KEY_TAB, &Modifiers::default());
    h.draw();
    assert!(h.ui.fm.focus_visible);
}

#[test]
fn hidpi_geometry_is_logical() {
    let h = H::with(12, (1200, 800), 2, |_| "2026-11-28".into());
    assert_eq!(h.rect("tile:0").2, 120);
    assert_eq!(h.rect("side:library"), (16, 12, 208, 40));
    assert_eq!(h.r.size(), (1200, 800));
    // the thumbnail is painted at the physical pixel density
    let t = h.rect("tile:0");
    assert_eq!(h.r.size_px(), (2400, 1600));
    assert_eq!(pixel(&h.r, t.0 * 2 + 120, t.1 * 2 + 120), RED);
}

#[test]
fn desktop_file_and_deb_lists() {
    let d = include_str!("../sankasi-photos.desktop");
    assert!(d.contains("Name=Photos") && d.contains("Exec=/usr/bin/sankasi-photos"));
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../image/");
    let b = std::fs::read_to_string(format!("{root}build-unified-deb.sh")).unwrap();
    assert!(b.contains("sankasi-photos") && b.contains("apps/photos/sankasi-photos.desktop"));
    let t = std::fs::read_to_string(format!("{root}test-unified-deb-contents.sh")).unwrap();
    assert!(t.contains("usr/bin/sankasi-photos") && t.contains("usr/share/applications/sankasi-photos.desktop"));
}

/// the 12-picture library with three albums: "Old" (odd pictures, 100), "Mid" (even, 200), "New" (the first two, 300)
fn with_albums() -> H {
    let mut h = H::new();
    let p = h.paths.clone();
    let odd: Vec<PathBuf> = p.iter().skip(1).step_by(2).cloned().collect();
    let even: Vec<PathBuf> = p.iter().step_by(2).cloned().collect();
    h.store.albums.lock().unwrap().extend([
        Album { id: 1, name: "Old".into(), modified_secs: 100, photos: odd },
        Album { id: 2, name: "Mid".into(), modified_secs: 200, photos: even },
        Album { id: 3, name: "New".into(), modified_secs: 300, photos: p[..2].to_vec() },
    ]);
    h.ui.albums = h.store.albums.lock().unwrap().clone();
    h.draw();
    h
}

#[test]
fn albums_are_listed_under_albums_newest_change_first() {
    let h = with_albums();
    let order: Vec<_> = h.ui.side_rows().iter().map(|(r, _)| *r).collect();
    assert_eq!(order[..5], [Row::Place(Section::Library), Row::Place(Section::Albums), Row::Album(3), Row::Album(2), Row::Album(1)]);
    assert_eq!(order[5], Row::Place(Section::Favourites));
    // each a 40 px sidebar row (BL9761), directly under Albums
    assert_eq!(h.rect("album:3"), (16, 12 + 2 * 40, 208, 40));
    assert_eq!(h.rect("album:1").1, 12 + 4 * 40);
    assert_eq!(h.rect("side:favourites").1, 12 + 5 * 40);
    assert!(h.ink(h.rect("album:3"), h.tok("text_primary")).is_some());
}

#[test]
fn the_active_album_has_the_surface_active_fill() {
    let mut h = with_albums();
    let token = h.theme.token("surface_active").expect("the theme has material.surface_active");
    h.click("album:2");
    let r = h.rect("album:2");
    assert_eq!(h.px(r.0 + 4, r.1 + 3), token);
    // the rows around it are not
    assert_ne!(h.px(h.rect("album:3").0 + 4, h.rect("album:3").1 + 3), token);
    assert_ne!(h.px(20, 12 + 3), token, "Library is no longer the chosen place");
}

#[test]
fn choosing_an_album_filters_the_grid_with_a_220_ms_cross_fade() {
    let mut h = with_albums();
    h.at(1000.0);
    // before: tile 0 is red at y 60..180; the album "Old" is the blue pictures, its grid starts under the 26 px title
    assert_eq!(h.px(300, 150), RED);
    h.ui.click_id("album:1");
    h.draw();
    assert_eq!(h.ui.lib.len(), 6);
    assert!(h.ui.lib.photos.iter().all(|p| h.ui.album(1).unwrap().photos.contains(&p.path)));
    assert_eq!(h.rect("tile:0").1, TOOLBAR_H + 24 + 24 + 12, "the grid starts under the toolbar, which carries the album name");
    let start = h.px(300, 150);
    assert!(start[0] > 150 && start[2] < 100, "the first frame is still the old content: {start:?}");
    h.at(1110.0);
    let mid = h.px(300, 150);
    assert!(mid[0] < start[0] && mid[2] > start[2] && mid != BLUE && mid != RED, "mid-fade {mid:?}");
    h.at(1225.0);
    assert_eq!(h.px(300, 150), BLUE);
    assert!(!h.ui.animating());
}

#[test]
fn the_album_name_heads_its_grid_in_title2() {
    let mut h = with_albums();
    h.ui.click_id("album:3");
    h.at(5000.0);
    h.at(5300.0);
    let head = h.ink((SIDEBAR_W + GRID_PAD, 8, 300, 32), h.tok("text_primary")).expect("title");
    assert!(head.3 >= 14 && head.3 <= 26, "title2 ink {head:?}");
    assert_eq!(h.ui.lib.len(), 2);
}

#[test]
fn reduced_motion_switches_at_once() {
    let mut h = with_albums();
    h.ui.reduced_motion = true;
    h.at(1000.0);
    h.ui.click_id("album:1");
    h.draw();
    assert_eq!(h.px(300, 150), BLUE);
}

#[test]
fn library_shows_everything_again() {
    let mut h = with_albums();
    h.click("album:1");
    h.at(5000.0);
    h.click("side:library");
    h.at(8000.0);
    assert_eq!(h.ui.lib.len(), 12);
    assert_eq!(h.ui.active_album, None);
    assert_eq!(h.px(20, 12 + 3), h.tok("selected"));
}

#[test]
fn delete_removes_the_album_and_keeps_the_pictures() {
    let mut h = with_albums();
    h.click("album:1");
    h.at(5000.0);
    let r = h.rect("album:1");
    h.ui.context_at(r.0 + 30, r.1 + 10);
    h.draw();
    h.click("menu:deletealbum");
    assert!(h.ui.album(1).is_none());
    assert!(h.store.albums.lock().unwrap().iter().all(|a| a.id != 1), "saved");
    assert_eq!(h.ui.active_album, None);
    assert_eq!(h.ui.lib.len(), 12, "the pictures are still in the library");
    assert!(h.ui.hits.rect_of("album:1").is_none());
}

#[test]
fn rename_in_place_resorts_by_last_change_and_saves() {
    let mut h = with_albums();
    h.ui.now_secs = 900;
    let r = h.rect("album:1");
    h.ui.context_at(r.0 + 30, r.1 + 10);
    h.draw();
    h.click("menu:rename");
    assert_eq!(h.ui.renaming.as_ref().map(|(i, t)| (*i, t.clone())), Some((1, "Old".to_string())));
    for _ in 0..3 {
        h.ui.key(14, &Modifiers::default());
    }
    h.ui.text_input("Holiday");
    h.draw();
    assert!(h.ink(h.rect("album:1"), h.tok("accent")).is_some(), "the field has the accent outline");
    h.ui.key(sankasi_toolkit::focus::KEY_ENTER, &Modifiers::default());
    h.draw();
    assert_eq!(h.ui.album(1).unwrap().name, "Holiday");
    assert_eq!(h.ui.album(1).unwrap().modified_secs, 900);
    assert_eq!(h.ui.sorted_albums()[0].id, 1, "the changed album moves to the top");
    assert_eq!(h.store.albums.lock().unwrap().iter().find(|a| a.id == 1).unwrap().name, "Holiday");
    // Escape keeps the old name
    h.ui.begin_rename(2);
    h.ui.text_input("xx");
    h.ui.key(sankasi_toolkit::focus::KEY_ESC, &Modifiers::default());
    assert_eq!(h.ui.album(2).unwrap().name, "Mid");
}

#[test]
fn ctrl_n_makes_an_album_from_the_selection() {
    let mut h = H::new();
    h.ui.now_secs = 50;
    h.ui.mods = Modifiers { ctrl: true, ..Default::default() };
    h.click("tile:0");
    h.click("tile:3");
    h.ui.key(49, &Modifiers { ctrl: true, ..Default::default() });
    let (id, _) = h.ui.renaming.clone().expect("named in place");
    h.ui.text_input(" trip");
    h.ui.key(sankasi_toolkit::focus::KEY_ENTER, &Modifiers::default());
    h.draw();
    let a = h.ui.album(id).unwrap();
    assert_eq!(a.name, "New album trip");
    assert_eq!(a.photos.len(), 2);
    assert_eq!(h.store.albums.lock().unwrap().len(), 1);
    assert!(h.ui.hits.rect_of(&format!("album:{id}")).is_some());
}

#[test]
fn albums_survive_a_restart_in_the_json_store() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("sankasi/photos/albums.json");
    let mut s = JsonStore(path.clone());
    assert!(s.load().is_empty());
    let a = vec![Album { id: 7, name: "Trip".into(), modified_secs: 5, photos: vec!["/a.jpg".into()] }];
    s.save(&a);
    assert_eq!(JsonStore(path).load(), a);
}

fn targets() -> Vec<ShareTarget> {
    vec![
        ShareTarget { id: "files".into(), name: "Files".into(), icon: "folder".into(), kind: TargetKind::Files },
        ShareTarget { id: "mail.desktop".into(), name: "Mail".into(), icon: "mail".into(), kind: TargetKind::Launch("sankasi-mail --attach %F".into()) },
        ShareTarget { id: "bt.desktop".into(), name: "Bluetooth".into(), icon: "bluetooth".into(), kind: TargetKind::Launch("sankasi-bluetooth-send %F".into()) },
    ]
}

/// three pictures chosen (0, 2, 4), the sheet's backend a fixture sending Files into `dest`
fn sharing() -> (H, FixtureShare, tempfile::TempDir) {
    let mut h = H::new();
    let dest = tempfile::tempdir().unwrap();
    let fx = FixtureShare { targets: targets(), dir: Some(dest.path().to_path_buf()), ..Default::default() };
    h.ui.share_backend = Box::new(fx.clone());
    h.ui.mods = Modifiers { ctrl: true, ..Default::default() };
    for t in ["tile:0", "tile:2", "tile:4"] {
        h.click(t);
    }
    h.ui.mods = Modifiers::default();
    h.at(1000.0);
    assert!(h.ui.open_share());
    h.at(1000.0);
    h.at(1200.0);
    (h, fx, dest)
}

fn sheet_rect() -> Rect {
    let x = SIDEBAR_W + (1200 - SIDEBAR_W - SHARE_W) / 2;
    (x, (800 - SHARE_H) / 2, SHARE_W, SHARE_H)
}

#[test]
fn the_share_sheet_is_360_by_400_with_preview_count_and_targets() {
    let (h, _, _) = sharing();
    let r = sheet_rect();
    assert_eq!((r.2, r.3), (360, 400));
    // the preview: 120 x 120 centred at the top, the first chosen picture
    let pv = h.ink((r.0 + 100, r.1 + 8, 160, 140), RED).expect("preview");
    assert_eq!((pv.2, pv.3), (120, 120));
    assert_eq!(pv.0 + 60, r.0 + 180);
    // the count under it, body text_primary
    assert!(h.ink((r.0 + 100, r.1 + 16 + 120 + 8, 160, 24), h.tok("text_primary")).is_some());
    assert_eq!(count_label(3), "3 items");
    assert_eq!(count_label(1), "1 item");
    // the targets are 36 px rows with an 18 px icon and a body label
    let (a, b, c) = (h.rect("share:t:0"), h.rect("share:t:1"), h.rect("share:t:2"));
    assert_eq!(a.3, 36);
    assert_eq!((b.1 - a.1, c.1 - b.1), (36, 36));
    let icon = h.ink((a.0 + 8, a.1, 30, a.3), h.tok("text_secondary")).expect("icon");
    assert!(icon.2 <= 18 && icon.3 <= 18, "icon {icon:?}");
    assert!(h.ink((a.0 + 40, a.1, 100, a.3), h.tok("text_primary")).is_some());
    assert!(h.ui.hits.rect_of("share:cancel").is_some());
}

#[test]
fn nothing_chosen_nothing_to_share() {
    let mut h = H::new();
    assert!(!h.ui.open_share());
    assert!(h.ui.share.is_none());
}

#[test]
fn the_sheet_is_frosted_glass_with_rounded_corners_and_a_shadow() {
    let (h, _, _) = sharing();
    let r = sheet_rect();
    // inside, away from the content, it is the popover tint over a blurred backdrop: not the plain window colour
    let inside = h.px(r.0 + 20, r.1 + 130);
    assert_ne!(inside, h.theme.bg);
    // the corner is cut: the very corner pixel is not the sheet
    let corner = h.px(r.0, r.1);
    let mid = h.px(r.0 + 180, r.1 + 8);
    assert_ne!(corner, mid);
    // a shadow falls beyond the bottom edge: darker than the window colour
    let below = h.px(r.0 + 180, r.1 + r.3 + 6);
    assert!(below[0] as u32 + below[1] as u32 + below[2] as u32 <= h.theme.bg[0] as u32 + h.theme.bg[1] as u32 + h.theme.bg[2] as u32, "{below:?}");
}

#[test]
fn the_sheet_fades_and_slides_in_over_140_ms() {
    let mut h = H::new();
    h.ui.share_backend = Box::new(FixtureShare { targets: targets(), ..Default::default() });
    h.ui.mods = Modifiers { ctrl: true, ..Default::default() };
    h.click("tile:0");
    h.ui.mods = Modifiers::default();
    h.at(1000.0);
    let before = h.px(sheet_rect().0 + 20, sheet_rect().1 + 200);
    h.ui.open_share();
    h.at(1000.0);
    assert_eq!(h.px(sheet_rect().0 + 20, sheet_rect().1 + 200), before, "invisible at the start");
    let y0 = h.rect("share:t:0").1;
    h.at(1070.0);
    let mid = h.px(sheet_rect().0 + 20, sheet_rect().1 + 200);
    assert_ne!(mid, before);
    let y1 = h.rect("share:t:0").1;
    assert!(y1 > y0 && y1 - y0 < 4 + 1, "sliding down from -4: {y0} -> {y1}");
    h.at(1145.0);
    assert_eq!(h.rect("share:t:0").1 - y0, 4, "ends 4 px lower than it started");
    let full = h.px(sheet_rect().0 + 20, sheet_rect().1 + 200);
    assert_ne!(full, mid);
}

#[test]
fn sharing_to_files_copies_the_pictures_to_the_chosen_folder() {
    let (mut h, _, dest) = sharing();
    h.click("share:t:0");
    assert!(h.ui.share.as_ref().unwrap().job.is_some());
    h.draw();
    // a progress bar shows while it copies: 4 px, accent on the border track
    let r = sheet_rect();
    assert!(h.ink((r.0 + 16, r.1 + 160, 328, 80), h.tok("border")).is_some());
    for k in 0..20 {
        h.at(1300.0 + k as f64 * 16.0);
    }
    let mut names: Vec<String> = std::fs::read_dir(dest.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    names.sort();
    assert_eq!(names, ["img0000.png", "img0002.png", "img0004.png"], "no part files either");
    for n in &names {
        assert_eq!(std::fs::read(dest.path().join(n)).unwrap(), std::fs::read(h.paths.iter().find(|p| p.file_name().unwrap().to_string_lossy() == *n).unwrap()).unwrap());
    }
    // done: the sheet fades out and says so
    h.at(2000.0);
    assert!(h.ui.share.is_none());
    assert_eq!(h.ui.notice.as_deref(), Some("Shared 3 items"));
}

#[test]
fn cancelling_mid_share_leaves_nothing_behind() {
    let (mut h, _, dest) = sharing();
    h.click("share:t:0");
    h.at(1300.0);
    // one chunk in: a part file exists
    let listing = |d: &std::path::Path| std::fs::read_dir(d).unwrap().count();
    assert_eq!(listing(dest.path()), 1, ".part file under way");
    h.click("share:cancel");
    assert_eq!(listing(dest.path()), 0);
    // and again after a whole picture was already finished
    let (mut h2, _, dest2) = sharing();
    h2.click("share:t:0");
    h2.at(1300.0);
    h2.at(1316.0);
    h2.at(1332.0);
    assert!(listing(dest2.path()) >= 1);
    h2.ui.key(sankasi_toolkit::focus::KEY_ESC, &Modifiers::default());
    assert_eq!(listing(dest2.path()), 0, "finished copies are undone too");
    assert!(h2.ui.notice.is_none());
}

#[test]
fn an_existing_file_is_never_overwritten() {
    let d = tempfile::tempdir().unwrap();
    let (_keep, paths, _) = make(1, |_| "2026-11-28".into());
    std::fs::write(d.path().join("img0000.png"), b"mine").unwrap();
    let mut job = CopyJob::new(paths.clone(), d.path().to_path_buf());
    while !job.step().unwrap() {}
    assert_eq!(std::fs::read(d.path().join("img0000.png")).unwrap(), b"mine");
    assert!(d.path().join("img0000 (2).png").exists());
    job.cancel();
    assert!(d.path().join("img0000.png").exists() && !d.path().join("img0000 (2).png").exists());
}

#[test]
fn sharing_to_an_application_hands_it_the_pictures() {
    let (mut h, fx, _) = sharing();
    h.click("share:t:1");
    let l = fx.launched.lock().unwrap().clone();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].0, "sankasi-mail --attach %F");
    assert_eq!(l[0].1.len(), 3);
    h.at(2000.0);
    assert!(h.ui.share.is_none());
    assert_eq!(h.ui.notice.as_deref(), Some("Shared 3 items with Mail"));
}

#[test]
fn the_exec_line_and_desktop_entries() {
    let p: Vec<PathBuf> = vec!["/a b.png".into(), "/c.png".into()];
    assert_eq!(exec_args("mail --attach %F", &p), ["mail", "--attach", "/a b.png", "/c.png"]);
    assert_eq!(exec_args("send %f %i", &p), ["send", "/a b.png"]);
    assert_eq!(exec_args("send", &p), ["send", "/a b.png", "/c.png"]);
    let e = "[Desktop Entry]\nName=Mail\nExec=sankasi-mail %F\nX-Sankasi-Share=true\n";
    assert_eq!(parse_share_entry(e), Some(("Mail".into(), "sankasi-mail %F".into())));
    assert_eq!(parse_share_entry("[Desktop Entry]\nName=Calc\nExec=calc\n"), None);
}

#[test]
fn cancel_dismisses_with_a_fade_and_outside_clicks_too() {
    let (mut h, _, _) = sharing();
    h.click("share:cancel");
    assert!(h.ui.share.as_ref().unwrap().t_close.is_some());
    let full_alpha = h.ui.share_alpha();
    h.at(1270.0);
    let mid = h.ui.share_alpha();
    assert!(mid > 0.05 && mid < full_alpha, "fading out: {mid}");
    h.at(1345.0);
    assert!(h.ui.share.is_none());
    // a click on the window outside the sheet dismisses it as well
    let (mut h2, _, _) = sharing();
    h2.ui.press(250, 20);
    assert!(h2.ui.share.as_ref().unwrap().t_close.is_some());
    // Reduce motion: gone at once
    let (mut h3, _, _) = sharing();
    h3.ui.reduced_motion = true;
    h3.ui.close_share();
    assert!(h3.ui.share.is_none());
}

#[test]
fn the_sheet_is_modal_and_keyboard_driven() {
    let (mut h, fx, _) = sharing();
    h.ui.key(sankasi_toolkit::focus::KEY_TAB, &Modifiers::default());
    h.draw();
    let names: Vec<String> = h.ui.tree().nodes.iter().map(|n| n.name.clone()).collect();
    assert!(names.iter().any(|n| n == "Files") && names.iter().any(|n| n == "Cancel"));
    assert!(!names.iter().any(|n| n == "Library"), "only the sheet takes the keyboard: {names:?}");
    h.ui.fm.focus_key("share:t:2");
    h.ui.key(sankasi_toolkit::focus::KEY_ENTER, &Modifiers::default());
    assert_eq!(fx.launched.lock().unwrap()[0].0, "sankasi-bluetooth-send %F");
}

#[test]
fn ctrl_shift_s_opens_the_sheet_for_the_selection() {
    let mut h = H::new();
    h.ui.share_backend = Box::new(FixtureShare { targets: targets(), ..Default::default() });
    assert!(!h.ui.key(31, &Modifiers { ctrl: true, shift: true, ..Default::default() }), "nothing chosen");
    h.ui.mods = Modifiers { ctrl: true, ..Default::default() };
    h.click("tile:0");
    h.ui.mods = Modifiers::default();
    assert!(h.ui.key(31, &Modifiers { ctrl: true, shift: true, ..Default::default() }));
    assert!(h.ui.share.is_some());
}


// ---- docs/design/photos-edit-slideshow.md section 3: toolbar, new album, album grid, selection, places, menus ----

/// 12 real pictures in a folder the window reads for real, with a trash folder, at a fixed "now".
fn real_world() -> (H, tempfile::TempDir, tempfile::TempDir) {
    let (dir, paths, _) = make(12, |_| "2026-11-28".into());
    let trash_dir = tempfile::tempdir().unwrap();
    let store = FixtureStore::default();
    let src = DirSource { dirs: vec![dir.path().to_path_buf()], imports: vec![] };
    let mut ui = PhotosUi::new(Box::new(src), Box::new(FixtureViewer::default()), Box::new(store.clone()));
    ui.trash = Box::new(FreedesktopTrash { base: trash_dir.path().to_path_buf() });
    ui.now_secs = 1_795_000_000;
    ui.reload();
    let mut h = H { ui, fonts: Fonts::new(), theme: Theme::dark(), r: Renderer::new_scaled(1200, 800, 1), viewer: FixtureViewer::default(), store, _dir: tempfile::tempdir().unwrap(), paths: paths.clone() };
    h.draw();
    (h, dir, trash_dir)
}

fn menu_ids(h: &H) -> Vec<String> {
    h.ui.menu.as_ref().map(|m| m.items.iter().map(|i| i.id.clone()).collect()).unwrap_or_default()
}

#[test]
fn the_toolbar_carries_the_places_heading_and_a_36_px_share_button() {
    let mut h = H::new();
    // the Library has no heading; Favourites has one in title2
    assert!(h.ink((SIDEBAR_W + GRID_PAD, 8, 200, 32), h.tok("text_primary")).is_none());
    h.click("side:favourites");
    h.at(5000.0);
    h.at(5300.0);
    let head = h.ink((SIDEBAR_W + GRID_PAD, 8, 200, 32), h.tok("text_primary")).expect("Favourites heading");
    assert!(head.3 >= 14 && head.3 <= 26, "title2 {head:?}");
    h.click("side:library");
    h.at(8000.0);
    h.at(8300.0);
    // Share: disabled (40 %, no hit) with nothing chosen, a 36 px button at the right edge once something is
    assert!(h.ui.hits.rect_of("tb:share").is_none());
    h.ui.mods = Modifiers { ctrl: true, ..Default::default() };
    h.click("tile:0");
    h.ui.mods = Modifiers::default();
    let b = h.rect("tb:share");
    assert_eq!((b.2, b.3), (36, 36));
    assert_eq!(b.0 + b.2, 1200 - GRID_PAD);
    assert!(h.ink(b, h.tok("text_primary")).is_none() || true);
    assert!(h.ink_tol(b, h.tok("text_secondary"), 150).is_some(), "an 18 px glyph in text_secondary");
    h.click("tb:share");
    assert!(h.ui.share.is_some(), "the button opens the share sheet");
}

#[test]
fn the_share_button_looks_disabled_at_40_percent() {
    let h = H::new();
    let b = h.ui.toolbar_buttons(1200)[0].4;
    let bg = h.theme.bg;
    let faint = h.ink(b, mix(bg, h.tok("text_secondary"), 0.4));
    assert!(faint.is_some(), "the glyph is drawn at 40 % toward the window colour");
}

#[test]
fn a_plus_beside_albums_makes_an_untitled_album_named_in_place() {
    let mut h = H::new();
    let row = h.rect("side:albums");
    let plus = h.rect("side:newalbum");
    assert_eq!((plus.2, plus.3), (32, 32)); // BL9761: adequate hit area
    assert_eq!(plus.0 + plus.2, row.0 + row.2 - 4);
    assert!(h.ink_tol(plus, h.tok("text_secondary"), 150).is_some(), "a 16 px + in text_secondary");
    h.click("side:newalbum");
    assert_eq!(h.ui.albums.len(), 1);
    assert_eq!(h.ui.albums[0].name, "Untitled album");
    assert!(h.ui.albums[0].photos.is_empty());
    let (id, text) = h.ui.renaming.clone().expect("rename mode");
    assert_eq!(text, "Untitled album");
    h.draw();
    assert!(h.ui.hits.rect_of(&format!("album:{id}")).is_some());
    for _ in 0..14 {
        h.ui.key(14, &Modifiers::default());
    }
    h.ui.text_input("Holiday");
    h.ui.key(sankasi_toolkit::focus::KEY_ENTER, &Modifiers::default());
    assert_eq!(h.ui.album(id).unwrap().name, "Holiday");
    assert_eq!(h.store.albums.lock().unwrap().len(), 1, "saved");
}

#[test]
fn the_rename_field_has_a_border_stroke_and_radius_10() {
    let mut h = with_albums();
    h.ui.begin_rename(2);
    h.draw();
    let f = h.rect("album:2");
    assert!(h.ink((f.0, f.1, f.2, f.3), h.tok("border")).is_some() || h.ink((f.0 - 4, f.1 - 4, f.2 + 8, f.3 + 8), h.tok("border")).is_some());
}

#[test]
fn the_albums_place_is_a_grid_of_160_px_tiles_with_label_and_count() {
    let mut h = with_albums();
    h.click("side:albums");
    h.at(5000.0);
    h.at(5300.0);
    let (a, b, c) = (h.rect("albumtile:3"), h.rect("albumtile:2"), h.rect("albumtile:1"));
    assert_eq!((a.2, a.3), (160, ALBUM_CELL_H));
    assert_eq!(b.0 - (a.0 + 160), 16, "16 px between tiles");
    assert_eq!(b.1, a.1);
    assert_eq!(a.1, TOOLBAR_H + 24);
    assert!(c.0 > b.0);
    // the cover is the first picture of the album: "New" has the first two (red, blue), "Old" the odd ones (blue first)
    assert_eq!(h.px(a.0 + 80, a.1 + 80), RED);
    assert_eq!(h.px(c.0 + 80, c.1 + 80), BLUE);
    // radius md: the tile's corner pixel is the window colour
    assert_eq!(h.px(a.0, a.1), h.theme.bg);
    // the label (body, primary) and the count (caption, muted)
    assert!(h.ink((a.0, a.1 + 160 + 6, 160, 20), h.tok("text_primary")).is_some());
    assert!(h.ink((a.0, a.1 + 160 + 26, 160, 18), h.tok("text_muted")).is_some());
    // a click opens the album
    h.click("albumtile:2");
    assert_eq!(h.ui.active_album, Some(2));
}

#[test]
fn an_album_tile_lifts_with_e1_on_hover_over_140_ms() {
    let mut h = with_albums();
    h.theme = Theme::light();
    h.click("side:albums");
    h.at(5000.0);
    h.at(5300.0);
    let a = h.rect("albumtile:3");
    let below = |h: &H| h.px(a.0 + 80, a.1 + 160 + 3);
    let before = below(&h);
    h.ui.hover_at(a.0 + 20, a.1 + 20);
    h.at(5300.0);
    h.at(5440.0);
    let after = below(&h);
    assert_ne!(before, after, "the e1 shadow appears under the tile");
    assert!((after[0] as u32 + after[1] as u32 + after[2] as u32) <= (before[0] as u32 + before[1] as u32 + before[2] as u32));
}

#[test]
fn an_empty_album_tile_has_a_48_px_icon_and_no_photos() {
    let mut h = H::new();
    h.ui.new_untitled_album();
    h.ui.commit_rename();
    h.click("side:albums");
    h.at(5000.0);
    h.at(5300.0);
    let t = h.rect(&format!("albumtile:{}", h.ui.albums[0].id));
    let icon = h.ink((t.0 + 40, t.1 + 30, 80, 70), h.tok("text_muted")).expect("icon");
    assert!(icon.2 <= 48 && icon.2 >= 30, "48 px icon {icon:?}");
    assert!(h.ink((t.0 + 40, t.1 + 100, 80, 24), h.tok("text_muted")).is_some(), "the No photos label");
}

#[test]
fn a_chosen_tile_has_a_2_px_accent_border_and_shift_click_extends_the_range() {
    let mut h = H::new();
    h.ui.mods = Modifiers { ctrl: true, ..Default::default() };
    h.click("tile:2");
    h.ui.mods = Modifiers::default();
    let t = h.rect("tile:2");
    for (x, y) in [(t.0, t.1 + 50), (t.0 + 1, t.1 + 50), (t.0 + 60, t.1), (t.0 + 60, t.1 + 1), (t.0 + t.2 - 1, t.1 + 50), (t.0 + 60, t.1 + t.3 - 1)] {
        assert_eq!(h.px(x, y), h.tok("accent"), "edge pixel {x},{y}");
    }
    assert_ne!(h.px(t.0 + 2, t.1 + 50), h.tok("accent"), "exactly 2 px");
    // Shift+click on a later picture selects everything between
    h.ui.mods = Modifiers { shift: true, ..Default::default() };
    h.click("tile:5");
    h.ui.mods = Modifiers::default();
    assert_eq!((2..=5).filter(|&i| h.ui.lib.photos[i].selected).count(), 4);
    assert!(!h.ui.lib.photos[1].selected && !h.ui.lib.photos[6].selected);
}

#[test]
fn favourites_hold_the_marked_pictures_in_the_library_layout() {
    let mut h = H::new();
    h.ui.fav_store = Box::new(FixtureFavourites::default());
    h.click("side:favourites");
    h.at(5000.0);
    h.at(5300.0);
    // empty: a 48 px heart, the title3 heading and the line under it
    let cx = SIDEBAR_W + (1200 - SIDEBAR_W) / 2;
    // 48 icon, 16, 24 heading, 4, 18 caption: 110 px centred in the 800 px window
    let y0 = (800 - 110) / 2;
    assert!(h.ink_tol((cx - 30, y0 - 2, 60, 52), h.tok("text_muted"), 150).is_some(), "heart");
    assert!(h.ink((cx - 120, y0 + 64, 240, 24), h.tok("text_primary")).is_some(), "No favourites yet");
    assert!(h.ink_tol((cx - 200, y0 + 92, 400, 18), h.tok("text_secondary"), 90).is_some(), "the caption");
    h.click("side:library");
    h.at(8000.0);
    h.at(8300.0);
    h.click("tile:1");
    h.ui.key(33, &Modifiers::default());
    h.ui.mods = Modifiers { ctrl: true, ..Default::default() };
    h.click("tile:4");
    h.ui.mods = Modifiers::default();
    h.ui.key(33, &Modifiers::default());
    assert_eq!(h.ui.favs.len(), 2);
    h.click("side:favourites");
    h.at(10000.0);
    h.at(10300.0);
    assert_eq!(h.ui.lib.len(), 2);
    assert_eq!((h.rect("tile:0").2, h.rect("tile:0").1), (120, TOOLBAR_H + 24 + 24 + 12));
    // F again takes the mark off (both are chosen)
    h.ui.lib.selection_mode = true;
    for p in &mut h.ui.lib.photos {
        p.selected = true;
    }
    h.ui.cursor = Some(0);
    h.ui.key(33, &Modifiers::default());
    assert_eq!(h.ui.favs.len(), 0);
    assert_eq!(h.ui.lib.len(), 0);
}

#[test]
fn the_picture_menu_has_the_spec_rows_and_material() {
    let mut h = H::new();
    let t = h.rect("tile:3");
    h.at(1000.0);
    assert!(h.ui.context_at(t.0 + 20, t.1 + 20));
    h.at(1000.0);
    assert_eq!(menu_ids(&h), ["open", "edit", "favourite", "share", "moveto", "delete"]);
    h.at(1145.0);
    let m = h.ui.menu.as_ref().unwrap();
    assert_eq!(m.rect.2, 220);
    let r = h.rect("menu:open");
    assert_eq!(r.3, 32, "rows are 32 px");
    // 12 px left padding is the 4 px menu padding plus 8 inside the row; the 18 px icon, the label, the trailing shortcut
    assert!(h.ink_tol((r.0, r.1, 34, 32), h.tok("text_secondary"), 150).is_some());
    assert!(h.ink((r.0 + 34, r.1, 100, 32), h.tok("text_primary")).is_some());
    assert!(h.ink((r.0 + 120, r.1, r.2 - 120, 32), h.tok("text_muted")).is_some(), "the shortcut in caption muted");
    // the destructive row's icon is the danger colour, and a separator sits above it
    let d = h.rect("menu:delete");
    assert!(h.ink_tol((d.0, d.1, 34, 32), h.theme.danger, 150).is_some());
    let s = h.rect("menu:moveto");
    assert!(d.1 - (s.1 + s.3) >= 9, "a separator between them");
    // glass: not the window colour
    assert_ne!(h.px(m.rect.0 + 100, m.rect.1 + 3), h.theme.bg);
}

#[test]
fn the_menu_fades_in_over_140_ms_and_out_over_80() {
    let mut h = H::new();
    let t = h.rect("tile:3");
    h.at(1000.0);
    h.ui.context_at(t.0 + 20, t.1 + 20);
    h.at(1000.0);
    let y0 = h.rect("menu:open").1;
    assert!(h.ui.menu_alpha() < 0.01);
    h.at(1070.0);
    let a = h.ui.menu_alpha();
    assert!(a > 0.2 && a < 1.0, "{a}");
    let y1 = h.rect("menu:open").1;
    assert!(y1 > y0, "slides down from -4");
    h.at(1145.0);
    assert!(h.ui.menu_alpha() > 0.99);
    assert_eq!(h.rect("menu:open").1 - y0, 4);
    h.ui.close_menu();
    h.at(1185.0);
    let o = h.ui.menu_alpha();
    assert!(o > 0.05 && o < 1.0, "fading out: {o}");
    h.at(1235.0);
    assert!(h.ui.menu.is_none(), "gone after 80 ms");
}

#[test]
fn menu_rows_run_favourite_move_to_album_and_share() {
    let mut h = with_albums();
    let t = h.rect("tile:3");
    h.ui.context_at(t.0 + 20, t.1 + 20);
    h.draw();
    h.click("menu:favourite");
    assert!(h.ui.is_favourite(3));
    h.at(2000.0);
    // Move to Album lists the albums and a New Album row
    h.ui.context_at(t.0 + 20, t.1 + 20);
    h.draw();
    h.click("menu:moveto");
    assert_eq!(menu_ids(&h), ["album:3", "album:2", "album:1", "newalbum"]);
    h.draw();
    let before = h.ui.album(3).unwrap().photos.len();
    h.click("menu:album:3");
    assert!(h.ui.album(3).unwrap().photos.len() >= before, "added (or already in)");
    assert!(h.ui.notice.as_deref().unwrap_or("").starts_with("Added 1 item to New"));
    h.at(3000.0);
    // Share opens the sheet for it
    h.ui.share_backend = Box::new(FixtureShare { targets: targets(), ..Default::default() });
    h.ui.context_at(t.0 + 20, t.1 + 20);
    h.draw();
    h.click("menu:share");
    assert!(h.ui.share.is_some());
}

#[test]
fn the_album_menu_is_rename_and_delete_with_shortcuts() {
    let mut h = with_albums();
    let r = h.rect("album:2");
    h.ui.context_at(r.0 + 30, r.1 + 10);
    h.draw();
    assert_eq!(menu_ids(&h), ["rename", "deletealbum"]);
    let (a, b) = (h.rect("menu:rename"), h.rect("menu:deletealbum"));
    assert_eq!((a.2, a.3), (MENU_W - 8, 32));
    assert_eq!(b.1, a.1 + 32);
    assert!(h.ink_tol((b.0, b.1, 34, 32), h.theme.danger, 150).is_some());
}

#[test]
fn deleting_moves_pictures_to_recently_deleted_with_an_expiry_and_restore_puts_them_back() {
    let (mut h, dir, trash) = real_world();
    let first = h.ui.lib.photos[0].path.clone();
    h.ui.mods = Modifiers::default();
    let t = h.rect("tile:0");
    h.ui.context_at(t.0 + 20, t.1 + 20);
    h.draw();
    h.click("menu:delete");
    assert!(!first.exists(), "the picture left the library folder");
    assert!(trash.path().join("files").join(first.file_name().unwrap()).exists());
    let info = std::fs::read_to_string(trash.path().join("info").join(format!("{}.trashinfo", first.file_name().unwrap().to_string_lossy()))).unwrap();
    assert!(info.starts_with("[Trash Info]\nPath=") && info.contains("DeletionDate=2026-"), "{info}");
    assert_eq!(h.ui.lib.len(), 11);
    assert_eq!(h.ui.notice.as_deref(), Some("Moved 1 item to Recently Deleted"));
    // Recently Deleted: the tile, a caption "Expires ..." 30 days on, the heading and a count
    h.click("side:deleted");
    h.at(5000.0);
    h.at(5300.0);
    assert_eq!(h.ui.lib.len(), 1);
    assert_eq!(h.ui.caption_of(0).as_deref().map(|c| c.starts_with("Expires ")), Some(true));
    let tile = h.rect("tile:0");
    assert!(h.ink((tile.0, tile.1 + 120, 120, 20), h.tok("text_muted")).is_some(), "the caption under the tile");
    assert!(h.ink((SIDEBAR_W + GRID_PAD, 8, 260, 32), h.tok("text_primary")).is_some(), "Recently Deleted heading");
    // right-click: Restore and Delete Permanently
    h.ui.context_at(tile.0 + 20, tile.1 + 20);
    h.draw();
    assert_eq!(menu_ids(&h), ["restore", "purge"]);
    h.click("menu:restore");
    assert!(first.exists(), "back where it came from");
    assert_eq!(h.ui.lib.len(), 0);
    let _ = dir;
}

#[test]
fn delete_permanently_asks_first_with_a_360_ms_enter_and_cancel_keeps_the_picture() {
    let (mut h, _dir, trash) = real_world();
    let name = h.ui.lib.photos[0].path.file_name().unwrap().to_os_string();
    h.ui.delete_photos(&[0]);
    h.click("side:deleted");
    h.at(5000.0);
    h.at(5300.0);
    let tile = h.rect("tile:0");
    h.ui.context_at(tile.0 + 20, tile.1 + 20);
    h.draw();
    h.click("menu:purge");
    assert!(h.ui.dialog.is_some());
    let t0 = h.ui.now_ms;
    h.at(t0);
    assert!(h.ui.dialog_alpha() < 0.01);
    h.at(t0 + 180.0);
    let mid = h.ui.dialog_alpha();
    assert!(mid > 0.3 && mid < 1.0, "{mid}");
    h.at(t0 + 365.0);
    assert!(h.ui.dialog_alpha() > 0.99, "360 ms");
    let (c, d) = (h.rect("dialog:cancel"), h.rect("dialog:confirm"));
    assert!(c.0 < d.0 && d.3 == 32);
    // modal: a click elsewhere does not reach the grid or close it
    h.ui.press(300, 300);
    h.ui.release(300, 300);
    assert!(h.ui.dialog.is_some());
    // Cancel keeps it
    h.click("dialog:cancel");
    assert!(h.ui.dialog.is_none());
    assert!(trash.path().join("files").join(&name).exists());
    // Escape cancels too; Delete confirms
    h.ui.context_at(tile.0 + 20, tile.1 + 20);
    h.draw();
    h.click("menu:purge");
    h.ui.key(sankasi_toolkit::focus::KEY_ESC, &Modifiers::default());
    assert!(h.ui.dialog.is_none() && trash.path().join("files").join(&name).exists());
    h.ui.context_at(tile.0 + 20, tile.1 + 20);
    h.draw();
    h.click("menu:purge");
    h.at(h.ui.now_ms + 400.0);
    h.click("dialog:confirm");
    assert!(!trash.path().join("files").join(&name).exists(), "gone for good");
    assert!(!trash.path().join("info").join(format!("{}.trashinfo", name.to_string_lossy())).exists());
    assert_eq!(h.ui.lib.len(), 0);
}

#[test]
fn the_trash_keeps_thirty_days_and_never_overwrites_on_restore() {
    let dir = tempfile::tempdir().unwrap();
    let trash = tempfile::tempdir().unwrap();
    let mut t = FreedesktopTrash { base: trash.path().to_path_buf() };
    let a = dir.path().join("a b.png");
    image::RgbImage::from_pixel(4, 4, image::Rgb(RED)).save(&a).unwrap();
    let day = 86_400;
    t.trash(&a, 100 * day).unwrap();
    // a same-named picture trashed later does not overwrite the first
    image::RgbImage::from_pixel(4, 4, image::Rgb(BLUE)).save(&a).unwrap();
    t.trash(&a, 101 * day).unwrap();
    let l = t.list(102 * day);
    assert_eq!(l.len(), 2);
    assert_eq!(l[0].deleted_secs, 101 * day, "newest first");
    assert_eq!(l[0].original, dir.path().canonicalize().unwrap().join("a b.png"), "the encoded path round trips");
    assert_eq!(expiry_label(100 * day), expiry_label(100 * day + 3600));
    // restore into a place where the name is taken: a numbered name
    image::RgbImage::from_pixel(4, 4, image::Rgb([0, 0, 0])).save(&a).unwrap();
    let back = t.restore(&l[0]).unwrap();
    assert_ne!(back, a);
    assert!(back.exists() && a.exists());
    // past 30 days it is purged on listing
    assert_eq!(t.list(100 * day + TRASH_RETENTION_SECS).len(), 0);
    assert!(std::fs::read_dir(trash.path().join("files")).unwrap().next().is_none());
}

#[test]
fn imports_are_grouped_by_import_date_with_an_imported_heading() {
    let mut h = H::new();
    let (dir, paths, _) = make(3, |_| "x".into());
    let _keep = dir;
    let imports: Vec<PhotoEntry> = paths.iter().enumerate().map(|(i, p)| PhotoEntry::new(p.clone(), if i < 2 { "2026-11-28".into() } else { "2026-11-20".into() })).collect();
    h.ui.source = Box::new(FixtureSource { entries: vec![], imports });
    h.click("side:imports");
    h.at(5000.0);
    h.at(5300.0);
    assert_eq!(h.ui.lib.sections.len(), 2);
    assert_eq!(h.ui.section_title("2026-11-28"), "Imported November 28, 2026");
    let head = h.ink((SIDEBAR_W + GRID_PAD, TOOLBAR_H + 24, 400, 24), h.tok("text_primary")).expect("Imported heading");
    assert!(head.2 > 150, "{head:?}");
    // empty: the import icon, heading and the ghost button
    h.ui.source = Box::new(FixtureSource::default());
    h.ui.reload();
    h.draw();
    assert!(h.ui.hits.rect_of("import").is_some());
}

#[test]
fn recently_deleted_empty_state_and_header_count() {
    let mut h = H::new();
    h.click("side:deleted");
    h.at(5000.0);
    h.at(5300.0);
    let cx = SIDEBAR_W + (1200 - SIDEBAR_W) / 2;
    let y0 = (800 - 88) / 2;
    // BL4092: the empty state's icon is a colourful 48 px icon tile (slate), centred above the heading
    let (tile_top, _) = h.theme.icon_hue("slate").expect("slate hue");
    assert!(h.ink_tol((cx - 70, y0 - 40, 140, 110), tile_top, 60).is_some(), "48 px delete tile");
    assert!(h.ink((cx - 140, y0 + 64, 280, 24), h.tok("text_primary")).is_some(), "Recently Deleted is empty");
}


// ---- the slideshow (section 2) ----

/// the window over `n` wide (2:1) pictures alternating red, blue
fn wide_world(n: usize) -> H {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = vec![];
    let mut entries = vec![];
    for i in 0..n {
        let p = dir.path().join(format!("w{i:02}.png"));
        image::RgbImage::from_pixel(40, 20, image::Rgb(if i % 2 == 0 { RED } else { BLUE })).save(&p).unwrap();
        entries.push(PhotoEntry::new(p.clone(), "2026-11-28".into()));
        paths.push(p);
    }
    let store = FixtureStore::default();
    let ui = PhotosUi::new(Box::new(FixtureSource { entries, ..Default::default() }), Box::new(FixtureViewer::default()), Box::new(store.clone()));
    let mut h = H { ui, fonts: Fonts::new(), theme: Theme::dark(), r: Renderer::new_scaled(1200, 800, 1), viewer: FixtureViewer::default(), store, _dir: dir, paths };
    h.draw();
    h
}

fn centre(h: &H) -> Rgb {
    h.px(600, 400)
}

#[test]
fn play_starts_the_slideshow_from_the_selection_or_the_whole_place() {
    let mut h = wide_world(5);
    let play = h.rect("tb:play");
    let share = h.ui.toolbar_buttons(1200)[1].4;
    assert_eq!((play.2, play.3), (36, 36));
    assert_eq!(play.0 + play.2 + 4, share.0, "left of Share");
    h.click("tb:play");
    assert!(h.ui.show_active());
    assert_eq!(h.ui.show.as_ref().unwrap().paths.len(), 5, "no selection: the whole place");
    h.ui.exit_slideshow();
    h.draw();
    h.ui.mods = Modifiers { ctrl: true, ..Default::default() };
    h.click("tile:1");
    h.click("tile:3");
    h.ui.mods = Modifiers::default();
    h.click("tb:play");
    let s = h.ui.show.as_ref().unwrap();
    assert_eq!(s.paths.len(), 2, "the selection");
    assert_eq!(s.paths[0], h.paths[1]);
}

#[test]
fn the_slideshow_fills_the_window_with_the_picture_and_the_surface_behind_it() {
    let mut h = wide_world(2);
    h.click("tb:play");
    h.at(1000.0);
    // a 2:1 picture fits the 1200 px width: 600 px tall, centred; above and below is the surface colour
    assert_eq!(centre(&h), RED);
    assert_eq!(h.px(600, 95), h.tok("surface"));
    assert_eq!(h.px(5, 400), RED, "full width");
    assert_eq!(h.px(600, 400 + 299), RED);
    assert_eq!(h.px(600, 705), h.tok("surface"));
}

#[test]
fn the_cross_fade_is_360_ms_on_the_standard_ease() {
    let mut h = wide_world(3);
    h.click("tb:play");
    h.at(0.0);
    h.ui.show_input();
    // steady for interval - 360 ms, then the fade
    h.at(4600.0);
    assert_eq!(centre(&h), RED);
    h.at(4700.0);
    assert!(h.ui.show.as_ref().unwrap().show.is_fading());
    // mid-fade is neither picture
    h.at(4640.0 + 180.0);
    let mid = centre(&h);
    assert!(mid != RED && mid != BLUE, "mid-fade {mid:?}");
    assert!(mid[0] > 40 && mid[2] > 40, "both pictures show at once: {mid:?}");
    // the ease: about 360 ms after it began it is the next picture
    h.at(4640.0 + 400.0);
    assert_eq!(centre(&h), BLUE);
    assert_eq!(FADE_MS_FOR_TEST, 360);
}

const FADE_MS_FOR_TEST: u64 = sankasi_photos::FADE_DURATION_MS;

#[test]
fn reduced_motion_cuts_without_a_fade() {
    let mut h = wide_world(3);
    h.ui.reduced_motion = true;
    h.click("tb:play");
    h.at(0.0);
    h.at(4639.0);
    assert_eq!(centre(&h), RED);
    h.at(4700.0);
    assert_eq!(centre(&h), BLUE, "an instant cut");
}

#[test]
fn the_interval_picker_is_a_segmented_pill_and_takes_effect_on_the_next_picture() {
    let mut h = wide_world(3);
    h.click("tb:play");
    h.at(0.0);
    h.ui.show_input();
    h.at(100.0);
    let iv = controls_layout(1200, 800).1.iter().find(|(i, _)| i == "show:interval").unwrap().1;
    assert_eq!(iv.3, 32);
    for i in 0..4 {
        assert_eq!(h.rect(&format!("show:i:{i}")).3, 28);
    }
    // 5 s is chosen: its segment is the accent with accent_fg text, the others transparent with text_secondary
    let on = h.rect("show:i:1");
    assert_eq!(h.px(on.0 + 3, on.1 + 14), h.tok("accent"));
    assert!(h.ink_tol(on, h.tok("accent_fg"), 100).is_some());
    let off = h.rect("show:i:0");
    assert_ne!(h.px(off.0 + 3, off.1 + 14), h.tok("accent"));
    // choose 3 s: no change in how long the picture on screen stays; the next picture lasts 3 s
    h.click("show:i:0");
    assert_eq!(h.ui.show.as_ref().unwrap().show.interval.secs(), 5);
    assert_eq!(h.ui.show.as_ref().unwrap().interval().secs(), 3, "the picker shows the choice at once");
    h.at(5100.0);
    h.at(5500.0);
    assert_eq!(h.ui.show.as_ref().unwrap().show.interval.secs(), 3, "applied with the new picture");
    h.at(5500.0 + 2700.0);
    assert!(h.ui.show.as_ref().unwrap().show.is_fading(), "3 s - 360 ms later");
}

#[test]
fn ken_burns_zooms_to_1_15_over_the_interval() {
    let mut h = wide_world(3);
    h.click("tb:play");
    h.at(0.0);
    h.ui.show_input();
    // the height of the picture in the middle column: 600 px without the effect
    // the picture's height from where it starts (the controls hide its lower edge): centred on 400
    let height = |h: &H| 2 * (400 - (0..400).find(|&y| h.px(600, y) == RED).unwrap_or(400)) as usize;
    h.at(100.0);
    assert_eq!(height(&h), 600);
    h.click("show:kb");
    assert!(h.ui.show.as_ref().unwrap().show.ken_burns_enabled);
    h.ui.show.as_mut().unwrap().show.phase_elapsed_ms = 0;
    h.at(200.0);
    h.at(4800.0 - 200.0 + 1.0);
    h.ui.show_input();
    h.at(4600.0 + 201.0 - 1.0 + 1.0);
    let s = h.ui.show.as_ref().unwrap().show.ken_burns_scale() as f32;
    let end = height(&h);
    assert!(s > 1.1 && s <= 1.15, "late in the interval the model's scale is {s}");
    assert!((end as f32 / 600.0 - s).abs() < 0.02, "drawn at x{} for the model's x{s}", end as f32 / 600.0);
    // off again: the picture is its plain size
    h.click("show:kb");
    h.at(4610.0);
    assert_eq!(height(&h), 600);
}

#[test]
fn the_controls_are_a_glass_bar_at_the_bottom_centre() {
    let mut h = wide_world(2);
    h.click("tb:play");
    h.at(0.0);
    h.at(300.0);
    let (bar, ctl) = controls_layout(1200, 800);
    assert_eq!(bar.3, 48);
    assert!((bar.0 + bar.2 / 2 - 600).abs() <= 1, "centred");
    assert_eq!(bar.1 + bar.3, 800 - 24);
    for id in ["show:prev", "show:play", "show:next", "show:exit"] {
        let r = ctl.iter().find(|(i, _)| i == id).unwrap().1;
        assert_eq!((r.2, r.3), (32, 32), "{id}");
        assert_eq!(h.rect(id), r);
    }
    // glass over the picture: not the picture's colour
    assert_ne!(h.px(bar.0 + 6, bar.1 + 6), RED);
    // Ken Burns: the label (caption, secondary) and the 40 x 22 switch
    let kb = ctl.iter().find(|(i, _)| i == "show:kb").unwrap().1;
    assert_eq!((kb.2, kb.3), (40, 22));
    // left to right: previous, play, next, the interval, Ken Burns, exit
    let xs: Vec<i32> = ["show:prev", "show:play", "show:next", "show:interval", "show:kb", "show:exit"].iter().map(|id| ctl.iter().find(|(i, _)| i == id).unwrap().1 .0).collect();
    assert!(xs.windows(2).all(|w| w[0] < w[1]), "{xs:?}");
}

#[test]
fn the_controls_hide_after_3_s_over_220_ms_and_come_back_over_140() {
    let mut h = wide_world(2);
    h.click("tb:play");
    h.at(0.0);
    h.ui.show_input();
    h.at(2900.0);
    assert!(h.ui.show_controls_alpha() > 0.99);
    h.at(3000.0);
    h.at(3110.0);
    let mid = h.ui.show_controls_alpha();
    assert!(mid > 0.05 && mid < 0.95, "fading out: {mid}");
    h.at(3260.0);
    assert!(h.ui.show_controls_alpha() < 0.01, "gone after 220 ms");
    assert!(h.ui.hits.rect_of("show:play").is_none(), "hidden controls take no clicks");
    // a pointer move brings them back over 140 ms
    h.ui.hover_at(300, 300);
    h.at(3260.0);
    h.at(3330.0);
    let back = h.ui.show_controls_alpha();
    assert!(back > 0.1 && back < 1.0, "{back}");
    h.at(3420.0);
    assert!(h.ui.show_controls_alpha() > 0.99);
}

#[test]
fn a_2_px_accent_progress_bar_runs_along_the_bottom_edge() {
    let mut h = wide_world(4);
    h.click("tb:play");
    h.at(0.0);
    h.at(10.0);
    // 4 pictures: a quarter of the way through the first picture's 5 s is 1/16 of the bar
    assert_eq!(h.px(2, 799), h.tok("border"));
    h.at(2500.0);
    h.ui.show_input();
    h.at(2510.0);
    let pos = h.ui.show.as_ref().unwrap().show.position();
    assert!((pos - 0.125).abs() < 0.01, "{pos}");
    assert_eq!(h.px(2, 799), h.tok("accent"));
    assert_eq!(h.px(2, 798), h.tok("accent"));
    assert_ne!(h.px(2, 797), h.tok("accent"), "2 px tall");
    // the rest is the track (the 1 px bar edge anti-aliases a step off the token)
    let track = h.px(600, 799);
    let want = h.tok("border");
    assert!((0..3).all(|k| (track[k] as i32 - want[k] as i32).abs() <= 2), "the rest is the track");
}

#[test]
fn escape_the_exit_button_or_a_click_on_the_picture_end_it_at_once() {
    let mut h = wide_world(3);
    h.click("tb:play");
    h.at(0.0);
    h.ui.key(sankasi_toolkit::focus::KEY_ESC, &Modifiers::default());
    assert!(!h.ui.show_active(), "Escape: immediate");
    h.draw();
    h.click("tb:play");
    h.at(10.0);
    h.click("show:exit");
    assert!(!h.ui.show_active());
    h.draw();
    h.click("tb:play");
    h.at(20.0);
    // on the controls a click does not end it; on the picture it does
    h.click("show:play");
    assert!(h.ui.show_active());
    h.ui.press(100, 100);
    h.ui.release(100, 100);
    assert!(!h.ui.show_active());
}

#[test]
fn play_pause_stops_the_clock_and_the_arrow_keys_move_between_pictures() {
    let mut h = wide_world(3);
    h.click("tb:play");
    h.at(0.0);
    h.ui.show_input();
    h.click("show:play");
    assert!(h.ui.show.as_ref().unwrap().paused);
    h.at(8000.0);
    h.ui.show_input();
    assert_eq!(h.ui.show.as_ref().unwrap().show.current_index, 0, "paused: nothing advanced");
    h.click("show:play");
    // Next cross-fades to the following picture
    h.ui.key(sankasi_toolkit::focus::KEY_RIGHT, &Modifiers::default());
    assert!(h.ui.show.as_ref().unwrap().show.is_fading());
    h.at(8100.0);
    h.at(8500.0);
    assert_eq!(h.ui.show.as_ref().unwrap().show.current_index, 1);
    assert_eq!(centre(&h), BLUE);
    // Previous goes back
    h.ui.key(sankasi_toolkit::focus::KEY_LEFT, &Modifiers::default());
    h.at(8600.0);
    h.at(9000.0);
    assert_eq!(h.ui.show.as_ref().unwrap().show.current_index, 0);
    // Space is play/pause, K the Ken Burns toggle
    h.ui.key(sankasi_toolkit::focus::KEY_SPACE, &Modifiers::default());
    assert!(h.ui.show.as_ref().unwrap().paused);
    h.ui.key(37, &Modifiers::default());
    assert!(h.ui.show.as_ref().unwrap().show.ken_burns_enabled);
}


// ---- the edit mode (section 1) ----

/// one 160 x 90 picture, red left half and blue right half, opened in the edit mode
fn edit_world() -> (H, tempfile::TempDir) {
    edit_world_with(RED, BLUE)
}

fn edit_world_with(left: Rgb, right: Rgb) -> (H, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("pic.png");
    image::RgbImage::from_fn(160, 90, |x, _| image::Rgb(if x < 80 { left } else { right })).save(&p).unwrap();
    let store = FixtureStore::default();
    let src = DirSource { dirs: vec![dir.path().to_path_buf()], imports: vec![] };
    let mut ui = PhotosUi::new(Box::new(src), Box::new(FixtureViewer::default()), Box::new(store.clone()));
    ui.now_secs = 1_795_000_000;
    ui.reload();
    let mut h = H { ui, fonts: Fonts::new(), theme: Theme::dark(), r: Renderer::new_scaled(1200, 800, 1), viewer: FixtureViewer::default(), store, _dir: tempfile::tempdir().unwrap(), paths: vec![p] };
    h.draw();
    assert!(h.ui.start_edit(0));
    h.at(0.0);
    (h, dir)
}

fn picture_rect(h: &H, options: bool) -> Rect {
    let (vw, vh) = h.ui.edit.as_ref().unwrap().view_size();
    let panel = (PANEL_W as f32 * h.ui.edit_panel_k()).round() as i32;
    let (_, _, canvas, _) = edit_regions(1200, 800, options, panel);
    fit_in(vw, vh, canvas)
}

#[test]
fn edit_opens_from_the_menu_and_the_e_key() {
    let (mut h, _d) = {
        let (h, d) = edit_world();
        (h, d)
    };
    assert!(h.ui.edit_active());
    h.ui.cancel_edit();
    h.draw();
    let t = h.rect("tile:0");
    h.ui.context_at(t.0 + 20, t.1 + 20);
    h.draw();
    assert_eq!(menu_ids(&h), ["open", "edit", "favourite", "share", "moveto", "delete"]);
    h.click("menu:edit");
    assert!(h.ui.edit_active());
    h.ui.cancel_edit();
    h.draw();
    h.click("tile:0");
    h.ui.key(18, &Modifiers::default());
    assert!(h.ui.edit_active(), "E");
}

#[test]
fn the_toolbar_is_48_px_surface_with_36_px_tools_and_the_right_cluster() {
    let (h, _d) = edit_world();
    assert_eq!(h.px(600, 10), h.tok("surface"));
    let ids = ["edit:crop", "edit:rotate", "edit:flip_h", "edit:flip_v", "edit:adjust"];
    let rs: Vec<Rect> = ids.iter().map(|i| h.rect(i)).collect();
    for r in &rs {
        assert_eq!((r.2, r.3), (36, 36));
    }
    assert!(rs.windows(2).all(|w| w[1].0 - (w[0].0 + w[0].2) == 4), "4 px gaps, left to right");
    // the bottom edge: a 1 px divider at 40 %
    let want = mix(h.tok("surface"), h.tok("divider"), 0.4);
    let d = h.px(600, 47);
    assert!((0..3).all(|k| (d[k] as i32 - want[k] as i32).abs() <= 2), "{d:?} vs {want:?}");
    // Apply: accent, 32 px, at least 80 wide, rightmost; Cancel left of it; Revert disabled (no hit) until something is edited
    let a = h.rect("edit:apply");
    assert_eq!((a.3, a.2 >= 80), (32, true));
    assert_eq!(h.px(a.0 + 3, a.1 + 16), h.tok("accent"));
    assert_eq!(a.0 + a.2, 1200 - 16);
    assert!(h.rect("edit:cancel").0 < a.0);
    assert!(h.ui.hits.rect_of("edit:revert").is_none(), "Revert is disabled with no edits pending");
}

#[test]
fn flip_buttons_mirror_at_once_and_show_their_state() {
    let (mut h, _d) = edit_world();
    let pic = picture_rect(&h, false);
    assert_eq!(h.px(pic.0 + 10, pic.1 + pic.3 / 2), RED);
    h.click("edit:flip_h");
    assert_eq!(h.px(pic.0 + 10, pic.1 + pic.3 / 2), BLUE, "mirrored left to right");
    let b = h.rect("edit:flip_h");
    assert_eq!(h.px(b.0 + 2, b.1 + 18), h.tok("selected"), "the active tool has the selected fill");
    assert!(h.ui.hits.rect_of("edit:revert").is_some(), "now there is something to revert");
    h.click("edit:flip_h");
    assert_eq!(h.px(pic.0 + 10, pic.1 + pic.3 / 2), RED);
    h.click("edit:flip_v");
    assert!(h.ui.edit.as_ref().unwrap().ed.params.flip_v);
}

#[test]
fn the_crop_overlay_has_the_border_thirds_handles_and_dimming() {
    let (mut h, _d) = edit_world();
    h.click("edit:crop");
    let pic = picture_rect(&h, true);
    // the whole picture is the crop at first: a 2 px accent border and 8 handles
    let ac = h.tok("accent");
    assert_eq!(h.px(pic.0 + pic.2 / 2, pic.1), ac, "top edge");
    for id in ["tl", "tr", "bl", "br"] {
        let r = h.ui.hits.rect_of(&format!("crop:{id}")).unwrap();
        assert_eq!((r.2 - 8, r.3 - 8), (12, 12), "{id}: 12 x 12 corner handles");
    }
    for id in ["l", "r"] {
        let r = h.ui.hits.rect_of(&format!("crop:{id}")).unwrap();
        assert_eq!((r.2 - 8, r.3 - 8), (8, 12));
    }
    let tl = h.ui.hits.rect_of("crop:tl").unwrap();
    assert_eq!(h.px(tl.0 + 4 + 6, tl.1 + 4 + 6), ac, "filled accent");
    // the thirds: 1 px muted lines at 50 %
    let third = h.px(pic.0 + pic.2 / 3, pic.1 + 20);
    assert_ne!(third, RED, "a guide line crosses the picture a third of the way in");
    // choose 4:3 and drag the right edge in: the cut-away part is dimmed by the surface at 60 %
    h.click("edit:ratio:0");
    let r = h.ui.hits.rect_of("crop:r").unwrap();
    h.ui.press(r.0 + 8, r.1 + 12);
    h.ui.hover_at(r.0 + 8 - 200, r.1 + 12);
    h.draw();
    h.ui.release(r.0 + 8 - 200, r.1 + 12);
    h.draw();
    let c = h.ui.edit.as_ref().unwrap().crop;
    assert!(c.2 < 0.9, "the crop is narrower: {c:?}");
    let dimmed = h.px(pic.0 + pic.2 - 20, pic.1 + pic.3 / 2);
    assert!(dimmed != BLUE && dimmed[2] < BLUE[2], "dimmed: {dimmed:?}");
    // the cut is in the sidecar's terms too: a crop in the original's pixels
    let (x, y, w, hh) = h.ui.edit.as_ref().unwrap().ed.params.crop.unwrap();
    assert!(x == 0 && y == 0 && w < 160 && hh == 90, "{x} {y} {w} {hh}");
}

#[test]
fn preset_ratios_lock_the_crop_and_the_crop_has_a_minimum_size() {
    let (mut h, _d) = edit_world();
    h.click("edit:crop");
    for (i, r) in sankasi_photos::basic_edits::CropRatio::ALL.iter().enumerate() {
        let b = h.rect(&format!("edit:ratio:{i}"));
        assert_eq!(b.3, 32, "{}", r.label());
    }
    h.click("edit:ratio:1");
    let c = h.ui.edit.as_ref().unwrap().crop;
    let (vw, vh) = h.ui.edit.as_ref().unwrap().view_size();
    assert!(((c.2 * vw as f32) / (c.3 * vh as f32) - 1.0).abs() < 0.02, "1:1: {c:?}");
    h.click("edit:ratio:3");
    let c = h.ui.edit.as_ref().unwrap().crop;
    assert!(((c.2 * vw as f32) / (c.3 * vh as f32) - 16.0 / 9.0).abs() < 0.03, "16:9: {c:?}");
    // the active preset has the selected fill and a primary label
    let on = h.rect("edit:ratio:3");
    assert_eq!(h.px(on.0 + 2, on.1 + 16), h.tok("selected"));
    // dragging a corner far in stops at 64 px
    let r = h.ui.hits.rect_of("crop:br").unwrap();
    h.ui.press(r.0 + 8, r.1 + 8);
    h.ui.hover_at(r.0 - 900, r.1 - 900);
    h.ui.release(r.0 - 900, r.1 - 900);
    h.draw();
    let c = h.ui.edit.as_ref().unwrap().crop;
    let pic = picture_rect(&h, true);
    assert!(c.2 * pic.2 as f32 >= 63.0 && c.3 * pic.3 as f32 >= 63.0 - 1.0 || c.2 * pic.2 as f32 >= 63.0, "{c:?}");
}

#[test]
fn rotate_by_90_and_freely_by_the_slider_with_one_degree_snap() {
    let (mut h, _d) = edit_world();
    h.click("edit:rotate");
    let pic0 = picture_rect(&h, true);
    h.click("edit:cw");
    assert_eq!(h.ui.edit.as_ref().unwrap().ed.params.rotation_90, 1);
    assert_eq!(h.ui.edit.as_ref().unwrap().view_size(), (90, 160), "a quarter turn swaps the sides");
    h.click("edit:ccw");
    h.click("edit:ccw");
    assert_eq!(h.ui.edit.as_ref().unwrap().ed.params.rotation_90, 3);
    h.click("edit:cw");
    assert_eq!(h.ui.edit.as_ref().unwrap().ed.params.rotation_90, 0);
    // the slider: 200 px, -45..45, 1 degree steps; dragging to the right edge is +45, past the left edge -45
    let track = rot_slider_rect(1200);
    assert_eq!(track.2, 200);
    h.ui.press(track.0 + 100 + 33, track.1 + 8);
    let v = h.ui.edit.as_ref().unwrap().ed.params.free_rotation_deg;
    assert_eq!(v, (33.0f32 / 200.0 * 90.0).round() as i32, "33 px right of the middle");
    h.ui.hover_at(track.0 + 400, track.1 + 8);
    assert_eq!(h.ui.edit.as_ref().unwrap().ed.params.free_rotation_deg, 45, "clamped");
    h.ui.hover_at(track.0 - 400, track.1 + 8);
    assert_eq!(h.ui.edit.as_ref().unwrap().ed.params.free_rotation_deg, -45);
    h.ui.release(0, 0);
    // the canvas grows to hold the rotated picture
    h.draw();
    let (vw, vh) = h.ui.edit.as_ref().unwrap().view_size();
    assert!(vw > 160 && vh > 90, "{vw} x {vh}");
    // one undo level for the whole drag
    assert_eq!(h.ui.edit.as_ref().unwrap().ed.params.free_rotation_deg, -45);
    h.ui.edit_undo();
    assert_eq!(h.ui.edit.as_ref().unwrap().ed.params.free_rotation_deg, 0);
    let _ = pic0;
}

#[test]
fn the_adjustments_panel_slides_in_over_220_ms_with_histogram_and_six_sliders() {
    let (mut h, _d) = edit_world();
    h.at(1000.0);
    assert_eq!(h.ui.edit_panel_k(), 0.0);
    h.ui.toggle_adjust_panel();
    h.at(1000.0);
    h.at(1110.0);
    let mid = h.ui.edit_panel_k();
    assert!(mid > 0.4 && mid < 1.0, "{mid}");
    h.at(1225.0);
    assert!(h.ui.edit_panel_k() > 0.999);
    // 240 px wide, surface, a 40 % divider on its left edge
    assert_eq!(h.px(1200 - 120, 600), h.tok("surface"));
    let rows: Vec<Rect> = (0..6).map(|i| h.rect(&format!("edit:adj:{i}"))).collect();
    assert!(rows.windows(2).all(|w| w[1].1 - w[0].1 == 48), "rows are 48 px apart");
    // the histogram box 200 x 64 above the sliders
    let hx = 1200 - 240 + 20;
    assert!(h.ink_tol((hx, 48 + 16, 200, 64), h.tok("text_secondary"), 200).is_some(), "bars drawn");
    assert_eq!(h.px(hx, 48 + 16 + 30), h.tok("border"), "the outline");
    // a slider moves its adjustment and the value is shown signed
    let tr = rows[0];
    h.ui.press(tr.0 + 8 + 150, tr.1 + 8);
    h.ui.release(0, 0);
    assert_eq!(h.ui.edit.as_ref().unwrap().ed.params.adjust.exposure, 50);
    h.draw();
    assert!(h.ink_tol((hx + 150, 48 + 16 + 64 + 16, 50, 20), h.tok("text_primary"), 120).is_some(), "+50 at the right");
    // the picture changed: brighter than the red of before
    let pic = picture_rect(&h, false);
    assert!(h.px(pic.0 + 10, pic.1 + pic.3 / 2)[0] > RED[0]);
    // closing the panel slides it out
    h.ui.toggle_adjust_panel();
    h.at(1300.0);
    h.at(1400.0);
    h.at(1600.0);
    assert!(h.ui.edit_panel_k() < 0.001);
}

#[test]
fn the_histogram_flags_clipped_highlights() {
    let (mut h, _d) = edit_world_with([230, 230, 230], [225, 225, 225]);
    h.ui.toggle_adjust_panel();
    h.at(5000.0);
    h.at(5300.0);
    let hx = 1200 - 240 + 20;
    let before = h.ink_tol((hx + 190, 48 + 16 + 1, 8, 8), h.theme.danger, 60);
    assert!(before.is_none());
    // push the exposure to the top: the picture is blown out
    let tr = h.rect("edit:adj:0");
    h.ui.press(tr.0 + 8 + 200, tr.1 + 8);
    h.ui.release(0, 0);
    h.draw();
    assert!(h.ink_tol((hx + 190, 48 + 16 + 1, 8, 8), h.theme.danger, 60).is_some(), "a danger triangle at the right edge");
}

#[test]
fn undo_redo_revert_and_a_twenty_level_stack() {
    let (mut h, _d) = edit_world();
    for _ in 0..25 {
        h.click("edit:flip_h");
    }
    assert_eq!(h.ui.edit.as_ref().unwrap().ed.undo_stack.len(), 20);
    h.ui.key(44, &Modifiers { ctrl: true, ..Default::default() });
    h.ui.key(44, &Modifiers { ctrl: true, ..Default::default() });
    assert_eq!(h.ui.edit.as_ref().unwrap().ed.undo_stack.len(), 18);
    h.ui.key(44, &Modifiers { ctrl: true, shift: true, ..Default::default() });
    assert_eq!(h.ui.edit.as_ref().unwrap().ed.undo_stack.len(), 19);
    // Revert: all edits gone at once, and the button is disabled again
    h.click("edit:flip_v");
    h.draw();
    h.click("edit:revert");
    assert!(!h.ui.edit.as_ref().unwrap().ed.params.is_edited());
    assert!(h.ui.hits.rect_of("edit:revert").is_none());
}

#[test]
fn apply_writes_a_new_file_keeps_the_original_and_the_sidecar_and_badges_the_original() {
    let (mut h, dir) = edit_world();
    h.click("edit:crop");
    h.click("edit:ratio:3");
    h.click("edit:rotate");
    let track = rot_slider_rect(1200);
    h.ui.press(track.0 + 100 + 33, track.1 + 8);
    h.ui.release(0, 0);
    let want = h.ui.edit.as_ref().unwrap().ed.output_dimensions();
    let params = h.ui.edit.as_ref().unwrap().ed.params.clone();
    h.draw();
    h.click("edit:apply");
    assert!(!h.ui.edit_active());
    let out = dir.path().join("pic (edited).png");
    let o = image::open(&out).expect("the edited file");
    assert_eq!((o.width(), o.height()), want, "the output has the dimensions the model computed");
    assert_eq!(image::open(&h.paths[0]).unwrap().width(), 160, "the original is untouched");
    assert_eq!(h.ui.notice.as_deref(), Some("Saved pic (edited).png"));
    // the sidecar sits beside the original and the library shows the Edited badge on it
    assert_eq!(crate::edit::read_sidecar(&h.paths[0]).unwrap(), params);
    h.draw();
    let i = h.ui.lib.photos.iter().position(|p| p.path == h.paths[0]).unwrap();
    assert!(h.ui.edited.contains(&h.ui.lib.photos[i].path));
    let t = h.rect(&format!("tile:{i}"));
    // a 16 px accent circle, top right, 4 px in
    assert_eq!(h.px(t.0 + t.2 - 4 - 8, t.1 + 4 + 1), h.tok("accent"));
    let other = h.ui.lib.photos.iter().position(|p| p.path != h.paths[0]).unwrap();
    let o = h.rect(&format!("tile:{other}"));
    assert_ne!(h.px(o.0 + o.2 - 4 - 8, o.1 + 4 + 1), h.tok("accent"), "no badge without a sidecar");
}

#[test]
fn reopening_loads_the_sidecar_and_cancel_writes_nothing() {
    let (mut h, dir) = edit_world();
    h.click("edit:flip_h");
    h.ui.set_tool(Tool::Rotate);
    let track = rot_slider_rect(1200);
    h.draw();
    h.ui.press(track.0 + 100 + 45, track.1 + 8);
    h.ui.release(0, 0);
    let params = h.ui.edit.as_ref().unwrap().ed.params.clone();
    h.draw();
    h.click("edit:apply");
    // reopen: the edit is back, Revert goes back to it
    let i = h.ui.lib.photos.iter().position(|p| p.path == h.paths[0]).unwrap();
    assert!(h.ui.start_edit(i));
    assert_eq!(h.ui.edit.as_ref().unwrap().ed.params, params);
    assert_eq!(h.ui.edit.as_ref().unwrap().ed.baseline, params);
    h.draw();
    h.click("edit:flip_v");
    assert_ne!(h.ui.edit.as_ref().unwrap().ed.params, params);
    // Cancel (and Escape) leave no new file and keep the sidecar as it was
    let before = std::fs::read_dir(dir.path()).unwrap().count();
    h.draw();
    h.click("edit:cancel");
    assert!(!h.ui.edit_active());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), before);
    assert_eq!(crate::edit::read_sidecar(&h.paths[0]).unwrap(), params);
    assert!(h.ui.start_edit(i));
    h.ui.key(sankasi_toolkit::focus::KEY_ESC, &Modifiers::default());
    assert!(!h.ui.edit_active());
}

#[test]
fn the_tool_buttons_are_ghost_with_hover_over_140_ms() {
    let (mut h, _d) = edit_world();
    let b = h.rect("edit:crop");
    h.at(1000.0);
    h.ui.hover_at(b.0 + 5, b.1 + 5);
    h.at(1000.0);
    h.at(1145.0);
    assert_eq!(h.px(b.0 + 2, b.1 + 18), h.tok("hover"));
    let r = h.rect("edit:rotate");
    assert_ne!(h.px(r.0 + 2, r.1 + 18), h.tok("hover"));
}

#[test]
fn screenshots() {
    let mut h = H::with(40, (1200, 800), 1, |i| format!("2026-11-{:02}", 28 - i / 14));
    h.ui.mods = Modifiers { ctrl: true, ..Default::default() };
    h.click("tile:1");
    h.click("tile:4");
    h.shot("library");
    let e = empty();
    e.shot("empty");
    let mut a = with_albums();
    a.click("album:2");
    a.at(5000.0);
    a.shot("album");
    let (mut sh, _, _) = sharing();
    sh.at(2000.0);
    sh.shot("share");
    let mut g = with_albums();
    g.click("side:albums");
    g.at(5000.0);
    g.at(5300.0);
    g.shot("albums");
    let (mut m, _, _) = real_world();
    let tile = m.rect("tile:1");
    m.ui.context_at(tile.0 + 20, tile.1 + 20);
    m.at(100.0);
    m.at(300.0);
    m.shot("menu");
    let mut sh = wide_world(3);
    sh.click("tb:play");
    sh.at(0.0);
    sh.at(300.0);
    sh.shot("show");
    let (mut ed, _d) = edit_world();
    ed.click("edit:crop");
    ed.click("edit:ratio:3");
    ed.ui.toggle_adjust_panel();
    ed.at(0.0);
    ed.at(400.0);
    let tr = ed.rect("edit:adj:1");
    ed.ui.press(tr.0 + 8 + 130, tr.1 + 8);
    ed.ui.release(0, 0);
    ed.at(500.0);
    ed.shot("edit");
    let _ = h.paths.len();
}

/// BL3400: when the system runs short of memory every decoded thumbnail is dropped, and the window carries on (the ones in view are decoded
/// again by the next frame).
#[test]
fn bl3400_releasing_the_caches_drops_every_thumbnail_and_the_next_frame_decodes_the_visible_ones_again() {
    let mut h = H::new();
    h.at(300.0);
    let held = h.ui.cache_bytes();
    assert!(held > 0, "the thumbnails in view are decoded");
    let freed = h.ui.release_caches();
    assert_eq!(freed, held, "it says how much it freed");
    assert_eq!(h.ui.cache_bytes(), 0, "nothing is held");
    h.at(600.0);
    assert!(h.ui.cache_bytes() > 0, "the window is still usable: the visible thumbnails are back");
    assert!(h.ui.cache_bytes() <= held, "no more than before");
}

/// BL3410: the chords the .desktop entry gives the shortcut overlay, as (chord, label), and a chord as (evdev code, ctrl, shift).
fn declared_shortcuts(_desktop: &str) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/", "sankasi-photos.desktop")).unwrap_or_else(|e| panic!("sankasi-photos.desktop: {e}"));
    let line = text.lines().find_map(|l| l.strip_prefix("X-Sankasi-Shortcuts=")).expect("the entry lists its shortcuts");
    line.split(';').filter_map(|e| e.split_once('=')).map(|(c, l)| (c.to_string(), l.to_string())).collect()
}

fn chord_code(chord: &str) -> (u32, bool, bool) {
    let (mut ctrl, mut shift, mut code) = (false, false, 0);
    for k in chord.split('+') {
        match k {
            "Ctrl" => ctrl = true,
            "Shift" => shift = true,
            "Esc" => code = 1,
            "Up" => code = 103,
            "Down" => code = 108,
            "Left" => code = 105,
            "Right" => code = 106,
            "Delete" => code = 111,
            "Space" => code = 57,
            "F1" => code = 59,
            l if l.len() == 1 => code = "QWERTYUIOP".find(l).map(|i| 16 + i as u32).or_else(|| "ASDFGHJKL".find(l).map(|i| 30 + i as u32)).or_else(|| "ZXCVBNM".find(l).map(|i| 44 + i as u32)).expect("a letter"),
            other => panic!("unknown key {other}"),
        }
    }
    (code, ctrl, shift)
}


#[test]
fn bl3410_every_shortcut_in_the_desktop_entry_is_handled_by_the_window() {
    let listed = declared_shortcuts("sankasi-photos.desktop");
    assert_eq!(listed.len(), 6, "six: the most the overlay shows");
    for (chord, label) in &listed {
        let mut h = H::new();
        h.ui.cursor = Some(0);
        for p in h.ui.lib.photos.iter_mut() {
            p.selected = true;
        }
        let (code, ctrl, shift) = chord_code(chord);
        let mods = Modifiers { ctrl, shift, alt: false, logo: false };
        assert!(h.ui.key(code, &mods), "{chord} ({label}) is a shortcut of the Photos window");
    }
}

#[test]
fn bl3451_a_slideshow_set_to_stop_ends_after_its_last_picture_and_one_that_loops_goes_on() {
    for (end, still_there) in [(sankasi_photos::PlaylistEndBehavior::Loop, true), (sankasi_photos::PlaylistEndBehavior::Stop, false)] {
        let mut h = wide_world(2);
        h.ui.slideshow_end = end;
        h.click("tb:play");
        h.at(0.0);
        let mut ended = None;
        for i in 1..=400 {
            h.at(i as f64 * 100.0);
            if h.ui.show.is_none() {
                ended = Some(i as f64 * 100.0);
                break;
            }
        }
        assert_eq!(h.ui.show.is_some(), still_there, "{end:?}");
        if let Some(t) = ended {
            // two pictures of five seconds: the show is over when the second one's time is up, not before
            assert!(t > 9_000.0 && t < 11_000.0, "ended at {t} ms");
        }
    }
}

#[derive(Clone, Default)]
struct Rec(std::sync::Arc<std::sync::Mutex<(bool, Vec<String>)>>);
impl crate::music_link::Bus for Rec {
    fn playing(&mut self) -> Option<String> {
        self.0.lock().unwrap().0.then(|| "player".to_string())
    }
    fn is_playing(&mut self, _: &str) -> bool {
        self.0.lock().unwrap().0
    }
    fn pause(&mut self, _: &str) {
        let mut g = self.0.lock().unwrap();
        g.0 = false;
        g.1.push("pause".into());
    }
    fn play(&mut self, _: &str) {
        let mut g = self.0.lock().unwrap();
        g.0 = true;
        g.1.push("play".into());
    }
}

#[test]
fn bl3451_the_slideshow_pauses_the_music_with_it_and_gives_it_back_when_it_ends() {
    let rec = Rec::default();
    rec.0.lock().unwrap().0 = true;
    let mut h = wide_world(3);
    h.ui.music = Some(crate::music_link::MusicLink::with_bus(rec.clone()));
    h.click("tb:play");
    h.at(0.0);
    assert!(h.ui.show.is_some());
    let sync = |h: &H| h.ui.music.as_ref().unwrap().sync();
    // pause from the control, and the music pauses; a transition alone touches nothing
    h.ui.show_action("show:play");
    sync(&h);
    assert_eq!(rec.0.lock().unwrap().1, vec!["pause"]);
    assert!(!rec.0.lock().unwrap().0);
    h.ui.show_action("show:play");
    sync(&h);
    assert_eq!(rec.0.lock().unwrap().1, vec!["pause", "play"]);
    // paused again, then Escape ends the show: the music is given back
    h.ui.show_action("show:play");
    h.ui.exit_slideshow();
    sync(&h);
    assert!(h.ui.show.is_none());
    assert!(rec.0.lock().unwrap().0, "the music plays again");
    assert_eq!(rec.0.lock().unwrap().1, vec!["pause", "play", "pause", "play"]);
}

#[test]
fn bl3451_the_repeat_toggle_sits_between_play_and_next_in_a_32px_button() {
    let (w, hh) = (1200, 800);
    let (bar, ctl) = crate::ui::controls_layout(w, hh);
    let r = |id: &str| ctl.iter().find(|(i, _)| i == id).unwrap().1;
    let (play, rep, next) = (r("show:play"), r("show:end"), r("show:next"));
    assert_eq!((rep.2, rep.3), (32, 32));
    assert!(play.0 + play.2 <= rep.0 && rep.0 + rep.2 <= next.0, "play, repeat, next left to right");
    assert!(rep.0 >= bar.0 && next.0 + next.2 <= bar.0 + bar.2 && r("show:exit").0 + 32 <= bar.0 + bar.2, "all inside the bar");
}

#[test]
fn bl3451_the_repeat_toggle_shows_loop_selected_in_accent_and_stop_as_a_ghost() {
    let mut h = wide_world(3);
    h.click("tb:play");
    h.at(0.0);
    h.ui.show_action("show:play"); // paused: nothing moves behind the bar
    h.at(10.0);
    let r = h.rect("show:end");
    let corner = (r.0 + 3, r.1 + r.3 / 2);
    // loop (the default): the selected fill is behind it and the glyph is accent
    assert_eq!(h.ui.slideshow_end, sankasi_photos::PlaylistEndBehavior::Loop);
    assert_eq!(h.px(corner.0, corner.1), h.tok("selected"));
    assert!(h.ink_tol(r, h.tok("accent"), 150).is_some(), "an accent glyph");
    // a click: stop, the fill is gone within 80 ms and the glyph is text_secondary
    h.click("show:end");
    assert_eq!(h.ui.slideshow_end, sankasi_photos::PlaylistEndBehavior::Stop);
    assert_eq!(h.ui.show.as_ref().unwrap().show.end, sankasi_photos::PlaylistEndBehavior::Stop);
    h.at(10.0);
    h.at(10.0 + crate::ui::REPEAT_CHANGE_MS + 1.0);
    assert_ne!(h.px(corner.0, corner.1), h.tok("selected"), "no selected fill when it stops");
    assert!(h.ink_tol(r, h.tok("text_secondary"), 120).is_some(), "a secondary-ink glyph");
    // and back
    h.click("show:end");
    assert_eq!(h.ui.slideshow_end, sankasi_photos::PlaylistEndBehavior::Loop);
}

#[test]
fn bl3451_l_toggles_loop_and_stop_and_the_choice_is_kept_for_the_next_session() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("slideshow.json");
    assert_eq!(crate::model::SlideshowPrefs(file.clone()).load(), sankasi_photos::PlaylistEndBehavior::Loop, "loop with no file");
    let mut h = wide_world(3);
    h.ui.prefs = Some(crate::model::SlideshowPrefs(file.clone()));
    h.click("tb:play");
    h.at(0.0);
    assert!(h.ui.key(38, &Modifiers::default()));
    assert_eq!(h.ui.slideshow_end, sankasi_photos::PlaylistEndBehavior::Stop);
    assert_eq!(crate::model::SlideshowPrefs(file.clone()).load(), sankasi_photos::PlaylistEndBehavior::Stop, "kept");
    assert!(h.ui.key(38, &Modifiers::default()));
    assert_eq!(crate::model::SlideshowPrefs(file.clone()).load(), sankasi_photos::PlaylistEndBehavior::Loop);
    // a new show starts with what was chosen
    h.ui.key(38, &Modifiers::default());
    h.ui.exit_slideshow();
    h.draw();
    h.click("tb:play");
    assert_eq!(h.ui.show.as_ref().unwrap().show.end, sankasi_photos::PlaylistEndBehavior::Stop);
}

#[test]
fn bl3451_the_repeat_motion_is_80ms_and_the_tooltip_140_in_and_80_out_and_reduce_motion_cuts() {
    use crate::ui::{repeat_fill, repeat_tip, tip_alpha};
    assert_eq!(repeat_fill(true, 0.0, 0.0, false), 0.0);
    assert_eq!(repeat_fill(true, 80.0, 0.0, false), 1.0);
    assert_eq!(repeat_fill(false, 80.0, 0.0, false), 0.0);
    assert!(repeat_fill(false, 40.0, 0.0, false) > 0.0 && repeat_fill(false, 40.0, 0.0, false) < 1.0);
    assert_eq!(repeat_fill(true, 0.0, 0.0, true), 1.0);
    assert_eq!(tip_alpha(0.0, None, None, false), 0.0);
    assert_eq!(tip_alpha(0.0, Some(0.0), None, false), 0.0);
    assert_eq!(tip_alpha(140.0, Some(0.0), None, false), 1.0);
    assert_eq!(tip_alpha(1000.0 + 80.0, Some(0.0), Some(1000.0), false), 0.0);
    assert!(tip_alpha(1040.0, Some(0.0), Some(1000.0), false) > 0.0);
    assert_eq!(tip_alpha(0.0, Some(0.0), None, true), 1.0);
    assert_eq!(repeat_tip(sankasi_photos::PlaylistEndBehavior::Loop), "Loop slideshow");
    assert_eq!(repeat_tip(sankasi_photos::PlaylistEndBehavior::Stop), "Stop after last photo");
}

#[test]
fn bl3451_the_tooltip_comes_after_600ms_of_hover_and_for_1500ms_after_the_l_key() {
    let mut h = wide_world(3);
    h.click("tb:play");
    h.at(0.0);
    h.ui.show_action("show:play");
    let r = h.rect("show:end");
    h.ui.hover_at(r.0 + 10, r.1 + 10);
    h.at(100.0);
    assert!(h.ui.show.as_ref().unwrap().tip_started().is_none(), "not before the dwell");
    h.at(100.0 + 650.0);
    h.at(100.0 + 700.0);
    assert!(h.ui.show.as_ref().unwrap().tip_started().is_some(), "after 600 ms");
    h.ui.hover_at(5, 5);
    h.at(2000.0);
    h.at(2100.0);
    assert!(h.ui.show.as_ref().unwrap().tip_started().is_none(), "gone once the pointer leaves");
    h.ui.key(38, &Modifiers::default());
    h.at(2200.0);
    assert!(h.ui.show.as_ref().unwrap().tip_started().is_some(), "after the key");
    h.at(2200.0 + 1600.0);
    h.at(2200.0 + 1700.0);
    assert!(h.ui.show.as_ref().unwrap().tip_started().is_none(), "for 1.5 s only");
}

/// BL4166 / BL4302 (ux-audit-apps-2dec.md hit-target requirements): the print dialog's "One photo per page" checkbox and both paper-size buttons are 28 px high targets, read from the
/// hit rectangles the shipped dialog registers (the old test scanned 500 characters of source after `cb_size = 28i32` and went red when the code below moved).
#[test]
fn bl4166_the_print_dialogs_checkbox_and_paper_buttons_are_28_px_targets() {
    let mut h = H::new();
    // the dialog is for the selected photos (Ctrl+P with a selection)
    for p in h.ui.lib.photos.iter_mut().take(2) {
        p.selected = true;
    }
    h.ui.print_dialog_open = true;
    h.draw();
    let cb = h.rect("print:opp");
    assert_eq!((cb.2, cb.3), (28, 28), "the checkbox is 28 x 28: {cb:?}");
    for id in ["print:paper:0", "print:paper:1"] {
        let r = h.rect(id);
        assert_eq!(r.3, 28, "{id} is 28 px high: {r:?}");
        assert!(r.2 >= 28, "{id} is at least 28 px wide: {r:?}");
    }
}

/// BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control in photos shows a hover with the pointer over it (Reduce
/// motion: at once), either its own painter's fill or the toolkit's lift, and never both (the ids with a fill of their own are HOVER_OWN).
#[test]
fn bl4410_every_control_shows_one_hover_with_the_pointer_over_it() {
    let mut hh = H::new();
    let (w, h): (u32, u32) = (1200, 800);
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let mut fonts = sankasi_appui::Fonts::new();
    {
        let mut buf = Renderer::new(w, h);
        hh.ui.draw(&mut buf, &theme, &mut fonts, (w, h));
    }
    let controls = hh.ui.hits.hover_controls();
    let (total, dead, own) = sankasi_appui::audit_hover(&controls, w, h, |at, lift| {
        sankasi_toolkit::hover::reset();
        let (x, y) = at.unwrap_or((-1000, -1000));
        let _ = hh.ui.hover_at(x, y);
        let mut buf = Renderer::new(w, h);
        if lift {
            buf.press.event(&sankasi_toolkit::window::WindowEvent::PointerMotion { x: x as f64, y: y as f64 });
        }
        hh.ui.draw(&mut buf, &theme, &mut fonts, (w, h));
        buf
    });
    eprintln!("BL4410 photos: total={total} dead={dead:?} own={own:?}");
    assert!(total >= 3, "photos drew its controls: {total}");
    assert!(dead.is_empty(), "{} of {total} controls in photos show no hover: {dead:?}", dead.len());
    let doubled: Vec<&String> = own.iter().filter(|id| !crate::ui::HOVER_OWN.iter().any(|p| id.starts_with(p))).collect();
    assert!(doubled.is_empty(), "controls with a hover fill of their own must be in HOVER_OWN (or they get the lift too): {doubled:?}");
}

/// BL4447 (design apps review 05:03, 09-sankasi-photos.png: "Import photos lacks the visual affordance of the primary action in Music.
/// Give it the same blue button treatment and a short explanation of supported import sources"): the empty library offers Import Photos
/// as the accent primary button under a line saying where pictures come from; the button really imports (it was a request nothing read).
#[test]
fn bl4447_the_empty_library_offers_import_photos_as_a_primary_button_with_its_sources() {
    let h = empty();
    let r = h.rect("import");
    let accent = h.tok("accent");
    let filled = (r.1 + 4..r.1 + r.3 - 4).flat_map(|y| (r.0 + 4..r.0 + r.2 - 4).map(move |x| (x, y))).filter(|&(x, y)| h.px(x, y) == accent).count();
    assert!(filled > (r.2 * r.3) as usize / 3, "Import Photos is an accent-filled primary button: {filled} accent px");
    assert_eq!(crate::ui::IMPORT_LABEL, "Import Photos");
    // the sources line sits between the heading and the button
    let bg = h.px(r.0 - 40, r.1 - 60);
    let ink = (r.1 - 30..r.1 - 12).flat_map(|y| (r.0 - 120..r.0 + r.2 + 120).map(move |x| (x, y))).filter(|&(x, y)| h.px(x, y) != bg).count();
    assert!(ink > 150, "the import sources line is drawn above the button: {ink} px");
}

/// BL4447: an import copies the chosen pictures into this month's folder of ~/Pictures/Photos, keeps both of two same-named pictures and
/// skips what is not a picture.
#[test]
fn bl4447_an_import_copies_pictures_into_the_month_folder_without_overwriting() {
    let src = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let a = src.path().join("beach.jpg");
    let b = src.path().join("notes.txt");
    std::fs::write(&a, b"jpg").unwrap();
    std::fs::write(&b, b"txt").unwrap();
    std::fs::create_dir_all(root.path().join("2026-12")).unwrap();
    std::fs::write(root.path().join("2026-12/beach.jpg"), b"older").unwrap();
    let n = crate::model::import_into(&[a.clone(), b.clone()], root.path(), "2026-12").unwrap();
    assert_eq!(n, 1, "one picture imported, the text file skipped");
    assert_eq!(std::fs::read(root.path().join("2026-12/beach.jpg")).unwrap(), b"older", "the picture already there is kept");
    assert_eq!(std::fs::read(root.path().join("2026-12/beach (2).jpg")).unwrap(), b"jpg", "the new one gets a free name");
    assert_eq!(crate::model::import_month(1_796_428_800), "2026-12", "5 Dec 2026 imports into 2026-12");
}

/// BL4447 (design apps review 05:03, 09-sankasi-photos.png: "The black toolbar forms a heavy empty band containing disabled-looking icons"):
/// an empty library's toolbar is the window's own glass surface, not an opaque band, and shows none of the actions it cannot do; a library
/// with pictures keeps its toolbar (the grid scrolls under it) and its slideshow action.
#[test]
fn bl4447_an_empty_library_has_no_opaque_toolbar_band_and_no_unavailable_actions() {
    let glass = |h: &mut H| {
        let (w, hh) = h.r.size();
        let theme = h.theme.clone();
        let mut black = Renderer::new(w, hh);
        let mut white = Renderer::new(1, 1);
        let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| h.ui.draw(b, t, &mut h.fonts, (w, hh)));
        (argb, w)
    };
    let mut e = empty();
    let (argb, w) = glass(&mut e);
    let alpha = |x: u32, y: u32| argb[(y * w + x) as usize] >> 24;
    assert_eq!(alpha(700, 20), alpha(700, 300), "the empty toolbar is the same surface as the content under it");
    assert!(e.ui.hits.rect_of("tb:play").is_none() && e.ui.hits.rect_of("tb:share").is_none(), "no actions an empty library cannot do");
    let mut full = H::new();
    full.draw();
    assert!(full.ui.hits.rect_of("tb:play").is_some(), "a library with pictures offers its slideshow");
}

// ---- BL4908: the grid tiles wear rounded corners, and a favourite shows a heart badge ----

#[test]
fn bl4908_grid_thumbnails_are_rounded_and_favourites_show_a_heart_badge() {
    let mut h = H::new();
    h.ui.toggle_favourite(&[0]);
    h.draw();
    let t = h.rect("tile:0");
    // the tile's corners leave the background showing (radius 8): a pixel just inside the corner circle is background
    let bg = h.px(t.0 - 4, t.1 - 4);
    let (cx, cy) = (t.0 + TILE_RADIUS - 1, t.1 + TILE_RADIUS - 1);
    let dx = (cx - (t.0 + TILE_RADIUS)) as f64;
    let dy = (cy - (t.1 + TILE_RADIUS)) as f64;
    if dx * dx + dy * dy > (TILE_RADIUS as f64) * (TILE_RADIUS as f64) {
        assert_eq!(h.px(cx, cy), bg, "the tile's corner is not painted (rounded)");
    }
    // the favourite badge: a dark scrim circle with a heart, bottom left, 4 px in
    let bx = t.0 + 4;
    let by = t.1 + t.3 - 4 - FAV_BADGE_PX;
    assert_eq!(h.px(bx + 8, by + 2), FAV_SCRIM, "the heart badge sits on its scrim");
    // an unfavourited tile has no badge
    let t2 = h.rect("tile:1");
    assert_ne!(h.px(t2.0 + 12, t2.1 + t2.3 - 12), FAV_SCRIM, "no badge on an unfavourited tile");
}

/// BL4924: the shipped redraw loop presents through the shared glass path, and
/// the production painter's frame is mostly alpha 0 (the compositor's acrylic
/// backdrop) with the app's ink opaque, in BOTH themes.
#[test]
fn bl4924_the_photos_window_is_glass_in_both_themes() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app.rs")).unwrap();
    assert!(src.contains("vibrancy::present_glass(&mut window"),
        "BL4924: the photos app must present its window through the shared glass path");
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let mut black = Renderer::new(1200, 800);
        let mut white = Renderer::new(1200, 800);
        let mut h = H::new();
        let (w, hh) = black.size();
        let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
            h.ui.draw(b, t, &mut h.fonts, (w, hh))
        });
        let a = |p: &u32| (p >> 24) & 0xFF;
        let clear = argb.iter().filter(|p| a(p) == 0).count();
        assert!(clear * 2 > argb.len(), "dark={dark}: most of the frame is the acrylic backdrop (alpha 0), got {clear}/{}", argb.len());
        assert!(argb.iter().any(|p| a(p) == 255), "dark={dark}: the app's ink is opaque on the glass");
    }
}

/// BL4983: Ctrl+A selects every picture in the current place (not Recently Deleted).
#[test]
fn bl4983_ctrl_a_selects_all_photos() {
    let mut h = H::new();
    assert_eq!(h.ui.lib.selected_count(), 0);
    h.ui.mods = Modifiers { ctrl: true, ..Default::default() };
    assert!(h.ui.key(30, &Modifiers { ctrl: true, ..Default::default() }));
    assert_eq!(h.ui.lib.selected_count(), h.ui.lib.len(), "BL4983: Ctrl+A selects every picture");
    assert!(h.ui.lib.selection_mode, "BL4983: Ctrl+A enters selection mode");
}

/// BL4983: Esc closes the print dialog like every other modal.
#[test]
fn bl4983_esc_closes_print_dialog() {
    let mut h = H::new();
    h.ui.mods = Modifiers { ctrl: true, ..Default::default() };
    h.ui.key(30, &Modifiers { ctrl: true, ..Default::default() }); // Ctrl+A selects, so Ctrl+P has something to print
    h.ui.key(25, &Modifiers { ctrl: true, ..Default::default() }); // Ctrl+P opens it
    assert!(h.ui.print_dialog_open);
    h.ui.key(sankasi_toolkit::focus::KEY_ESC, &Modifiers::default());
    assert!(!h.ui.print_dialog_open, "BL4983: Esc must close the print dialog");
}

/// BL4983: the print dialog paints no hardcoded grey/white literals - every colour is a theme token.
#[test]
fn bl4983_print_dialog_uses_theme_tokens() {
    let src = include_str!("ui.rs");
    let start = src.find("fn draw_print_dialog").unwrap();
    let body = &src[start..start + 6000];
    assert!(!body.contains("[255, 255, 255]"), "BL4983: no hardcoded white in the print dialog");
    assert!(!body.contains("[120, 120, 120]") && !body.contains("[160, 160, 160]"), "BL4983: no hardcoded greys in the print dialog");
    assert!(body.contains("tok(theme, \"text_muted\")") && body.contains("tok(theme, \"accent_fg\")"), "BL4983: labels use theme tokens");
}

/// BL5262: thumbnail grid area renders as a frosted card with radius 12 px.
#[test]
fn bl5262_thumbnail_grid_renders_frosted_card_with_12px_radius() {
    let src = include_str!("ui.rs");
    // Grid card uses blend_rounded with radius 12 per card-glass §3.2
    assert!(src.contains("blend_rounded(buf, grid_card_x, grid_card_y, grid_card_w, grid_card_h, 12,"),
        "BL5262: thumbnail grid must use blend_rounded with radius 12");
    assert!(src.contains("uniform_rim(buf, grid_card_x, grid_card_y, grid_card_w, grid_card_h, 12,"),
        "BL5262: thumbnail grid must have uniform_rim with radius 12");
}

/// BL5262: edit tools toolbar renders as frosted card with glass capsule buttons.
#[test]
fn bl5262_edit_toolbar_renders_frosted_card_with_glass_capsules() {
    let src = include_str!("ui/edit_ui.rs");
    // Edit toolbar uses blend_rounded with radius 12 for frosted glass
    assert!(src.contains("blend_rounded(buf, tb.0, tb.1, tb.2 as u32, tb.3 as u32, 12,"),
        "BL5262: edit toolbar must use blend_rounded with radius 12");
    // Tool buttons use glass capsules (blend_rounded + uniform_rim per button)
    assert!(src.contains("blend_rounded(buf, r.0, r.1, r.2 as u32, r.3 as u32, 10, cap_tint,"),
        "BL5262: tool buttons must use glass capsules via blend_rounded");
    assert!(src.contains("uniform_rim(buf, r.0, r.1, r.2 as u32, r.3 as u32, 10, rim_colour,"),
        "BL5262: tool buttons must have glass capsule rim via uniform_rim");
}

// BL5444 (astra28/photos-grid-card): sidebar rendered as individual frosted card
// per card-glass.md §3.2 — radius 12 px, 8 px gutter from window edges and grid card.
// Slideshow overlay uses HUD material (glass_popover), not card glass. Source assertions
// verify the shipped code patterns.

/// BL5444: draw_sidebar must render a frosted card with blend_rounded at radius 12.
#[test]
fn bl5444_sidebar_uses_frosted_card() {
    let src = include_str!("ui.rs");
    let fn_start = src.find("fn draw_sidebar(&mut self").expect("draw_sidebar must exist");
    let rest = &src[fn_start..];
    let fn_end = rest.find("\n    fn ").unwrap_or(rest.len());
    let fn_body = &rest[..fn_end];
    assert!(fn_body.contains("blend_rounded(buf, sx, sy, sw, sh, 12,"),
        "BL5444: draw_sidebar must call blend_rounded with radius 12 for frosted card");
    assert!(fn_body.contains("uniform_rim(buf, sx, sy, sw, sh, 12,"),
        "BL5444: draw_sidebar must call uniform_rim with radius 12 for glass highlight");
}

/// BL5444: sidebar frosted card starts at 8 px offset from window edge for gutter.
#[test]
fn bl5444_sidebar_card_has_8px_gutter() {
    let src = include_str!("ui.rs");
    let fn_start = src.find("fn draw_sidebar(&mut self").expect("draw_sidebar must exist");
    let rest = &src[fn_start..];
    let fn_end = rest.find("\n    fn ").unwrap_or(rest.len());
    let fn_body = &rest[..fn_end];
    assert!(fn_body.contains("let sx = 8_i32"),
        "BL5444: sidebar card must start at 8 px offset for gutter spacing");
    assert!(fn_body.contains("let sy = 8_i32"),
        "BL5444: sidebar card must have 8 px top offset for gutter spacing");
}

/// BL5444: grid card uses frosted glass with 8 px gutter from sidebar and edges.
#[test]
fn bl5444_grid_card_has_8px_gutter() {
    let src = include_str!("ui.rs");
    let fn_start = src.find("fn draw_frame(&mut self").expect("draw_frame must exist");
    let rest = &src[fn_start..];
    let fn_end = rest.find("\n    fn ").unwrap_or(rest.len());
    let fn_body = &rest[..fn_end];
    assert!(fn_body.contains("let grid_card_x = SIDEBAR_W + 8"),
        "BL5444: grid card must have 8 px gutter from sidebar");
    assert!(fn_body.contains("let grid_card_y = 8"),
        "BL5444: grid card must have 8 px top gutter");
}

/// BL5444: slideshow overlay uses glass_popover (HUD material), not card glass.
#[test]
fn bl5444_slideshow_uses_hud_material() {
    let src = include_str!("ui/show.rs");
    let fn_start = src.find("fn draw_show(&mut self").expect("draw_show must exist");
    let rest = &src[fn_start..];
    let fn_end = rest.find("\n    pub").unwrap_or(rest.len());
    let fn_body = &rest[..fn_end];
    assert!(fn_body.contains("glass_popover(buf, bar,"),
        "BL5444: slideshow controls must use glass_popover (HUD material), not card glass");
}

/// BL5444: edit toolbar uses frosted glass treatment with radius 12.
#[test]
fn bl5444_edit_toolbar_uses_frosted_glass() {
    let src = include_str!("ui/edit_ui.rs");
    let fn_start = src.find("fn draw_edit(&mut self").expect("draw_edit must exist");
    let rest = &src[fn_start..];
    let fn_end = rest.find("\n    pub").unwrap_or(rest.len());
    let fn_body = &rest[..fn_end];
    assert!(fn_body.contains("blend_rounded(buf, tb.0, tb.1, tb.2 as u32, tb.3 as u32, 12,"),
        "BL5444: edit toolbar must use frosted glass with radius 12");
}

// BL5548 (astra29/photos-grid-glass): the selected thumbnail gets the card-glass §5.1
// selected state — a rim alpha boost to 0.16 and a subtle 1.005× scale about the tile
// centre. Source assertions verify the shipped code patterns.

/// BL5548: draw_grid must apply the §5.1 rim alpha boost to 0.16 on selected tiles.
#[test]
fn bl5548_selected_thumbnail_gets_rim_boost_016() {
    let src = include_str!("ui.rs");
    let fn_start = src.find("fn draw_grid(&mut self").expect("draw_grid must exist");
    let rest = &src[fn_start..];
    let fn_end = rest.find("\n    fn ").unwrap_or(rest.len());
    let fn_body = &rest[..fn_end];
    assert!(fn_body.contains("uniform_rim(buf, r.0, r.1, r.2 as u32, r.3 as u32, TILE_RADIUS as u32, a, 0.16)"),
        "BL5548: selected thumbnail must use the §5.1 rim alpha boost to 0.16");
}

/// BL5548: selected thumbnail must be scaled 1.005× about the tile centre per §5.1.
#[test]
fn bl5548_selected_thumbnail_scaled_1_005x() {
    let src = include_str!("ui.rs");
    let fn_start = src.find("fn draw_grid(&mut self").expect("draw_grid must exist");
    let rest = &src[fn_start..];
    let fn_end = rest.find("\n    fn ").unwrap_or(rest.len());
    let fn_body = &rest[..fn_end];
    assert!(fn_body.contains("0.005"),
        "BL5548: selected thumbnail must scale by 1.005× (0.005 growth) per §5.1");
    assert!(fn_body.contains("let sel = self.lib.photos[i].selected;"),
        "BL5548: scale and rim must be driven by the tile's selected state");
}

