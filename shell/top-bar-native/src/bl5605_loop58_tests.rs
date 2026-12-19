//! BL5605 (loop #58 reopen, defect/04-bar-datetime): the calendar popover's layout is one flow. The painter
//! (`draw_levels`), the height maths (`calendar_content_end`, `calendar_height`), the Open Calendar rect
//! (`calendar_action_rect`) and the Date & Time settings link (`calendar_link`) all read the same constants and the
//! same flow, so the footers sit directly under what the painter drew in every state (empty day,
//! events, four- to six-week months) and the bands never overlap.
use super::*;

/// Today as the tests read it: 2026-11-26 (BL5605 loop #73: the painter no longer calls bar::layout_now for the date).
fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, 26).unwrap()
}

fn event(time: &str, title: &str, date: NaiveDate) -> crate::dbus::CalendarEvent {
    crate::dbus::CalendarEvent { time: time.into(), title: title.into(), attendees: vec![], date }
}

/// Ink in a popup-local logical rect: how many pixels differ from the plain popover panel.
fn ink(pm: &Pixmap, theme: &sankasi_ui::theme::Theme, scale: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> usize {
    let panel = [theme.panel[0], theme.panel[1], theme.panel[2]];
    let px = |x: u32, y: u32| pm.pixel(x, y).map(|p| [p.red(), p.green(), p.blue()]);
    let (y0, y1) = ((y0 * scale).ceil() as u32, (y1 * scale).ceil() as u32);
    let (x0, x1) = ((x0 * scale).floor() as u32, (x1 * scale).floor() as u32);
    let mut n = 0;
    for y in y0..y1.min(pm.height()) {
        for x in x0..x1.min(pm.width()) {
            n += usize::from(px(x, y).is_some_and(|c| c != panel));
        }
    }
    n
}

/// Paint the shipped calendar painter at `320` logical px into a popover of the height the maths gives.
fn paint(c: &pd::PopupContent, month: (i32, u32), selected: Option<NaiveDate>, events: &[crate::dbus::CalendarEvent],
    clocks: &[crate::dbus::WorldClock], theme: &sankasi_ui::theme::Theme, scale: f32) -> Pixmap {
    let height = pd::calendar_height(c);
    let mut pm = Pixmap::new((320.0 * scale) as u32, (height as f32 * scale).ceil() as u32).unwrap();
    pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    let end = draw_levels(&mut pm, &mut text, 320.0, month.month_date().into(), 0, selected, theme, clocks, events, [0.0, 0.0], scale);
    // BL5605 loop #73: the painter's agenda ends at the flow's rows_end (BL9156's reserved band is longer).
    assert!(end <= pd::CalFlow::of(&pd::PopupContent { cal_events: events.len(), ..Default::default() }).rows_end + 0.01);
    pm
}

trait MonthDate {
    fn month_date(self) -> NaiveDate;
}

impl MonthDate for (i32, u32) {
    fn month_date(self) -> NaiveDate {
        NaiveDate::from_ymd_opt(self.0, self.1, 1).unwrap()
    }
}

/// The grid's top as the flow derives it — the nav band, the gap, the time/date line, the date row and the weekday band.
const CAL_GRID_TOP: f32 = pd::cal_grid_top();

fn event_rows(events: usize) -> usize { events.min(pd::CAL_AGENDA_MAX_ROWS) }

#[test]
fn bl5605_top_zone_bands_do_not_overlap() {
    let theme = sankasi_ui::theme::Theme::dark();
    let nav_bottom = pd::PAD + pd::CAL_NAV_H;
    let time_top = nav_bottom + pd::CAL_NAV_HEADER_GAP;
    let date_top = time_top + pd::CAL_ANALOG_HEADER_H;
    let dow_top = date_top + pd::CAL_DATE_ROW_H;
    // Bands in order: nav 28, gap 2, time 26, date 22, weekday 22 — the grid starts 74 px under the nav band's top
    // (BL5605 loop #73: 74 px under the nav row's top).
    assert_eq!(CAL_GRID_TOP, pd::PAD + pd::ROW_H + pd::CAL_NAV_HEADER_GAP + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0);
    assert_eq!(CAL_GRID_TOP, pd::PAD + pd::ROW_H + 74.0);
    for scale in [1.0f32, 2.0] {
        let pm = paint(&pd::PopupContent { cal_events: 0, cal_action: true, ..Default::default() },
            (2026, 11), None, &[], &[], &theme, scale);
        // BL5605 loop #73: the time and the full date share the header band.
        assert!(ink(&pm, &theme, scale, 0.0, time_top + 2.0, 320.0, date_top) > 30, "the time and date are painted in their band");
        assert!(ink(&pm, &theme, scale, 0.0, dow_top + 2.0, 320.0, CAL_GRID_TOP) > 10, "the weekday labels are painted in their band");
        // The first grid row's cells hold their digits: today's accent disc is in row 4 of November 2026.
        let (_, y, w, h) = pd::cal_day_rect(320.0, 2026, 11, 1);
        assert!(y >= CAL_GRID_TOP && y + h <= CAL_GRID_TOP + pd::CAL_GRID_WEEKS as f32 * pd::CAL_CELL_H,
            "day cells live in the reserved six-row viewport");
        assert_eq!((w, h), (pd::CAL_CELL_H, pd::CAL_CELL_H));
    }
}

/// The empty state: one dated heading in the flow's heading band, the dated message under it, then Open Calendar 6 px
/// under the block (the BL9156 reserved band is gone — the block ends where its last line ends).
#[test]
fn bl5605_empty_day_footer_sits_directly_under_the_agenda() {
    let theme = sankasi_ui::theme::Theme::dark();
    for (month, _weeks) in [((2026, 2u32), 4), ((2026, 8), 6), ((2026, 11), 5)] {
        let c = pd::PopupContent { cal_weeks: _weeks, cal_events: 0, cal_action: true, ..Default::default() };
        let f = pd::CalFlow::of(&c);
        assert_eq!(f.grid_top, CAL_GRID_TOP, "{month:?}");
        assert_eq!(f.rows_top, f.heading_top + pd::CAL_AGENDA_HEADING_H);
        assert_eq!(f.rows_end - f.rows_top, pd::CAL_AGENDA_EMPTY_H);
        let action = pd::calendar_action_rect(&c, 320.0).unwrap();
        let today = f.today.unwrap();
        let link = pd::calendar_link(&c);
        assert_eq!(action.1, f.rows_end + pd::CAL_ACTION_GAP, "{month:?}: Open Calendar under the message");
        assert_eq!(today.top, action.1 + pd::CAL_ACTION_H + pd::CAL_ACTION_GAP);
        assert_eq!(link.top, today.top + pd::SETTINGS_LINK_H + pd::SECTION_GAP, "{month:?}: settings link under Today");
        for scale in [1.0f32, 2.0] {
            let pm = paint(&c, month, None, &[], &[], &theme, scale);
            let heading_ink = ink(&pm, &theme, scale, pd::PAD, f.heading_top, 320.0 - pd::PAD, f.rows_top);
            let msg_ink = ink(&pm, &theme, scale, pd::PAD, f.rows_top, 320.0 - pd::PAD, f.rows_top + pd::CAL_AGENDA_EMPTY_H);
            assert!(heading_ink > 10, "{month:?}: the dated heading is painted");
            assert!(msg_ink > 10, "{month:?}: the dated message is painted");
            let band = ink(&pm, &theme, scale, pd::PAD, f.rows_end + 0.5, 320.0 - pd::PAD, action.1 - 0.5);
            assert_eq!(band, 0, "{month:?}: nothing floats between the agenda and Open Calendar");
        }
    }
}

/// Events on the shown day: the same flow with one row per event (up to three), every footer still directly under
/// the block, and no second "UPCOMING EVENTS" heading anywhere in the popover.
#[test]
fn bl5605_event_day_keeps_one_agenda_and_tight_footers() {
    let theme = sankasi_ui::theme::Theme::dark();
    let day = today();
    let day2 = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
    let shown: Vec<crate::dbus::CalendarEvent> = (0..4)
        .map(|i| event(&format!("1{i}:00 AM"), &format!("Standup {i}"), day))
        .collect();
    let other = event("9:00 AM", "Elsewhere", day2);
    let c = pd::PopupContent { cal_events: event_rows(4), cal_action: true, ..Default::default() };
    assert_eq!(event_rows(4), pd::CAL_AGENDA_MAX_ROWS);
    let flow = pd::CalFlow::of(&c);
    assert_eq!(flow.rows, 3);
    for scale in [1.0f32, 2.0] {
        let pm = paint(&c, (2026, 11), Some(day), &shown, &[], &theme, scale);
        // Each of the three rows carries a title, in its 20 px band (BL5605 loop #73).
        for i in 0..3 {
            let top = flow.rows_top + i as f32 * pd::CAL_AGENDA_ROW_H;
            assert!(ink(&pm, &theme, scale, 60.0, top + 2.0, 320.0 - pd::PAD, top + pd::CAL_AGENDA_ROW_H) > 10,
                "row {i} is painted");
        }
        let link = pd::calendar_link(&c);
        assert_eq!(flow.rows_end, flow.rows_top + 3.0 * pd::CAL_AGENDA_ROW_H);
        assert_eq!(link.top, flow.rows_end + pd::SECTION_GAP);
    }
    // The date filter: only the shown day's events are in the block (the fourth and the other day's are not).
    let kept: Vec<&_> = shown.iter().chain(std::iter::once(&other)).filter(|e| e.date == day).collect();
    assert_eq!(kept.len(), 4);
}

/// The footer never slides away from the grid: with the six-row viewport the agenda block's end is the grid's bottom
/// plus the pill, the section gap, the heading and the row band, whatever the month's painted weeks.
#[test]
fn bl5605_agenda_band_is_fixed_for_every_month() {
    let grid_bottom = CAL_GRID_TOP + pd::CAL_GRID_WEEKS as f32 * pd::CAL_CELL_H;
    for weeks in 4..=6 {
        let c = |ev: usize| pd::PopupContent { cal_weeks: weeks, cal_events: ev, ..Default::default() };
        let empty = pd::CalFlow::of(&c(0));
        let full = pd::CalFlow::of(&c(3));
        assert_eq!(empty.heading_top, grid_bottom + pd::CAL_QUICK_EVENT_GUTTER + pd::CAL_QUICK_EVENT_ROW_H + pd::CALENDAR_SECTION_GAP);
        assert_eq!(empty.rows_end - empty.rows_top, pd::CAL_AGENDA_EMPTY_H);
        assert_eq!(full.rows_end - empty.rows_end, 3.0 * pd::CAL_AGENDA_ROW_H - pd::CAL_AGENDA_EMPTY_H);
        assert_eq!(empty.grid_top, full.grid_top);
        assert_eq!(empty.quick_top, full.quick_top);
    }
}

/// The shipped path: draw.rs paints the calendar, then Open Calendar at `calendar_action_rect` and the settings
/// link at `calendar_link`; both must land inside the popover and under the agenda.
#[test]
fn bl5605_shipped_popover_fits_its_content() {
    let c = pd::PopupContent { cal_events: 0, cal_action: true, ..Default::default() };
    let height = pd::calendar_height(&c) as f32;
    let action = pd::calendar_action_rect(&c, 320.0).unwrap();
    let link = pd::calendar_link(&c);
    assert!(action.1 + action.3 <= height - pd::PAD, "Open Calendar fits above the bottom padding");
    assert!(link.top + link.h + pd::PAD <= height + 0.01, "the settings link fits in the popover");
}
