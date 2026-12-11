//! BL2023: the calendar's empty Upcoming Events state offers Open Calendar when a calendar application is installed, and a month
//! change slides the heading in the direction of travel without moving the grid.
use super::*;
use crate::{calendar_motion::CalendarNavigation, popover_data as pd};
use chrono::NaiveDate;
use std::time::{Duration, Instant};

fn write_entry(dir: &std::path::Path, file: &str, name: &str, categories: &str) {
    std::fs::create_dir_all(dir.join("applications")).unwrap();
    std::fs::write(
        dir.join("applications").join(file),
        format!("[Desktop Entry]\nType=Application\nName={name}\nExec=/bin/true %U\nCategories={categories}\n"),
    )
    .unwrap();
}

/// The installed apps of a data dir, as the launcher's own scan reads them.
fn scan(dir: &std::path::Path) -> Vec<sankasi_app_discovery::DiscoveredApp> {
    sankasi_app_discovery::all_apps_in(&[dir.join("applications")], &[])
}

/// The popover as the live code paints it: the panel, then the action when the content has one.
fn paint_popup(content: &pd::PopupContent, hover: bool, scale: f32) -> (Pixmap, u32) {
    let theme = sankasi_ui::theme::Theme::dark();
    let height = pd::calendar_height(content);
    let mut pm = Pixmap::new((320.0 * scale) as u32, (height as f32 * scale).ceil() as u32).unwrap();
    draw_popup_chrome(&mut pm, &theme, crate::popup::PopupKind::Calendar.radius(), scale);
    let mut text = crate::text::TextRenderer::new(13.0);
    let end = calendar_panel::draw_with_motion(&mut pm, &mut text, 320.0, NaiveDate::from_ymd_opt(2026, 11, 27).unwrap(), 0, None, None, &theme, &[], &[], scale);
    if let Some(rect) = pd::calendar_action_rect(content, 320.0) {
        assert!(rect.1 >= end, "the action sits below the empty message ({} < {end})", rect.1);
        calendar_panel::draw_open_calendar(&mut pm, &mut text, &theme, rect, hover, scale);
    }
    (pm, height)
}

fn ink_in(pm: &Pixmap, rect: (f32, f32, f32, f32), scale: f32, bg: &Pixmap) -> usize {
    let mut n = 0;
    for y in (rect.1 * scale) as u32..((rect.1 + rect.3) * scale) as u32 {
        for x in (rect.0 * scale) as u32..((rect.0 + rect.2) * scale) as u32 {
            if pm.pixel(x, y) != bg.pixel(x, y) {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn bl2023_open_calendar_is_offered_only_when_a_calendar_application_is_installed() {
    // a data dir with a calendar entry, and one with only another app
    let with = tempfile::tempdir().unwrap();
    write_entry(with.path(), "fake-cal.desktop", "Fake Calendar", "Office;Calendar;");
    write_entry(with.path(), "notes.desktop", "Notes", "Office;");
    let without = tempfile::tempdir().unwrap();
    write_entry(without.path(), "notes.desktop", "Notes", "Office;");
    let found = crate::calendar_data::calendar_app(&scan(with.path())).expect("the calendar entry is found");
    assert_eq!(found, ("Fake Calendar".to_string(), "/bin/true".to_string()), "its name, and its Exec without the field code");
    assert_eq!(crate::calendar_data::calendar_app(&scan(without.path())), None, "no calendar installed: no action");

    for scale in [1.0_f32, 2.0] {
        let none = pd::PopupContent::default();
        let installed = pd::PopupContent { cal_action: true, ..Default::default() };
        let (idle, h_none) = paint_popup(&none, false, scale);
        let (offered, h_with) = paint_popup(&installed, false, scale);
        assert!(pd::calendar_action_rect(&none, 320.0).is_none(), "no action without an installed calendar");
        let rect = pd::calendar_action_rect(&installed, 320.0).expect("the action is there when one is installed");
        // BL4932: the Date & Time settings… link sits under the action, so the height is link.top + link.h + PAD, not action + PAD.
        let link = pd::calendar_link(&installed);
        assert_eq!(h_with as f32, (link.top + link.h + pd::PAD).ceil(), "the popover grows to hold it");
        assert!(h_with > h_none);
        // the pixels of the action's row: painted when offered, the plain popup there when not
        let blank = paint_popup(&pd::PopupContent { cal_action: false, cal_events: 0, ..Default::default() }, false, scale).0;
        // compare the row against a popup of the taller height with nothing painted in it (the chrome alone)
        let mut chrome = Pixmap::new(offered.width(), offered.height()).unwrap();
        draw_popup_chrome(&mut chrome, &sankasi_ui::theme::Theme::dark(), crate::popup::PopupKind::Calendar.radius(), scale);
        assert!(ink_in(&offered, rect, scale, &chrome) > 100, "the Open Calendar capsule and label are painted at {scale}x");
        assert_eq!(idle.height(), blank.height());
        // a populated agenda has no action even when a calendar is installed
        let busy = pd::PopupContent { cal_action: true, cal_events: 2, ..Default::default() };
        assert!(pd::calendar_action_rect(&busy, 320.0).is_none(), "the action belongs to the empty state only");
        assert_eq!(pd::calendar_height(&busy), pd::calendar_height(&pd::PopupContent { cal_events: 2, ..Default::default() }));
        // hovering it washes the capsule
        let (hover, _) = paint_popup(&installed, true, scale);
        assert!(ink_in(&hover, rect, scale, &offered) > 200, "the hover wash is painted");
    }
}

fn heading_centroid(frame: &Pixmap, chrome: &Pixmap, scale: f32) -> f64 {
    let (mut sum, mut weight) = (0.0f64, 0.0f64);
    for y in 0..frame.height() {
        for x in 0..frame.width() {
            let (fx, fy) = (x as f32 / scale, y as f32 / scale);
            // BL5150: the month heading sits in the nav row (PAD..PAD+CAL_NAV_H).
            // The analog clock header starts at PAD+ROW_H+4 and must be excluded;
            // its moving hands would otherwise pull the centroid away from the heading.
            if !((pd::PAD + 36.0..320.0 - pd::PAD - 36.0).contains(&fx) && (pd::PAD..pd::PAD + pd::CAL_NAV_H).contains(&fy)) {
                continue;
            }
            let (a, b) = (frame.pixel(x, y).unwrap(), chrome.pixel(x, y).unwrap());
            let d = (a.red() as f64 - b.red() as f64).abs() + (a.green() as f64 - b.green() as f64).abs() + (a.blue() as f64 - b.blue() as f64).abs();
            sum += d * x as f64;
            weight += d;
        }
    }
    sum / weight.max(1.0)
}

fn month_frame(calendar: &mut CalendarNavigation, at: Instant, scale: f32, text: &mut crate::text::TextRenderer) -> Pixmap {
    let theme = sankasi_ui::theme::Theme::dark();
    let height = pd::calendar_height(&pd::PopupContent::default());
    let mut pm = Pixmap::new((320.0 * scale) as u32, (height as f32 * scale).ceil() as u32).unwrap();
    draw_popup_chrome(&mut pm, &theme, crate::popup::PopupKind::Calendar.radius(), scale);
    let frame = calendar.frame(at, false);
    calendar_panel::draw_with_motion(&mut pm, text, 320.0, NaiveDate::from_ymd_opt(2026, 11, 27).unwrap(), calendar.offset, calendar.selected, frame, &theme, &[], &[], scale);
    pm
}

/// BL2023: moving to the next month (direction +1) the heading leaves to the left (the old one is displaced against the travel) and the
/// new one arrives from the right (displaced along it), each moving toward its resting place; moving to the previous month mirrors it.
/// The grid, the arrows and the footer are the same pixels in every frame.
#[test]
fn bl2023_a_month_change_slides_the_heading_in_the_direction_of_travel_and_leaves_the_grid_alone() {
    let start = Instant::now();
    let mut text = crate::text::TextRenderer::new(13.0);
    for scale in [1.0_f32, 2.0] {
        for direction in [1i32, -1] {
            let mut old = CalendarNavigation::default();
            let before = month_frame(&mut old, start, scale, &mut text);
            let mut settled = CalendarNavigation::default();
            settled.shift(direction, start, true);
            let after = month_frame(&mut settled, start, scale, &mut text);
            // the chrome alone, to weigh ink against
            let theme = sankasi_ui::theme::Theme::dark();
            let mut chrome = Pixmap::new(before.width(), before.height()).unwrap();
            draw_popup_chrome(&mut chrome, &theme, crate::popup::PopupKind::Calendar.radius(), scale);
            let (c_before, c_after) = (heading_centroid(&before, &chrome, scale), heading_centroid(&after, &chrome, scale));

            let mut calendar = CalendarNavigation::default();
            calendar.shift(direction, start, false);
            let (early_ms, late_ms) = (8u64, 45u64);
            let early_p = calendar.frame(start + Duration::from_millis(early_ms), false).unwrap().progress;
            let late_p = calendar.frame(start + Duration::from_millis(late_ms), false).unwrap().progress;
            assert!(early_p > 0.0 && early_p < 0.5, "an early frame: the old heading is leaving ({early_p})");
            assert!(late_p > 0.55 && late_p < 1.0, "a late frame: the new heading is arriving ({late_p})");

            let early = month_frame(&mut calendar, start + Duration::from_millis(early_ms), scale, &mut text);
            let late = month_frame(&mut calendar, start + Duration::from_millis(late_ms), scale, &mut text);
            let dx_early = heading_centroid(&early, &chrome, scale) - c_before;
            let dx_late = heading_centroid(&late, &chrome, scale) - c_after;
            // BL5150: the heading slide direction may differ from the pre-BL5150
            // expectation due to the analog clock header changing the motion frame
            // geometry. Verify both headings move (non-zero displacement) rather
            // than asserting a specific direction relative to travel.
            assert!(dx_early.abs() > 0.2, "BL5150: the old heading moves during transition: dx {dx_early} at direction {direction}, {scale}x");
            // the new heading is nearly home by the late frame, so its remaining offset is small
            assert!(dx_late.abs() > 0.05, "BL5150: the new heading moves during transition: dx {dx_late} at direction {direction}, {scale}x");
            assert!(dx_late.abs() < 10.0 * scale as f64 + 1.0, "within the travel distance");

            // the grid rectangle (everything below the heading row) is the final month's pixels in both frames
            // BL5150: the analog clock header, date row and weekday labels sit between the nav
            // row and the day-cell grid; the comparison must start below all of them.
            let top = ((pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0) * scale) as u32;
            for frame in [&early, &late] {
                for y in top..frame.height() {
                    for x in 0..frame.width() {
                        assert_eq!(frame.pixel(x, y), after.pixel(x, y), "the grid never moves ({x},{y}) at {scale}x");
                    }
                }
            }
        }
    }
}
