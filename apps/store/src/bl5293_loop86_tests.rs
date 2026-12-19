//! BL5293 (defect/12-store-grid) loop #86: the Discover page's lower viewport.
//!
//! The capture scored 1/5 with four findings on the page under the hero: the wallpaper showing through the content area,
//! a coloured horizontal band and a detached dark disc interrupting the page, "Top Free" with no visible entries, and
//! application names cut to a stub. Three of those are the code's, and this file measures them on the shipped frame:
//!
//! - the content plane is the solid window material (owner rule 15 Dec, BL9956 / BL10072), so no wallpaper shows
//!   between the cards and the scroll cue's disc sits on a page rather than on the wallpaper;
//! - a section draws no header when every one of its tiles is still below the viewport, and a tile is drawn as soon as
//!   the viewport reaches any part of it (the renderer's clip cuts the rest);
//! - a long name wraps to two lines instead of being ellipsised to a stub in a ~122 px column.
use crate::browse_model as bm;
use crate::state::StoreState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// The store's own test catalogue, on the curated home.
fn home_state() -> StoreState {
    let mut s = StoreState::new_for_test();
    s.discover_all = false;
    assert!(s.home_visible());
    s
}

/// The pixel at (x, y) as RGB.
fn px(buf: &Renderer, w: u32, x: i32, y: i32) -> [u8; 3] {
    let p = buf.pixels()[(y as u32 * w + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

/// A loud backdrop, as a wallpaper would be: nothing drawn over it stays the backdrop.
fn wallpaper(w: u32, h: u32) -> Renderer {
    let mut buf = Renderer::new(w, h);
    for (i, p) in buf.pixels_mut().iter_mut().enumerate() {
        let x = (i as u32 % w) as f32 / w as f32;
        let y = (i as u32 / w) as f32 / h as f32;
        let c = [(200.0 * x) as u8, (60.0 + 120.0 * y) as u8, (220.0 * (1.0 - x)) as u8];
        *p = 0xFF00_0000 | ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32;
    }
    buf
}

/// BL5293: the Discover content plane is the solid window body in both looks — the wallpaper shows nowhere in it, and the
/// strip across the lower viewport (where the review saw a coloured band and a disc floating on the wallpaper) is that
/// same solid colour between the cards.
#[test]
fn bl5293_the_content_plane_is_the_solid_window_body_not_the_wallpaper() {
    let (w, h) = (1400u32, 900u32);
    let content_x = bm::v3_content_x();
    // the gutter between the hero and the first section, and the lower viewport above the footer's reserve
    let gap_y = bm::v3_content_top() + bm::V3_HERO_H + bm::V3_SECTION_GAP / 2;
    let low_y = (h as i32) - (28 + 12) - 60;
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let body = sankasi_ui::material::material(sankasi_ui::material::SurfaceKind::Window, dark).body;
        let mut state = home_state();
        state.catalog_status.fetched_at = Some(std::time::SystemTime::now());
        let mut font = FontCache::new(14.0);
        let mut buf = wallpaper(w, h);
        crate::v3_discover::draw(std::time::Instant::now(), &mut buf, &theme, &mut font, 0, 0, w, h, &state);

        // the gutter under the hero: a run of the body colour across the content width, so no wallpaper leaks anywhere
        let run = (gap_y..gap_y + 8)
            .flat_map(|y| (content_x + 4..(w as i32) - 4).map(move |x| (x, y)))
            .filter(|&(x, y)| px(&buf, w, x, y) == body)
            .count();
        let area = 8 * ((w as i32) - 4 - content_x - 4) as usize;
        assert!(run * 10 >= area * 9, "dark={dark}: the gutter under the hero is {run}/{area} px of the solid body; the wallpaper shows through");

        // the lower viewport: the same body colour where no card or the scroll cue covers it
        let low = (low_y..low_y + 24)
            .flat_map(|y| (content_x + 4..(w as i32) - 4).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let p = px(&buf, w, x, y);
                // the body, or a card's own surface on top of it — never the wallpaper's loud colours
                p == body || (p[0] as i32 - p[1] as i32).abs() < 24 && (p[1] as i32 - p[2] as i32).abs() < 24
            })
            .count();
        let low_area = 24 * ((w as i32) - 4 - content_x - 4) as usize;
        assert!(low * 10 >= low_area * 9, "dark={dark}: the lower viewport keeps {low}/{low_area} px on the page; the wallpaper's colours show through it");
    }
}

/// BL5293 (loop #86, "Top Free has no visible entries"): a section draws no heading while every one of its tiles is still
/// outside the viewport, so no heading is left over an empty gap. Tiles stay whole-or-not-at-all (BL10056).
#[test]
fn bl5293_no_heading_over_an_empty_gap() {
    let w = 1400u32;
    let h = 900u32;
    let state = home_state();
    let sections = state.v3_sections();
    assert!(sections.len() >= 2, "the test catalogue curates at least two sections");
    let counts: Vec<usize> = sections.iter().map(|s| s.apps.len()).collect();
    let view_top = bm::v3_content_top();
    let view_bottom = (h - (28 + 12)) as i32;

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let step = crate::v3_sections::section_h(counts[0], w).max(1);
    let mut seen_heading_with_no_tiles = 0;
    let mut frames_with_content = 0;
    // walk the page down in half-section steps: at every stop, a heading is drawn only when one of its tiles is, and
    // some tile is drawn at every stop that has any section reaching the viewport at all
    for scroll in (0..=(step * 4)).step_by((step / 2).max(1) as usize) {
        let tops = crate::v3_sections::tops(&counts, w, scroll);
        let mut buf = Renderer::new(w, h);
        crate::v3_sections_draw::draw(&mut buf, &theme, &font, &state, w, scroll, view_top, view_bottom, std::time::Instant::now());
        let (headers, tiles) = crate::v3_sections_draw::last_drawn();
        // the invariant the review found broken: no heading over an empty gap
        for header in &headers {
            if !tiles.iter().any(|t| &t.section == header) {
                seen_heading_with_no_tiles += 1;
            }
        }
        // and the tiles do appear: a section with a whole tile in the viewport contributes its tiles
        let reaches = sections.iter().zip(&tops).any(|(s, &top)| {
            (0..crate::v3_sections::shown(s.apps.len(), w)).any(|i| {
                let t = crate::v3_sections::tile_rect(i, w, top);
                t.1 >= view_top && t.1 + t.3 <= view_bottom
            })
        });
        if reaches {
            assert!(!tiles.is_empty(), "BL5293: at scroll {scroll} a section has a whole tile in the viewport but none is drawn");
            frames_with_content += 1;
        }
    }
    assert_eq!(seen_heading_with_no_tiles, 0, "BL5293: a heading was drawn over a gap with none of its tiles in view");
    assert!(frames_with_content >= 4, "BL5293: the walk visited {frames_with_content} stops with content to draw; the test is not measuring anything");
}

/// BL5293: a long application name is not cut to a stub. The tile's column is ~122 px at the narrowest tile, so the name
/// wraps to two lines; what the frame reports for the tile still carries the app's own words.
#[test]
fn bl5293_a_long_name_wraps_instead_of_truncating_to_a_stub() {
    let name = "Organization of Free Desktop Applications Suite";
    // the wrap itself: whole words, at most two lines, each within the column
    let column = 122i32;
    let mut font = FontCache::with_weight(13.0, 600);
    let lines = crate::v3_sections_draw::wrap_to_lines(&mut font, name, column, 2);
    assert_eq!(lines.len(), 2, "BL5293: {name:?} breaks over two lines in a {column} px column, got {lines:?}");
    assert!(lines.iter().all(|l| font.measure(l).ceil() as i32 <= column), "BL5293: no line is wider than the column: {lines:?}");
    // the wrap is greedy and honest: the words it shows are the name's own leading words, and it stops only where the
    // next word provably does not fit the last line (a 122 px column cannot hold all six of these, so the invariant is
    // "as much of the name as fits, in whole words", not "every word")
    let words: Vec<&str> = name.split_whitespace().collect();
    let shown: Vec<&str> = lines.iter().flat_map(|l| l.split_whitespace()).collect();
    assert!(words.starts_with(&shown[..]), "BL5293: the lines are the name's leading words, got {shown:?} of {words:?}");
    assert!(shown.len() > 1, "BL5293: the second line carries more of the name than one ellipsised line could: {shown:?}");
    if let Some(next) = words.get(shown.len()) {
        let last = lines.last().unwrap();
        let wider = font.measure(&format!("{last} {next}")).ceil() as i32;
        assert!(wider > column, "BL5293: the wrap stopped with {next:?} still fitting the {column} px column");
    }

    // and a word wider than the column keeps its own line, ellipsised rather than lost
    let one = crate::v3_sections_draw::wrap_to_lines(&mut font, "Supercalifragilisticexpialidocious", column, 2);
    assert_eq!(one.len(), 1, "BL5293: a single long word is one line");
    assert!(one[0].ends_with('\u{2026}'), "BL5293: the line that cannot fit is ellipsised, got {:?}", one[0]);
}