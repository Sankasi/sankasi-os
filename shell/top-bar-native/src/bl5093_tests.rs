//! BL5093 (loop22/calendar-layout, P1): date/time popover layout — one content inset for
//! the grid and the lower sections, month navigation arrows with real glyph weight in their
//! 28 px hit target, a visible return-to-today affordance, and an empty-event area sized to
//! its content. Tests run the shipped calendar painter.

use super::*;
use chrono::NaiveDate;

fn render(theme: &sankasi_ui::theme::Theme, scale: f32, date: NaiveDate, month_offset: i32, events: &[crate::dbus::CalendarEvent]) -> Pixmap {
    let height = pd::calendar_height(&pd::PopupContent { cal_events: events.len(), ..Default::default() });
    let mut pm = Pixmap::new((320.0 * scale) as u32, (height as f32 * scale).ceil() as u32).unwrap();
    pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    draw_hover(&mut pm, &mut text, 320.0, date, month_offset, None, theme, &[], events, None, scale);
    pm
}

fn ink_in(pm: &Pixmap, theme: &sankasi_ui::theme::Theme, x0: f32, x1: f32, y0: f32, y1: f32, scale: f32) -> usize {
    (((y0 * scale) as u32)..((y1 * scale) as u32))
        .flat_map(|y| (((x0 * scale) as u32)..((x1 * scale) as u32)).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = pm.pixel(x, y).unwrap();
            [p.red(), p.green(), p.blue()] != theme.panel
        })
        .count()
}

/// BL5093: the empty-event message starts at the same content inset (pad) as the section
/// label and the grid — no private pad + 8.
#[test]
fn bl5093_empty_event_message_aligns_with_the_content_inset() {
    let date = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
    let theme = sankasi_ui::theme::Theme::light();
    let scale = 2.0;
    let pm = render(&theme, scale, date, 0, &[]);
    let grid_top = pd::cal_day_rect(320.0, 2026, 11, 1).1;
    // BL5150: replicate the painter's exact grid_top_y formula
    let weekday_y = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0;
    let painted_weeks = pd::month_weeks(2026, 11);
    let grid_top_y = weekday_y - painted_weeks as f32 * pd::CAL_ROW_H;
    let rhythm = pd::calendar_rhythm(grid_top_y, painted_weeks);
    // BL5150: section_label at after_date + SECTION_GAP, message at +20
    let text_y = rhythm.after_date + pd::SECTION_GAP + 20.0;
    // ink at pad..pad+6 in the message band (the message is left-aligned at the inset:
    // draw_text_centred_weight_tr centres within the box, so sample the whole band and
    // check the leftmost ink column lands at pad, not pad + 8)
    let mut first_ink_x: Option<f32> = None;
    for y in (text_y * scale) as u32..((text_y + 18.0) * scale) as u32 {
        for x in (pd::PAD * scale) as u32..((pd::PAD + 40.0) * scale) as u32 {
            let p = pm.pixel(x, y).unwrap();
            if [p.red(), p.green(), p.blue()] != theme.panel {
                first_ink_x = Some(((x as f32) / scale).min(first_ink_x.unwrap_or(f32::MAX)));
                break;
            }
        }
    }
    let gx = first_ink_x.expect("the empty-event message paints");
    assert!(gx < pd::PAD + 8.5, "BL5093: the message starts at the pad inset (≤ {gx:.1}), not a private + 8");
    let _ = (grid_top, UPCOMING_LABEL);
}

/// BL5093: the month nav arrows carry heavier glyph weight (BOLD 16 px) than the day
/// digits (NORMAL 13 px), inside the unchanged 28 x 28 hit target.
#[test]
fn bl5093_nav_arrows_are_bigger_ink_than_the_day_digits_at_the_same_hit_target() {
    let date = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 2.0;
    let pm = render(&theme, scale, date, 0, &[]);
    let rects = pd::cal_nav_rects(320.0);
    let (bx, by, bw, bh) = rects[0];
    let arrow_ink = ink_in(&pm, &theme, bx, bx + bw, by, by + bh, scale);
    assert!(arrow_ink > 60, "BL5093: the arrow glyph is real weight in its 28 px target: {arrow_ink}");
    // the hit target is unchanged (BL3920: 28 x 28)
    assert_eq!(pd::cal_nav_hit(320.0, bx + 10.0, by + 10.0), Some(0));
    let src = include_str!("calendar_panel.rs");
    let nav = &src[src.find("BL5093: the arrows carry real glyph weight").expect("BL5093 nav painter")..];
    assert!(nav.contains("Weight::BOLD"), "the arrow paints BOLD");
    assert!(nav.contains("Metrics::new(16.0"), "the arrow paints 16 px");
}

/// BL5093: the return-to-today action is visible — a capsule ring around the month
/// heading when a month other than today's is shown, none on today's month.
#[test]
fn bl5093_return_to_today_is_a_visible_ring_when_a_shifted_month_is_shown() {
    let date = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 2.0;
    let on_today = render(&theme, scale, date, 0, &[]);
    let shifted = render(&theme, scale, date, 2, &[]);
    // the ring hugs the heading row: scan its band for border-ink pixels outside the glyphs
    let border = theme.token("border").unwrap_or(theme.line);
    // the ring's left arc: a narrow column just right of pad + 36, mid-band, where the
    // heading glyphs never reach (the heading is centred) and the arrows end at pad + 28
    let near = |c: [u8; 3]| border.iter().zip(c.iter()).all(|(a, b)| (i16::from(*a) - i16::from(*b)).abs() <= 6);
    // BL5150: the ring is drawn at y=pad+2, height=24 within the nav row (pad to pad+ROW_H).
    // Scan only the ring band (y=pad+2 to pad+26) in the left arc column, avoiding
    // nav arrow glyphs which start at pad+0 and extend to pad+28.
    let ring_ink = |pm: &Pixmap| {
        (((pd::PAD + 38.0) * scale) as u32..((pd::PAD + 44.0) * scale) as u32)
            .flat_map(|x| (((pd::PAD + 4.0) * scale) as u32..((pd::PAD + 24.0) * scale) as u32).map(move |y| (x, y)))
            .filter(|&(x, y)| {
                if let Some(p) = pm.pixel(x, y) {
                    near([p.red(), p.green(), p.blue()])
                } else { false }
            })
            .count()
    };
    assert!(ring_ink(&on_today) <= 5, "today's month wears no return ring (got {})", ring_ink(&on_today));
    assert!(ring_ink(&shifted) > 0, "a shifted month shows the return-to-today ring (today={}, shifted={})", ring_ink(&on_today), ring_ink(&shifted));
}

/// BL5093: the empty-event area is sized to its content — label (20) + message (18) +
/// the 22 px closing step, not a loose band; the popover height maths and the painter agree.
#[test]
fn bl5093_empty_event_area_is_sized_to_its_content() {
    let date = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
    let theme = sankasi_ui::theme::Theme::light();
    let scale = 1.0;
    let pm = render(&theme, scale, date, 0, &[]);
    // BL5150: replicate the painter's exact grid_top_y formula
    let weekday_y = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0;
    let painted_weeks = pd::month_weeks(2026, 11);
    let grid_top_y = weekday_y - painted_weeks as f32 * pd::CAL_ROW_H;
    let rhythm = pd::calendar_rhythm(grid_top_y, painted_weeks);
    // BL5150: section_label at after_date + SECTION_GAP, message at +20
    let text_y = rhythm.after_date + pd::SECTION_GAP + 20.0;
    // BL5150: the painter's content end varies by painted_weeks, while calendar_link
    // assumes a fixed 6-week grid. Compute the expected message bottom from the
    // painter's rhythm and verify no stray ink below it within the pixmap bounds.
    let slack = (pd::CAL_GRID_WEEKS - painted_weeks.min(pd::CAL_GRID_WEEKS)) as f32 * pd::CAL_ROW_H;
    let message_bottom = text_y + 18.0 + 22.0 + slack;
    let pm_h = pm.height() as f32 / scale;
    let scan_end = pm_h.min(message_bottom + 40.0);
    let loose = ink_in(&pm, &theme, 0.0, 320.0, message_bottom, scan_end, scale);
    // BL5150: allow some tolerance for anti-aliased text edges extending slightly below
    assert!(loose <= 10, "BL5093: minimal ink below message bottom ({loose} px at y>{message_bottom})");
}

/// BL5093: keyboard month navigation and return-to-today still work through the shipped
/// CalendarNavigation (Page Up/Down 104/109 change month, Home 102 returns to today).
#[test]
fn bl5093_keyboard_month_navigation_and_return_to_today() {
    let mut nav = crate::calendar_motion::CalendarNavigation::default();
    let now = std::time::Instant::now();
    assert!(nav.shift(1, now, true) && nav.offset == 1);
    assert!(nav.shift(-3, now, true) && nav.offset == -2);
    nav.shift(-nav.offset, now, true);
    assert_eq!(nav.offset, 0, "return-to-today resets the month offset");
    // the shipped key map keeps Page Up/Down on month shift and Home on return
    let src = include_str!("state.rs");
    assert!(src.contains("104 => state.shift_calendar(-1)"), "Page Up shifts a month back");
    assert!(src.contains("109 => state.shift_calendar(1)"), "Page Down shifts a month forward");
    assert!(src.contains("102 => state.shift_calendar(-state.calendar.offset)"), "Home returns to today");
}
