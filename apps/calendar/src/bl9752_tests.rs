//! BL9752 (pc5audit/calendar-sidebar-density): the sidebar no longer compresses the mini calendar, week
//! numbers and calendar list into tiny type — the card keeps 8 px margins and padding, dates and names
//! render at callout (14 px), week numbers at body (13 px), headings at title3 (18 px), and the weekday
//! headings stay column-aligned with the date cells. These tests render the shipped draw path and assert
//! every date and calendar name is drawn in full inside its cell/row at the captured scale (1x and the
//! owner's 2x), in both themes.

use crate::ui::*;
use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use sankasi_appui::{pixel, tok, Fonts, Rect, Rgb};
use sankasi_calendar::Store;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_top, FontCache};
use sankasi_toolkit::typography::Role;
use sankasi_ui::theme::Theme;

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 3, d).unwrap()
}

fn ui() -> CalendarUi {
    CalendarUi::new(Store::new(), day(14), NaiveTime::from_hms_opt(10, 30, 0).unwrap())
}

/// The first of the cursor's month (the mini calendar's month).
fn month_start(u: &CalendarUi) -> NaiveDate {
    NaiveDate::from_ymd_opt(u.cursor.year(), u.cursor.month(), 1).unwrap()
}

/// The drawn text runs: (text, x, top, w, h) in logical px, from the shipped draw path.
fn draw_runs(u: &mut CalendarUi, theme: &Theme, buf: &mut Renderer, size: (u32, u32)) -> Vec<(String, i32, i32, i32, i32)> {
    sankasi_toolkit::text::text_run_log_start();
    u.draw(buf, theme, &mut Fonts::new(), size);
    sankasi_toolkit::text::text_run_log_take()
}

/// The ink height (ascent + descent) a role draws with — the run log records exactly this.
fn role_h(role: Role) -> i32 {
    let f = FontCache::for_role(role);
    f.ascent().round() as i32 + f.descent().round() as i32
}

/// The frosted mini-card's background, sampled in its bottom-left padding (clear of glyphs and the rim).
fn card_bg(buf: &Renderer, s: i32) -> Rgb {
    pixel(buf, (MINI_X - 2) * s, (MINI_ROWS_Y + 6 * MINI_CELL + 4) * s)
}

fn ink_in(buf: &Renderer, bg: Rgb, r: Rect, s: i32) -> bool {
    (r.1 * s..(r.1 + r.3) * s).any(|y| (r.0 * s..(r.0 + r.2) * s).any(|x| pixel(buf, x, y) != bg))
}

/// BL9752 headline: at the captured 960x720 scale every one of the 42 dates and all three calendar names
/// is drawn in full inside its cell/row, at the larger type sizes, with the weekday headings aligned to
/// the date columns and the grid clear of the sidebar edges (both themes).
#[test]
fn bl9752_sidebar_dates_and_names_are_readable_untruncated_at_the_captured_scale() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut u = ui();
        let mut buf = Renderer::new(960, 720);
        let runs = draw_runs(&mut u, &theme, &mut buf, (960, 720));

        // breathing room: a wider sidebar, 32 px cells, and the grid keeps clear of the divider
        assert!(SIDEBAR_W >= 280, "BL9752: the sidebar grew from 240 px: {SIDEBAR_W}");
        assert!(MINI_CELL >= 32, "BL9752: mini cells grew from 28 px: {MINI_CELL}");
        assert!(MINI_GRID_X + 7 * MINI_PITCH <= SIDEBAR_W - 12, "the date grid keeps clear of the sidebar divider");
        // the card margin is visible: plain root left and right of the card, frost inside it
        let root = pixel(&buf, 4, 100);
        assert_eq!(root, pixel(&buf, SIDEBAR_W - 4, 100), "both sides of the card are the plain window root");
        assert_ne!(pixel(&buf, 12, 100), root, "the card's frosted tint sits inside its 8 px margin");
        assert_eq!(pixel(&buf, SIDEBAR_W - 1, 100), tok(&theme, "divider"), "the sidebar divider");

        // every date: a full, untruncated run inside its own 32 px cell, at callout size (up from caption)
        let g0 = week_start(month_start(&u));
        let bg = card_bg(&buf, 1);
        let (callout_h, caption_h, body_h) = (role_h(Role::Callout), role_h(Role::Caption), role_h(Role::Body));
        assert!(callout_h > caption_h, "callout is larger than the old caption type");
        assert!(body_h > caption_h, "body is larger than the old caption week-number type");
        for k in 0..42i64 {
            let d = g0 + Duration::days(k);
            let cell = u.hits.rect_of(&format!("mini:{}", d.format("%Y-%m-%d"))).expect("the mini cell hit");
            assert_eq!((cell.2, cell.3), (MINI_CELL, MINI_CELL), "32 px cells");
            assert!(cell.0 >= 8 && cell.0 + cell.2 <= SIDEBAR_W - 8, "the cell keeps the sidebar's margins: {cell:?}");
            let label = d.day().to_string();
            let run = runs
                .iter()
                .find(|t| t.0 == label && t.1 >= cell.0 && t.1 + t.3 <= cell.0 + cell.2 && t.2 >= cell.1 && t.2 < cell.1 + cell.3)
                .unwrap_or_else(|| panic!("date {label} drawn in full inside its cell: {runs:?}"));
            assert!(!run.0.contains('\u{2026}'), "no ellipsis on a date");
            assert!(run.3 <= MINI_CELL, "the date fits its cell's width: {run:?}");
            assert!((run.4 - callout_h).abs() <= 1, "date {label} draws at callout size ({}), not caption ({caption_h}): {run:?}", callout_h);
            assert!(ink_in(&buf, bg, cell, 1), "date {label} has ink in its cell");
        }

        // the weekday headings: one per column, centred on the date column they head (aligned with the cells)
        let heads: Vec<&(String, i32, i32, i32, i32)> = runs
            .iter()
            .filter(|t| t.2 >= MINI_HEAD_Y && t.2 < MINI_HEAD_Y + 20 && t.1 >= MINI_GRID_X && t.1 < MINI_GRID_X + 7 * MINI_PITCH)
            .collect();
        assert_eq!(heads.len(), 7, "seven weekday headings: {heads:?}");
        for (i, h) in heads.iter().enumerate() {
            let col_x = MINI_GRID_X + i as i32 * MINI_PITCH;
            let cell = u.hits.rect_of(&format!("mini:{}", (g0 + Duration::days(i as i64)).format("%Y-%m-%d"))).unwrap();
            assert_eq!(cell.0, col_x, "column {i} of the grid");
            assert!(h.1 >= col_x && h.1 + h.3 <= col_x + MINI_CELL, "heading {i} stays in its column: {h:?}");
            assert!(((h.1 * 2 + h.3) - (cell.0 * 2 + cell.2)).abs() <= 2, "heading {i} is centred on its date column: {h:?} vs {cell:?}");
            assert!((h.4 - callout_h).abs() <= 1, "weekday headings draw at callout size: {h:?}");
        }

        // the week numbers: all six in the gutter, at body size (up from caption), never crossing into the grid
        for r in 0..6i64 {
            let d = g0 + Duration::days(r * 7);
            let label = d.iso_week().week().to_string();
            let band_y = MINI_ROWS_Y + r as i32 * MINI_CELL;
            let run = runs
                .iter()
                .find(|t| t.0 == label && t.1 >= MINI_X && t.1 < MINI_GRID_X && t.2 >= band_y && t.2 < band_y + MINI_CELL)
                .unwrap_or_else(|| panic!("week {label} drawn in the gutter: {runs:?}"));
            assert!(run.1 + run.3 <= MINI_GRID_X, "week {label} fits the {} px gutter: {run:?}", MINI_GUTTER);
            assert!((run.4 - body_h).abs() <= 1, "week numbers draw at body size ({body_h}): {run:?}");
        }

        // the calendar list: every name in full at callout size (up from body), inside its 32 px row
        let list_y = MINI_ROWS_Y + 6 * MINI_CELL + 8 + 16;
        let (callout_f, body_f) = (FontCache::for_role(Role::Callout), FontCache::for_role(Role::Body));
        for name in CALENDARS.iter() {
            let row = u.hits.rect_of(&format!("cal:{name}")).expect("the calendar row hit");
            assert!(row.3 >= 32, "BL9752: calendar rows grew from 28 px: {row:?}");
            let run = runs
                .iter()
                .find(|t| t.0 == *name && t.2 >= list_y)
                .unwrap_or_else(|| panic!("calendar name {name} drawn in full: {runs:?}"));
            assert!(!run.0.contains('\u{2026}'), "no ellipsis on a calendar name");
            assert!(run.3 <= SIDEBAR_W - MINI_GRID_X - 8, "the name fits the row's text width: {run:?}");
            assert!(run.1 + run.3 <= SIDEBAR_W - 8, "the name keeps clear of the divider: {run:?}");
            assert!(run.2 >= row.1 && run.2 + run.4 <= row.1 + row.3, "the name sits inside its row: {run:?} vs {row:?}");
            assert!((run.4 - callout_h).abs() <= 1, "names draw at callout size ({callout_h}): {run:?}");
            assert!(callout_f.measure(name) > body_f.measure(name), "the name type grew from body: {name}");
        }

        // the headings grew too: the month title and "Calendars" at title3 (up from headline)
        let title3_h = role_h(Role::Title3);
        for title in ["March 2026", "Calendars"] {
            let run = runs.iter().find(|t| t.0 == title && t.1 < SIDEBAR_W).unwrap_or_else(|| panic!("sidebar heading {title}: {runs:?}"));
            assert!((run.4 - title3_h).abs() <= 1, "{title} draws at title3 size ({title3_h}): {run:?}");
            assert!(run.4 > role_h(Role::Headline), "the heading type grew: {run:?}");
        }
    }
}

/// BL9752: at the owner's 2x display scale (960x540 logical, the 1080p capture) the same layout holds —
/// every date and name is drawn in full inside its cell/row, the headings stay aligned, nothing truncates.
#[test]
fn bl9752_the_sidebar_stays_readable_at_the_owners_2x_scale() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut u = ui();
        let mut buf = Renderer::new_scaled(960, 540, 2);
        let runs = draw_runs(&mut u, &theme, &mut buf, (960, 540));
        let g0 = week_start(month_start(&u));
        let bg = card_bg(&buf, 2);
        for k in 0..42i64 {
            let d = g0 + Duration::days(k);
            let cell = u.hits.rect_of(&format!("mini:{}", d.format("%Y-%m-%d"))).expect("the mini cell hit");
            let label = d.day().to_string();
            let run = runs
                .iter()
                .find(|t| t.0 == label && t.1 >= cell.0 && t.1 + t.3 <= cell.0 + cell.2 && t.2 >= cell.1 && t.2 < cell.1 + cell.3)
                .unwrap_or_else(|| panic!("2x: date {label} drawn in full inside its cell: {runs:?}"));
            assert!(run.3 <= MINI_CELL, "2x: the date fits its cell: {run:?}");
            assert!(ink_in(&buf, bg, cell, 2), "2x: date {label} has ink in its cell");
        }
        for name in CALENDARS.iter() {
            let row = u.hits.rect_of(&format!("cal:{name}")).unwrap();
            let run = runs.iter().find(|t| t.0 == *name && t.2 >= row.1).unwrap_or_else(|| panic!("2x: name {name}: {runs:?}"));
            assert!(run.1 + run.3 <= SIDEBAR_W - 8, "2x: the name keeps clear of the divider: {run:?}");
            assert!(run.2 >= row.1 && run.2 + run.4 <= row.1 + row.3, "2x: the name sits inside its row: {run:?}");
        }
        // alignment holds at 2x as well
        let heads: Vec<&(String, i32, i32, i32, i32)> = runs
            .iter()
            .filter(|t| t.2 >= MINI_HEAD_Y && t.2 < MINI_HEAD_Y + 20 && t.1 >= MINI_GRID_X && t.1 < MINI_GRID_X + 7 * MINI_PITCH)
            .collect();
        assert_eq!(heads.len(), 7, "2x: seven weekday headings");
        for (i, h) in heads.iter().enumerate() {
            let col_x = MINI_GRID_X + i as i32 * MINI_PITCH;
            assert!(((h.1 * 2 + h.3) - (col_x * 2 + MINI_CELL)).abs() <= 2, "2x: heading {i} centred on its column: {h:?}");
        }
    }
}

/// BL9752: the mini calendar's type really is the larger role on the rendered page — a date digit's ink
/// stands taller than the same digit drawn at the old caption size (the shipped sidebar path, not a model).
#[test]
fn bl9752_a_rendered_date_digit_stands_taller_than_the_old_caption_size() {
    let theme = Theme::dark();
    let mut u = ui();
    let mut buf = Renderer::new(960, 720);
    let _ = draw_runs(&mut u, &theme, &mut buf, (960, 720));
    // March 10: a plain current-month date (no circle or wash behind it)
    let cell = u.hits.rect_of("mini:2026-03-10").unwrap();
    let bg = card_bg(&buf, 1);
    let ink_h = |x0: i32, y0: i32, x1: i32, y1: i32, bg: Rgb, b: &Renderer| -> i32 {
        let ys: Vec<i32> = (y0..y1).filter(|&y| (x0..x1).any(|x| pixel(b, x, y) != bg)).collect();
        ys.last().copied().unwrap_or(0) - ys.first().copied().unwrap_or(0) + 1
    };
    let drawn = ink_h(cell.0 + 2, cell.1 + 2, cell.0 + cell.2 - 2, cell.1 + cell.3 - 2, bg, &buf);
    // the same digit at the old caption size, rasterised through the same text path
    let mut scratch = Renderer::new(64, 48);
    scratch.clear(bg);
    let mut caption = FontCache::for_role(Role::Caption);
    draw_text_top(&mut scratch, &mut caption, 4, 4, "10", tok(&theme, "text_primary"));
    let old = ink_h(0, 0, 64, 48, bg, &scratch);
    assert!(drawn > old, "BL9752: the sidebar's date ink ({drawn} px) stands taller than the old caption digit ({old} px)");
}
