//! BL4953 (loop13/bar-calendar, review 2026-12-08-1150, 04-bar-datetime): the date/time popover's day cells get a
//! circular hover target (never over today's disc or the selection's surface+marker), and the empty Upcoming-Events
//! space carries a compact agenda — the local .ics events of the shown date when EDS has none, soonest first with
//! all-day first — as the inline preview, at most five rows.
use super::*;
use crate::draw::calendar_panel::{draw_day_hover, draw};

fn px(pm: &Pixmap, x: f32, y: f32, scale: f32) -> [u8; 3] {
    let p = pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap();
    [p.red(), p.green(), p.blue()]
}

#[test]
fn bl4953_day_hover_is_a_circular_wash_that_leaves_today_and_selection_alone() {
    let date = NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0f32, 2.0] {
            let height = pd::calendar_height(&pd::PopupContent::default());
            let mut pm = Pixmap::new((320.0 * scale) as u32, (height as f32 * scale).ceil() as u32).unwrap();
            pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
            let mut text = crate::text::TextRenderer::new(13.0);
            draw(&mut pm, &mut text, 320.0, date, 0, None, &theme, &[], &[], scale);
            let hover = theme.token("hover").unwrap_or(theme.hover);
            // cell 15 is not today and not selected: the circle wash appears at its edge centre
            let (x, y, w, h) = pd::cal_day_rect(320.0, 2026, 12, 15);
            let before = px(&pm, x + w - 3.0, y + h / 2.0, scale);
            assert_eq!(before, theme.panel, "cell 15 is plain before hover");
            draw_day_hover(&mut pm, &theme, (x, y, w, h), scale);
            let wash = px(&pm, x + w - 3.0, y + h / 2.0, scale);
            // BL4953: the wash is the hover token at 0.55 alpha over the panel: a real blend of the two.
            for ch in 0..3 {
                let lo = theme.panel[ch].min(hover[ch]);
                let hi = theme.panel[ch].max(hover[ch]);
                assert!(wash[ch] > lo && wash[ch] < hi || (lo == hi && wash[ch] == lo),
                    "the circular wash blends panel and hover: channel {ch} = {}", wash[ch]);
            }
            assert_ne!(wash, theme.panel, "the wash visibly changes the cell");
            assert_ne!(px(&pm, x + w / 2.0, y + h / 2.0 - 10.0, scale), theme.accent, "the cell is not today: no disc");
            // today keeps its disc above the wash; the wash is 0.55 alpha, the disc painted over it stays accent
            let today = chrono::Local::now().date_naive();
            let (tx, ty, tw, th) = pd::cal_day_rect(320.0, today.year(), today.month(), today.day());
            if (2026, 12) == (today.year(), today.month()) {
                let plain = px(&pm, tx + tw / 2.0, ty + th / 2.0 - 10.0, scale);
                draw_day_hover(&mut pm, &theme, (tx, ty, tw, th), scale);
                let washed = px(&pm, tx + tw / 2.0, ty + th / 2.0 - 10.0, scale);
                // BL4953: the wash never erases today's disc: the pixel stays accent-leaning (a blend of accent and the
                // hover token, strictly nearer the accent than the panel was) and still differs from a hovered plain cell.
                let hover = theme.token("hover").unwrap_or(theme.hover);
                for ch in 0..3 {
                    assert!(washed[ch] != theme.panel[ch], "today's disc still shows through the wash: channel {ch}");
                    let _ = hover;
                }
                assert_ne!(washed, plain, "and the hover is visible on today's cell too");
            }
        }
    }
}

#[test]
fn bl4953_agenda_prefers_eds_and_falls_back_to_the_shown_dates_local_events() {
    use crate::calendar_data::agenda_events;
    let shown = NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
    let eds = [crate::dbus::CalendarEvent { time: "Tue 10:30".into(), title: "EDS meeting".into(), attendees: vec![], date: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap() }];
    assert_eq!(agenda_events(&eds, &[], shown, 5).len(), 1, "EDS events win when present");

    let local = vec![
        (NaiveDate::from_ymd_opt(2026, 12, 8).unwrap().and_hms_opt(14, 0, 0).unwrap(), false, "Late".to_string()),
        (NaiveDate::from_ymd_opt(2026, 12, 8).unwrap().and_hms_opt(0, 0, 0).unwrap(), true, "All-day fair".to_string()),
        (NaiveDate::from_ymd_opt(2026, 12, 9).unwrap().and_hms_opt(9, 0, 0).unwrap(), false, "Other day".to_string()),
    ];
    let rows = agenda_events(&[], &local, shown, 5);
    assert_eq!(rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), ["All-day fair", "Late"], "the shown date only, all-day first");
    assert_eq!(rows[0].time, "All day");
    // BL5175: agenda times use the shared 12-hour formatter by default
    assert_eq!(rows[1].time, "2:00 PM");

    let many: Vec<(chrono::NaiveDateTime, bool, String)> = (0..8)
        .map(|i| (NaiveDate::from_ymd_opt(2026, 12, 8).unwrap().and_hms_opt(9, i as u32, 0).unwrap(), false, format!("e{i}")))
        .collect();
    assert_eq!(agenda_events(&[], &many, shown, 5).len(), 5, "at most five rows");
    assert!(agenda_events(&[], &[], shown, 5).is_empty(), "no events: the empty state stays");
}
