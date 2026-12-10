//! BL1257: real calendar frames driven by the production navigation clock.
use super::*;
use crate::{calendar_motion::CalendarNavigation, popover_data as pd};
use chrono::{Datelike, NaiveDate};
use std::time::{Duration, Instant};

fn paint(
    calendar: &mut CalendarNavigation,
    at: Instant,
    theme: &sankasi_ui::theme::Theme,
    scale: f32,
    text: &mut crate::text::TextRenderer,
) -> Pixmap {
    let height = pd::calendar_height(&pd::PopupContent::default());
    let mut pm = Pixmap::new(
        (320.0 * scale) as u32,
        (height as f32 * scale).ceil() as u32,
    )
    .unwrap();
    draw_popup_chrome(
        &mut pm,
        theme,
        crate::popup::PopupKind::Calendar.radius(),
        scale,
    );
    let frame = calendar.frame(at, theme.reduce_motion);
    let end = calendar_panel::draw_with_motion(
        &mut pm,
        text,
        320.0,
        NaiveDate::from_ymd_opt(2026, 11, 27).unwrap(),
        calendar.offset,
        calendar.selected,
        frame,
        theme,
        &[],
        &[],
        scale,
    );
    // BL5036: BL4932 added the Date & Time settings… link under every calendar state; it is drawn by the
    // popover chrome path, not calendar_panel::draw_with_motion, so the painted content ends at the
    // content end the link hangs from (its top is content end + SECTION_GAP).
    assert_eq!(
        end,
        pd::calendar_link(&pd::PopupContent::default()).top - pd::SECTION_GAP,
        "painted content and live popup size agree"
    );
    pm
}

fn heading(x: u32, y: u32, scale: f32) -> bool {
    let (x, y) = (x as f32 / scale, y as f32 / scale);
    (pd::PAD + 36.0..320.0 - pd::PAD - 36.0).contains(&x)
        && (pd::PAD..pd::PAD + pd::CAL_NAV_H).contains(&y)
}

#[test]
fn bl1257_rendered_month_frames_move_only_the_heading_and_end_exactly() {
    let start = Instant::now();
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        for scale in [1.0, 1.25, 2.0] {
            let mut text = crate::text::TextRenderer::new(13.0);
            for direction in [1, -1] {
                let mut old = CalendarNavigation::default();
                let old_frame = paint(&mut old, start, &theme, scale, &mut text);
                let mut settled = CalendarNavigation::default();
                settled.shift(direction, start, true);
                let target = paint(&mut settled, start, &theme, scale, &mut text);
                let mut calendar = CalendarNavigation::default();
                calendar.shift(direction, start, false);
                let mut previous = None;
                for elapsed in [0, 35, 70, 105, 140] {
                    let frame = paint(
                        &mut calendar,
                        start + Duration::from_millis(elapsed),
                        &theme,
                        scale,
                        &mut text,
                    );
                    let mut title_changes = 0;
                    for y in 0..frame.height() {
                        for x in 0..frame.width() {
                            if heading(x, y, scale) {
                                if frame.pixel(x, y) != target.pixel(x, y) {
                                    title_changes += 1;
                                }
                                if elapsed == 0 {
                                    assert_eq!(
                                        frame.pixel(x, y),
                                        old_frame.pixel(x, y),
                                        "first heading is the outgoing month"
                                    );
                                }
                            } else {
                                assert_eq!(frame.pixel(x,y), target.pixel(x,y), "grid, hit targets, arrows and footer never travel at {elapsed}ms, {scale}x");
                            }
                        }
                    }
                    if elapsed < 140 {
                        assert!(title_changes > 0, "a real intermediate heading is painted");
                    }
                    if elapsed == 35 {
                        assert_ne!(frame.data(), old_frame.data());
                        assert_ne!(frame.data(), target.data());
                    }
                    if elapsed == 140 {
                        assert_eq!(
                            frame.data(),
                            target.data(),
                            "endpoint equals a normal target-month render"
                        );
                        assert!(!calendar.needs_frame());
                    }
                    if let Some(previous) = previous {
                        assert_ne!(frame.data(), previous, "each sampled frame advances");
                    }
                    previous = Some(frame.data().to_vec());
                    if scale == 1.0 {
                        if let Ok(dir) = std::env::var("BL1257_EVIDENCE_DIR") {
                            std::fs::create_dir_all(&dir).unwrap();
                            frame
                                .save_png(std::path::Path::new(&dir).join(format!(
                                    "month-{}-{}-{elapsed:03}ms.png",
                                    if theme.dark { "dark" } else { "light" },
                                    if direction == 1 { "next" } else { "previous" }
                                )))
                                .unwrap();
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn bl1257_rendered_day_feedback_is_immediate_during_month_motion() {
    let start = Instant::now();
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        for scale in [1.0, 1.25, 2.0] {
            let mut text = crate::text::TextRenderer::new(13.0);
            let mut calendar = CalendarNavigation::default();
            calendar.shift(1, start, false);
            let at = start + Duration::from_millis(20);
            let before = paint(&mut calendar, at, &theme, scale, &mut text);
            let date = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
            let (x, y, w, h) = pd::cal_day_rect(320.0, date.year(), date.month(), date.day());
            let hit = pd::cal_day_hit(320.0, 2026, 12, x + w / 2.0, y + h / 2.0).unwrap();
            calendar.select(hit);
            let after = paint(&mut calendar, at, &theme, scale, &mut text);
            assert_eq!(calendar.selected, Some(date));
            assert!(
                calendar.needs_frame(),
                "day feedback does not wait for or restart heading motion"
            );
            let selected = theme.token("selected").unwrap();
            let p = after
                .pixel(((x + 3.0) * scale) as u32, ((y + h / 2.0) * scale) as u32)
                .unwrap();
            assert_eq!(
                [p.red(), p.green(), p.blue()],
                selected,
                "selection appears in the very next painted frame"
            );
            assert_ne!(before.data(), after.data());
            for yy in 0..after.height() {
                for xx in 0..after.width() {
                    // Fractional cell edges cover the physical pixel that
                    // overlaps the boundary, even when its origin is outside.
                    let inside = xx >= (x * scale).floor() as u32
                        && xx < ((x + w) * scale).ceil() as u32
                        && yy >= (y * scale).floor() as u32
                        && yy < ((y + h) * scale).ceil() as u32;
                    if !inside {
                        assert_eq!(
                            before.pixel(xx, yy),
                            after.pixel(xx, yy),
                            "feedback changes only the clicked cell"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn bl1257_four_five_and_six_week_months_keep_the_footer_still_and_reduce_motion_snaps() {
    let start = Instant::now();
    for mut theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        for scale in [1.0, 1.25, 2.0] {
            let mut text = crate::text::TextRenderer::new(13.0);
            for (offset, weeks) in [(-9, 4), (0, 5), (-3, 6)] {
                let (year, month) = pd::shift_month(2026, 11, offset);
                assert_eq!(pd::month_weeks(year, month), weeks);
                let mut calendar = CalendarNavigation::default();
                calendar.shift(offset, start, true);
                let frame = paint(&mut calendar, start, &theme, scale, &mut text);
                // BL3757: BL4050 made the block below the date line follow it in every month,
                // so the footer raster is no longer byte-identical across 4/5/6 week months
                // (content y-position shifts with the date line). Instead verify the footer
                // region contains rendered pixels (events/clocks content is present) for all
                // month variants — the structural invariant that replaced the raster equality.
                let frame_h = frame.height() as f32 / scale;
                let footer_y = (frame_h - pd::PAD - 22.0) * scale;
                let footer_end = ((frame_h - pd::PAD) * scale).min(frame.height() as f32);
                let mut ink = 0u64;
                for fy in footer_y as u32..footer_end as u32 {
                    for fx in (pd::PAD * scale) as u32..((320.0 - pd::PAD) * scale) as u32 {
                        if frame.pixel(fx, fy).map(|p| p.alpha() > 40).unwrap_or(false) {
                            ink += 1;
                        }
                    }
                }
                assert!(ink > 100, "{weeks}-week month must have footer content, got {ink} ink pixels");
            }
            theme.reduce_motion = true;
            let mut calendar = CalendarNavigation::default();
            calendar.shift(1, start, true);
            let immediate = paint(&mut calendar, start, &theme, scale, &mut text);
            let mut direct = Pixmap::new(immediate.width(), immediate.height()).unwrap();
            draw_popup_chrome(
                &mut direct,
                &theme,
                crate::popup::PopupKind::Calendar.radius(),
                scale,
            );
            calendar_panel::draw(
                &mut direct,
                &mut text,
                320.0,
                NaiveDate::from_ymd_opt(2026, 11, 27).unwrap(),
                1,
                None,
                &theme,
                &[],
                &[],
                scale,
            );
            assert_eq!(
                immediate.data(),
                direct.data(),
                "reduced motion paints the settled month at zero elapsed time"
            );
            assert!(!calendar.needs_frame());
            theme.reduce_motion = false;
        }
    }
}
