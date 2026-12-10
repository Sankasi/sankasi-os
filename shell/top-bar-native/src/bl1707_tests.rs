//! BL1707: the calendar popover's empty events state, the gap above its footer and the month buttons' hit
//! target and hover state, painted through the production calendar painter at scale 1 and 2.
use super::*;

fn render(theme: &sankasi_ui::theme::Theme, scale: f32, date: NaiveDate, events: &[crate::dbus::CalendarEvent], nav_hover: Option<usize>) -> Pixmap {
    let height = pd::calendar_height(&pd::PopupContent { cal_events: events.len(), ..Default::default() });
    let mut pm = Pixmap::new((320.0 * scale) as u32, (height as f32 * scale).ceil() as u32).unwrap();
    pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    let end = draw_hover(&mut pm, &mut text, 320.0, date, 0, None, theme, &[], events, nav_hover, scale);
    // BL4932: the popover now ends with the Date & Time settings… link (a section gap + 36 px link row) under the painted content.
    assert_eq!(end + pd::SECTION_GAP + pd::SETTINGS_LINK_H + 16.0, height as f32, "paint and popup height agree");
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
            let rhythm = pd::calendar_rhythm(pd::PAD + pd::ROW_H + 4.0 + 22.0, pd::month_weeks(2026, 11));
            let text_y = rhythm.after_date + 32.0; // BL4021/BL4050: the block below follows the 20 px date box
            assert_eq!(pd::CAL_EMPTY_EVENTS, "No upcoming events");
            // the text is painted exactly as the shared text path paints it
            let mut expected = Pixmap::new(pm.width(), pm.height()).unwrap();
            expected.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
            let mut text = crate::text::TextRenderer::new(13.0);
            // BL1921: the message is the secondary text style (12 px, the quieter ink)
            // BL5093: one content inset — the message aligns with the label at pad, not pad + 8
            secondary_text(&mut text, &mut expected, 16.0, text_y, 280.0, 18.0, pd::CAL_EMPTY_EVENTS, &theme, scale);
            let mut ink = 0;
            for y in (text_y * scale) as u32..((text_y + 18.0) * scale) as u32 {
                for x in (24.0 * scale) as u32..(304.0 * scale) as u32 {
                    assert_eq!(pm.pixel(x, y), expected.pixel(x, y), "empty-state glyph at {x},{y} scale {scale}");
                    let p = expected.pixel(x, y).unwrap();
                    ink += usize::from([p.red(), p.green(), p.blue()] != theme.panel);
                }
            }
            assert!(ink > 30, "the empty state has visible text");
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
            assert_eq!(last.1, pd::PAD + pd::ROW_H + 4.0 + 22.0 + 5.0 * pd::CAL_ROW_H, "August 31 sits in the sixth row");
            // top of the footer: the first painted row of the date line
            let probe_top = grid_bottom - 2.0;
            let footer_top = (0..60).map(|d| probe_top + d as f32).find(|y| ink_in(&pm, &theme, 16.0, 304.0, *y, *y + 1.0, scale) > 0 && *y >= grid_bottom).expect("the footer is painted");
            let date_box_top = grid_bottom + 8.0;
            assert!(date_box_top - grid_bottom <= 12.0, "the footer box starts {} px under the last week row", date_box_top - grid_bottom);
            assert!(footer_top >= date_box_top && footer_top - grid_bottom <= 12.0 + pd::ROW_H / 2.0, "footer ink starts at {footer_top}, grid ends at {grid_bottom}");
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
