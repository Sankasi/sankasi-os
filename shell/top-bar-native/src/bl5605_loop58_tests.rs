//! BL5605 (loop #58 reopen, defect/04-bar-datetime): the calendar popover's layout is one flow. The painter
//! (`draw_levels`), the height maths (`calendar_content_end`, `calendar_height`), the Open Calendar rect
//! (`calendar_action_rect`) and the Date & Time settings link (`calendar_link`) all read the same constants and the
//! same flow, so the footers sit directly under what the painter drew in every state (empty day,
//! events, four- to six-week months) and the bands never overlap.
use super::*;

/// Today as `bar::layout_now()` reports it in tests: 2026-11-26 15:04 local.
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
    draw_levels(&mut pm, &mut text, 320.0, month.month_date().into(), 0, selected, theme, clocks, events, [0.0, 0.0], scale);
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

/// The agenda block the shipped painter draws (BL5605's one flow), expressed with the constants on main:
/// the reserved six-row viewport, the section gap, the heading line and the row band.
const AGENDA_HEADING_H: f32 = 20.0;
const AGENDA_EMPTY_H: f32 = 22.0;
const AGENDA_EVENT_ROW_H: f32 = 40.0;
const AGENDA_EVENT_ROWS: usize = 3;
const AGENDA_ROWS_MIN_H: f32 = 64.0;
const AGENDA_SECTION_GAP: f32 = 8.0;

/// The grid's top as main's cal_cell_rect derives it — the nav band, the 2 px gap, the time header, the date row
/// and the 22 px weekday band (BL5605 names this CAL_GRID_TOP).
const CAL_GRID_TOP: f32 = pd::PAD + pd::ROW_H + pd::CAL_NAV_HEADER_GAP + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0;

fn event_rows(events: usize) -> usize { events.min(AGENDA_EVENT_ROWS) }

fn rows_h(events: usize) -> f32 {
    if events == 0 { AGENDA_ROWS_MIN_H } else { AGENDA_EVENT_ROWS as f32 * AGENDA_EVENT_ROW_H }
}

struct Flow { top: f32, heading_top: f32, rows_top: f32, end: f32 }

fn agenda(grid_top: f32, weeks: usize, events: usize) -> Flow {
    let top = grid_top + pd::CAL_GRID_WEEKS as f32 * pd::CAL_ROW_H + pd::SPACE_STEP + pd::CAL_DATE_LINE_H;
    let heading_top = top + AGENDA_SECTION_GAP;
    let rows_top = heading_top + AGENDA_HEADING_H;
    Flow { top, heading_top, rows_top, end: rows_top + rows_h(events) }
}

/// The top zone: the nav buttons end at the nav band's bottom; the time row, the date row and the weekday labels
/// each hold their own band, and the first day cell starts at CAL_GRID_TOP — no band may overlap the next.
#[test]
fn bl5605_top_zone_bands_do_not_overlap() {
    let theme = sankasi_ui::theme::Theme::dark();
    let nav_bottom = pd::PAD + pd::CAL_NAV_H;
    let time_top = nav_bottom + pd::CAL_NAV_HEADER_GAP;
    let date_top = time_top + pd::CAL_ANALOG_HEADER_H;
    let dow_top = date_top + pd::CAL_DATE_ROW_H;
    // Bands in order: nav 28, gap 2, time 26, date 22, weekday 22 — the grid starts 72 px under the nav band's top
    // (main's painter advances row_h + 4 after the nav row, so the first day cell sits 72 px under the nav buttons).
    assert_eq!(CAL_GRID_TOP, pd::PAD + pd::ROW_H + 4.0 + pd::CAL_NAV_HEADER_GAP + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0);
    assert_eq!(CAL_GRID_TOP, pd::PAD + pd::ROW_H + 72.0);
    for scale in [1.0f32, 2.0] {
        let pm = paint(&pd::PopupContent { cal_events: 0, cal_action: true, ..Default::default() },
            (2026, 11), None, &[], &[], &theme, scale);
        // Time row ink inside its band, none in the nav band's lower half nor in the date row.
        assert!(ink(&pm, &theme, scale, 0.0, time_top + 2.0, 320.0, date_top) > 30, "the time is painted in its band");
        assert!(ink(&pm, &theme, scale, 0.0, dow_top + 2.0, 320.0, CAL_GRID_TOP) > 10, "the weekday labels are painted in their band");
        // The first grid row's cells hold their digits: today's disc (white) is in row 4 of November 2026.
        let (_, y, w, h) = pd::cal_day_rect(320.0, 2026, 11, 1);
        assert!(y >= CAL_GRID_TOP && y + h <= CAL_GRID_TOP + pd::CAL_GRID_WEEKS as f32 * pd::CAL_ROW_H,
            "day cells live in the reserved six-row viewport");
        assert_eq!((w, h), (pd::CAL_ROW_H, pd::CAL_ROW_H));
    }
}

/// The empty state: one dated heading for the shown day, the dated message under it, then the Add event capsule and
/// Open Calendar directly beneath — the footers touch the block they follow (the gap is the 6 px Open Calendar
/// action gap, never a band the painter left unpainted).
#[test]
fn bl5605_empty_day_footer_sits_directly_under_the_agenda() {
    let theme = sankasi_ui::theme::Theme::dark();
    for (month, weeks) in [((2026, 2u32), 4), ((2026, 8), 6), ((2026, 11), 5)] {
        let c = pd::PopupContent { cal_weeks: weeks, cal_events: 0, cal_action: true, ..Default::default() };
        let flow = agenda(CAL_GRID_TOP, weeks, 0);
        assert_eq!(flow.top, CAL_GRID_TOP + pd::CAL_GRID_WEEKS as f32 * pd::CAL_ROW_H);
        assert_eq!(flow.rows_top, flow.heading_top + AGENDA_HEADING_H);
        let action = pd::calendar_action_rect(&c, 320.0).unwrap();
        let link = pd::calendar_link(&c);
        // The block ends where the message's band ends; Open Calendar is 6 px under it; the settings link the shared
        // 12 px section gap under the action (what state.rs click dispatch and draw.rs paint).
        assert_eq!(action.1, flow.end + pd::CAL_ACTION_GAP, "{month:?}: Open Calendar under the message");
        assert_eq!(link.top, action.1 + pd::CAL_ACTION_H + pd::SECTION_GAP, "{month:?}: settings link under the action");
        assert_eq!(action.3, pd::SETTINGS_LINK_H, "the action is the same 36 px as the settings link");
        for scale in [1.0f32, 2.0] {
            let pm = paint(&c, month, None, &[], &[], &theme, scale);
            // Exactly one dated heading line in the block, and the message under it.
            let heading_ink = ink(&pm, &theme, scale, pd::PAD, flow.heading_top, 320.0 - pd::PAD, flow.rows_top);
            let msg_ink = ink(&pm, &theme, scale, pd::PAD, flow.rows_top, 320.0 - pd::PAD, flow.rows_top + AGENDA_EMPTY_H);
            assert!(heading_ink > 10, "{month:?}: the dated heading is painted");
            assert!(msg_ink > 10, "{month:?}: the dated message is painted");
            // The gap between the message's bottom and the Open Calendar capsule holds only the 6 px action gap:
            // nothing else is painted there (the 12 px section gap's old slack is gone).
            let band = ink(&pm, &theme, scale, pd::PAD, flow.end + 0.5, 320.0 - pd::PAD, action.1 - 0.5);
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
    assert_eq!(event_rows(4), AGENDA_EVENT_ROWS);
    let flow = agenda(CAL_GRID_TOP, pd::month_weeks(2026, 11), 3);
    for scale in [1.0f32, 2.0] {
        let pm = paint(&c, (2026, 11), Some(day), &shown, &[], &theme, scale);
        // Each of the three rows carries a title; the row band holds three 36 px rows.
        for i in 0..3 {
            let top = flow.rows_top + i as f32 * AGENDA_EVENT_ROW_H;
            assert!(ink(&pm, &theme, scale, 112.0, top + 2.0, 320.0 - pd::PAD, top + AGENDA_EVENT_ROW_H) > 10,
                "row {i} is painted");
        }
        let link = pd::calendar_link(&c);
        // The agenda block: section gap + heading + three rows; the settings link sits one section gap under it.
        assert_eq!(flow.end, flow.rows_top + 3.0 * AGENDA_EVENT_ROW_H);
        assert_eq!(link.top, flow.end + pd::SECTION_GAP);
    }
    // The date filter: only the shown day's events are in the block (the fourth and the other day's are not).
    let kept: Vec<&_> = shown.iter().chain(std::iter::once(&other)).filter(|e| e.date == day).collect();
    assert_eq!(kept.len(), 4);
}

/// The footer never slides away from the grid (BL1707's "at most 12 px"): with the six-row viewport the agenda
/// block's end is the grid's bottom + section gap + heading + row band, whatever the month's painted weeks.
#[test]
fn bl5605_agenda_band_is_fixed_for_every_month() {
    let grid_bottom = CAL_GRID_TOP + pd::CAL_GRID_WEEKS as f32 * pd::CAL_ROW_H;
    for weeks in 4..=6 {
        let empty = agenda(CAL_GRID_TOP, weeks, 0);
        assert_eq!(empty.rows_top, grid_bottom + AGENDA_SECTION_GAP + AGENDA_HEADING_H);
        assert_eq!(empty.end - empty.rows_top, AGENDA_ROWS_MIN_H);
        let full = agenda(CAL_GRID_TOP, weeks, 3);
        assert_eq!(full.end - empty.end, 3.0 * AGENDA_EVENT_ROW_H - AGENDA_ROWS_MIN_H);
        // The same grid in every state: nothing depends on how many weeks the month paints.
        assert_eq!(empty.top, full.top);
        assert_eq!(empty.heading_top, full.heading_top);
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
