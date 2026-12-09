//! BL4720 (design loop 7, the test laptop light theme, loop-20261206-2255-pc4/apps/01-sankasi-calendar*.png): large-screen
//! alignment refinements of the month grid — the ISO week numbers sit in the same 28 px band as their row's
//! day numbers instead of floating midway down a variable-height row, today stays the restrained accent circle
//! (no loud cell fill), and the selected day's wash is a quiet quarter-alpha tint that never competes with it.

use crate::ui::*;
use chrono::{NaiveDate, NaiveTime};
use sankasi_appui::{pixel, tok, Fonts};
use sankasi_calendar::Store;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 3, d).unwrap()
}

fn ui() -> CalendarUi {
    CalendarUi::new(Store::new(), day(14), NaiveTime::from_hms_opt(10, 30, 0).unwrap())
}

fn render(ui: &mut CalendarUi, theme: &Theme) -> Renderer {
    let (w, h) = (960u32, 720u32);
    let mut buf = Renderer::new(w, h);
    ui.draw(&mut buf, theme, &mut Fonts::new(), (w, h));
    buf
}

fn ink(buf: &Renderer, x: i32, y: i32, theme: &Theme) -> bool {
    let p = pixel(buf, x, y);
    p != tok(theme, "surface") && p != tok(theme, "bg")
}

fn dist(a: [u8; 3], b: [u8; 3]) -> i32 {
    (0..3).map(|k| (a[k] as i32 - b[k] as i32).abs()).sum()
}

/// BL4720: every month-view week number is drawn inside the top 28 px band of its row — the band the day
/// numbers share — so the label aligns with its date row instead of floating midway down it (both themes).
#[test]
fn bl4720_month_week_numbers_align_with_their_date_rows() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut u = ui();
        let b = render(&mut u, &theme);
        let sx = SIDEBAR_W; // the month grid's left edge; the 32 px week gutter is sx..sx+32
        // March 2026: six rows (Feb 23 .. Apr 5). Row 1's day cells give the row's y and height.
        let d1 = u.hits.rect_of("day:2026-03-02").expect("row 1 day cell");
        let ch = d1.3;
        assert!(ch > 40, "rows are tall enough for a label to drift: {ch}");
        for r in 1..6 {
            let cell_y = d1.1 + (r - 1) * ch;
            let band_ink = (cell_y + 2..cell_y + 30).filter(|&y| (sx..sx + 32).any(|x| ink(&b, x, y, &theme))).count();
            assert!(band_ink > 0, "dark={}: week number for row {r} has ink in the top 28 px band", theme.dark);
            let drift = (cell_y + 34..cell_y + ch - 2).filter(|&y| (sx..sx + 32).any(|x| ink(&b, x, y, &theme))).count();
            assert_eq!(drift, 0, "dark={}: week number for row {r} must not float below the day-number band", theme.dark);
        }
    }
}

/// BL4720: today's month-view highlight is the restrained 28 px accent circle behind the number — the rest of
/// the big day cell stays the page colour, never a loud full-cell fill (both themes).
#[test]
fn bl4720_today_highlight_is_the_accent_circle_not_a_cell_fill() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut u = ui();
        u.selected = day(10); // selection elsewhere, so only today's own treatment is probed
        let b = render(&mut u, &theme);
        let cell = u.hits.rect_of("day:2026-03-14").expect("today's cell");
        let accent = tok(&theme, "accent");
        assert_eq!(pixel(&b, cell.0 + 18, cell.1 + 3), accent, "dark={}: the accent circle sits behind the number", theme.dark);
        let page = pixel(&b, cell.0 + cell.2 - 6, cell.1 + cell.3 - 6);
        assert_eq!(page, tok(&theme, "surface"), "dark={}: the rest of today's cell keeps the page colour (no loud fill)", theme.dark);
    }
}

/// BL4720 (01-sankasi-calendar.png: the broad selected fill "competes with the blue date circle"): the
/// selected day's wash is quarter-alpha — closer to the page than to the selected token — so it never
/// outshouts today's circle (both themes).
#[test]
fn bl4720_selected_day_wash_is_restrained() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut u = ui();
        u.selected = day(10); // not today: only the wash is on this cell
        let b = render(&mut u, &theme);
        let cell = u.hits.rect_of("day:2026-03-10").expect("the selected cell");
        let probe = pixel(&b, cell.0 + cell.2 - 6, cell.1 + cell.3 - 6);
        let surface = tok(&theme, "surface");
        let selected = tok(&theme, "selected");
        assert_ne!(probe, selected, "dark={}: the wash is not the full selected fill", theme.dark);
        assert_ne!(probe, surface, "dark={}: a wash is drawn at all", theme.dark);
        assert!(
            dist(probe, surface) < dist(probe, selected),
            "dark={}: the wash stays quarter-alpha - nearer the page ({probe:?}) than the selected token ({selected:?})",
            theme.dark
        );
    }
}
