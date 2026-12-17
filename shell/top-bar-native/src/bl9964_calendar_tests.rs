//! BL9964 (review0714/invoked-overlays-blank): the calendar popover must show its grid and be fully
//! open within 200 ms of the invocation, on the paths a capture reads.
//!
//! - the open motion: the calendar popover opens on the shell's 140 ms token, so 200 ms after
//!   `popup_frame` starts it, `PopoverFrame` is the resting endpoint (opacity 1.0, done).
//! - the grid itself: rendered through the shipped `calendar_panel::draw` at scale 1 and 2 on both
//!   themes, every day cell of the shown month carries ink (its date figure), today carries its
//!   accent disc, and the whole grid fits the popover height (nothing truncated).
use super::*;
use crate::motion;
use tiny_skia::{Color, Pixmap};

fn ink_runs(pm: &Pixmap, rect: (f32, f32, f32, f32), bg: [u8; 3], scale: f32) -> u32 {
    let (x, y, w, h) = rect;
    let mut n = 0u32;
    let mut py = (y * scale).floor() as u32;
    while py < ((y + h) * scale).ceil() as u32 && py < pm.height() {
        let mut px = (x * scale).floor() as u32;
        while px < ((x + w) * scale).ceil() as u32 && px < pm.width() {
            let p = pm.pixel(px, py).unwrap();
            let c = [p.red(), p.green(), p.blue()];
            if c != bg {
                n += 1;
            }
            px += 1;
        }
        py += 1;
    }
    n
}

/// The calendar popover is fully open 200 ms after it is invoked: the shell's open token is 140 ms,
/// so at 200 ms the frame is the resting endpoint (and the BL5319 configure gate cannot delay the
/// endpoint past the token once the surface is configured - the settled capture waits longer).
#[test]
fn bl9964_calendar_popover_is_fully_open_200ms_after_it_is_invoked() {
    assert_eq!(motion::popover_duration_kind(false, true, false), 140.0,
        "the calendar popover (not the control centre, not notifications) opens on the 140 ms token");
    let f = motion::popover_frame(true, 200.0, false);
    assert!(f.done, "200 ms after the open starts the motion is done");
    assert!((f.opacity - 1.0).abs() < 1e-6, "and it is at full opacity: {:?}", f);
    assert_eq!(f.dy_px, 0.0, "and at rest position");
    // and the retargeted path the shipped popup_frame uses agrees
    let from = motion::popover_frame(true, 0.0, false);
    let r = motion::popover_frame_from_kind(false, from, true, 200.0, false);
    assert!(r.done && (r.opacity - 1.0).abs() < 1e-6, "the retargeted open settles too: {:?}", r);
}

/// Rendered grid: every day cell of the shown month shows its date figure, today shows its accent
/// disc, and the grid fits inside the popover height (look-and-feel: nothing truncated).
#[test]
fn bl9964_calendar_grid_renders_with_a_figure_in_every_day_cell() {
    let today = chrono::Local::now().date_naive();
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0f32, 2.0] {
            let height = pd::calendar_height(&pd::PopupContent::default());
            let mut pm = Pixmap::new((320.0 * scale) as u32, (height as f32 * scale).ceil() as u32).unwrap();
            pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
            let mut text = crate::text::TextRenderer::new(13.0);
            draw(&mut pm, &mut text, 320.0, today, 0, None, &theme, &[], &[], scale);
            // the month has its days: scan the first and last day cells of the shown month for ink
            let (year, month) = (today.year(), today.month());
            let first = chrono::NaiveDate::from_ymd_opt(year, month, 1).unwrap();
            let next = if month == 12 {
                chrono::NaiveDate::from_ymd_opt(year + 1, 1, 1).unwrap()
            } else {
                chrono::NaiveDate::from_ymd_opt(year, month + 1, 1).unwrap()
            };
            let days = (next - first).num_days() as u32;
            let mut empty: Vec<u32> = vec![];
            for day in 1..=days {
                let rect = pd::cal_day_rect(320.0, year, month, day);
                if rect.2 == 0.0 {
                    continue; // a leading blank cell before the 1st
                }
                let ink = ink_runs(&pm, rect, theme.panel, scale);
                if ink < 4 {
                    empty.push(day);
                }
            }
            assert!(empty.is_empty(), "{:?} scale {}: day cells with no figure: {empty:?}", theme.dark, scale);
            // today's cell carries its white disc (BL5320: white, never the accent)
            if (year, month) == (today.year(), today.month()) {
                let (tx, ty, tw, th) = pd::cal_day_rect(320.0, year, month, today.day());
                // count the near-white pixels of the disc inside today's cell
                let mut disc_px = 0u32;
                let mut py = (ty * scale).floor() as u32;
                while py < ((ty + th) * scale).ceil() as u32 && py < pm.height() {
                    let mut px = (tx * scale).floor() as u32;
                    while px < ((tx + tw) * scale).ceil() as u32 && px < pm.width() {
                        let p = pm.pixel(px, py).unwrap();
                        if p.red() > 235 && p.green() > 235 && p.blue() > 235 {
                            disc_px += 1;
                        }
                        px += 1;
                    }
                    py += 1;
                }
                assert!(disc_px >= 20, "today's cell carries its white disc (BL5320): {disc_px} white pixels in {tw}x{th} cell");
            }
            // nothing truncated: the last day cell's bottom sits inside the popover height
            let last = pd::cal_day_rect(320.0, year, month, days);
            assert!(last.1 + last.3 <= height as f32 + 0.5,
                "{:?} scale {}: the grid overflows the popover ({} > {})", theme.dark, scale, last.1 + last.3, height);
        }
    }
}