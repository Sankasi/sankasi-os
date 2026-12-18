//! BL9999 (launcher/final-row-no-captions, P0) — VERIFY FAIL of BL9986, PC5 build 00f9b48, 2560x1600 at 2x, dark and
//! light: "with 24 apps the last, partial row of the launcher grid (three icons, incl. Claude and YouTube) has no names;
//! the footer line starts right under the icons. The other rows are right. Wanted: every tile shows its name above the
//! footer."
//!
//! The cause: the painter counted the rows a page carries from the grid's first row to the card's bottom padding, and
//! bounded what it drew by the card's bottom edge too. With a `Recent` section the rows below the divider start well
//! lower (the overline, the recent rows, the divider and their gaps), so a page's last row was laid out on the footer
//! band — and the page controls are painted after the grid, so the icons showed and their names were covered.
//!
//! The fix is in the shipped painter: `grid_layout` counts the rows from the band the grid may draw in (its bottom is
//! the footer band's top, `grid_band_bottom`) and the draw bound is that same band. These tests render the shipped
//! `draw_frame_with_opacity`, read the grid the painter itself recorded (`last_frame_grid`), and check the pixels: every
//! tile drawn shows its name inside the card and above the footer band, in both looks and on every page.

use super::*;
use sankasi_ui::theme::Theme;

/// PC5's verification geometry: 2560x1600 at 2x is 1280x800 logical.
const W: u32 = 1280;
const H: u32 = 800;

fn app(i: usize, name: &str) -> AppEntry {
    AppEntry {
        app_id: format!("app{i:02}"),
        name: name.into(),
        generic_name: None,
        icon_png: None,
        instance_count: 0,
        update_count: 0,
    }
}

/// The capture's grid: 24 apps, Claude and YouTube among the last ones the reviewer named.
fn apps_24() -> Vec<AppEntry> {
    let names = [
        "Calculator", "Calendar", "Camera", "Clock", "Files", "Help", "Images", "Keyboard", "Logs", "Maps", "Music",
        "Notes", "Photos", "Print", "Settings", "Store", "System", "Terminal", "Text", "Weather", "Claude", "YouTube",
        "Browser", "Mail",
    ];
    names.iter().enumerate().map(|(i, n)| app(i, n)).collect()
}

/// The last-launch times that put four apps in the `Recent` section, the way PC5's history does.
fn uses() -> std::collections::HashMap<String, u64> {
    let mut uses = std::collections::HashMap::new();
    for (t, id) in [1u64, 2, 3, 4].into_iter().zip(["app20", "app21", "app05", "app17"]) {
        uses.insert(id.to_string(), 1_000_000 - t);
    }
    uses
}

fn rgb(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = buf.size();
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32) as usize * w as usize + x as usize])
}

/// How many pixels of a rectangle differ from the card's own colour (the ink painted over it).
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

/// One rendered frame plus the grid the shipped painter recorded for it.
fn frame(theme: &Theme, apps: &[AppEntry], uses: &std::collections::HashMap<String, u64>, page: usize) -> (Renderer, FrameGrid) {
    GRID_PAGE.with(|p| p.set(page));
    let mut buf = Renderer::new(W, H);
    // The card's height eases in over the entry animation (BL5315/BL5317): the first frames of a process start that
    // transition from zero, so frames are drawn until the height stops changing and the settled one is what is read.
    let mut last_h = 0;
    for _ in 0..60 {
        draw_frame_with_opacity(&mut buf, theme, apps, "", 0, FocusRegion::Results, CategoryFilter::All, 1.0, uses, false);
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

/// The acceptance, on the shipped painter's pixels: every tile the launcher draws shows its name, and the whole caption
/// band lies inside the card above the footer band. Both looks, every page of the 24-app grid with a `Recent` section —
/// the state of the capture.
#[test]
fn bl9999_every_drawn_tile_shows_its_name_above_the_footer_in_both_looks() {
    for theme in [Theme::dark(), Theme::light()] {
        let look = if theme.dark { "dark" } else { "light" };
        let apps = apps_24();
        let uses = uses();
        let card = launcher_card_body(theme.dark);
        let (_, first) = frame(&theme, &apps, &uses, 0);
        assert!(first.recent > 0, "{look}: the recent section is what pushed the rows into the footer");
        // The footer is the page controls' band, measured from the card itself: the painter's own bound must BE it.
        let footer_limit = first.card_y + first.card_h as i32 - FOOTER_BAND_H;
        assert_eq!(first.band_bottom, footer_limit, "{look}: the painter bounds the grid at the footer, not the card's edge");
        let pages = (apps.len() + first.per_page.max(1) - 1) / first.per_page.max(1);
        let mut seen: Vec<usize> = Vec::new();
        for page in 0..pages {
            let (buf, grid) = frame(&theme, &apps, &uses, page);
            assert_eq!(grid.page, page, "{look}: page {page} is the page drawn");
            assert!(!grid.tiles.is_empty(), "{look}: page {page} draws tiles");
            for &(i, tx, ty) in &grid.tiles {
                // the caption band the painter writes: 12 px under the tile's top the 48 px icon, 4 px, one 16 px line
                let caption_top = ty + 12 + 48 + 4;
                let caption_bottom = caption_top + 16;
                assert!(caption_bottom <= footer_limit, "{look} page {page}: tile {i}'s caption ends at {caption_bottom}, over the footer at {footer_limit}");
                assert!(caption_bottom <= grid.band_bottom, "{look} page {page}: tile {i}'s caption ends at {caption_bottom}, under the band at {}", grid.band_bottom);
                assert!(ty >= grid.card_y && caption_bottom <= grid.card_y + grid.card_h as i32, "{look} page {page}: tile {i}'s caption leaves the card");
                // the name is painted in it, and the icon above it
                let icon_ink = ink(&buf, card, tx, ty + 12, 72, 48);
                let name_ink = ink(&buf, card, tx, caption_top, 72, 16);
                assert!(icon_ink > 20, "{look} page {page}: tile {i} ({}) draws its icon ({icon_ink} px)", apps[i].app_id);
                assert!(name_ink > 20, "{look} page {page}: tile {i} ({}) shows its name — {name_ink} px of ink in its caption band {caption_top}..{caption_bottom}", apps[i].name);
                seen.push(i);
            }
            // the footer band holds the page controls: the chevrons are painted there
            let controls = ink(&buf, card, 0, grid.band_bottom, W, (FOOTER_CONTROLS_H + FOOTER_CONTROLS_GAP + CARD_EDGE_PADDING - 1) as u32);
            assert!(controls > 20, "{look} page {page}: the footer band shows the page controls ({controls} px)");
        }
        let mut unique = seen.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), apps.len(), "{look}: every app of the grid is drawn on some page ({} of {})", unique.len(), apps.len());
    }
}

/// The reviewer's case, spelled out: a sectioned grid's rows below the divider start far under the grid's first row, so
/// the rows a page carries must be counted from there — and no page's last row reaches the controls.
#[test]
fn bl9999_the_page_is_counted_from_the_rows_the_grid_can_draw() {
    let apps = apps_24();
    let uses = uses();
    let (_, grid) = frame(&Theme::dark(), &apps, &uses, 0);
    let sec = recent_section(grid.grid_y, grid.cols, grid.tile_h, grid.recent);
    let drop = sec.rest_y - grid.grid_y;
    assert!(drop > 100, "the recent section pushes the rest of the grid down: {drop} px");
    // The count the painter used before: rows from grid_y to the card's 12 px padding, whatever the section. Its page
    // then carried more tiles than the grid can draw above the controls, and its last row's name landed on them.
    let cols = grid.cols as usize;
    let th = grid.tile_h as i32;
    let old_rows = ((grid.card_y + grid.card_h as i32 - 12 - grid.grid_y) / th) as usize;
    let old_per_page = old_rows * cols;
    assert!(old_per_page > grid.per_page, "the old page carried {old_per_page} tiles where the band holds {}", grid.per_page);
    let old_rest_rows = (old_per_page - grid.recent).div_ceil(cols);
    let old_last_caption = sec.rest_y + (old_rest_rows as i32 - 1) * th + 12 + 48 + 4 + 16;
    let footer_limit = grid.card_y + grid.card_h as i32 - FOOTER_BAND_H;
    assert!(old_last_caption > footer_limit, "the old layout put its last row's caption at {old_last_caption}, over the controls at {footer_limit}");
    // The shipped layout: no page's last row reaches the controls.
    for page in 0..((apps.len() + grid.per_page - 1) / grid.per_page) {
        let (_, grid) = frame(&Theme::dark(), &apps, &uses, page);
        let last = grid.tiles.iter().map(|&(_, _, ty)| ty + 12 + 48 + 4 + 16).max().expect("tiles");
        assert!(last <= grid.band_bottom, "page {page}'s last caption ends at {last}, the controls start at {}", grid.band_bottom);
    }
}

/// The footer band is the page controls, their gap and the card's edge padding — the numbers the painter uses for the
/// controls — and the shipped painter bounds and pages by it.
#[test]
fn bl9999_the_footer_band_is_the_page_controls_their_gap_and_the_card_padding() {
    assert_eq!(FOOTER_BAND_H, FOOTER_CONTROLS_H + FOOTER_CONTROLS_GAP + CARD_EDGE_PADDING);
    let (card_y, card_h) = (100i32, 600u32);
    let band = grid_band_bottom(card_y, card_h);
    // the painter places the controls at card_y + card_h - edge_padding - 28 - 4
    let controls_top = card_y + card_h as i32 - CARD_EDGE_PADDING - FOOTER_CONTROLS_H - FOOTER_CONTROLS_GAP;
    assert_eq!(band, controls_top, "the grid stops where the Previous/Next controls start");
    let src = include_str!("main.rs");
    assert!(src.contains("if caption_bottom > band_bottom"), "the shipped painter bounds the grid by the band");
    assert!(src.contains("grid_layout(grid_y, card_y, card_h, cols, tile_h"), "the shipped painter pages by the band");
    assert!(src.contains("let page_recent = if sectioned && bl9510_page == 0"), "a later page is not laid out as the Recent block");
}
