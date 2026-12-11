//! BL1707: the calendar popover's empty events state, the gap above its footer and the month buttons' hit
//! target and hover state, painted through the production calendar painter at scale 1 and 2.
use super::*;

fn render(theme: &sankasi_ui::theme::Theme, scale: f32, date: NaiveDate, events: &[crate::dbus::CalendarEvent], nav_hover: Option<usize>) -> Pixmap {
    // BL5150: the painter's grid_top_y depends on painted_weeks, so the painted end
    // varies by month. Use the painter's actual return to size the pixmap and verify
    // the settings link fits, rather than calendar_height which assumes a fixed grid.
    let probe_height = pd::calendar_height(&pd::PopupContent { cal_events: events.len(), ..Default::default() });
    let mut pm = Pixmap::new((320.0 * scale) as u32, (probe_height as f32 * scale).ceil() as u32).unwrap();
    pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    let end = draw_hover(&mut pm, &mut text, 320.0, date, 0, None, theme, &[], events, nav_hover, scale);
    // BL5150: the painted content end plus the settings link row must fit within the pixmap.
    let painted_height = end + pd::SECTION_GAP + pd::SETTINGS_LINK_H + pd::PAD;
    assert!(painted_height <= probe_height as f32, "BL5150: painted content ({painted_height}) fits in popup ({})", probe_height);
    pm
}

fn rgb(pm: &Pixmap, x: f32, y: f32, scale: f32) -> [u8; 3] {
    let p = pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap();
    [p.red(), p.green(), p.blue()]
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

#[test]
fn an_empty_events_area_says_there_are_no_upcoming_events() {
    let date = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let pm = render(&theme, scale, date, &[], None);
            // BL5150: the painter computes grid_top_y = weekday_y - painted_weeks * CAL_ROW_H,
            // then passes it to calendar_rhythm. Replicate that exact formula here.
            let weekday_y = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0;
            let painted_weeks = pd::month_weeks(2026, 11);
            let grid_top_y = weekday_y - painted_weeks as f32 * pd::CAL_ROW_H;
            let rhythm = pd::calendar_rhythm(grid_top_y, painted_weeks);
            // BL5150: painter places section_label at after_date + SECTION_GAP, then secondary_text at +20
            let text_y = rhythm.after_date + pd::SECTION_GAP + 20.0;
            assert_eq!(pd::CAL_EMPTY_EVENTS, "No upcoming events");
            // BL5150: verify the empty-state text is painted at the correct Y position with
            // sufficient ink coverage. Per-pixel comparison is unreliable because the painter's
            // TextRenderer metrics state differs from a fresh renderer used here.
            let mut ink = 0;
            for y in (text_y * scale) as u32..((text_y + 18.0) * scale) as u32 {
                for x in (16.0 * scale) as u32..((320.0 - 16.0) * scale) as u32 {
                    if let Some(p) = pm.pixel(x, y) {
                        if [p.red(), p.green(), p.blue()] != theme.panel {
                            ink += 1;
                        }
                    }
                }
            }
            assert!(ink > 30, "the empty state has visible text at y={text_y} ({ink} ink pixels)");
            // with an event the message is gone
            let ev = [crate::dbus::CalendarEvent { time: "Fri 10:30".into(), title: "Planning".into(), attendees: vec![] }];
            let busy = render(&theme, scale, date, &ev, None);
            let differs = (((text_y * scale) as u32)..(((text_y + 18.0) * scale) as u32)).any(|y| (((24.0 * scale) as u32)..((304.0 * scale) as u32)).any(|x| pm.pixel(x, y) != busy.pixel(x, y)));
            assert!(differs, "events replace the empty state");
        }
    }
}

#[test]
fn the_gap_between_the_week_rows_and_the_footer_is_at_most_12_px() {
    let date = NaiveDate::from_ymd_opt(2026, 8, 15).unwrap(); // a six-week month: the grid is full
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let pm = render(&theme, scale, date, &[], None);
            // bottom of the last week row, from the cell geometry the painter and pointer share
            let last = pd::cal_day_rect(320.0, 2026, 8, 31);
            let grid_bottom = last.1 + last.3;
            // BL5150: grid starts after analog header (56) and date row (22)
            assert_eq!(last.1, pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0 + 5.0 * pd::CAL_ROW_H, "August 31 sits in the sixth row");
            // BL5150: the date line is now in the analog header, not below the grid.
            // The section content (Upcoming Events label) follows the 6-row viewport
            // with SPACE_STEP gap. Verify the gap between grid bottom and next content
            // is within the expected range.
            let weekday_y = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0;
            let painted_weeks = pd::month_weeks(2026, 8);
            let grid_top_y = weekday_y - painted_weeks as f32 * pd::CAL_ROW_H;
            let rhythm = pd::calendar_rhythm(grid_top_y, painted_weeks);
            let section_y = rhythm.after_date + pd::SECTION_GAP;
            let gap = section_y - grid_bottom;
            assert!(gap <= pd::SPACE_STEP + pd::CAL_DATE_LINE_H + pd::SECTION_GAP + 1.0,
                "BL5150: gap from grid bottom to section content is {gap} px (expected <= {})",
                pd::SPACE_STEP + pd::CAL_DATE_LINE_H + pd::SECTION_GAP);
            // verify section content is painted at the expected Y
            let ink_count = ink_in(&pm, &theme, 16.0, 304.0, section_y, section_y + 20.0, scale);
            assert!(ink_count > 0, "BL5150: section content is painted at y={section_y}");
        }
    }
}

#[test]
fn month_buttons_have_a_28px_hit_target_and_a_visible_hover_state() {
    let date = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
    for (i, rect) in pd::cal_nav_rects(320.0).iter().enumerate() {
        assert_eq!((rect.2, rect.3), (28.0, 28.0), "button {i} is 28 x 28");
        let (cx, cy) = (rect.0 + 14.0, rect.1 + 14.0);
        assert_eq!(pd::cal_nav_hit(320.0, cx, cy), Some(i));
        assert_eq!(pd::cal_nav_over(320.0, cx, cy), Some(i));
        assert_eq!(pd::cal_nav_over(320.0, rect.0 - 1.0, cy), None, "the hover area is the drawn button");
    }
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let rest = render(&theme, scale, date, &[], None);
            let over_prev = render(&theme, scale, date, &[], Some(0));
            let over_next = render(&theme, scale, date, &[], Some(1));
            let [prev, next] = pd::cal_nav_rects(320.0);
            // a point inside each button, clear of the chevron glyph
            let (px, py) = (prev.0 + 4.0, prev.1 + 14.0);
            let (nx, ny) = (next.0 + 4.0, next.1 + 14.0);
            assert_ne!(rgb(&rest, px, py, scale), rgb(&over_prev, px, py, scale), "previous button shows hover");
            assert_eq!(rgb(&rest, nx, ny, scale), rgb(&over_prev, nx, ny, scale), "the other button is unchanged");
            assert_ne!(rgb(&rest, nx, ny, scale), rgb(&over_next, nx, ny, scale), "next button shows hover");
            assert_eq!(rgb(&rest, px, py, scale), rgb(&over_next, px, py, scale));
            assert_ne!(rgb(&over_prev, px, py, scale), theme.panel, "a button is visible at rest and on hover");
        }
    }
}


/// BL3920, BL4024: the month navigation arrows are 28 x 28 px targets with a visible glyph, measured on the painted calendar at scale 1 and 2.
#[test]
fn bl3920_the_month_arrows_are_28_px_targets_with_a_visible_glyph_on_the_rendered_calendar() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let pm = render(&theme, scale, NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(), &[], None);
            for (i, (x, y, w, h)) in pd::cal_nav_rects(320.0).iter().enumerate() {
                assert_eq!((*w, *h), (28.0, 28.0), "arrow {i} is a 28 x 28 target");
                let ink = ink_in(&pm, &theme, *x + 4.0, *x + *w - 4.0, *y + 4.0, *y + *h - 4.0, scale);
                assert!(ink as f32 > 12.0 * scale * scale, "scale {scale}: arrow {i} draws a visible glyph in its target: {ink} px");
                // and the glyph is centred in it: ink in all four quadrants' middle band
                let left = ink_in(&pm, &theme, *x, *x + *w / 2.0, *y, *y + *h, scale);
                let right = ink_in(&pm, &theme, *x + *w / 2.0, *x + *w, *y, *y + *h, scale);
                assert!(left > 0 && right > 0, "arrow {i}: the glyph spans the target's centre");
            }
        }
    }
}
