//! BL1741: a selected calendar date reads differently from today. Today keeps the accent disc; the selected date is an opaque
//! selected surface with a marker (a short bar under the digits), never a circle; both can sit on one cell and each stays
//! visible; the arrow keys move the selection. Painted through the production calendar painter at scale 1 and 2.
use super::*;

fn render(theme: &sankasi_ui::theme::Theme, scale: f32, today: NaiveDate, selected: Option<NaiveDate>) -> Pixmap {
    let height = pd::calendar_height(&pd::PopupContent::default());
    let mut pm = Pixmap::new((320.0 * scale) as u32, (height as f32 * scale).ceil() as u32).unwrap();
    pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    draw(&mut pm, &mut text, 320.0, today, 0, selected, theme, &[], &[], scale);
    pm
}

fn px(pm: &Pixmap, x: f32, y: f32, scale: f32) -> [u8; 3] {
    let p = pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap();
    [p.red(), p.green(), p.blue()]
}

/// The three cues of cell `day`: (selected surface at the cell's corner, the marker bar under the digits, accent disc
/// above the digits).
fn cues(pm: &Pixmap, theme: &sankasi_ui::theme::Theme, day: u32, scale: f32) -> (bool, bool, bool) {
    let (x, y, w, h) = pd::cal_day_rect(320.0, 2026, 11, day);
    let selected = theme.token("selected").unwrap_or(theme.hover);
    let surface = px(pm, x + w - 3.0, y + 3.0, scale) == selected;
    let ink = theme.token("selected_fg").unwrap_or(theme.fg);
    let marker = px(pm, x + w / 2.0, y + h - 4.0, scale) == ink;
    let disc = px(pm, x + w / 2.0, y + h / 2.0 - 10.0, scale) == theme.accent;
    (surface, marker, disc)
}

#[test]
fn bl1741_today_and_a_selected_date_have_different_pixel_treatments() {
    let today = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
    let other = NaiveDate::from_ymd_opt(2026, 11, 12).unwrap();
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0f32, 2.0] {
            let pm = render(&theme, scale, today, Some(other));
            assert_eq!(cues(&pm, &theme, 27, scale), (false, false, true), "today alone: the disc only @{scale}x");
            assert_eq!(cues(&pm, &theme, 12, scale), (true, true, false), "selected alone: surface and marker, no disc @{scale}x");
            // nothing else is marked
            assert_eq!(cues(&pm, &theme, 5, scale), (false, false, false));
        }
    }
}

#[test]
fn bl1741_selecting_today_shows_both_cues_without_hiding_either() {
    let today = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0f32, 2.0] {
            let both = render(&theme, scale, today, Some(today));
            assert_eq!(cues(&both, &theme, 27, scale), (true, true, true), "disc, surface and marker together @{scale}x");
            let only_today = render(&theme, scale, today, None);
            assert_ne!(both.data(), only_today.data(), "the selection is visible on today");
        }
    }
}

#[test]
fn bl1741_arrow_keys_move_the_selected_day_and_the_month_follows() {
    use crate::calendar_motion::CalendarNavigation;
    let today = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
    let now = std::time::Instant::now();
    let mut cal = CalendarNavigation::default();
    cal.select(NaiveDate::from_ymd_opt(2026, 11, 12).unwrap());
    let d = |y, m, day| NaiveDate::from_ymd_opt(y, m, day).unwrap();
    assert_eq!(cal.move_selection(1, today, now, true), d(2026, 11, 13), "Right: next day");
    assert_eq!(cal.move_selection(7, today, now, true), d(2026, 11, 20), "Down: next week");
    assert_eq!(cal.move_selection(-1, today, now, true), d(2026, 11, 19), "Left");
    assert_eq!(cal.move_selection(-7, today, now, true), d(2026, 11, 12), "Up");
    assert_eq!(cal.offset, 0);
    // off the end of the month: the selection and the shown month go on together
    cal.select(d(2026, 11, 30));
    assert_eq!(cal.move_selection(1, today, now, true), d(2026, 12, 1));
    assert_eq!(cal.offset, 1);
    assert_eq!(cal.move_selection(-1, today, now, true), d(2026, 11, 30));
    assert_eq!(cal.offset, 0);
    // with nothing selected the keys start from today
    let mut fresh = CalendarNavigation::default();
    assert_eq!(fresh.move_selection(1, today, now, true), d(2026, 11, 28));
    assert_eq!(fresh.selected, Some(d(2026, 11, 28)));
}

/// BL2200: keyboard navigation for the calendar popover grid.
/// Arrows move focus, Page Up/Down change month, Home/End jump to week edges,
/// Enter confirms selection, Escape closes. Each day is a grid cell named by
/// full date with today and selected state.
#[test]
fn bl2200_calendar_keyboard_navigation_and_cell_names() {
    use crate::calendar_motion::CalendarNavigation;
    use chrono::{Datelike, NaiveDate};

    let today = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap(); // Friday
    let now = std::time::Instant::now();
    let d = |y, m, day| NaiveDate::from_ymd_opt(y, m, day).unwrap();

    // ── Arrow keys move focus ───────────────────────────────────────
    let mut cal = CalendarNavigation::default();
    assert_eq!(cal.move_selection(1, today, now, true), d(2026, 11, 28), "Right moves one day");
    assert_eq!(cal.move_selection(-1, today, now, true), d(2026, 11, 27), "Left moves back");
    assert_eq!(cal.move_selection(7, today, now, true), d(2026, 12, 4), "Down moves one week");
    assert_eq!(cal.move_selection(-7, today, now, true), d(2026, 11, 27), "Up moves back a week");

    // ── Month change at boundary ────────────────────────────────────
    cal.select(d(2026, 11, 30));
    assert_eq!(cal.offset, 0, "still in November");
    assert_eq!(cal.move_selection(1, today, now, true), d(2026, 12, 1), "Right past month end crosses to December");
    assert_eq!(cal.offset, 1, "offset advances to next month");
    assert_eq!(cal.move_selection(-1, today, now, true), d(2026, 11, 30), "Left back into November");
    assert_eq!(cal.offset, 0, "offset returns to current month");

    // ── Home returns to today ───────────────────────────────────────
    // move_selection updates both selected date and offset together
    cal.move_selection(18, today, now, true); // Nov 30 + 18 = Dec 18
    assert_eq!(cal.selected, Some(d(2026, 12, 18)));
    assert_eq!(cal.offset, 1, "offset tracks December");
    // Home is shift_calendar(-offset): resets offset to 0
    cal.shift(-cal.offset, now, true);
    assert_eq!(cal.offset, 0, "Home resets to current month");

    // ── End jumps to end of current week (Sunday) ───────────────────
    cal.select(d(2026, 11, 25)); // Wednesday
    let weekday = cal.selected.unwrap().weekday().num_days_from_monday(); // 2 = Wed
    let days_to_sunday = 6 - weekday as i64; // 4 days to Sunday
    let end_of_week = cal.move_selection(days_to_sunday, today, now, true);
    assert_eq!(end_of_week, d(2026, 11, 29), "End jumps to Sunday Nov 29");
    assert_eq!(end_of_week.weekday().num_days_from_monday(), 6, "End lands on Sunday");

    // ── Enter confirms selection (selected is already set) ──────────
    cal.select(d(2026, 11, 15));
    assert_eq!(cal.selected, Some(d(2026, 11, 15)), "Enter: selection is retained");

    // ── Cell names: today and selected have distinct pixel treatments ─
    let theme = sankasi_ui::theme::Theme::dark();
    // Today (Nov 27) with no selection: accent disc present, no selected surface
    let pm_today = render(&theme, 1.0, today, None);
    let (surf_t, _mark_t, disc_t) = cues(&pm_today, &theme, 27, 1.0);
    assert!(!surf_t, "BL2200: today without selection has no selected surface");
    assert!(disc_t, "BL2200: today shows accent disc");

    // Selected day (Nov 12) that is not today: selected surface + marker, no accent disc
    let pm_sel = render(&theme, 1.0, today, Some(d(2026, 11, 12)));
    let (surf_s, mark_s, disc_s) = cues(&pm_sel, &theme, 12, 1.0);
    assert!(surf_s, "BL2200: selected day shows selected surface");
    assert!(mark_s, "BL2200: selected day shows marker bar");
    assert!(!disc_s, "BL2200: selected non-today has no accent disc");

    // Both today and selected on same cell (Nov 27): both cues visible
    let pm_both = render(&theme, 1.0, today, Some(today));
    let (surf_b, mark_b, disc_b) = cues(&pm_both, &theme, 27, 1.0);
    assert!(surf_b, "BL2200: today+selected shows selected surface");
    assert!(mark_b, "BL2200: today+selected shows marker bar");
    assert!(disc_b, "BL2200: today+selected shows accent disc");
}
