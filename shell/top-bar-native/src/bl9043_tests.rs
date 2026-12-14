//! BL9043 (defect/desktop-loop66-round2): three non-glass defects of loop 66's top-bar popovers (04-bar-volume, 04-bar-datetime), each measured on the shipped
//! painters: (1) the Sound popover's no-device hint ran off its card and the window ("Connect speakers or he..."); (2) the calendar's day grid sat 16 px right of
//! the popover's centre because an invisible week-number gutter was reserved while the numbers are hidden; (3) the calendar's Open Calendar action was 28 px
//! tall over a 36 px Date & Time settings footer, two different controls.
use crate::popover_data as pd;
use chrono::NaiveDate;
use tiny_skia::{Color, Pixmap};

fn px(pm: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    let p = pm.pixel(x, y).unwrap().demultiply();
    [p.red(), p.green(), p.blue(), p.alpha()]
}

fn themes() -> [sankasi_ui::theme::Theme; 2] {
    [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()]
}

fn no_device(theme: &sankasi_ui::theme::Theme, scale: f32) -> Pixmap {
    let mut pm = Pixmap::new((200.0 * scale) as u32, (260.0 * scale) as u32).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    let avail = sankasi_audio_state::AudioAvailability { has_output: false, discovering: false };
    crate::draw::draw_volume_master_typed_avail(&mut text, &mut pm, theme, 200.0, 50, false, scale, None, Some(&avail));
    pm
}

/// (1) The hint wraps whole words inside the recovery card: no line is wider than the reason's box, nothing is painted right of the card or past the popover
/// (the old one-line hint ran 170 px from x = 62 in a 200 px popover), both lines carry ink, and the Retry pill keeps clear of the second line.
#[test]
fn bl9043_the_no_device_hint_wraps_inside_its_card_and_clears_the_retry_pill() {
    let mut text = crate::text::TextRenderer::new(13.0);
    text.metrics = cosmic_text::Metrics::new(12.0, 16.0);
    let (_, _, rw, _) = crate::draw::volume_no_device_reason_rect(200.0);
    let lines = crate::draw::wrap_words(&mut text, "Connect speakers or headphones", rw);
    assert!(lines.len() >= 2, "the hint needs more than one line at {rw} px: {lines:?}");
    assert_eq!(lines.join(" "), "Connect speakers or headphones", "no word is lost or split");
    for l in &lines {
        assert!(text.measure_width(l) <= rw + 0.5, "line {l:?} is {} px, wider than {rw}", text.measure_width(l));
    }
    for theme in themes() {
        for scale in [1.0f32, 2.0] {
            let pm = no_device(&theme, scale);
            let (cx, cy, cw, ch) = crate::draw::volume_no_device_card(200.0);
            let (rx, ry, rw, _) = crate::draw::volume_no_device_reason_rect(200.0);
            let (_, py, _, _) = crate::draw::volume_rescan_rect(200.0);
            let s = |v: f32| (v * scale) as u32;
            // nothing right of the card (3 px clear of its rim) inside the card's rows
            for y in s(cy)..s(cy + ch) {
                for x in s(cx + cw + 3.0)..pm.width() {
                    assert_eq!(px(&pm, x, y)[3], 0, "dark={} {scale}x: ink right of the card at ({x},{y})", theme.dark);
                }
            }
            // both hint lines are inked, inside the reason's box
            let ink = |y0: f32, y1: f32| -> usize {
                (s(y0)..s(y1)).flat_map(|y| (s(rx)..s(rx + rw)).map(move |x| (x, y))).filter(|&(x, y)| px(&pm, x, y)[3] > 0).count()
            };
            assert!(ink(ry + 24.0, ry + 40.0) > 20, "dark={} {scale}x: the first hint line is painted", theme.dark);
            assert!(ink(ry + 40.0, ry + 56.0) > 10, "dark={} {scale}x: the second hint line is painted", theme.dark);
            // the Retry pill starts at least 8 px under the second line's box
            assert!(py >= ry + 56.0 + 8.0, "the Retry pill ({py}) keeps clear of the hint's second line (ends {})", ry + 56.0);
            // the card still holds the pill with its 16 px under it
            let (_, by, _, bh) = crate::draw::volume_rescan_rect(200.0);
            assert!((cy + ch) - (by + bh) >= 15.9, "16 px under the Retry pill");
        }
    }
}

fn calendar(theme: &sankasi_ui::theme::Theme, scale: f32) -> Pixmap {
    let probe_height = pd::calendar_height(&pd::PopupContent { cal_events: 0, ..Default::default() });
    let mut pm = Pixmap::new((320.0 * scale) as u32, (probe_height as f32 * scale).ceil() as u32).unwrap();
    pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    super::calendar_panel::draw_levels(&mut pm, &mut text, 320.0, NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(), 0, None, theme, &[], &[], [0.0, 0.0], scale);
    pm
}

/// (2) With the week numbers hidden (the default, BL4399) the seven day columns are centred in the popover: the same margin left and right, and the digits of
/// a full week (6 to 12 December 2026) are centred in their columns on the render. (The opt-in Wk column keeps its gutter and shifts the grid by half of it.)
#[test]
fn bl9043_the_day_grid_is_centred_in_the_popover_when_week_numbers_are_hidden() {
    let _g = super::calendar_panel::WK_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let old = std::env::var_os("SANKASI_CALENDAR_WEEK_NUMBERS");
    std::env::remove_var("SANKASI_CALENDAR_WEEK_NUMBERS");
    assert_eq!(pd::cal_week_gutter(), 0.0, "no gutter without the week numbers");
    for w in [320.0f32, 280.0] {
        let (left, right) = (pd::cal_col_x(w, 0), w - (pd::cal_col_x(w, 6) + pd::CAL_ROW_H));
        assert!((left - right).abs() < 0.01, "{w}: the grid is centred: {left} left, {right} right");
    }
    for theme in themes() {
        let scale = 2.0f32;
        let pm = calendar(&theme, scale);
        // the whole second week row (6..=12 Dec 2026): its ink's horizontal extent is centred on the popover
        let (_, y, _, _) = pd::cal_day_rect(320.0, 2026, 12, 6);
        let mut xs: Vec<u32> = Vec::new();
        for yy in (y * scale) as u32..((y + pd::CAL_ROW_H) * scale) as u32 {
            for x in 0..pm.width() {
                if px(&pm, x, yy)[..3] != theme.panel[..] { xs.push(x); }
            }
        }
        let (lo, hi) = (*xs.iter().min().unwrap() as f32 / scale, (*xs.iter().max().unwrap() + 1) as f32 / scale);
        let centre = (lo + hi) / 2.0;
        assert!((centre - 160.0).abs() <= 3.0, "dark={}: the week's ink is centred at {centre}, the popover at 160 (ink {lo}..{hi})", theme.dark);
    }
    if let Some(v) = old { std::env::set_var("SANKASI_CALENDAR_WEEK_NUMBERS", v); }
}

/// (3) The calendar's two footer actions are the same control: equal height (36 px) and the same width and left edge.
#[test]
fn bl9043_open_calendar_and_the_settings_footer_are_the_same_height() {
    let c = pd::PopupContent { cal_events: 0, cal_action: true, ..Default::default() };
    let (ax, ay, aw, ah) = pd::calendar_action_rect(&c, 320.0).expect("the Open Calendar action shows");
    let link = pd::calendar_link(&c);
    assert_eq!(ah, link.h, "Open Calendar ({ah} px) is as tall as the Date & Time settings footer ({} px)", link.h);
    assert_eq!((ax, aw), (pd::PAD, 320.0 - 2.0 * pd::PAD), "and spans the same inner width");
    assert!(link.top >= ay + ah, "the footer sits under the action");
}
